//! # helix-core
//!
//! The Trinity made executable:
//!
//! - **§α Observer Axiom** — a point of reference creates a dimension. See [`Vantage`].
//! - **§β Dimensional Programming Axiom** — observe, do not instantiate. See [`observe`].
//! - **§0  Prime Axiom** — `z = x · y`; `z` becomes the next `x`. See [`step`] and [`Surface`].
//!
//! This crate is the ground floor of every other HELIX crate. It owns no I/O, no
//! persistence, no network, no time. It is pure: given the same coordinates on
//! the same surface from the same vantage, it returns the same observation.
//!
//! ## Frame order (strict)
//!
//! Every substrate built on `helix-core` must run its tick in this order:
//!
//! 1. **SAMPLE**  — read coordinates the substrate cares about from the [`Registry`].
//! 2. **EVALUATE** — call [`step`] / [`observe`] to derive the next coordinate.
//! 3. **PUBLISH** — write the result to the substrate's own surface in the [`Registry`].
//! 4. **RENDER**  — present, persist, transmit. Side effects only happen here.
//!
//! The [`Registry`] is single-writer, multi-reader, double-buffered: writes during
//! frame `N` become visible to readers in frame `N+1`. This is how substrates
//! coordinate without ever calling each other (per `GOVERNANCE.md` §β).

#![doc(html_root_url = "https://docs.rs/helix-core/0.1.0")]

use std::collections::HashMap;
use std::sync::RwLock;

/// A scalar coordinate on a HELIX surface.
///
/// At v0.1 every coordinate is an `f64`. This is deliberate — the Trinity must
/// be provable in the simplest possible numeric type before lifting to vectors,
/// tensors, or symbolic forms in later versions.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Coord(pub f64);

impl Coord {
    /// Construct a coordinate.
    #[must_use]
    pub const fn new(value: f64) -> Self {
        Self(value)
    }

    /// Extract the raw scalar.
    #[must_use]
    pub const fn value(self) -> f64 {
        self.0
    }
}

impl From<f64> for Coord {
    fn from(v: f64) -> Self {
        Self(v)
    }
}

/// A point of reference. Per §α, a vantage is what brings a dimension into being:
/// without a vantage there is no `x`, no `y`, no `z` — only undifferentiated potential.
///
/// At v0.1 a vantage is just a name. Later versions will lift it to a position
/// in the embedding space and use it to weight observations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Vantage {
    /// Human-readable label for the observer. Must be unique within a [`Registry`].
    pub name: String,
}

impl Vantage {
    /// Construct a vantage with the given label.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// The two governing surfaces of the HELIX manifold.
///
/// - [`Surface::Relation`] is `z = x · y` — the relation surface. Linear in each
///   coordinate; the gradient is `∇f = (y, x)`. This is where state, basic audio,
///   and AI decisions live.
/// - [`Surface::Form`] is `z = x · y²` — the form surface. Non-linear in `y`; the
///   gradient is `∇f = (y², 2xy)`. This is where harmonic audio, structure, and
///   non-linear AI live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// `z = x · y`
    Relation,
    /// `z = x · y²`
    Form,
}

impl Surface {
    /// Apply the surface equation to the pair `(x, y)` and return `z`.
    #[must_use]
    pub fn apply(self, x: Coord, y: Coord) -> Coord {
        match self {
            Self::Relation => Coord(x.0 * y.0),
            Self::Form => Coord(x.0 * y.0 * y.0),
        }
    }

    /// Return the gradient `(∂z/∂x, ∂z/∂y)` at the pair `(x, y)`.
    ///
    /// The magnitude of this vector is the local *decision confidence*.
    #[must_use]
    pub fn gradient(self, x: Coord, y: Coord) -> (Coord, Coord) {
        match self {
            Self::Relation => (Coord(y.0), Coord(x.0)),
            Self::Form => (Coord(y.0 * y.0), Coord(2.0 * x.0 * y.0)),
        }
    }
}

/// The Prime Axiom in function form: take a pair `(x, y)` on a [`Surface`] and
/// return the resulting `z`. Per §0, this `z` becomes the next `x` for whatever
/// observation follows.
#[must_use]
pub fn step(x: Coord, y: Coord, surface: Surface) -> Coord {
    surface.apply(x, y)
}

/// The single fact produced by an act of observation.
///
/// Per §β: nothing is instantiated, only observed. An `Observation` is a record
/// that — from this [`Vantage`], on this [`Surface`], the pair `(x, y)` was seen
/// to yield `z` with gradient magnitude `confidence`.
#[derive(Debug, Clone)]
pub struct Observation {
    /// Who observed.
    pub vantage: Vantage,
    /// Which surface the observation was made on.
    pub surface: Surface,
    /// The `x` coordinate at the moment of observation.
    pub x: Coord,
    /// The `y` coordinate at the moment of observation.
    pub y: Coord,
    /// The resulting `z = surface.apply(x, y)`.
    pub z: Coord,
    /// `|∇surface(x, y)|` — local decision confidence.
    pub confidence: f64,
}

/// Perform an observation: combine §α (a vantage exists), §β (we observe rather
/// than instantiate), and §0 (`z = x · y`) into a single record.
#[must_use]
pub fn observe(x: Coord, y: Coord, surface: Surface, vantage: Vantage) -> Observation {
    let z = step(x, y, surface);
    let (dx, dy) = surface.gradient(x, y);
    let confidence = (dx.0 * dx.0 + dy.0 * dy.0).sqrt();
    Observation { vantage, surface, x, y, z, confidence }
}

/// Single-writer, multi-reader, double-buffered coordinate store.
///
/// Substrates publish coordinates to the `write` buffer during frame `N`; the
/// `read` buffer is what every reader sees during the same frame. At the frame
/// boundary, [`Registry::commit`] swaps them, making the new writes visible
/// to frame `N+1`.
///
/// This is the only legal mechanism for substrate-to-substrate communication.
/// No callbacks, no event buses, no message queues — only published coordinates.
#[derive(Debug, Default)]
pub struct Registry {
    inner: RwLock<RegistryInner>,
}

#[derive(Debug, Default)]
struct RegistryInner {
    read: HashMap<String, Coord>,
    write: HashMap<String, Coord>,
}

impl Registry {
    /// Construct an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Read a coordinate visible during the current frame. Returns `None` if no
    /// substrate has published to this key yet.
    #[must_use]
    pub fn read(&self, key: &str) -> Option<Coord> {
        self.inner
            .read()
            .expect("registry read poisoned")
            .read
            .get(key)
            .copied()
    }

    /// Stage a coordinate for publication. It becomes readable on the next
    /// [`Registry::commit`].
    pub fn publish(&self, key: impl Into<String>, value: Coord) {
        self.inner
            .write()
            .expect("registry write poisoned")
            .write
            .insert(key.into(), value);
    }

    /// End the current frame. All staged writes become readable; the write
    /// buffer is cleared and ready for frame `N+1`.
    pub fn commit(&self) {
        let mut g = self.inner.write().expect("registry write poisoned");
        for (k, v) in g.write.drain().collect::<Vec<_>>() {
            g.read.insert(k, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prime_axiom_holds_on_relation_surface() {
        // §0: z = x · y
        assert_eq!(step(Coord(3.0), Coord(4.0), Surface::Relation), Coord(12.0));
    }

    #[test]
    fn form_surface_squares_y() {
        // z = x · y²
        assert_eq!(step(Coord(2.0), Coord(3.0), Surface::Form), Coord(18.0));
    }

    #[test]
    fn relation_gradient_is_y_then_x() {
        let (dx, dy) = Surface::Relation.gradient(Coord(7.0), Coord(11.0));
        assert_eq!((dx, dy), (Coord(11.0), Coord(7.0)));
    }

    #[test]
    fn observation_carries_all_three_axioms() {
        let obs = observe(
            Coord(3.0),
            Coord(4.0),
            Surface::Relation,
            Vantage::new("test"),
        );
        // §α: there was a vantage.
        assert_eq!(obs.vantage.name, "test");
        // §0: z = x · y.
        assert_eq!(obs.z, Coord(12.0));
        // confidence = |(y, x)| = √(16 + 9) = 5.
        assert!((obs.confidence - 5.0).abs() < 1e-12);
    }

    #[test]
    fn registry_is_double_buffered() {
        let reg = Registry::new();
        reg.publish("a", Coord(1.0));
        // Before commit, write is not visible.
        assert_eq!(reg.read("a"), None);
        reg.commit();
        // After commit, frame N+1 sees it.
        assert_eq!(reg.read("a"), Some(Coord(1.0)));
    }

    #[test]
    fn z_becomes_next_x() {
        // §0 second clause: z becomes the next x.
        let z1 = step(Coord(2.0), Coord(3.0), Surface::Relation); // 6
        let z2 = step(z1, Coord(5.0), Surface::Relation); // 30
        assert_eq!(z2, Coord(30.0));
    }
}
