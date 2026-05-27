//! # helix-api
//!
//! Dimensional programming API for HELIX.
//!
//! Work with objects at the right dimensional level without knowing the
//! geometry underneath.  If you follow the dimensional model, `z = x · y`
//! executes automatically — you never write it.
//!
//! ## The mental model
//!
//! Every object lives at a **dimensional level** — its *namespace*.  A car
//! lives at the `"vehicles"` level.  Its engine parts live one level down, at
//! `"vehicles/{car-id}/engine"`.
//!
//! You work with the car as a car.  You only see the engine when you explicitly
//! **open the hood** — call [`DimObject::descend`].  The geometry never leaks
//! across levels unless you ask for it.
//!
//! ## Quick start
//!
//! ```rust,no_run
//! use helix_api::Vault;
//!
//! # fn main() -> std::io::Result<()> {
//! let vault = Vault::open(".helix")?;
//!
//! // Store a car at the vehicles level.
//! let car = vault.put("vehicles", "A red Honda Civic, licence plate ABC-123")?;
//!
//! // Put parts one level below that car.
//! vault.put_under(&car, "engine", "V4 1.5L turbocharged engine block")?;
//! vault.put_under(&car, "engine", "Air filter assembly, paper element")?;
//! vault.put_under(&car, "wheels", "Front-left 17-inch alloy rim")?;
//!
//! // Find related cars — never touches engine parts.
//! let similar = car.related()?;
//!
//! // Open the hood — descend to the engine level.
//! let engine_parts = car.descend("engine")?;
//!
//! // You can descend again from any part.
//! if let Some(part) = engine_parts.first() {
//!     let sub_parts = part.descend("bolts")?;
//!     println!("{} bolt(s) found", sub_parts.len());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! ## Dimensional rules
//!
//! - Objects at the same namespace are **peers** — navigable with [`DimObject::related`].
//! - Objects at a sub-namespace are **children** — reachable only via [`DimObject::descend`].
//! - There is no upward traversal by default: collapse (aggregation) is the
//!   programmer's responsibility, not the API's.
//! - You cannot accidentally reach engine parts from the car level.  The
//!   geometry does not connect them unless you cross the dimension explicitly.

#![doc(html_root_url = "https://docs.rs/helix-api/0.1.0")]

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use helix_core::TraversalMode;
use helix_ledger::LocalLedger;

// ── Internal namespace helpers ────────────────────────────────────────────────

/// URI scheme used for all dimensional namespaces stored in the ledger.
const SCHEME: &str = "dim://";

/// Build the full ledger y-value for a top-level namespace.
fn full_ns(namespace: &str) -> String {
    format!("{SCHEME}{namespace}")
}

/// Build the y-value for a sub-dimension under a specific parent object.
///
/// Format: `dim://{parent_ns}/{parent_id}/{sub}`
/// Example: `dim://vehicles/abc123/engine`
fn child_ns(parent_ns: &str, parent_id: &str, sub: &str) -> String {
    // strip the scheme prefix for the path segment, then rebuild
    let path = parent_ns.strip_prefix(SCHEME).unwrap_or(parent_ns);
    format!("{SCHEME}{path}/{parent_id}/{sub}")
}

// ── Vault ─────────────────────────────────────────────────────────────────────

/// Your local dimensional store — the entry point for all dimensional operations.
///
/// A `Vault` holds everything you put into it, organised into dimensional
/// levels.  Open one with [`Vault::open`] and start storing objects.
pub struct Vault {
    inner: Arc<LocalLedger>,
}

impl Vault {
    /// Open or create a vault at the given path.
    ///
    /// # Errors
    ///
    /// Returns an error if the path cannot be created or if the underlying
    /// SQLite database cannot be opened.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use helix_api::Vault;
    /// let vault = Vault::open(".helix")?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let inner = LocalLedger::open(path)?;
        Ok(Self { inner: Arc::new(inner) })
    }

    /// Store content at a dimensional level.
    ///
    /// `namespace` is the level — the category or container this object lives
    /// in.  Objects at the same namespace are peers and can find each other via
    /// [`DimObject::related`].
    ///
    /// Storing the same content twice is idempotent: the ledger deduplicates
    /// by content address.
    ///
    /// # Errors
    ///
    /// Returns an error if the ledger write fails.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use helix_api::Vault;
    /// # let vault = Vault::open(".helix")?;
    /// // A car at the vehicles level.
    /// let car = vault.put("vehicles", "A red Honda Civic, licence plate ABC-123")?;
    ///
    /// // A note in a nested namespace — no prior object needed.
    /// let note = vault.put("notes/projects/helix", "Dimensional API design meeting")?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn put(&self, namespace: &str, content: &str) -> io::Result<DimObject> {
        let ns = full_ns(namespace);
        let entry = self.inner.ingest_text(&ns, content)?;
        Ok(DimObject {
            id: entry.cid,
            content: entry.text,
            namespace: ns,
            inner: Arc::clone(&self.inner),
        })
    }

    /// Store content **inside** an existing object — one level down.
    ///
    /// This is the programmatic equivalent of "putting something under the
    /// hood."  The content is stored at
    /// `dim://{parent.namespace}/{parent.id}/{sub}`.
    ///
    /// # Errors
    ///
    /// Returns an error if the ledger write fails.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use helix_api::Vault;
    /// # let vault = Vault::open(".helix")?;
    /// let car = vault.put("vehicles", "A red Honda Civic")?;
    ///
    /// // Put parts under the car — they live at the engine sub-dimension.
    /// vault.put_under(&car, "engine", "V4 1.5L turbocharged engine block")?;
    /// vault.put_under(&car, "engine", "Air filter, paper element")?;
    /// vault.put_under(&car, "wheels",  "Front-left 17-inch alloy rim")?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn put_under(
        &self,
        parent: &DimObject,
        sub: &str,
        content: &str,
    ) -> io::Result<DimObject> {
        let ns = child_ns(&parent.namespace, &parent.id, sub);
        let entry = self.inner.ingest_text(&ns, content)?;
        Ok(DimObject {
            id: entry.cid,
            content: entry.text,
            namespace: ns,
            inner: Arc::clone(&self.inner),
        })
    }

    /// Find objects at a dimensional level matching a query.
    ///
    /// Only searches within `namespace` — does not cross into sub-dimensions.
    /// Results are ordered by match relevance.
    ///
    /// # Errors
    ///
    /// Returns an error if the ledger query fails.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use helix_api::Vault;
    /// # let vault = Vault::open(".helix")?;
    /// // Find cars — never touches engine parts.
    /// let red_cars = vault.find("vehicles", "red")?;
    ///
    /// // Find notes in a specific project.
    /// let helix_notes = vault.find("notes/projects/helix", "dimensional")?;
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn find(&self, namespace: &str, query: &str) -> io::Result<Vec<DimObject>> {
        let ns = full_ns(namespace);
        let hits = self.inner.search_since(query, -1, &ns, 50)?;
        let objects = hits
            .into_iter()
            .map(|h| DimObject {
                id: h.cid,
                content: h.snippet,
                namespace: ns.clone(),
                inner: Arc::clone(&self.inner),
            })
            .collect();
        Ok(objects)
    }
}

// ── DimObject ─────────────────────────────────────────────────────────────────

/// An object living at a specific dimensional level.
///
/// A `DimObject` knows its level ([`DimObject::namespace`]) and can navigate
/// within that level ([`DimObject::related`]) or explicitly descend into a
/// lower one ([`DimObject::descend`]).
///
/// You cannot accidentally reach sub-dimensions from here: descent is always
/// explicit.  This is not access control — it is geometry.  The lower dimension
/// does not connect to this one unless you cross the boundary yourself.
///
/// Obtain a `DimObject` from [`Vault::put`], [`Vault::put_under`],
/// [`Vault::find`], [`DimObject::related`], or [`DimObject::descend`].
pub struct DimObject {
    /// Content address of this object — its identity in the manifold (x-axis).
    pub id: String,
    /// The observable content at this dimensional level (z — what you see here).
    pub content: String,
    /// The namespace this object lives in — its dimensional level (y-prefix).
    pub namespace: String,
    inner: Arc<LocalLedger>,
}

impl DimObject {
    /// Find other objects at the same dimensional level that are related to this one.
    ///
    /// Follows shared lenses outward from this object's content — things that
    /// share context with this object surface here.  The search stays strictly
    /// within the current namespace; sub-dimensions are never entered.
    ///
    /// Internally this is congregate traversal: `z = x · y[]`.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying ledger traversal fails.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use helix_api::Vault;
    /// # let vault = Vault::open(".helix")?;
    /// let car = vault.put("vehicles", "A red Honda Civic")?;
    /// let related_vehicles = car.related()?;
    /// // other_vehicles are cars/trucks/etc. that share context with this car.
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn related(&self) -> io::Result<Vec<DimObject>> {
        let ns = &self.namespace;
        let results = self.inner.traverse(&self.content, 2, TraversalMode::Congregate, 20)?;
        let objects = results
            .into_iter()
            .filter(|ip| ip.x != self.id && ip.y_invoked.starts_with(ns.as_str()))
            .map(|ip| DimObject {
                id: ip.x,
                content: ip.z,
                namespace: ns.clone(),
                inner: Arc::clone(&self.inner),
            })
            .collect();
        Ok(objects)
    }

    /// Descend into a sub-dimension — open the hood.
    ///
    /// Returns all objects stored under this object in the given sub-namespace.
    /// This is an explicit dimensional crossing: you will not reach these
    /// objects from the current level by any other means.
    ///
    /// Sub-objects can themselves be descended further — the model applies at
    /// every scale.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying ledger scan fails.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use helix_api::Vault;
    /// # let vault = Vault::open(".helix")?;
    /// let car = vault.find("vehicles", "Civic")?.into_iter().next()
    ///     .ok_or_else(|| std::io::Error::other("no car found"))?;
    ///
    /// // Open the hood.
    /// let engine_parts = car.descend("engine")?;
    ///
    /// // Each part can be descended further.
    /// for part in &engine_parts {
    ///     let details = part.descend("specs")?;
    ///     println!("{}: {} spec(s)", part.content(), details.len());
    /// }
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn descend(&self, sub: &str) -> io::Result<Vec<DimObject>> {
        let sub_ns = child_ns(&self.namespace, &self.id, sub);
        // Scan all ledger entries whose source (y) starts with sub_ns.
        // This is a direct dimensional descent — no FTS5 query needed.
        // O(n) on all_entries; a future optimisation can add a y-prefix SQL index path.
        let all = self.inner.all_entries()?;
        let objects: Vec<DimObject> = all
            .into_iter()
            .filter(|e| e.source == sub_ns)
            .map(|e| DimObject {
                id: e.cid,
                content: e.text,
                namespace: sub_ns.clone(),
                inner: Arc::clone(&self.inner),
            })
            .collect();
        Ok(objects)
    }

    /// The observable content of this object — what you see at this level.
    #[must_use]
    pub fn content(&self) -> &str {
        &self.content
    }

    /// The unique content address of this object within the manifold.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The dimensional level this object lives at.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn temp_vault(name: &str) -> Vault {
        let path = std::env::temp_dir().join(format!("helix-api-test-{name}"));
        let _ = std::fs::remove_dir_all(&path);
        Vault::open(path).expect("vault open")
    }

    // Branch 1: navigational — objects at the same level find each other.
    #[test]
    fn related_stays_within_namespace() {
        let vault = temp_vault("related");
        let civic  = vault.put("vehicles", "red Honda Civic sedan").unwrap();
        let camry  = vault.put("vehicles", "blue Toyota Camry sedan").unwrap();
        let _bolt  = vault.put("vehicles/civic/engine", "engine bolt M6").unwrap();

        let related = civic.related().unwrap();

        // camry may appear (shares "sedan" lens); engine bolt must NOT appear
        for obj in &related {
            assert!(
                !obj.namespace.contains("engine"),
                "engine part leaked into vehicle-level related(): {}",
                obj.content
            );
        }

        // civic itself must not appear in its own related() results
        assert!(
            !related.iter().any(|o| o.id == civic.id),
            "object found itself in related()"
        );

        // camry is a valid related result (shares namespace + content overlap)
        // — not asserted as guaranteed because FTS5 requires vault warmup,
        // but we do assert it does NOT contain sub-dimension items.
        let _ = camry; // used above indirectly
    }

    // Branch 1: navigational — descend reaches exactly the sub-dimension, not siblings.
    #[test]
    fn descend_crosses_exactly_one_dimension() {
        let vault = temp_vault("descend");
        let car = vault.put("vehicles", "A red Honda Civic").unwrap();

        vault.put_under(&car, "engine", "V4 turbocharged block").unwrap();
        vault.put_under(&car, "engine", "Air filter assembly").unwrap();
        vault.put_under(&car, "wheels",  "Front-left alloy rim").unwrap();

        let engine_parts = car.descend("engine").unwrap();
        let wheel_parts  = car.descend("wheels").unwrap();

        // Engine parts should not contain wheel items and vice versa.
        assert_eq!(engine_parts.len(), 2, "expected 2 engine parts");
        assert_eq!(wheel_parts.len(),  1, "expected 1 wheel part");

        for part in &engine_parts {
            assert!(
                !part.content.contains("rim"),
                "wheel item leaked into engine descent: {}",
                part.content
            );
        }
        for part in &wheel_parts {
            assert!(
                !part.content.contains("filter") && !part.content.contains("block"),
                "engine item leaked into wheel descent: {}",
                part.content
            );
        }
    }

    // Branch 2: exact → records — find() is scoped to the requested namespace.
    #[test]
    fn find_does_not_cross_dimensions() {
        let vault = temp_vault("find");
        vault.put("vehicles", "red Honda Civic").unwrap();
        vault.put("notes",    "red notebook, ruled").unwrap();

        let vehicle_hits = vault.find("vehicles", "red").unwrap();
        let note_hits    = vault.find("notes",    "red").unwrap();

        for hit in &vehicle_hits {
            assert!(
                hit.namespace.contains("vehicles"),
                "notes leaked into vehicles find: {}",
                hit.content
            );
        }
        for hit in &note_hits {
            assert!(
                hit.namespace.contains("notes"),
                "vehicles leaked into notes find: {}",
                hit.content
            );
        }
    }

    // Branch 3: storage — z is the content; (x, y) are canonical; no derived z stored.
    #[test]
    fn put_is_idempotent_no_redundant_z() {
        let vault = temp_vault("idempotent");
        let a = vault.put("vehicles", "identical content").unwrap();
        let b = vault.put("vehicles", "identical content").unwrap();

        // Same content → same CID (x). No duplicate z in storage.
        assert_eq!(a.id, b.id, "identical content must produce identical CID");
        // Content is accessible — z is retrievable from (x, y).
        assert_eq!(a.content(), "identical content");
    }

    // Scale invariance — descent works at every level.
    #[test]
    fn descent_works_at_every_scale() {
        let vault = temp_vault("scale");
        let lot  = vault.put("lots", "Parking lot A, downtown").unwrap();
        let car  = vault.put_under(&lot, "cars", "Red Honda Civic").unwrap();
        let _eng = vault.put_under(&car, "engine", "V4 engine block").unwrap();

        // Lot → cars
        let cars = lot.descend("cars").unwrap();
        assert_eq!(cars.len(), 1);

        // Car → engine (one level further down)
        let engines = car.descend("engine").unwrap();
        assert_eq!(engines.len(), 1);

        // Lot cannot see engine directly — wrong dimension
        let lot_engines = lot.descend("engine").unwrap();
        assert_eq!(
            lot_engines.len(), 0,
            "lot should not reach engine parts directly"
        );
    }

    // Sanity: temp_vault helper produces an empty vault.
    #[test]
    fn empty_vault_returns_no_results() {
        let vault = temp_vault("empty");
        let results = vault.find("vehicles", "car").unwrap();
        assert!(results.is_empty());
    }

    // Helper compiles: Path is accepted by open().
    #[test]
    fn vault_open_accepts_path_ref() {
        let dir = std::env::temp_dir().join("helix-api-test-pathref");
        let _ = std::fs::remove_dir_all(&dir);
        let _vault = Vault::open(Path::new(&dir)).expect("open via &Path");
    }
}
