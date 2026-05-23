//! # helix-eval
//!
//! Manifold Choice Evaluator — pure logic, no I/O, no persistence.
//!
//! Models a decision as `z = x · y[]`:
//! - `x`    — the problem identity (invariant across all options)
//! - `y[]`  — the array of options (potential lenses)
//! - `z[i]` — the outcome observed through option `y[i]` (materialised on evaluation)
//!
//! The evaluator runs both manifold operators:
//! - **Congregate** (`z = x · y[]`): aggregate all criterion scores → rank options.
//! - **Bloom** (`z = x / y[]`): decompose each option → surface benefits and consequences.
//!
//! The human decides which leaf to take.  This crate never picks.
//!
//! ## Standalone use
//! ```no_run
//! # use helix_eval::{Choice, evaluate};
//! # let choice = Choice { problem: String::new(), options: vec![], criteria: vec![], scores: vec![] };
//! let result = evaluate(&choice);
//! println!("{}", result.determination);
//! ```

use helix_core::{AxisConnectivity, Connectivity};
use serde::{Deserialize, Serialize};

// ── Input types ───────────────────────────────────────────────────────────────

/// One option in a [`Choice`] — a single element of `y[]`.
///
/// Each option is a lens through which the problem `x` is observed.
/// `z = x · y[i]` materialises only when the option is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvalOption {
    /// Short unique key (e.g. `"A"`, `"sqlite"`, `"defer"`).
    pub id: String,
    /// Human-readable label displayed in output.
    pub label: String,
}

impl EvalOption {
    /// Construct an option.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into() }
    }
}

/// One criterion — a dimension along which options are scored.
///
/// In the manifold equation the criterion is the `y` axis of a scoring surface:
/// `z = score · weight`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    /// Short unique key (e.g. `"C1"`, `"local-first"`, `"complexity"`).
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// Weight 1–5 (default 3).  Higher weights pull the determination harder.
    pub weight: u8,
    /// If `true`, a `Fail` score eliminates the option regardless of all other scores.
    pub is_gate: bool,
}

impl Criterion {
    /// Construct a criterion with default weight (3) and no gate.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into(), weight: 3, is_gate: false }
    }

    /// Mark this criterion as a gate: `Fail` → elimination.
    #[must_use]
    pub fn gate(mut self) -> Self {
        self.is_gate = true;
        self
    }

    /// Set the weight (clamped to 1–5).
    #[must_use]
    pub fn weight(mut self, w: u8) -> Self {
        self.weight = w.clamp(1, 5);
        self
    }
}

/// Score value for one cell in the truth table.
///
/// Maps directly to dimensional connectivity:
/// - `Pass` → `Full`       (all operations admitted)
/// - `Warn` → `SingleLine` (bridge — partial satisfaction, flagged consequence)
/// - `Fail` → `None`       (void — eliminates option when criterion is a gate)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Score {
    /// Full contact — criterion satisfied.
    Pass,
    /// Bridge — partial or uncertain satisfaction; a flagged consequence.
    Warn,
    /// Void — criterion not satisfied.
    Fail,
}

impl Score {
    /// Map to the dimensional connectivity equivalent.
    #[must_use]
    pub fn connectivity(self) -> Connectivity {
        match self {
            Score::Pass => AxisConnectivity::Full,
            Score::Warn => AxisConnectivity::SingleLine,
            Score::Fail => AxisConnectivity::None,
        }
    }

    /// Numeric value for weighted scoring (Pass=1.0, Warn=0.5, Fail=0.0).
    #[must_use]
    pub fn value(self) -> f64 {
        match self {
            Score::Pass => 1.0,
            Score::Warn => 0.5,
            Score::Fail => 0.0,
        }
    }
}

/// One cell in the truth table: how `option_id` scores on `criterion_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellScore {
    /// Which option this score belongs to.
    pub option_id: String,
    /// Which criterion this score was applied against.
    pub criterion_id: String,
    /// The score value.
    pub score: Score,
    /// Optional note explaining the score.
    pub note: Option<String>,
}

impl CellScore {
    /// Construct a cell score without a note.
    #[must_use]
    pub fn new(
        option_id: impl Into<String>,
        criterion_id: impl Into<String>,
        score: Score,
    ) -> Self {
        Self { option_id: option_id.into(), criterion_id: criterion_id.into(), score, note: None }
    }
}

/// The full input to an evaluation: the problem, its options `y[]`, the
/// criteria, and the truth table of scores.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choice {
    /// Problem statement — the `x` identity (what is being decided).
    pub problem: String,
    /// Options — the `y[]` array.  Each is a potential lens on the problem.
    pub options: Vec<EvalOption>,
    /// Criteria — the scoring dimensions.
    pub criteria: Vec<Criterion>,
    /// Truth table: one `CellScore` per `(option, criterion)` pair.
    /// Missing cells default to `Score::Warn` (ambiguous = bridge state).
    pub scores: Vec<CellScore>,
}

// ── Output types ──────────────────────────────────────────────────────────────

/// One ranked option in the result, with its Bloom decomposition.
///
/// Congregate produced the `weighted_score`.
/// Bloom produced `benefits` (Pass cells) and `consequences` (Warn/Fail cells).
#[derive(Debug, Clone)]
pub struct RankedOption {
    /// Option id.
    pub option_id: String,
    /// Option label.
    pub label: String,
    /// Weighted score: `Σ(score.value() × weight) / Σweight`.
    pub weighted_score: f64,
    /// Dimensional connectivity derived from the weighted score.
    pub connectivity: Connectivity,
    /// Criteria where this option scored `Pass` — the Bloom benefits.
    pub benefits: Vec<String>,
    /// Criteria where this option scored `Warn` or `Fail` — the Bloom consequences.
    pub consequences: Vec<String>,
}

/// Full result of an evaluation run.
///
/// `eliminated` lists options removed by gate criteria.
/// `ranked` lists remaining options sorted by `weighted_score` descending.
/// `determination` is a plain-English summary — the human decides which leaf to take.
#[derive(Debug, Clone)]
pub struct EvalResult {
    /// The original problem statement.
    pub problem: String,
    /// Options removed by gate criteria (failed a must-pass criterion).
    pub eliminated: Vec<String>,
    /// Remaining options ranked by weighted score, highest first.
    pub ranked: Vec<RankedOption>,
    /// Plain-English determination statement.  The human decides.
    pub determination: String,
}

// ── Core evaluation ───────────────────────────────────────────────────────────

/// Evaluate a [`Choice`] using both manifold operators.
///
/// **Congregate** (`z = x · y[]`): aggregates all criterion scores to rank options.
/// **Bloom** (`z = x / y[]`): decomposes each option into benefits and consequences.
///
/// Returns an [`EvalResult`].  The human decides which ranked option to take.
#[must_use]
pub fn evaluate(choice: &Choice) -> EvalResult {
    let mut eliminated = Vec::new();
    let mut ranked = Vec::new();

    'options: for opt in &choice.options {
        // Gate check: Fail on any gate criterion = elimination (void = nothing passes)
        for crit in choice.criteria.iter().filter(|c| c.is_gate) {
            if score_of(choice, &opt.id, &crit.id) == Score::Fail {
                eliminated.push(opt.label.clone());
                continue 'options;
            }
        }

        // Congregate: z = x · y[i] — weighted aggregate score
        let total_weight: f64 = choice.criteria.iter().map(|c| f64::from(c.weight)).sum();
        let weighted_sum: f64 = choice
            .criteria
            .iter()
            .map(|c| score_of(choice, &opt.id, &c.id).value() * f64::from(c.weight))
            .sum();
        let weighted_score = if total_weight > 0.0 { weighted_sum / total_weight } else { 0.0 };

        // Map score to connectivity: Full ≥ 0.75, SingleLine ≥ 0.4, None < 0.4
        let connectivity = if weighted_score >= 0.75 {
            AxisConnectivity::Full
        } else if weighted_score >= 0.4 {
            AxisConnectivity::SingleLine
        } else {
            AxisConnectivity::None
        };

        // Bloom: z = x / y[i] — decompose into benefits and consequences
        let benefits: Vec<String> = choice
            .criteria
            .iter()
            .filter(|c| score_of(choice, &opt.id, &c.id) == Score::Pass)
            .map(|c| c.label.clone())
            .collect();

        let consequences: Vec<String> = choice
            .criteria
            .iter()
            .filter(|c| {
                let s = score_of(choice, &opt.id, &c.id);
                s == Score::Warn || s == Score::Fail
            })
            .map(|c| c.label.clone())
            .collect();

        ranked.push(RankedOption {
            option_id: opt.id.clone(),
            label: opt.label.clone(),
            weighted_score,
            connectivity,
            benefits,
            consequences,
        });
    }

    ranked.sort_by(|a, b| {
        b.weighted_score
            .partial_cmp(&a.weighted_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let determination = build_determination(&eliminated, &ranked);

    EvalResult { problem: choice.problem.clone(), eliminated, ranked, determination }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn score_of(choice: &Choice, option_id: &str, criterion_id: &str) -> Score {
    choice
        .scores
        .iter()
        .find(|s| s.option_id == option_id && s.criterion_id == criterion_id)
        .map(|s| s.score)
        .unwrap_or(Score::Warn) // missing = ambiguous = bridge state
}

fn build_determination(eliminated: &[String], ranked: &[RankedOption]) -> String {
    if ranked.is_empty() {
        return "All options eliminated by gate criteria. \
                Revise criteria or options before deciding."
            .to_string();
    }

    let top = &ranked[0];
    let conn_label = match top.connectivity {
        AxisConnectivity::Full => "Full",
        AxisConnectivity::SingleLine => "Bridge",
        AxisConnectivity::None => "Void",
    };

    let elim_note = if eliminated.is_empty() {
        String::new()
    } else {
        format!(" ({} eliminated by gate.)", eliminated.join(", "))
    };

    if ranked.len() == 1 {
        return format!(
            "One option survives gate checks: \"{label}\" scores {score:.0}% ({conn}).{elim} \
             Human decides.",
            label = top.label,
            score = top.weighted_score * 100.0,
            conn = conn_label,
            elim = elim_note,
        );
    }

    let second = &ranked[1];
    if (top.weighted_score - second.weighted_score).abs() < 0.05 {
        return format!(
            "\"{a}\" and \"{b}\" are tied at {score:.0}%. \
             Add a criterion or adjust weights to break the tie. Human decides.",
            a = top.label,
            b = second.label,
            score = top.weighted_score * 100.0,
        );
    }

    format!(
        "Operators pick \"{label}\" ({score:.0}%, {conn}).{elim} Human decides.",
        label = top.label,
        score = top.weighted_score * 100.0,
        conn = conn_label,
        elim = elim_note,
    )
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_choice() -> Choice {
        Choice {
            problem: "Which database backend?".to_string(),
            options: vec![
                EvalOption::new("A", "SQLite"),
                EvalOption::new("B", "Traditional"),
                EvalOption::new("C", "Text file"),
            ],
            criteria: vec![
                Criterion::new("C1", "Local-first").gate().weight(5),
                Criterion::new("C2", "Doctrine fidelity").weight(4),
                Criterion::new("C3", "Query simplicity").weight(3),
                Criterion::new("C4", "Deduplication").weight(4),
            ],
            scores: vec![
                CellScore::new("A", "C1", Score::Pass),
                CellScore::new("A", "C2", Score::Pass),
                CellScore::new("A", "C3", Score::Warn),
                CellScore::new("A", "C4", Score::Pass),
                CellScore::new("B", "C1", Score::Pass),
                CellScore::new("B", "C2", Score::Fail),
                CellScore::new("B", "C3", Score::Pass),
                CellScore::new("B", "C4", Score::Fail),
                CellScore::new("C", "C1", Score::Fail), // gate → eliminated
                CellScore::new("C", "C2", Score::Fail),
                CellScore::new("C", "C3", Score::Pass),
                CellScore::new("C", "C4", Score::Fail),
            ],
        }
    }

    #[test]
    fn gate_eliminates_option() {
        let choice = make_choice();
        let result = evaluate(&choice);
        assert!(
            result.eliminated.contains(&"Text file".to_string()),
            "Text file must be eliminated by gate C1"
        );
        assert_eq!(result.ranked.len(), 2);
    }

    #[test]
    fn sqlite_ranks_first() {
        let choice = make_choice();
        let result = evaluate(&choice);
        assert_eq!(result.ranked[0].option_id, "A", "SQLite should rank first");
    }

    #[test]
    fn bloom_decomposes_benefits_and_consequences() {
        let choice = make_choice();
        let result = evaluate(&choice);
        let sqlite = result.ranked.iter().find(|r| r.option_id == "A").unwrap();
        assert!(sqlite.benefits.contains(&"Local-first".to_string()));
        assert!(sqlite.consequences.contains(&"Query simplicity".to_string()));
    }

    #[test]
    fn score_maps_to_connectivity() {
        assert_eq!(Score::Pass.connectivity(), AxisConnectivity::Full);
        assert_eq!(Score::Warn.connectivity(), AxisConnectivity::SingleLine);
        assert_eq!(Score::Fail.connectivity(), AxisConnectivity::None);
    }

    #[test]
    fn missing_score_defaults_to_warn() {
        let choice = Choice {
            problem: "test".to_string(),
            options: vec![EvalOption::new("X", "Option X")],
            criteria: vec![Criterion::new("C1", "Crit 1")],
            scores: vec![], // no scores → defaults to Warn
        };
        let result = evaluate(&choice);
        // Warn = 0.5 → SingleLine connectivity
        assert_eq!(result.ranked[0].connectivity, AxisConnectivity::SingleLine);
    }

    #[test]
    fn tied_options_determination_says_tied() {
        let choice = Choice {
            problem: "tie test".to_string(),
            options: vec![EvalOption::new("A", "Alpha"), EvalOption::new("B", "Beta")],
            criteria: vec![Criterion::new("C1", "Crit")],
            scores: vec![
                CellScore::new("A", "C1", Score::Pass),
                CellScore::new("B", "C1", Score::Pass),
            ],
        };
        let result = evaluate(&choice);
        assert!(result.determination.contains("tied"), "determination should mention tie");
    }

    #[test]
    fn all_eliminated_returns_helpful_message() {
        let choice = Choice {
            problem: "no options".to_string(),
            options: vec![EvalOption::new("A", "Only")],
            criteria: vec![Criterion::new("C1", "Gate crit").gate()],
            scores: vec![CellScore::new("A", "C1", Score::Fail)],
        };
        let result = evaluate(&choice);
        assert!(result.eliminated.contains(&"Only".to_string()));
        assert!(result.ranked.is_empty());
        assert!(result.determination.contains("All options eliminated"));
    }
}
