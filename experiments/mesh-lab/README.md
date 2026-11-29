# HELIX mesh lab

This is an isolated Rust experiment for the proposed neighbor mesh. It is deliberately outside the HELIX workspace crates because the current product scope defers live P2P transport.

## Run locally

From this directory:

```powershell
cargo test --offline
cargo run --release --offline -- bench mesh-lab.conf bench/results.csv
```

The benchmark sweeps periodic diamond-cubic meshes with sides 2, 3, 4, 5, and at least 6. Each lattice site has two sublattice nodes and four primary links per node; each node also gets up to two key-space ring fallbacks. It compares the local greedy key-space router with a BFS shortest-hop graph oracle. The BFS oracle sees the full simulated graph, so its hop counts are a topology lower bound, not a distributed forwarding implementation. Its lookup rate measures a graph-wide search. The report includes lookup success, hop percentiles, a deterministic simulated link-latency estimate, route computation throughput, topology build time, encrypted storage throughput, storage amplification, and replica healing time. `bench/results.csv` contains the host run; `bench/results-docker.csv` contains the container run.

The storage path encrypts client-side with ChaCha20-Poly1305, chunks ciphertext, hashes chunks with BLAKE3, and places three replicas. Storage terms are signed by the owner and holder with Ed25519. The simulator checks quotas and hashes, and heals missing replicas from surviving ciphertext. It is an in-process functional model: it opens no sockets and does not implement neighbor-to-neighbor join/failure gossip, NAT traversal, erasure coding, persistent storage, trust/reputation, or reciprocal resource accounting. Its heartbeat helper updates link hints centrally for simulation. The reported link latency is generated from peer identities; it is not measured network latency. Throughput and timing numbers are local process measurements and should not be interpreted as production capacity.

## Container recipe

`docker-compose.yml` runs the benchmark with no network namespace, a non-root user, a read-only root filesystem, all Linux capabilities dropped, no-new-privileges, a 512 MiB memory limit, two CPU limit, and a 64 PID limit. Only the read-only config and a dedicated output volume are mounted. There are no published ports because this simulator has no network transport. Build and run with:

```powershell
docker compose up --build --abort-on-container-exit
docker compose down
```

The benchmark CSV is written to the `mesh-lab-data` named volume at `/data/results.csv`. This recipe built and ran successfully; the effective container settings were inspected after exit. The container's build stage downloads locked Rust dependencies, while the benchmark runtime has no network.
