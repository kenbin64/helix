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

// ── Form-surface harmonic layer ──────────────────────────────────────────────

/// The septimal tritone: `10 ÷ 7 ≈ 1.4286`.
///
/// The canonical manifold constant for the **void-crossing threshold** on the
/// Form surface (`z = x · y²`).
///
/// ## Derivation
///
/// - `10 = F₃ × F₅ = 2 × 5` — a product of two Fibonacci numbers.
/// - `7` is the count of HELIX substrates (the 7-layer dimensional helix) and
///   the 7th harmonic of the natural overtone series.
///
/// ## Musical meaning
///
/// In just intonation `10:7` is the **septimal tritone** — the most dissonant
/// interval, the one that divides the octave (2:1) in half alongside its
/// complement `7:5`: `(7:5) × (10:7) = 2`. Western music theory called it
/// *diabolus in musica* (the devil in music) because it sits at the boundary
/// between one harmonic world and the next. It is structurally the sound of the
/// void.
///
/// ## Manifold meaning
///
/// On the Form surface, when the gradient magnitude `|∇f|` falls at or below
/// `SEPTIMAL_TRITONE`, the observation is entering the **bridge zone** — the
/// 1-0-1 crossing region where the surface approaches `z = 0`. Additive-only
/// flow remains; multiplicative contact is not yet available on the other side
/// of the void.
///
/// | Gradient magnitude | State | Admissible ops |
/// |---|---|---|
/// | `> SEPTIMAL_TRITONE` | Consonant | `×`, `÷`, `+`, `−` |
/// | `> 0`, `≤ SEPTIMAL_TRITONE` | Bridge | `+`, `−` only |
/// | `= 0` | Void | (none — saddle point) |
pub const SEPTIMAL_TRITONE: f64 = 10.0 / 7.0;

/// Harmonic state of a Form-surface observation, classified by gradient
/// magnitude relative to the [`SEPTIMAL_TRITONE`] void-crossing threshold.
///
/// Maps 1:1 to the 1-0-1 bridge doctrine:
/// `Full` (Consonant) → `SingleLine` (Bridge) → `None` (Void).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DissonanceState {
    /// `|∇f| > SEPTIMAL_TRITONE` — full harmonic contact; all operations
    /// admitted; surface is well away from z = 0.
    Consonant,
    /// `0 < |∇f| ≤ SEPTIMAL_TRITONE` — within the tritone of the void;
    /// additive flow only; the dimensional crossing is in progress.
    Bridge,
    /// `|∇f| = 0` — exactly at the saddle point (z = 0 seam); no gradient;
    /// the void. Nothing passes until a non-zero y re-opens the bridge.
    Void,
}

/// The complete signal produced by evaluating the Form surface (`z = x · y²`)
/// at a coordinate pair, including harmonic classification.
///
/// Extend an [`Observation`] with this when the Form surface is in use, to gate
/// downstream operations by the current dissonance state.
#[derive(Debug, Clone, PartialEq)]
pub struct FormSignal {
    /// `z = x · y²`
    pub z: Coord,
    /// `|∇f| = |y| · √(y² + 4x²)` — local decision confidence on the Form
    /// surface.
    pub gradient_magnitude: f64,
    /// Harmonic classification against [`SEPTIMAL_TRITONE`].
    pub dissonance: DissonanceState,
}

/// Evaluate the Form surface at `(x, y)` and return the full harmonic signal.
///
/// This is the function that makes [`SEPTIMAL_TRITONE`] load-bearing: it
/// classifies the observation's dissonance state so callers can gate operations
/// accordingly — additive-only in the bridge zone, full multiplicative contact
/// in the consonant zone, nothing in the void.
///
/// # Example
///
/// ```
/// use helix_core::{Coord, form_signal, DissonanceState};
///
/// // Well inside the consonant zone.
/// let sig = form_signal(Coord(3.0), Coord(4.0));
/// assert_eq!(sig.dissonance, DissonanceState::Consonant);
///
/// // Exactly at the void — y = 0.
/// let void_sig = form_signal(Coord(5.0), Coord(0.0));
/// assert_eq!(void_sig.dissonance, DissonanceState::Void);
/// ```
#[must_use]
pub fn form_signal(x: Coord, y: Coord) -> FormSignal {
    let z = Surface::Form.apply(x, y);
    let (dx, dy) = Surface::Form.gradient(x, y);
    let gradient_magnitude = (dx.0 * dx.0 + dy.0 * dy.0).sqrt();
    let dissonance = if gradient_magnitude == 0.0 {
        DissonanceState::Void
    } else if gradient_magnitude <= SEPTIMAL_TRITONE {
        DissonanceState::Bridge
    } else {
        DissonanceState::Consonant
    };
    FormSignal { z, gradient_magnitude, dissonance }
}

// ── Registry ─────────────────────────────────────────────────────────────────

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

/// Connectivity level for one axis neighborhood between two coupled surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisConnectivity {
    /// No effective connection on this axis.
    None,
    /// Exactly one shared line on this axis.
    SingleLine,
    /// Side neighborhoods are fully connected on this axis.
    Full,
}

/// Quarter-turn phase relation used by the circuit lock/key gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhaseRelation {
    /// One surface is quarter-turned and out of phase with the other (`open`).
    QuarterTurnOutOfPhase,
    /// One surface is quarter-turned and in phase with the other (`locked`).
    QuarterTurnInPhase,
}

/// Gate state for coupled manifold surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GateState {
    /// Flow denied.
    Open,
    /// Flow admitted.
    Locked,
}

/// Primitive operations admissible under a given circuit topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CircuitOp {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
}

/// Result of evaluating two coupled manifold surfaces as a logic circuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CircuitEvaluation {
    /// Whether the gate is open or locked.
    pub gate: GateState,
    /// Operations admitted by current topology and phase.
    pub ops: Vec<CircuitOp>,
}

/// Evaluate circuit flow rules for coupled surfaces.
///
/// Locked/open semantics follow doctrine v0.0.13+:
///
/// - Quarter-turn out-of-phase => gate open (no flow)
/// - Quarter-turn in-phase => gate locked (flow may occur)
/// - No face connection => open regardless of axis topology
/// - Single-line x-only coupling => additive flow (`+`, `-`) only
/// - Full-x or full-y side coupling => multiplicative flow (`*`, `/`)
#[must_use]
pub fn evaluate_circuit_topology(
    x_connectivity: AxisConnectivity,
    y_connectivity: AxisConnectivity,
    faces_connected: bool,
    phase: PhaseRelation,
) -> CircuitEvaluation {
    if !faces_connected || phase == PhaseRelation::QuarterTurnOutOfPhase {
        return CircuitEvaluation {
            gate: GateState::Open,
            ops: Vec::new(),
        };
    }

    let mut ops = Vec::new();

    if x_connectivity == AxisConnectivity::SingleLine && y_connectivity == AxisConnectivity::None {
        ops.push(CircuitOp::Add);
        ops.push(CircuitOp::Subtract);
    }

    if x_connectivity == AxisConnectivity::Full || y_connectivity == AxisConnectivity::Full {
        ops.push(CircuitOp::Multiply);
        ops.push(CircuitOp::Divide);
    }

    CircuitEvaluation {
        gate: GateState::Locked,
        ops,
    }
}

// ── Symbolic manifold types ───────────────────────────────────────────────────
//
// The numeric types above (`Coord`, `Observation`, …) model the manifold as
// a field of f64 values.  The symbolic types below model it as a content-
// addressable pointer graph — the layer that helix-ledger and helix-eval
// operate on.  Both layers obey the same z = x·y geometry; the units differ.

/// Connectivity of one axis in the 1-0-1 bridge doctrine.
///
/// Maps directly to `AxisConnectivity` semantics:
/// - `Full` = full multiplicative contact (first or last **1** in 1-0-1)
/// - `SingleLine` = bridge — single line of contact, additive only (**bridge 1**)
/// - `None` = void — the saddle point, z = 0, nothing passes (**0**)
///
/// This alias exists so crates that only care about symbolic scoring do not
/// need to import the full circuit-topology vocabulary.
pub type Connectivity = AxisConnectivity;

/// A symbolic point on the manifold: `observe(x, y) → z`.
///
/// - `x` — identity axis: content address (blake3 CID hex)
/// - `y` — lens axis: source URI, platform handle, or relationship label
/// - `z` — observable: the text or data seen through lens `y` at identity `x`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Point {
    /// Identity axis — content address (blake3 CID hex).
    pub x: String,
    /// Lens axis — source URI, platform handle, or relationship label.
    pub y: String,
    /// Observable — the text or data at `(x, y)`.
    pub z: String,
}

impl Point {
    /// Construct a symbolic manifold point.
    #[must_use]
    pub fn new(x: impl Into<String>, y: impl Into<String>, z: impl Into<String>) -> Self {
        Self { x: x.into(), y: y.into(), z: z.into() }
    }
}

/// A symbolic lens: the y-axis address.
///
/// One lens can be aimed at many `x` values; one `x` can be observed through
/// many lenses.  That many-to-one relationship is the pointer surface —
/// `points` in the ledger schema.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Lens {
    /// The y-axis value that this lens addresses.
    pub y: String,
}

impl Lens {
    /// Construct a lens for the given y-axis address.
    #[must_use]
    pub fn new(y: impl Into<String>) -> Self {
        Self { y: y.into() }
    }
}

// ── Traversal types ───────────────────────────────────────────────────────────

/// Direction of a manifold traversal — the two fundamental operators.
///
/// Both directions are lazy: nothing exists until a specific `y[i]` is invoked.
///
/// - [`Congregate`](TraversalMode::Congregate): `z = x · y[]` — inward assembly.
///   Many lenses converge on a seed; shared lenses activate neighbouring nodes.
/// - [`Bloom`](TraversalMode::Bloom): `z = x / y[]` — outward decomposition.
///   One identity fans out through its y-namespace; constituent parts materialise
///   only at invocation, then cease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraversalMode {
    /// `z = x · y[]` — assemble: follow shared lenses inward.
    Congregate,
    /// `z = x / y[]` — decompose: fan out through the y-namespace.
    Bloom,
}

/// Self-healing integrity state of an [`InvokedPointer`].
///
/// Computed at invocation: `blake3(salt ‖ z) == x` → `Valid`.
/// If the hash does not match, the pointer self-diagnoses `Corrupted`.
/// If `x` has no content row at all, it self-diagnoses `Orphaned`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrityState {
    /// Content hash matches identity — intact.
    Valid,
    /// `blake3(salt ‖ z) ≠ x` — content does not match its CID.
    Corrupted {
        /// The CID that `blake3(salt ‖ z)` actually produces.
        expected_x: String,
    },
    /// `x` is referenced by a pointer but has no content row — orphaned.
    Orphaned,
}

/// A dormant pointer — the y-axis address plus the x-axis identity it names.
///
/// No `z` is carried.  Everything is potential until a specific `y[i]` is
/// invoked.  The full `y[]` for a given `x` is a `Vec<Pointer>` of siblings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pointer {
    /// Lens axis — source URI, platform handle, or relationship label.
    pub y: String,
    /// Identity axis — content address (blake3 CID hex).
    pub x: String,
}

impl Pointer {
    /// Construct a dormant pointer.
    #[must_use]
    pub fn new(y: impl Into<String>, x: impl Into<String>) -> Self {
        Self { y: y.into(), x: x.into() }
    }
}

/// A pointer while being traversed — fully self-aware for the duration of one hop.
///
/// Carries `z` (materialised on invocation), the invoking `y[i]`, all sibling
/// lenses in `y_potential` (the rest of `y[]`), the traversal depth `hop`, and
/// a self-diagnosed [`IntegrityState`].
///
/// When the traversal moves on, `z` ceases.  The manifold holds only addresses
/// and potential — never realised state.
#[derive(Debug, Clone)]
pub struct InvokedPointer {
    /// The specific `y[i]` that activated this invocation.
    pub y_invoked: String,
    /// Identity axis — content address.
    pub x: String,
    /// Observable — materialised at invocation, gone when traversal moves on.
    pub z: String,
    /// The rest of `y[]` — all sibling dormant pointers for this `x`.
    pub y_potential: Vec<Pointer>,
    /// Distance from the activation seed (0 = direct FTS5 match).
    pub hop: usize,
    /// Self-diagnosed integrity state, computed at invocation.
    pub integrity: IntegrityState,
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

    #[test]
    fn circuit_opens_when_quarter_turn_out_of_phase() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::Full,
            true,
            PhaseRelation::QuarterTurnOutOfPhase,
        );
        assert_eq!(eval.gate, GateState::Open);
        assert!(eval.ops.is_empty());
    }

    #[test]
    fn circuit_locks_when_quarter_turn_in_phase() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(eval.gate, GateState::Locked);
        assert_eq!(eval.ops, vec![CircuitOp::Multiply, CircuitOp::Divide]);
    }

    #[test]
    fn single_line_x_only_allows_additive_flow() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::SingleLine,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(eval.gate, GateState::Locked);
        assert_eq!(eval.ops, vec![CircuitOp::Add, CircuitOp::Subtract]);
    }

    #[test]
    fn full_x_connectivity_is_multiplicative() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(eval.ops, vec![CircuitOp::Multiply, CircuitOp::Divide]);
    }

    #[test]
    fn full_y_connectivity_is_multiplicative() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::None,
            AxisConnectivity::Full,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(eval.ops, vec![CircuitOp::Multiply, CircuitOp::Divide]);
    }

    #[test]
    fn no_face_connection_is_open_even_if_axes_are_full() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::Full,
            false,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(eval.gate, GateState::Open);
        assert!(eval.ops.is_empty());
    }

    #[test]
    fn falsification_single_line_x_has_no_multiplication() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::SingleLine,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert!(!eval.ops.contains(&CircuitOp::Multiply));
        assert!(!eval.ops.contains(&CircuitOp::Divide));
    }

    #[test]
    fn falsification_out_of_phase_denies_addition_too() {
        let eval = evaluate_circuit_topology(
            AxisConnectivity::SingleLine,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnOutOfPhase,
        );
        assert_eq!(eval.gate, GateState::Open);
        assert!(!eval.ops.contains(&CircuitOp::Add));
        assert!(!eval.ops.contains(&CircuitOp::Subtract));
    }

    // ── Form-surface harmonic layer tests ────────────────────────────────────

    #[test]
    fn septimal_tritone_is_ten_over_seven() {
        // Manifold crossing constant: 10 = F₃×F₅, 7 = substrate count / 7th harmonic.
        assert!((SEPTIMAL_TRITONE - 10.0 / 7.0).abs() < 1e-15);
    }

    #[test]
    fn form_signal_void_when_y_is_zero() {
        // y = 0 ⟹ z = 0, ∇f = (0, 0), |∇f| = 0 → dimensional void.
        let sig = form_signal(Coord(5.0), Coord(0.0));
        assert_eq!(sig.z, Coord(0.0));
        assert_eq!(sig.gradient_magnitude, 0.0);
        assert_eq!(sig.dissonance, DissonanceState::Void);
    }

    #[test]
    fn form_signal_void_when_x_and_y_both_zero() {
        let sig = form_signal(Coord(0.0), Coord(0.0));
        assert_eq!(sig.dissonance, DissonanceState::Void);
    }

    #[test]
    fn form_signal_bridge_within_tritone_threshold() {
        // x=0.1, y=0.5: ∇f=(0.25, 0.10), |∇f|=√(0.0625+0.01)≈0.269 ≤ 10/7 → Bridge.
        let sig = form_signal(Coord(0.1), Coord(0.5));
        assert!(sig.gradient_magnitude <= SEPTIMAL_TRITONE);
        assert_eq!(sig.dissonance, DissonanceState::Bridge);
    }

    #[test]
    fn form_signal_consonant_above_tritone_threshold() {
        // x=3.0, y=4.0: ∇f=(16, 24), |∇f|=√(256+576)≈28.8 >> 10/7 → Consonant.
        let sig = form_signal(Coord(3.0), Coord(4.0));
        assert!(sig.gradient_magnitude > SEPTIMAL_TRITONE);
        assert_eq!(sig.dissonance, DissonanceState::Consonant);
    }

    #[test]
    fn form_signal_bridge_maps_to_additive_axis_connectivity() {
        // Doctrine: Bridge ↔ SingleLine connectivity (additive-only, the crossing zone).
        // Verify the mapping is coherent: a Bridge signal's AxisConnectivity
        // counterpart only admits Add/Subtract, matching 1-0-1 doctrine.
        let sig = form_signal(Coord(0.1), Coord(0.5));
        assert_eq!(sig.dissonance, DissonanceState::Bridge);
        let circuit = evaluate_circuit_topology(
            AxisConnectivity::SingleLine,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(circuit.gate, GateState::Locked);
        assert!(circuit.ops.contains(&CircuitOp::Add));
        assert!(!circuit.ops.contains(&CircuitOp::Multiply));
    }

    #[test]
    fn form_signal_z_is_x_times_y_squared() {
        // Sanity: form_signal delegates z computation to Surface::Form.
        let sig = form_signal(Coord(2.0), Coord(3.0));
        assert_eq!(sig.z, Coord(18.0)); // 2 * 9 = 18
    }

    // ── 90° rotation tests ────────────────────────────────────────────────────
    //
    // A 90° CCW rotation: (x, y) → (−y, x).
    //
    // Relation surface (z = x·y):
    //   z_rot = (−y)·x = −xy = −z_std
    //   The rotation is a pure sign inversion. This is EXACTLY what
    //   QuarterTurnOutOfPhase encodes — the output flips, so the gate opens.
    //
    // Form surface (z = x·y²):
    //   z_rot = (−y)·(x²) = −x²y  ≠  −x·y² = −z_std  (unless x = y)
    //   The surface shape changes under rotation, not just its sign.
    //   This is why Form is orientation-dependent: the lock requires the
    //   key to arrive in-phase or the circuit topology is fundamentally
    //   different, not merely negated.

    fn rotate_90_ccw(x: f64, y: f64) -> (f64, f64) {
        (-y, x)
    }

    #[test]
    fn relation_rotation_90_negates_z() {
        // For ALL (x, y): z_rot = step(−y, x, Relation) = −step(x, y, Relation).
        let cases = [(3.0f64, 4.0), (0.0, 1.0), (1.0, 0.0), (-2.0, 5.0), (1.0, 1.0)];
        for (x, y) in cases {
            let z_std = step(Coord(x), Coord(y), Surface::Relation).0;
            let (xr, yr) = rotate_90_ccw(x, y);
            let z_rot = step(Coord(xr), Coord(yr), Surface::Relation).0;
            assert!(
                (z_rot - (-z_std)).abs() < 1e-12,
                "x={x}, y={y}: z_rot={z_rot} expected {}", -z_std
            );
        }
    }

    #[test]
    fn form_rotation_90_is_not_simple_negation() {
        // For Form surface, z_rot = −x²y which differs from −z_std = −xy²
        // whenever x ≠ y.  Pick a case where x ≠ y and confirm the difference.
        let (x, y) = (2.0f64, 3.0);
        let z_std = step(Coord(x), Coord(y), Surface::Form).0; // 2·9 = 18
        let (xr, yr) = rotate_90_ccw(x, y);                    // (−3, 2)
        let z_rot = step(Coord(xr), Coord(yr), Surface::Form).0; // (−3)·4 = −12
        let expected_if_simple_negation = -z_std; // −18
        // z_rot = −12, not −18 → rotation ≠ simple negation
        assert!(
            (z_rot - expected_if_simple_negation).abs() > 1e-6,
            "Form rotation should differ from simple negation when x ≠ y"
        );
        // Exact expected value: (−y)·x² = (−3)·4 = −12
        assert!((z_rot - (-12.0)).abs() < 1e-12, "z_rot expected −12, got {z_rot}");
    }

    #[test]
    fn form_rotation_90_equals_negation_when_x_equals_y() {
        // Special case: x = y → z_std = x·x² = x³; z_rot = (−x)·x² = −x³ = −z_std.
        let x = 2.0f64;
        let y = x;
        let z_std = step(Coord(x), Coord(y), Surface::Form).0;
        let (xr, yr) = rotate_90_ccw(x, y);
        let z_rot = step(Coord(xr), Coord(yr), Surface::Form).0;
        assert!(
            (z_rot - (-z_std)).abs() < 1e-12,
            "When x=y, Form rotation is simple negation: {z_rot} vs {}", -z_std
        );
    }

    #[test]
    fn out_of_phase_is_the_circuit_encoding_of_90_rotation() {
        // QuarterTurnOutOfPhase represents the sign-inverted (90°-rotated) phase.
        // The gate opens because the surfaces are no longer in constructive alignment.
        let eval_aligned = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::Full,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        let eval_rotated = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::Full,
            true,
            PhaseRelation::QuarterTurnOutOfPhase,
        );
        // Aligned → locked (flow admitted)
        assert_eq!(eval_aligned.gate, GateState::Locked);
        assert!(eval_aligned.ops.contains(&CircuitOp::Multiply));
        // 90° rotated → open (z-inversion blocks constructive gate)
        assert_eq!(eval_rotated.gate, GateState::Open);
        assert!(eval_rotated.ops.is_empty());
    }

    // ── Known gate truth table emulation ─────────────────────────────────────

    #[test]
    fn relation_surface_boolean_domain_emulates_and_gate() {
        // z = x·y on {0, 1} is identical to the AND truth table.
        let and_truth = [(0.0f64, 0.0, 0.0), (0.0, 1.0, 0.0), (1.0, 0.0, 0.0), (1.0, 1.0, 1.0)];
        for (x, y, expected) in and_truth {
            let z = step(Coord(x), Coord(y), Surface::Relation).0;
            assert!((z - expected).abs() < 1e-12, "AND({x},{y}): got {z}, expected {expected}");
        }
    }

    #[test]
    fn relation_surface_with_additive_circuit_emulates_xor_gate() {
        // The additive gate (SingleLine topology, in-phase) admits Add/Subtract.
        // XOR = x + y − 2xy.  Verify the formula and the topology admit it.
        let xor_truth = [(0.0f64, 0.0, 0.0), (0.0, 1.0, 1.0), (1.0, 0.0, 1.0), (1.0, 1.0, 0.0)];
        let circuit = evaluate_circuit_topology(
            AxisConnectivity::SingleLine,
            AxisConnectivity::None,
            true,
            PhaseRelation::QuarterTurnInPhase,
        );
        assert_eq!(circuit.gate, GateState::Locked);
        assert!(circuit.ops.contains(&CircuitOp::Add));
        assert!(circuit.ops.contains(&CircuitOp::Subtract));

        for (x, y, expected) in xor_truth {
            // XOR via Relation surface: x + y − 2·step(x, y, Relation)
            let z_and = step(Coord(x), Coord(y), Surface::Relation).0;
            let z_xor = x + y - 2.0 * z_and;
            assert!((z_xor - expected).abs() < 1e-12, "XOR({x},{y}): got {z_xor}, expected {expected}");
        }
    }

    #[test]
    fn out_of_phase_rotation_blocks_all_gate_output_emulating_nand_denial() {
        // When the 90° flip (OutOfPhase) opens the gate, no operation is admitted.
        // This is the structural denial that corresponds to NAND/NOR behavior:
        // the gate itself is the inverter — by refusing to let the AND value through.
        let eval = evaluate_circuit_topology(
            AxisConnectivity::Full,
            AxisConnectivity::Full,
            true,
            PhaseRelation::QuarterTurnOutOfPhase,
        );
        assert_eq!(eval.gate, GateState::Open, "90° flip must open gate (NAND structural denial)");
        assert!(eval.ops.is_empty(), "no ops admitted when gate is open");
    }
}

