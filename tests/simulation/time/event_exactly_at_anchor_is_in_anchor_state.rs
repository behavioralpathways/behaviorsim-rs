//! Test: an event declared exactly at the anchor time is part of the anchor state.
//!
//! Scenario: Priya's snapshot is taken at the moment she hears she lost her job.
//! The snapshot is the truth at that moment, so it already contains the news.
//! Expected: Querying the anchor returns the snapshot unchanged; a minute later
//! the news is not applied a second time; a minute earlier the news has not
//! happened yet, so its effect is taken back out (one rule in both directions).

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, MoodPath, NeedsPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, Timestamp};

#[test]
fn event_exactly_at_anchor_is_in_anchor_state() {
    // Stage 1: Priya's snapshot at the moment of the layoff call
    let layoff_call = Timestamp::from_ymd_hms(2024, 4, 15, 9, 0, 0);
    let mut sim = Simulation::new(layoff_call);
    let priya = EntityBuilder::new()
        .id("priya")
        .species(Species::Human)
        .age(Duration::years(41))
        .build()
        .unwrap();
    let priya_id = EntityId::new("priya").unwrap();
    sim.add_entity(priya, layoff_call);

    let layoff = EventBuilder::new(
        EventId::new("priya_laid_off").unwrap(),
        EventType::LoseJobLayoff,
    )
    .target(priya_id.clone())
    .severity(0.8)
    .build()
    .unwrap();
    sim.add_event(layoff, layoff_call);

    let handle = sim.entity(&priya_id).unwrap();
    let snapshot = handle.state_at(layoff_call);
    let snapshot_stress = snapshot.individual_state().needs().stress();
    assert!(
        snapshot_stress.delta().abs() < 1e-9,
        "snapshot as declared: no extra stress delta"
    );

    // Stage 2: one minute later the layoff is not added a second time
    let minute_after = handle.state_at(layoff_call + Duration::minutes(1));
    let stress_after = minute_after.individual_state().needs().stress().delta();
    assert!(
        stress_after.abs() < 1e-3,
        "layoff already in the snapshot; stress delta a minute later stays ~0, got {stress_after}"
    );
    assert!(minute_after.regression_quality().is_exact());

    // Stage 3: one minute earlier the layoff has not happened, so it is taken out
    let minute_before = handle.state_at(layoff_call - Duration::minutes(1));
    let stress_before = minute_before.individual_state().needs().stress().delta();
    assert!(
        stress_before < -0.05,
        "before the call, the layoff's stress is removed from the snapshot, got {stress_before}"
    );
    // Dominance (12h half-life) is reversed exactly over one minute. Year-scale
    // dimensions the layoff touches are held instead, so they are flagged.
    // Stress is also moved by her surroundings, and no surroundings were
    // declared before the snapshot, so stress is flagged before it too.
    let quality = minute_before.regression_quality_by_dimension();
    assert!(quality[&StatePath::Mood(MoodPath::Dominance)].is_exact());
    assert!(quality[&StatePath::Needs(NeedsPath::Stress)].is_approximate());

    // The jump across the call equals the layoff's own stress effect
    let jump = (stress_after - stress_before).abs();
    assert!(jump > 0.05);
}
