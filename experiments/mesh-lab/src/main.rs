use blake3::Hasher;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use ring::rand::SecureRandom;
use ring::{aead, rand};
use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

type NodeId = u64;
type Cid = [u8; 32];
type LabResult<T> = Result<T, String>;

const LINK_TIMEOUT_MS: u64 = 2_000;
const AGREEMENT_LIFETIME_MS: u64 = 60_000;
const DEFAULT_SHARD_BYTES: usize = 64 * 1024;

#[derive(Debug)]
struct Identity {
    id: NodeId,
    public: [u8; 32],
    signing: SigningKey,
}

impl Identity {
    fn from_seed(seed: [u8; 32]) -> Self {
        let signing = SigningKey::from_bytes(&seed);
        let public = signing.verifying_key().to_bytes();
        let id = id_from_public_key(&public);
        Self {
            id,
            public,
            signing,
        }
    }

    fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing.sign(message).to_bytes()
    }
}

fn id_from_public_key(public: &[u8; 32]) -> NodeId {
    let digest = blake3::hash(public);
    u64::from_be_bytes(digest.as_bytes()[..8].try_into().expect("8-byte id"))
}

#[derive(Clone, Copy, Debug)]
struct Terms {
    quota_bytes: u64,
    max_shard_bytes: u64,
    reciprocal_quota_bytes: u64,
    min_uptime_permille: u16,
    expires_at_ms: u64,
}

#[derive(Clone, Debug)]
struct Agreement {
    owner_id: NodeId,
    holder_id: NodeId,
    owner_public: [u8; 32],
    holder_public: [u8; 32],
    terms: Terms,
    owner_signature: [u8; 64],
    holder_signature: [u8; 64],
}

impl Agreement {
    fn between(owner: &Identity, holder: &Identity, terms: Terms) -> Self {
        let mut value = Self {
            owner_id: owner.id,
            holder_id: holder.id,
            owner_public: owner.public,
            holder_public: holder.public,
            terms,
            owner_signature: [0; 64],
            holder_signature: [0; 64],
        };
        let unsigned = value.canonical_bytes();
        value.owner_signature = owner.sign(&unsigned);
        let mut accepted = unsigned;
        accepted.extend_from_slice(&value.owner_signature);
        value.holder_signature = holder.sign(&accepted);
        value
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(128);
        bytes.extend_from_slice(b"helix-mesh-agreement-v1\0");
        bytes.extend_from_slice(&self.owner_id.to_be_bytes());
        bytes.extend_from_slice(&self.holder_id.to_be_bytes());
        bytes.extend_from_slice(&self.terms.quota_bytes.to_be_bytes());
        bytes.extend_from_slice(&self.terms.max_shard_bytes.to_be_bytes());
        bytes.extend_from_slice(&self.terms.reciprocal_quota_bytes.to_be_bytes());
        bytes.extend_from_slice(&self.terms.min_uptime_permille.to_be_bytes());
        bytes.extend_from_slice(&self.terms.expires_at_ms.to_be_bytes());
        bytes
    }

    fn verify(&self) -> bool {
        if id_from_public_key(&self.owner_public) != self.owner_id
            || id_from_public_key(&self.holder_public) != self.holder_id
            || self.terms.quota_bytes == 0
            || self.terms.max_shard_bytes == 0
            || self.terms.min_uptime_permille > 1_000
        {
            return false;
        }
        let Ok(owner) = VerifyingKey::from_bytes(&self.owner_public) else {
            return false;
        };
        let Ok(holder) = VerifyingKey::from_bytes(&self.holder_public) else {
            return false;
        };
        let unsigned = self.canonical_bytes();
        let owner_signature = Signature::from_bytes(&self.owner_signature);
        if owner.verify_strict(&unsigned, &owner_signature).is_err() {
            return false;
        }
        let mut accepted = unsigned;
        accepted.extend_from_slice(&self.owner_signature);
        let holder_signature = Signature::from_bytes(&self.holder_signature);
        holder.verify_strict(&accepted, &holder_signature).is_ok()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LinkRole {
    Primary,
    Fallback,
}

#[derive(Clone, Debug)]
struct LinkHint {
    peer: usize,
    peer_id: NodeId,
    role: LinkRole,
    latency_us: u32,
    available_bytes: u64,
    last_heartbeat_ms: u64,
    online: bool,
}

#[derive(Debug)]
struct Peer {
    identity: Identity,
    primary: Vec<usize>,
    fallback: Vec<usize>,
    links: Vec<LinkHint>,
    alive: bool,
    capacity_bytes: u64,
    used_bytes: u64,
    owner_used: HashMap<NodeId, u64>,
    shards: HashMap<Cid, Vec<u8>>,
}

impl Peer {
    fn store_shard(
        &mut self,
        owner: NodeId,
        cid: Cid,
        bytes: &[u8],
        agreement: &Agreement,
        now_ms: u64,
    ) -> LabResult<()> {
        if !self.alive {
            return Err("peer is offline".into());
        }
        if !agreement.verify()
            || agreement.owner_id != owner
            || agreement.holder_id != self.identity.id
            || agreement.terms.expires_at_ms < now_ms
            || bytes.len() as u64 > agreement.terms.max_shard_bytes
        {
            return Err("agreement rejected".into());
        }
        if blake3::hash(bytes).as_bytes() != &cid {
            return Err("content hash mismatch".into());
        }
        if let Some(existing) = self.shards.get(&cid) {
            return if existing == bytes {
                Ok(())
            } else {
                Err("content-address collision".into())
            };
        }
        let owner_usage = self.owner_used.get(&owner).copied().unwrap_or(0);
        if owner_usage + bytes.len() as u64 > agreement.terms.quota_bytes {
            return Err("owner quota exceeded".into());
        }
        if self.used_bytes + bytes.len() as u64 > self.capacity_bytes {
            return Err("peer capacity exceeded".into());
        }
        self.shards.insert(cid, bytes.to_vec());
        self.used_bytes += bytes.len() as u64;
        *self.owner_used.entry(owner).or_insert(0) += bytes.len() as u64;
        Ok(())
    }
}

#[derive(Debug)]
struct RouteResult {
    success: bool,
    hops: usize,
    estimated_latency_us: u64,
}

#[derive(Debug)]
struct Mesh {
    peers: Vec<Peer>,
    ring_order: Vec<usize>,
    ring_rank: Vec<usize>,
    owner_quota_bytes: u64,
}

impl Mesh {
    fn new(side: usize, capacity_bytes: u64) -> LabResult<Self> {
        if side < 2 {
            return Err("diamond lattice side must be at least 2".into());
        }
        let count = 2 * side * side * side;
        let mut peers = Vec::with_capacity(count);
        for x in 0..side {
            for y in 0..side {
                for z in 0..side {
                    for sublattice_b in [false, true] {
                        let mut seed_hasher = Hasher::new();
                        seed_hasher.update(b"helix-mesh-lab-peer-v1\0");
                        seed_hasher.update(&(x as u64).to_be_bytes());
                        seed_hasher.update(&(y as u64).to_be_bytes());
                        seed_hasher.update(&(z as u64).to_be_bytes());
                        seed_hasher.update(&[u8::from(sublattice_b)]);
                        let seed = *seed_hasher.finalize().as_bytes();
                        peers.push(Peer {
                            identity: Identity::from_seed(seed),
                            primary: Vec::with_capacity(4),
                            fallback: Vec::with_capacity(2),
                            links: Vec::with_capacity(6),
                            alive: true,
                            capacity_bytes,
                            used_bytes: 0,
                            owner_used: HashMap::new(),
                            shards: HashMap::new(),
                        });
                    }
                }
            }
        }

        let index = |x: usize, y: usize, z: usize, b: bool| {
            (((x * side + y) * side + z) * 2) + usize::from(b)
        };
        for x in 0..side {
            for y in 0..side {
                for z in 0..side {
                    let a = index(x, y, z, false);
                    let b = index(x, y, z, true);
                    peers[a].primary = vec![
                        b,
                        index((x + side - 1) % side, y, z, true),
                        index(x, (y + side - 1) % side, z, true),
                        index(x, y, (z + side - 1) % side, true),
                    ];
                    peers[b].primary = vec![
                        a,
                        index((x + 1) % side, y, z, false),
                        index(x, (y + 1) % side, z, false),
                        index(x, y, (z + 1) % side, false),
                    ];
                }
            }
        }

        let mut ring_order: Vec<usize> = (0..count).collect();
        ring_order.sort_by_key(|peer| peers[*peer].identity.id);
        let mut ring_rank = vec![0; count];
        for (rank, peer) in ring_order.iter().copied().enumerate() {
            ring_rank[peer] = rank;
        }
        for rank in 0..count {
            let peer = ring_order[rank];
            peers[peer].fallback = vec![
                ring_order[(rank + count - 1) % count],
                ring_order[(rank + 1) % count],
            ];
        }

        for peer in 0..count {
            let mut seen = HashSet::new();
            let source_id = peers[peer].identity.id;
            let primary = peers[peer].primary.clone();
            let fallback = peers[peer].fallback.clone();
            for neighbor in primary {
                if seen.insert(neighbor) {
                    let peer_id = peers[neighbor].identity.id;
                    let latency_us = link_latency_us(source_id, peer_id);
                    peers[peer].links.push(LinkHint {
                        peer: neighbor,
                        peer_id,
                        role: LinkRole::Primary,
                        latency_us,
                        available_bytes: capacity_bytes,
                        last_heartbeat_ms: 0,
                        online: true,
                    });
                }
            }
            for neighbor in fallback {
                if seen.insert(neighbor) {
                    let peer_id = peers[neighbor].identity.id;
                    let latency_us = link_latency_us(source_id, peer_id);
                    peers[peer].links.push(LinkHint {
                        peer: neighbor,
                        peer_id,
                        role: LinkRole::Fallback,
                        latency_us,
                        available_bytes: capacity_bytes,
                        last_heartbeat_ms: 0,
                        online: true,
                    });
                }
            }
        }
        Ok(Self {
            peers,
            ring_order,
            ring_rank,
            owner_quota_bytes: 8 * 1024 * 1024,
        })
    }

    fn count(&self) -> usize {
        self.peers.len()
    }

    fn heartbeat_all(&mut self, now_ms: u64) {
        let alive: Vec<bool> = self.peers.iter().map(|peer| peer.alive).collect();
        let capacity: Vec<u64> = self
            .peers
            .iter()
            .map(|peer| peer.capacity_bytes - peer.used_bytes)
            .collect();
        for peer_index in 0..self.peers.len() {
            for link in &mut self.peers[peer_index].links {
                link.available_bytes = capacity[link.peer];
                link.online = alive[peer_index] && alive[link.peer];
                if link.online {
                    link.last_heartbeat_ms = now_ms;
                }
            }
        }
    }

    fn responsible_peer(&self, key: u64) -> usize {
        let position = self
            .ring_order
            .partition_point(|peer| self.peers[*peer].identity.id < key);
        let start = if position == self.ring_order.len() {
            0
        } else {
            position
        };
        for offset in 0..self.ring_order.len() {
            let peer = self.ring_order[(start + offset) % self.ring_order.len()];
            if self.peers[peer].alive {
                return peer;
            }
        }
        self.ring_order[0]
    }

    fn route_to_key(&self, source: usize, key: u64, now_ms: u64, timeout_ms: u64) -> RouteResult {
        let destination = self.responsible_peer(key);
        self.route_to_peer(source, destination, now_ms, timeout_ms)
    }

    fn route_to_peer(
        &self,
        source: usize,
        destination: usize,
        now_ms: u64,
        timeout_ms: u64,
    ) -> RouteResult {
        let destination_id = self.peers[destination].identity.id;
        let mut current = source;
        let mut hops = 0;
        let mut estimated_latency_us = 0;
        let max_hops = self.peers.len();
        while hops <= max_hops {
            if !self.peers[current].alive {
                return RouteResult {
                    success: false,
                    hops,
                    estimated_latency_us,
                };
            }
            if current == destination {
                return RouteResult {
                    success: true,
                    hops,
                    estimated_latency_us,
                };
            }
            let current_id = self.peers[current].identity.id;
            let total_progress = clockwise_distance(current_id, destination_id);
            let mut best: Option<(&LinkHint, u64)> = None;
            for link in &self.peers[current].links {
                if !link.online || now_ms.saturating_sub(link.last_heartbeat_ms) > timeout_ms {
                    continue;
                }
                let progress = clockwise_distance(current_id, link.peer_id);
                if progress == 0 || progress > total_progress {
                    continue;
                }
                let replace = match best {
                    None => true,
                    Some((old, old_progress)) => {
                        progress > old_progress
                            || (progress == old_progress
                                && (link.latency_us < old.latency_us
                                    || (link.latency_us == old.latency_us
                                        && link.available_bytes > old.available_bytes)))
                    }
                };
                if replace {
                    best = Some((link, progress));
                }
            }
            let Some((next, _)) = best else {
                return RouteResult {
                    success: false,
                    hops,
                    estimated_latency_us,
                };
            };
            estimated_latency_us += u64::from(next.latency_us);
            current = next.peer;
            hops += 1;
        }
        RouteResult {
            success: false,
            hops,
            estimated_latency_us,
        }
    }

    fn shortest_hop_route(
        &self,
        source: usize,
        destination: usize,
        now_ms: u64,
        timeout_ms: u64,
    ) -> RouteResult {
        if !self.peers[source].alive || !self.peers[destination].alive {
            return RouteResult {
                success: false,
                hops: 0,
                estimated_latency_us: 0,
            };
        }
        let mut parent = vec![None; self.count()];
        let mut queue = VecDeque::from([source]);
        parent[source] = Some(source);
        while let Some(current) = queue.pop_front() {
            if current == destination {
                break;
            }
            if !self.peers[current].alive {
                continue;
            }
            for link in &self.peers[current].links {
                if !link.online
                    || !self.peers[link.peer].alive
                    || now_ms.saturating_sub(link.last_heartbeat_ms) > timeout_ms
                    || parent[link.peer].is_some()
                {
                    continue;
                }
                parent[link.peer] = Some(current);
                queue.push_back(link.peer);
            }
        }
        if parent[destination].is_none() {
            return RouteResult {
                success: false,
                hops: 0,
                estimated_latency_us: 0,
            };
        }
        let mut path = vec![destination];
        while *path.last().expect("path includes destination") != source {
            let current = *path.last().expect("path includes destination");
            let Some(previous) = parent[current] else {
                return RouteResult {
                    success: false,
                    hops: 0,
                    estimated_latency_us: 0,
                };
            };
            path.push(previous);
        }
        path.reverse();
        let estimated_latency_us = path
            .windows(2)
            .map(|pair| {
                self.peers[pair[0]]
                    .links
                    .iter()
                    .find(|link| link.peer == pair[1])
                    .map(|link| u64::from(link.latency_us))
                    .unwrap_or(0)
            })
            .sum();
        RouteResult {
            success: true,
            hops: path.len() - 1,
            estimated_latency_us,
        }
    }

    fn ring_candidates_from(&self, start_peer: usize) -> impl Iterator<Item = usize> + '_ {
        let start_rank = self.ring_rank[start_peer];
        (0..self.ring_order.len())
            .map(move |offset| self.ring_order[(start_rank + offset) % self.ring_order.len()])
    }

    fn put_encrypted(
        &mut self,
        owner: &Identity,
        entry_peer: usize,
        plaintext: &[u8],
        shard_bytes: usize,
        replica_count: usize,
        now_ms: u64,
    ) -> LabResult<EncryptedObject> {
        if shard_bytes == 0 || replica_count == 0 {
            return Err("shard size and replication factor must be positive".into());
        }
        let (key, nonce, ciphertext) = encrypt_client_side(plaintext)?;
        let mut manifest = EncryptedObject {
            key,
            nonce,
            plaintext_len: plaintext.len(),
            ciphertext_len: ciphertext.len(),
            shards: Vec::new(),
        };
        for chunk in ciphertext.chunks(shard_bytes) {
            let cid = *blake3::hash(chunk).as_bytes();
            let ring_start = self.responsible_peer(cid_key(&cid));
            let mut replicas = Vec::with_capacity(replica_count);
            let candidates: Vec<usize> = self.ring_candidates_from(ring_start).collect();
            for peer_index in candidates {
                if replicas.len() == replica_count {
                    break;
                }
                if !self.peers[peer_index].alive || replicas.contains(&peer_index) {
                    continue;
                }
                let route = self.route_to_peer(entry_peer, peer_index, now_ms, LINK_TIMEOUT_MS);
                if !route.success {
                    continue;
                }
                let agreement = Agreement::between(
                    owner,
                    &self.peers[peer_index].identity,
                    Terms {
                        quota_bytes: self.owner_quota_bytes,
                        max_shard_bytes: shard_bytes as u64,
                        reciprocal_quota_bytes: self.owner_quota_bytes,
                        min_uptime_permille: 900,
                        expires_at_ms: now_ms + AGREEMENT_LIFETIME_MS,
                    },
                );
                if self.peers[peer_index]
                    .store_shard(owner.id, cid, chunk, &agreement, now_ms)
                    .is_ok()
                {
                    replicas.push(peer_index);
                }
            }
            if replicas.len() != replica_count {
                return Err(format!(
                    "only placed {}/{} replicas for shard",
                    replicas.len(),
                    replica_count
                ));
            }
            manifest.shards.push(ShardMeta {
                cid,
                bytes: chunk.len(),
                replicas,
            });
        }
        Ok(manifest)
    }

    fn read_decrypt(&self, object: &EncryptedObject) -> LabResult<Vec<u8>> {
        let mut ciphertext = Vec::with_capacity(object.ciphertext_len);
        for shard in &object.shards {
            let mut found = None;
            for peer_index in &shard.replicas {
                let peer = &self.peers[*peer_index];
                if !peer.alive {
                    continue;
                }
                if let Some(bytes) = peer.shards.get(&shard.cid) {
                    if bytes.len() == shard.bytes && blake3::hash(bytes).as_bytes() == &shard.cid {
                        found = Some(bytes.as_slice());
                        break;
                    }
                }
            }
            let Some(bytes) = found else {
                return Err("no valid replica remains for shard".into());
            };
            ciphertext.extend_from_slice(bytes);
        }
        if ciphertext.len() != object.ciphertext_len {
            return Err("reassembled ciphertext length mismatch".into());
        }
        let plaintext = decrypt_client_side(&object.key, &object.nonce, &ciphertext)?;
        if plaintext.len() != object.plaintext_len {
            return Err("decrypted plaintext length mismatch".into());
        }
        Ok(plaintext)
    }

    fn heal(
        &mut self,
        owner: &Identity,
        object: &mut EncryptedObject,
        replica_count: usize,
        entry_peer: usize,
        now_ms: u64,
    ) -> LabResult<HealReport> {
        let mut repaired_shards = 0;
        let mut repaired_bytes = 0;
        for shard in &mut object.shards {
            let mut valid = Vec::new();
            for peer_index in &shard.replicas {
                let peer = &self.peers[*peer_index];
                if peer.alive
                    && peer
                        .shards
                        .get(&shard.cid)
                        .is_some_and(|data| blake3::hash(data).as_bytes() == &shard.cid)
                {
                    valid.push(*peer_index);
                }
            }
            if valid.is_empty() {
                return Err("cannot heal: every replica is offline or corrupt".into());
            }
            if valid.len() >= replica_count {
                shard.replicas = valid;
                continue;
            }
            let bytes = self.peers[valid[0]].shards[&shard.cid].clone();
            let ring_start = self.responsible_peer(cid_key(&shard.cid));
            for peer_index in self.ring_candidates_from(ring_start).collect::<Vec<_>>() {
                if valid.len() >= replica_count {
                    break;
                }
                if !self.peers[peer_index].alive || valid.contains(&peer_index) {
                    continue;
                }
                if !self
                    .route_to_peer(entry_peer, peer_index, now_ms, LINK_TIMEOUT_MS)
                    .success
                {
                    continue;
                }
                let agreement = Agreement::between(
                    owner,
                    &self.peers[peer_index].identity,
                    Terms {
                        quota_bytes: self.owner_quota_bytes,
                        max_shard_bytes: bytes.len() as u64,
                        reciprocal_quota_bytes: self.owner_quota_bytes,
                        min_uptime_permille: 900,
                        expires_at_ms: now_ms + AGREEMENT_LIFETIME_MS,
                    },
                );
                if self.peers[peer_index]
                    .store_shard(owner.id, shard.cid, &bytes, &agreement, now_ms)
                    .is_ok()
                {
                    valid.push(peer_index);
                    repaired_bytes += bytes.len();
                }
            }
            if valid.len() < replica_count {
                return Err(format!(
                    "healing stopped at {}/{} copies",
                    valid.len(),
                    replica_count
                ));
            }
            repaired_shards += 1;
            shard.replicas = valid;
        }
        Ok(HealReport {
            repaired_shards,
            repaired_bytes,
        })
    }

    fn max_degree(&self) -> usize {
        self.peers
            .iter()
            .map(|peer| peer.links.len())
            .max()
            .unwrap_or(0)
    }

    fn max_role_degree(&self, role: LinkRole) -> usize {
        self.peers
            .iter()
            .map(|peer| peer.links.iter().filter(|link| link.role == role).count())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug)]
struct ShardMeta {
    cid: Cid,
    bytes: usize,
    replicas: Vec<usize>,
}

#[derive(Debug)]
struct EncryptedObject {
    key: [u8; 32],
    nonce: [u8; 12],
    plaintext_len: usize,
    ciphertext_len: usize,
    shards: Vec<ShardMeta>,
}

#[derive(Debug)]
struct HealReport {
    repaired_shards: usize,
    repaired_bytes: usize,
}

fn encrypt_client_side(plaintext: &[u8]) -> LabResult<([u8; 32], [u8; 12], Vec<u8>)> {
    let rng = rand::SystemRandom::new();
    let mut key = [0u8; 32];
    let mut nonce = [0u8; 12];
    rng.fill(&mut key)
        .map_err(|_| "secure random key generation failed")?;
    rng.fill(&mut nonce)
        .map_err(|_| "secure random nonce generation failed")?;
    let unbound = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &key)
        .map_err(|_| "AEAD key construction failed")?;
    let cipher = aead::LessSafeKey::new(unbound);
    let mut ciphertext = plaintext.to_vec();
    cipher
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut ciphertext,
        )
        .map_err(|_| "client-side encryption failed")?;
    Ok((key, nonce, ciphertext))
}

fn decrypt_client_side(key: &[u8; 32], nonce: &[u8; 12], ciphertext: &[u8]) -> LabResult<Vec<u8>> {
    let unbound = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, key)
        .map_err(|_| "AEAD key construction failed")?;
    let cipher = aead::LessSafeKey::new(unbound);
    let mut plaintext = ciphertext.to_vec();
    let opened = cipher
        .open_in_place(
            aead::Nonce::assume_unique_for_key(*nonce),
            aead::Aad::empty(),
            &mut plaintext,
        )
        .map_err(|_| "ciphertext authentication failed")?;
    Ok(opened.to_vec())
}

fn clockwise_distance(from: NodeId, to: NodeId) -> u64 {
    to.wrapping_sub(from)
}

fn cid_key(cid: &Cid) -> u64 {
    u64::from_be_bytes(cid[..8].try_into().expect("8-byte key"))
}

fn link_latency_us(a: NodeId, b: NodeId) -> u32 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    let mut hasher = Hasher::new();
    hasher.update(b"helix-mesh-lab-latency-v1\0");
    hasher.update(&lo.to_be_bytes());
    hasher.update(&hi.to_be_bytes());
    let digest = hasher.finalize();
    250 + (u32::from_be_bytes(digest.as_bytes()[..4].try_into().expect("4-byte sample")) % 4_750)
}

#[derive(Debug, Clone)]
struct Config {
    side: usize,
    route_queries: usize,
    payload_bytes: usize,
    storage_iterations: usize,
    replicas: usize,
    shard_bytes: usize,
    node_capacity_bytes: u64,
    owner_quota_bytes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            side: 4,
            route_queries: 5_000,
            payload_bytes: 256 * 1024,
            storage_iterations: 8,
            replicas: 3,
            shard_bytes: DEFAULT_SHARD_BYTES,
            node_capacity_bytes: 64 * 1024 * 1024,
            owner_quota_bytes: 8 * 1024 * 1024,
        }
    }
}

impl Config {
    fn load(path: &Path) -> LabResult<Self> {
        let mut config = Self::default();
        let source =
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        for line in source.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("invalid config line: {line}"));
            };
            let value = value.trim();
            match key.trim() {
                "side" => config.side = parse_value(value, key)?,
                "route_queries" => config.route_queries = parse_value(value, key)?,
                "payload_bytes" => config.payload_bytes = parse_value(value, key)?,
                "storage_iterations" => config.storage_iterations = parse_value(value, key)?,
                "replicas" => config.replicas = parse_value(value, key)?,
                "shard_bytes" => config.shard_bytes = parse_value(value, key)?,
                "node_capacity_bytes" => config.node_capacity_bytes = parse_value(value, key)?,
                "owner_quota_bytes" => config.owner_quota_bytes = parse_value(value, key)?,
                unknown => return Err(format!("unknown config key: {unknown}")),
            }
        }
        if config.side < 2
            || config.route_queries == 0
            || config.storage_iterations == 0
            || config.replicas < 2
        {
            return Err(
                "side>=2, route_queries>0, storage_iterations>0, replicas>=2 required".into(),
            );
        }
        if config.shard_bytes == 0
            || config.payload_bytes == 0
            || config.node_capacity_bytes == 0
            || config.owner_quota_bytes == 0
        {
            return Err("byte sizes and quotas must be positive".into());
        }
        Ok(config)
    }
}

fn parse_value<T: std::str::FromStr>(value: &str, key: &str) -> LabResult<T> {
    value
        .parse()
        .map_err(|_| format!("invalid value for {key}: {value}"))
}

fn deterministic_bytes(len: usize, mut state: u64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_be_bytes());
    }
    bytes.truncate(len);
    bytes
}

fn percentile(sorted: &[usize], pct: usize) -> usize {
    if sorted.is_empty() {
        return 0;
    }
    let index = ((sorted.len() - 1) * pct).div_ceil(100);
    sorted[index.min(sorted.len() - 1)]
}

#[derive(Debug)]
struct RouteMeasurement {
    hops: Vec<usize>,
    successes: usize,
    average_hops: f64,
    average_latency_ms: f64,
    lookups_per_second: f64,
    elapsed: Duration,
}

fn measure_routes(mesh: &Mesh, queries: &[(usize, u64)], shortest_hop: bool) -> RouteMeasurement {
    let started = Instant::now();
    let mut hops = Vec::with_capacity(queries.len());
    let mut estimated_latency = 0u64;
    let mut successes = 0usize;
    for (source, target_key) in queries {
        let destination = mesh.responsible_peer(*target_key);
        let route = if shortest_hop {
            mesh.shortest_hop_route(*source, destination, 1_000, LINK_TIMEOUT_MS)
        } else {
            mesh.route_to_key(*source, *target_key, 1_000, LINK_TIMEOUT_MS)
        };
        if route.success {
            successes += 1;
            hops.push(route.hops);
            estimated_latency += route.estimated_latency_us;
        }
    }
    let elapsed = started.elapsed();
    let average_hops = if hops.is_empty() {
        0.0
    } else {
        hops.iter().sum::<usize>() as f64 / hops.len() as f64
    };
    let average_latency_ms = if successes == 0 {
        0.0
    } else {
        estimated_latency as f64 / successes as f64 / 1_000.0
    };
    let lookups_per_second = queries.len() as f64 / elapsed.as_secs_f64();
    RouteMeasurement {
        hops,
        successes,
        average_hops,
        average_latency_ms,
        lookups_per_second,
        elapsed,
    }
}

fn run_bench(config_path: &Path, output_path: &Path) -> LabResult<()> {
    let config = Config::load(config_path)?;
    let mut csv = String::from("scenario,side,nodes,samples,success_pct,avg_hops,p50_hops,p95_hops,p99_hops,avg_estimated_link_ms,measured_ops_per_sec,max_neighbor_degree,detail\n");
    println!("HELIX mesh lab — deterministic local simulation, no socket traffic");
    println!(
        "topology: periodic diamond-cubic graph; 4 primary links + up to 2 keyspace fallbacks"
    );
    println!("route policies: greedy key-space forwarding vs BFS shortest-hop graph oracle");
    println!("crypto: ChaCha20-Poly1305 before 64 KiB sharding; Ed25519 dual-signed storage terms; BLAKE3 CIDs");

    for side in [2usize, 3, 4, 5, config.side.max(6)] {
        let build_start = Instant::now();
        let mesh = Mesh::new(side, config.node_capacity_bytes)?;
        let build_time = build_start.elapsed();
        let mut state = 0x9e37_79b9_7f4a_7c15u64 ^ side as u64;
        let mut queries = Vec::with_capacity(config.route_queries);
        for _ in 0..config.route_queries {
            state = xorshift(state);
            let source = (state as usize) % mesh.count();
            state = xorshift(state);
            queries.push((source, state));
        }
        let measurements = [
            ("greedy", measure_routes(&mesh, &queries, false)),
            ("shortest_hop", measure_routes(&mesh, &queries, true)),
        ];
        for (name, mut measurement) in measurements {
            measurement.hops.sort_unstable();
            let success_pct = measurement.successes as f64 * 100.0 / config.route_queries as f64;
            println!("route={name} side={side} nodes={} success={success_pct:.2}% hops avg={:.2} p50={} p95={} p99={} simulated-link={:.3}ms measured={:.0} lookups/s build={:.2}ms degrees=primary:{} fallback:{} total:{}", mesh.count(), measurement.average_hops, percentile(&measurement.hops, 50), percentile(&measurement.hops, 95), percentile(&measurement.hops, 99), measurement.average_latency_ms, measurement.lookups_per_second, build_time.as_secs_f64() * 1_000.0, mesh.max_role_degree(LinkRole::Primary), mesh.max_role_degree(LinkRole::Fallback), mesh.max_degree());
            csv.push_str(&format!("{name},{side},{},{},{success_pct:.3},{:.3},{},{},{},{:.6},{:.3},{},build_ms={:.3};route_ms={:.3}\n", mesh.count(), config.route_queries, measurement.average_hops, percentile(&measurement.hops, 50), percentile(&measurement.hops, 95), percentile(&measurement.hops, 99), measurement.average_latency_ms, measurement.lookups_per_second, mesh.max_degree(), build_time.as_secs_f64() * 1_000.0, measurement.elapsed.as_secs_f64() * 1_000.0));
        }
    }

    let storage_side = config.side.max(3);
    let mut mesh = Mesh::new(storage_side, config.node_capacity_bytes)?;
    mesh.owner_quota_bytes = config.owner_quota_bytes;
    mesh.heartbeat_all(1_000);
    let owner = Identity::from_seed(*blake3::hash(b"helix-mesh-lab-benchmark-owner-v1").as_bytes());
    let mut objects = Vec::with_capacity(config.storage_iterations);
    let mut put_time = Duration::ZERO;
    let mut get_time = Duration::ZERO;
    let mut bytes_written = 0u64;
    let mut stored_bytes = 0u64;
    let total_start = Instant::now();
    for iteration in 0..config.storage_iterations {
        let payload = deterministic_bytes(config.payload_bytes, 0xfeed_beef ^ iteration as u64);
        let start = Instant::now();
        let object = mesh.put_encrypted(
            &owner,
            0,
            &payload,
            config.shard_bytes,
            config.replicas,
            1_000,
        )?;
        put_time += start.elapsed();
        let start = Instant::now();
        let restored = mesh.read_decrypt(&object)?;
        get_time += start.elapsed();
        if restored != payload {
            return Err("benchmark round trip did not match input".into());
        }
        bytes_written += payload.len() as u64;
        stored_bytes += object
            .shards
            .iter()
            .map(|shard| (shard.bytes * shard.replicas.len()) as u64)
            .sum::<u64>();
        objects.push((object, payload));
    }
    let storage_elapsed = total_start.elapsed();
    let mut affected = vec![0usize; mesh.count()];
    for shard in &objects[0].0.shards {
        for peer in &shard.replicas {
            affected[*peer] += 1;
        }
    }
    let failed_peer = affected
        .iter()
        .enumerate()
        .max_by_key(|(_, count)| *count)
        .map(|(peer, _)| peer)
        .unwrap_or(0);
    mesh.peers[failed_peer].alive = false;
    mesh.heartbeat_all(2_000);
    let (mut repair_object, repair_payload) = objects.remove(0);
    let heal_start = Instant::now();
    let heal = mesh.heal(&owner, &mut repair_object, config.replicas, 0, 2_000)?;
    let heal_elapsed = heal_start.elapsed();
    let healed_payload = mesh.read_decrypt(&repair_object)?;
    if healed_payload != repair_payload {
        return Err("post-heal read did not match input".into());
    }
    let ops_per_sec = config.storage_iterations as f64 / storage_elapsed.as_secs_f64();
    let put_mib_s = (bytes_written as f64 / (1024.0 * 1024.0)) / put_time.as_secs_f64();
    let get_mib_s = (bytes_written as f64 / (1024.0 * 1024.0)) / get_time.as_secs_f64();
    let amplification = stored_bytes as f64 / bytes_written.max(1) as f64;
    println!("storage side={storage_side} nodes={} payload={} bytes x{} replicas={} chunks/op≈{} put={put_mib_s:.2} MiB/s get+decrypt={get_mib_s:.2} MiB/s amplification={amplification:.2}x", mesh.count(), config.payload_bytes, config.storage_iterations, config.replicas, config.payload_bytes.div_ceil(config.shard_bytes));
    println!(
        "healing peer={} rebuilt_chunks={} moved={} bytes time={:.2}ms; post-heal integrity=ok",
        failed_peer,
        heal.repaired_shards,
        heal.repaired_bytes,
        heal_elapsed.as_secs_f64() * 1_000.0
    );
    csv.push_str(&format!("storage,{storage_side},{},{},{:.3},0,0,0,0,0,{ops_per_sec:.3},{},put_mib_s={put_mib_s:.3};get_mib_s={get_mib_s:.3};amplification={amplification:.3}x\n", mesh.count(), config.storage_iterations, 100.0, mesh.max_degree()));
    csv.push_str(&format!(
        "heal,{storage_side},{},1,100,0,0,0,0,0,0,{},chunks={};bytes={};ms={:.3}\n",
        mesh.count(),
        mesh.max_degree(),
        heal.repaired_shards,
        heal.repaired_bytes,
        heal_elapsed.as_secs_f64() * 1_000.0
    ));

    if let Some(parent) = output_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::File::create(output_path)
        .and_then(|mut file| file.write_all(csv.as_bytes()))
        .map_err(|error| format!("{}: {error}", output_path.display()))?;
    println!("CSV saved: {}", output_path.display());
    Ok(())
}

fn xorshift(mut state: u64) -> u64 {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state
}

fn run_demo() -> LabResult<()> {
    let mut mesh = Mesh::new(3, 64 * 1024 * 1024)?;
    mesh.heartbeat_all(1_000);
    let owner = Identity::from_seed(*blake3::hash(b"helix-mesh-lab-demo-owner-v1").as_bytes());
    let text = b"The Stevens residence: neighbor-held encrypted shards remain unreadable without the owner's key.";
    let mut object = mesh.put_encrypted(&owner, 0, text, 32, 3, 1_000)?;
    println!(
        "created {} encrypted shards; each has 3 signed-quota copies",
        object.shards.len()
    );
    let lost_peer = object.shards[0].replicas[0];
    mesh.peers[lost_peer].alive = false;
    mesh.heartbeat_all(2_000);
    let repaired = mesh.heal(&owner, &mut object, 3, 0, 2_000)?;
    let restored = mesh.read_decrypt(&object)?;
    println!(
        "peer {} went offline; repaired {} shard(s), copied {} ciphertext byte(s)",
        lost_peer, repaired.repaired_shards, repaired.repaired_bytes
    );
    println!(
        "client decrypted after repair: {}",
        String::from_utf8_lossy(&restored)
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let result = match args.get(1).map(String::as_str).unwrap_or("demo") {
        "demo" => run_demo(),
        "bench" => {
            let config = args
                .get(2)
                .map(Path::new)
                .unwrap_or(Path::new("mesh-lab.conf"));
            let output = args
                .get(3)
                .map(Path::new)
                .unwrap_or(Path::new("bench/results.csv"));
            run_bench(config, output)
        }
        command => Err(format!(
            "unknown command: {command}; use demo or bench [config] [output.csv]"
        )),
    };
    if let Err(error) = result {
        eprintln!("mesh-lab error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Mesh, Identity) {
        let mut mesh = Mesh::new(2, 8 * 1024 * 1024).expect("mesh");
        mesh.heartbeat_all(1_000);
        let owner = Identity::from_seed(*blake3::hash(b"test-owner").as_bytes());
        (mesh, owner)
    }

    #[test]
    fn diamond_lattice_has_four_primary_links_and_bounded_degree() {
        let mesh = Mesh::new(3, 1_000_000).expect("mesh");
        assert_eq!(mesh.count(), 54);
        assert!(mesh.peers.iter().all(|peer| peer.primary.len() == 4));
        assert!(mesh.peers.iter().all(|peer| peer.links.len() <= 6));
        for (index, peer) in mesh.peers.iter().enumerate() {
            assert_eq!(
                peer.links
                    .iter()
                    .filter(|link| link.role == LinkRole::Primary)
                    .count(),
                4
            );
            assert!(
                peer.links
                    .iter()
                    .filter(|link| link.role == LinkRole::Fallback)
                    .count()
                    <= 2
            );
            assert!(peer.primary.iter().all(|neighbor| *neighbor != index));
            for neighbor in &peer.primary {
                assert!(mesh.peers[*neighbor].primary.contains(&index));
            }
        }
    }

    #[test]
    fn local_neighbor_routing_reaches_every_peer() {
        let mesh = Mesh::new(2, 1_000_000).expect("mesh");
        for source in 0..mesh.count() {
            for destination in 0..mesh.count() {
                let route = mesh.route_to_peer(source, destination, 1_000, LINK_TIMEOUT_MS);
                assert!(route.success, "{source} -> {destination}");
                assert!(route.hops < mesh.count());
            }
        }
    }

    #[test]
    fn shortest_hop_path_is_never_longer_than_greedy_route() {
        let mesh = Mesh::new(3, 1_000_000).expect("mesh");
        let mut improvements = 0;
        for source in 0..mesh.count() {
            for destination in 0..mesh.count() {
                let greedy = mesh.route_to_peer(source, destination, 1_000, LINK_TIMEOUT_MS);
                let shortest = mesh.shortest_hop_route(source, destination, 1_000, LINK_TIMEOUT_MS);
                assert!(shortest.success);
                assert!(greedy.success);
                assert!(shortest.hops <= greedy.hops);
                improvements += usize::from(shortest.hops < greedy.hops);
            }
        }
        assert!(
            improvements > 0,
            "baseline should find routes the greedy policy misses"
        );
    }

    #[test]
    fn object_is_encrypted_before_sharding_and_replication() {
        let (mut mesh, owner) = fixture();
        let mut plaintext = vec![b'X'; 200_000];
        plaintext[..25].copy_from_slice(b"HELIX-PLAINTEXT-CANARY-01");
        let object = mesh
            .put_encrypted(&owner, 0, &plaintext, 64 * 1024, 3, 1_000)
            .expect("put");
        assert_eq!(object.shards.len(), 4);
        assert!(object.shards.iter().all(|shard| shard.replicas.len() == 3));
        assert_eq!(mesh.read_decrypt(&object).expect("read"), plaintext);
        let canary = b"HELIX-PLAINTEXT-CANARY-01";
        assert!(!mesh
            .peers
            .iter()
            .flat_map(|peer| peer.shards.values())
            .any(|bytes| bytes.windows(canary.len()).any(|window| window == canary)));
    }

    #[test]
    fn bilateral_agreement_signatures_and_storage_quota_are_checked() {
        let (mut mesh, owner) = fixture();
        let host = &mesh.peers[1].identity;
        let agreement = Agreement::between(
            &owner,
            host,
            Terms {
                quota_bytes: 4,
                max_shard_bytes: 5,
                reciprocal_quota_bytes: 4,
                min_uptime_permille: 900,
                expires_at_ms: 10_000,
            },
        );
        assert!(agreement.verify());
        let cid = *blake3::hash(b"12345").as_bytes();
        let result = mesh.peers[1].store_shard(owner.id, cid, b"12345", &agreement, 1_000);
        assert_eq!(result.expect_err("quota exceeded"), "owner quota exceeded");
        let mut tampered = agreement.clone();
        tampered.terms.quota_bytes += 1;
        assert!(!tampered.verify());
    }

    #[test]
    fn corrupt_replica_is_rejected_and_another_copy_serves_the_read() {
        let (mut mesh, owner) = fixture();
        let plaintext = b"integrity checked ciphertext";
        let object = mesh
            .put_encrypted(&owner, 0, plaintext, 64, 3, 1_000)
            .expect("put");
        let shard = &object.shards[0];
        let replica = shard.replicas[0];
        mesh.peers[replica]
            .shards
            .get_mut(&shard.cid)
            .expect("copy")[0] ^= 0x80;
        assert_eq!(
            mesh.read_decrypt(&object)
                .expect("read from another replica"),
            plaintext
        );
    }

    #[test]
    fn lost_replica_is_repaired_from_surviving_ciphertext() {
        let (mut mesh, owner) = fixture();
        let plaintext = deterministic_bytes(100_000, 91);
        let mut object = mesh
            .put_encrypted(&owner, 0, &plaintext, 32 * 1024, 3, 1_000)
            .expect("put");
        let lost = object.shards[0].replicas[0];
        let expected_repairs = object
            .shards
            .iter()
            .filter(|shard| shard.replicas.contains(&lost))
            .count();
        mesh.peers[lost].alive = false;
        mesh.heartbeat_all(2_000);
        let report = mesh.heal(&owner, &mut object, 3, 0, 2_000).expect("heal");
        assert_eq!(report.repaired_shards, expected_repairs);
        assert_eq!(
            mesh.read_decrypt(&object).expect("read after heal"),
            plaintext
        );
        assert!(
            object.shards[0]
                .replicas
                .iter()
                .filter(|peer| mesh.peers[**peer].alive)
                .count()
                >= 3
        );
    }

    #[test]
    fn no_surviving_copy_means_recovery_fails_closed() {
        let (mut mesh, owner) = fixture();
        let mut object = mesh
            .put_encrypted(&owner, 0, b"do not invent lost data", 64, 2, 1_000)
            .expect("put");
        for peer in object.shards[0].replicas.clone() {
            mesh.peers[peer].alive = false;
        }
        mesh.heartbeat_all(2_000);
        assert!(mesh.heal(&owner, &mut object, 2, 0, 2_000).is_err());
    }

    #[test]
    fn stale_heartbeat_hints_are_not_used_for_routing() {
        let mut mesh = Mesh::new(2, 1_000_000).expect("mesh");
        let route = mesh.route_to_peer(0, 1, 5_000, 1_000);
        assert!(!route.success);
        mesh.heartbeat_all(5_000);
        assert!(mesh.route_to_peer(0, 1, 5_000, 1_000).success);
    }
}
