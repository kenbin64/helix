//! Surface Rotation Proof — z=xy aligned vs. 90° flip
//!
//! Runs the same queries the circuit topology tests use, but outputs every
//! result as machine-readable JSON that can be piped, parsed, or stored.
//!
//! ```
//! cargo run -p helix-core --example surface_rotation
//! ```
//!
//! # What this proves
//!
//! 1. **Relation surface** (`z = x·y`): a 90° CCW rotation of (x,y) → (−y, x)
//!    inverts z.  `z_rot = −z_std`.  The sign flip is exactly what
//!    `PhaseRelation::QuarterTurnOutOfPhase` encodes — it opens the gate.
//!
//! 2. **Form surface** (`z = x·y²`): the same rotation gives `z_rot = −x²·y`,
//!    which is *not* `−z_std = −x·y²`.  The surface shape changes under
//!    rotation.  Circuit behaviour is orientation-dependent on Form.
//!
//! 3. **Known circuit mapping** (boolean domain {0, 1}):
//!    - Full+Full, in-phase  → Multiply / Divide → AND gate
//!    - SingleLine+None, in-phase → Add / Subtract → XOR / OR additive gate
//!    - Any topology, out-of-phase → Open → NAND / NOR (flow denied)
//!    - No face connection → Open (void — open circuit)

#![allow(clippy::cast_sign_loss)]

use helix_core::{
    evaluate_circuit_topology, form_signal, step, AxisConnectivity, CircuitOp, Coord,
    DissonanceState, GateState, PhaseRelation, Surface,
};

// ── helpers ──────────────────────────────────────────────────────────────────

/// Apply a 90° CCW rotation to (x, y): x' = −y, y' = x.
fn rotate_90_ccw(x: f64, y: f64) -> (f64, f64) {
    (-y, x)
}

fn gate_str(g: GateState) -> &'static str {
    match g {
        GateState::Locked => "LOCKED",
        GateState::Open => "OPEN  ",
    }
}

fn ops_str(ops: &[CircuitOp]) -> String {
    if ops.is_empty() {
        return "[]".into();
    }
    let parts: Vec<&str> = ops
        .iter()
        .map(|o| match o {
            CircuitOp::Add => "Add",
            CircuitOp::Subtract => "Sub",
            CircuitOp::Multiply => "Mul",
            CircuitOp::Divide => "Div",
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

fn dissonance_str(d: DissonanceState) -> &'static str {
    match d {
        DissonanceState::Consonant => "Consonant",
        DissonanceState::Bridge => "Bridge   ",
        DissonanceState::Void => "Void     ",
    }
}

// ── Section 1: Surface rotation numeric proof ─────────────────────────────────

fn section_surface_rotation() {
    println!("=== SECTION 1: Surface rotation numeric proof ===");
    println!();
    println!("Relation (z=xy): 90° CCW rotation → z_rot = −z_std");
    println!("Form    (z=xy²): 90° CCW rotation → z_rot = −x²y  ≠  −z_std");
    println!();
    println!(
        "{:<6} {:<6} │ {:<10} {:<10} {:<10} │ {:<10} {:<10} {:<10} │ {:<6} {:<6}",
        "x", "y",
        "z_rel_std", "z_rel_rot", "Δ_rel",
        "z_frm_std", "z_frm_rot", "Δ_frm",
        "rel_sym", "frm_sym"
    );
    println!("{}", "-".repeat(95));

    // Machine-readable JSON array start
    println!();
    println!("JSON:");
    println!("[");

    let sample_points: &[(f64, f64)] = &[
        // Boolean domain
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (1.0, 1.0),
        // Continuous samples
        (2.0, 3.0),
        (-1.0, 2.0),
        (3.0, -2.0),
        (-2.0, -3.0),
        (0.5, 0.5),
    ];

    for (idx, &(x, y)) in sample_points.iter().enumerate() {
        let xc = Coord(x);
        let yc = Coord(y);

        let z_rel_std = step(xc, yc, Surface::Relation).0;
        let (xr, yr) = rotate_90_ccw(x, y);
        let z_rel_rot = step(Coord(xr), Coord(yr), Surface::Relation).0;

        let z_frm_std = step(xc, yc, Surface::Form).0;
        let z_frm_rot = step(Coord(xr), Coord(yr), Surface::Form).0;

        // Δ: how much does rotation differ from −z_std?
        let delta_rel = z_rel_rot - (-z_rel_std); // should be 0.0 always
        let delta_frm = z_frm_rot - (-z_frm_std); // should be non-zero for Form when x≠y

        // Is rotation just a sign flip?
        let rel_symmetric = delta_rel.abs() < 1e-12;
        // Form is sign-symmetric only when x == y (special case)
        let frm_symmetric = delta_frm.abs() < 1e-12;

        println!(
            "{:<6.1} {:<6.1} │ {:<10.3} {:<10.3} {:<10.3} │ {:<10.3} {:<10.3} {:<10.3} │ {:<6} {:<6}",
            x, y,
            z_rel_std, z_rel_rot, delta_rel,
            z_frm_std, z_frm_rot, delta_frm,
            rel_symmetric, frm_symmetric
        );

        let comma = if idx < sample_points.len() - 1 { "," } else { "" };
        println!(
            "  {{ \"x\": {}, \"y\": {}, \"z_rel_std\": {}, \"z_rel_rot90\": {}, \
             \"rel_rotation_is_negation\": {}, \"z_form_std\": {}, \"z_form_rot90\": {}, \
             \"form_rotation_is_negation\": {} }}{}",
            x, y,
            z_rel_std, z_rel_rot,
            rel_symmetric,
            z_frm_std, z_frm_rot,
            frm_symmetric,
            comma
        );
    }

    println!("]");
    println!();
}

// ── Section 2: Circuit topology gate matrix ───────────────────────────────────

fn section_circuit_topology() {
    println!("=== SECTION 2: Circuit topology gate matrix ===");
    println!();
    println!(
        "{:<14} {:<14} {:<7} {:<15} │ {:<8} {:<20}",
        "x_conn", "y_conn", "faces", "phase", "gate", "ops"
    );
    println!("{}", "-".repeat(85));

    struct Case {
        x_conn: AxisConnectivity,
        y_conn: AxisConnectivity,
        faces: bool,
        phase: PhaseRelation,
        label: &'static str,
    }

    let cases = [
        Case {
            x_conn: AxisConnectivity::Full,
            y_conn: AxisConnectivity::Full,
            faces: true,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "AND-gate (Full+Full, in-phase)",
        },
        Case {
            x_conn: AxisConnectivity::Full,
            y_conn: AxisConnectivity::Full,
            faces: true,
            phase: PhaseRelation::QuarterTurnOutOfPhase,
            label: "NAND/NOR (Full+Full, 90° flip → open)",
        },
        Case {
            x_conn: AxisConnectivity::SingleLine,
            y_conn: AxisConnectivity::None,
            faces: true,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "XOR/OR additive gate (bridge)",
        },
        Case {
            x_conn: AxisConnectivity::SingleLine,
            y_conn: AxisConnectivity::None,
            faces: true,
            phase: PhaseRelation::QuarterTurnOutOfPhase,
            label: "bridge + 90° flip → denied",
        },
        Case {
            x_conn: AxisConnectivity::Full,
            y_conn: AxisConnectivity::None,
            faces: true,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "Full-x only, in-phase",
        },
        Case {
            x_conn: AxisConnectivity::None,
            y_conn: AxisConnectivity::Full,
            faces: true,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "Full-y only, in-phase",
        },
        Case {
            x_conn: AxisConnectivity::Full,
            y_conn: AxisConnectivity::Full,
            faces: false,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "no face connection → open circuit",
        },
        Case {
            x_conn: AxisConnectivity::None,
            y_conn: AxisConnectivity::None,
            faces: false,
            phase: PhaseRelation::QuarterTurnInPhase,
            label: "void",
        },
    ];

    println!();
    println!("JSON:");
    println!("[");

    for (idx, c) in cases.iter().enumerate() {
        let eval = evaluate_circuit_topology(c.x_conn, c.y_conn, c.faces, c.phase);

        let x_str = match c.x_conn {
            AxisConnectivity::Full => "Full      ",
            AxisConnectivity::SingleLine => "SingleLine",
            AxisConnectivity::None => "None      ",
        };
        let y_str = match c.y_conn {
            AxisConnectivity::Full => "Full      ",
            AxisConnectivity::SingleLine => "SingleLine",
            AxisConnectivity::None => "None      ",
        };
        let phase_str = match c.phase {
            PhaseRelation::QuarterTurnInPhase => "InPhase      ",
            PhaseRelation::QuarterTurnOutOfPhase => "OutOfPhase   ",
        };

        println!(
            "{} {} {:<7} {} │ {} {}  # {}",
            x_str,
            y_str,
            c.faces,
            phase_str,
            gate_str(eval.gate),
            ops_str(&eval.ops),
            c.label
        );

        let ops_json: Vec<&str> = eval
            .ops
            .iter()
            .map(|o| match o {
                CircuitOp::Add => "\"Add\"",
                CircuitOp::Subtract => "\"Sub\"",
                CircuitOp::Multiply => "\"Mul\"",
                CircuitOp::Divide => "\"Div\"",
            })
            .collect();
        let comma = if idx < cases.len() - 1 { "," } else { "" };
        println!(
            "  {{ \"label\": {:?}, \"gate\": {:?}, \"ops\": [{}] }}{}",
            c.label,
            if eval.gate == GateState::Locked { "LOCKED" } else { "OPEN" },
            ops_json.join(", "),
            comma
        );
    }
    println!("]");
    println!();
}

// ── Section 3: Known gate truth tables ───────────────────────────────────────

fn section_gate_truth_tables() {
    println!("=== SECTION 3: Known gate truth tables — Relation surface, boolean domain ===");
    println!();
    println!("Standard orientation (z = x·y) vs 90° rotation (z_rot = -x·y)");
    println!();
    println!(
        "{:<5} {:<5} │ {:<8} {:<8} │ {:<5} {:<5} {:<5} {:<5} {:<5} │ matches_AND",
        "x", "y", "z_std", "z_rot", "AND", "NAND", "OR", "NOR", "XOR"
    );
    println!("{}", "-".repeat(72));

    // Known gate truth values for reference
    let known: &[(f64, f64, f64, f64, f64, f64, f64)] = &[
        // x    y    AND  NAND  OR   NOR  XOR
        (0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0),
        (0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0),
        (1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0),
        (1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0),
    ];

    println!();
    println!("JSON:");
    println!("[");

    for (idx, &(x, y, and, nand, or, nor, xor)) in known.iter().enumerate() {
        let z_std = step(Coord(x), Coord(y), Surface::Relation).0;
        let (xr, yr) = rotate_90_ccw(x, y);
        let z_rot = step(Coord(xr), Coord(yr), Surface::Relation).0;
        let matches_and = (z_std - and).abs() < 1e-12;

        println!(
            "{:<5.0} {:<5.0} │ {:<8.1} {:<8.1} │ {:<5.0} {:<5.0} {:<5.0} {:<5.0} {:<5.0} │ {}",
            x, y, z_std, z_rot, and, nand, or, nor, xor, matches_and
        );

        let comma = if idx < known.len() - 1 { "," } else { "" };
        println!(
            "  {{ \"x\": {}, \"y\": {}, \"z_std\": {}, \"z_rot90\": {}, \
             \"AND\": {}, \"NAND\": {}, \"OR\": {}, \"NOR\": {}, \"XOR\": {}, \
             \"z_std_matches_AND\": {} }}{}",
            x, y, z_std, z_rot, and, nand, or, nor, xor, matches_and, comma
        );
    }
    println!("]");
    println!();
}

// ── Section 4: Form surface dissonance under rotation ────────────────────────

fn section_form_dissonance() {
    println!("=== SECTION 4: Form surface dissonance — standard vs 90° rotated ===");
    println!();
    println!(
        "{:<6} {:<6} │ {:<10} {:<12} {:<10} │ {:<10} {:<12} {:<10}",
        "x", "y",
        "z_std", "|∇f|_std", "diss_std",
        "z_rot90", "|∇f|_rot", "diss_rot"
    );
    println!("{}", "-".repeat(96));

    let samples: &[(f64, f64)] = &[
        (0.0, 0.0),
        (0.1, 0.5),
        (1.0, 1.0),
        (3.0, 4.0),
        (0.5, 0.1),
        (2.0, 0.3),
        (-1.0, 2.0),
    ];

    println!();
    println!("JSON:");
    println!("[");

    for (idx, &(x, y)) in samples.iter().enumerate() {
        let sig_std = form_signal(Coord(x), Coord(y));
        let (xr, yr) = rotate_90_ccw(x, y);
        let sig_rot = form_signal(Coord(xr), Coord(yr));

        println!(
            "{:<6.1} {:<6.1} │ {:<10.4} {:<12.4} {:<10} │ {:<10.4} {:<12.4} {:<10}",
            x, y,
            sig_std.z.0, sig_std.gradient_magnitude, dissonance_str(sig_std.dissonance),
            sig_rot.z.0, sig_rot.gradient_magnitude, dissonance_str(sig_rot.dissonance)
        );

        let comma = if idx < samples.len() - 1 { "," } else { "" };
        println!(
            "  {{ \"x\": {}, \"y\": {}, \
             \"form_std\": {{ \"z\": {:.4}, \"gradient\": {:.4}, \"dissonance\": {:?} }}, \
             \"form_rot90\": {{ \"z\": {:.4}, \"gradient\": {:.4}, \"dissonance\": {:?} }} }}{}",
            x, y,
            sig_std.z.0, sig_std.gradient_magnitude, format!("{:?}", sig_std.dissonance),
            sig_rot.z.0, sig_rot.gradient_magnitude, format!("{:?}", sig_rot.dissonance),
            comma
        );
    }
    println!("]");
    println!();
}

// ── Main ──────────────────────────────────────────────────────────────────────

fn main() {
    println!();
    println!("╔══════════════════════════════════════════════════════════════════════════════╗");
    println!("║  HELIX — Surface Rotation Proof: z=xy aligned vs 90° flip                  ║");
    println!("╚══════════════════════════════════════════════════════════════════════════════╝");
    println!();
    println!("Governing tenant: Use geometry when navigational. Use records when exact.");
    println!("This proof: 90° rotation (QuarterTurnOutOfPhase) opens the gate — proven");
    println!("numerically for both Relation (z=xy) and Form (z=xy²) surfaces.");
    println!();

    section_surface_rotation();
    section_circuit_topology();
    section_gate_truth_tables();
    section_form_dissonance();

    println!("=== SUMMARY ===");
    println!();
    println!("Relation surface:  rotation = negation. |z_rot| = |z_std|. Phase mismatch");
    println!("                   opens gate; values are symmetric, circuit is not.");
    println!();
    println!("Form surface:      rotation ≠ negation (unless x=y). Surface shape changes.");
    println!("                   Dissonance class can shift Consonant→Bridge or Bridge→Void.");
    println!("                   This is why Form is orientation-dependent and load-bearing");
    println!("                   as a lock: the same key must arrive in-phase or it doesn't fit.");
    println!();
    println!("Circuit mapping:   Full+Full+InPhase  → Mul/Div  → AND-gate");
    println!("                   SingleLine+InPhase → Add/Sub  → XOR/OR additive");
    println!("                   Any+OutOfPhase     → Open     → NAND/NOR (denied)");
    println!("                   No faces           → Open     → open circuit");
}
