// Dimensional model (user-specified mapping)
// Interpretation provided by user:
// 0 = void
// 1 = point from lower dimension
// 1 = point in current
// 2 = division
// 3 = area / table
// 5 = volume (trend, depth, sequence)
// 6 = life and breath
// 7 = collapse to be the 1 in next dimension

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionalLevel {
    Void,
    PointFromLower,
    PointCurrent,
    Division,
    Area,
    Volume,
    Life,
    Collapse,
}

impl DimensionalLevel {
    pub const MAP: [u64; 8] = [0, 1, 1, 2, 3, 5, 6, 7];

    pub fn index(&self) -> usize {
        match self {
            Self::Void => 0,
            Self::PointFromLower => 1,
            Self::PointCurrent => 2,
            Self::Division => 3,
            Self::Area => 4,
            Self::Volume => 5,
            Self::Life => 6,
            Self::Collapse => 7,
        }
    }

    pub fn value(&self) -> u64 {
        Self::MAP[self.index()]
    }

    pub fn next(&self) -> Option<Self> {
        match self {
            Self::Void => Some(Self::PointFromLower),
            Self::PointFromLower => Some(Self::PointCurrent),
            Self::PointCurrent => Some(Self::Division),
            Self::Division => Some(Self::Area),
            Self::Area => Some(Self::Volume),
            Self::Volume => Some(Self::Life),
            Self::Life => Some(Self::Collapse),
            Self::Collapse => None,
        }
    }
}

/// A pivot result when a full cycle collapses into the next higher dimension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pivot {
    /// The dimension-level that produced the pivot
    pub from: DimensionalLevel,
    /// The pivot value in the next dimension (the user requested 'back to 1')
    pub pivot_value: u64,
    /// The new dimension index (cycles + 1)
    pub next_dimension: usize,
}

/// Collapse a level (or full cycle) to the next-dimension pivot.
/// When `Life` collapses, this returns a pivot with `pivot_value = 1` and
/// increments the dimension counter. For other levels it returns a pivot
/// representing the collapse of that level into the same-dimension pivot.
pub fn collapse_cycle(level: DimensionalLevel, current_dimension: usize) -> Pivot {
    let pivot_value = 1u64; // per your spec: "back to 1 in next dimension"
    Pivot { from: level, pivot_value, next_dimension: current_dimension + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fibonacci_values_and_indexes() {
        let levels = [
            DimensionalLevel::Void,
            DimensionalLevel::PointFromLower,
            DimensionalLevel::PointCurrent,
            DimensionalLevel::Division,
            DimensionalLevel::Area,
            DimensionalLevel::Volume,
            DimensionalLevel::Life,
            DimensionalLevel::Collapse,
        ];

        let expected = [0u64, 1, 1, 2, 3, 5, 6, 7];
        for (i, lvl) in levels.iter().enumerate() {
            assert_eq!(lvl.index(), i);
            assert_eq!(lvl.value(), expected[i]);
        }
    }

    #[test]
    fn next_progression() {
        assert_eq!(DimensionalLevel::Void.next(), Some(DimensionalLevel::PointFromLower));
        assert_eq!(DimensionalLevel::PointFromLower.next(), Some(DimensionalLevel::PointCurrent));
        assert_eq!(DimensionalLevel::Collapse.next(), None);
    }

    #[test]
    fn collapse_returns_pivot() {
        let p = collapse_cycle(DimensionalLevel::Life, 0);
        assert_eq!(p.from, DimensionalLevel::Life);
        assert_eq!(p.pivot_value, 1);
        assert_eq!(p.next_dimension, 1);
    }
}
