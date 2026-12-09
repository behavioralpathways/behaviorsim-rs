//! Diagnostics for the state calculator's segment grid.
//!
//! Not part of the consumer API (hidden from the docs). It exists so tooling
//! outside the crate (the baseline harness in `examples/`) can measure the
//! monthly grid against a daily reference grid and list threshold-gate flips.

use crate::simulation::{ComputedState, EntityQueryHandle};
use crate::types::Timestamp;

pub use crate::context::segment_grid::GridResolution;
pub use crate::simulation::segment_walk::{FlippedGate, GateFlip};

/// `state_at` on the chosen grid. `GridResolution::Monthly` is the model
/// (same as `state_at`); `GridResolution::Daily` is the error reference.
#[must_use]
pub fn state_at_on_grid(
    handle: &EntityQueryHandle<'_>,
    timestamp: Timestamp,
    resolution: GridResolution,
) -> ComputedState {
    handle.state_at_on_grid(timestamp, resolution)
}

/// Threshold-gate flips (reciprocity, withdrawal, per-microsystem proximal
/// gates) between consecutive segments of the walk for a query at `timestamp`.
#[must_use]
pub fn gate_flips(
    handle: &EntityQueryHandle<'_>,
    timestamp: Timestamp,
    resolution: GridResolution,
) -> Vec<GateFlip> {
    crate::simulation::gate_flips(&handle.segment_trace(timestamp, resolution))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{ContextChange, Microsystem, WorkContext};
    use crate::entity::EntityBuilder;
    use crate::enums::{MoodPath, Species, StatePath};
    use crate::simulation::Simulation;
    use crate::types::{Duration, MicrosystemId};

    #[test]
    fn monthly_grid_is_state_at_and_daily_grid_lists_its_own_flips() {
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let joined = Timestamp::from_ymd_hms(2024, 3, 10, 0, 0, 0);
        let query = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        let entity = EntityBuilder::new()
            .id("diagnosed")
            .species(Species::Human)
            .age(Duration::years(30))
            .build()
            .unwrap();
        let mut sim = Simulation::new(anchor);
        let id = sim.add_entity(entity, anchor);
        let work = ContextChange::EnterMicrosystem {
            id: MicrosystemId::new("work").unwrap(),
            microsystem: Microsystem::new_work(WorkContext::default()),
        };
        sim.add_context_change(id.clone(), work, joined);
        let handle = sim.entity(&id).unwrap();

        let valence = StatePath::Mood(MoodPath::Valence);
        let monthly = state_at_on_grid(&handle, query, GridResolution::Monthly);
        let daily = state_at_on_grid(&handle, query, GridResolution::Daily);
        assert_eq!(
            monthly.get_effective(valence),
            handle.state_at(query).get_effective(valence)
        );
        assert!((daily.get_effective(valence) - monthly.get_effective(valence)).abs() < 0.05);
        let flips = gate_flips(&handle, query, GridResolution::Daily);
        assert!(flips.iter().any(|flip| flip.at == joined));
    }
}
