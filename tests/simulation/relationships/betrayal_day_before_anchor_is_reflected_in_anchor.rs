//! Test: a betrayal declared the day before the snapshot is already in the snapshot.
//!
//! Scenario: Lena's clinical intake snapshot is taken the day after she learns
//! her business partner Omar embezzled from their company. The intake records
//! her as she was that day. The betrayal is declared one day before it.
//! Expected: The snapshot is the truth at intake. Querying before the betrayal
//! takes the betrayal's effect back out, so the dimensions the betrayal raised
//! sit below the snapshot (negative delta). Querying after the intake does not
//! apply the betrayal again.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, Timestamp};

#[test]
fn betrayal_day_before_anchor_is_reflected_in_anchor() {
    // Stage 1: Lena, Omar and their partnership
    let intake = Timestamp::from_ymd_hms(2024, 9, 10, 10, 0, 0);
    let mut sim = Simulation::new(intake);
    let lena = EntityBuilder::new()
        .id("lena")
        .species(Species::Human)
        .age(Duration::years(46))
        .build()
        .unwrap();
    let omar = EntityBuilder::new()
        .id("omar")
        .species(Species::Human)
        .age(Duration::years(50))
        .build()
        .unwrap();
    let lena_id = EntityId::new("lena").unwrap();
    let omar_id = EntityId::new("omar").unwrap();
    sim.add_entity(lena, intake);
    sim.add_entity(omar, intake);
    sim.add_relationship(
        lena_id.clone(),
        omar_id.clone(),
        RelationshipSchema::Peer,
        intake - Duration::years(12),
    );

    // Stage 2: the betrayal, one day before intake
    let discovery = intake - Duration::days(1);
    let embezzlement = EventBuilder::new(
        EventId::new("omar_embezzlement").unwrap(),
        EventType::ExperienceBetrayalTrust,
    )
    .source(omar_id.clone())
    .target(lena_id.clone())
    .severity(0.9)
    .build()
    .unwrap();
    sim.add_event(embezzlement, discovery);

    let handle = sim.entity(&lena_id).unwrap();

    // Stage 3: intake is returned exactly as declared
    let at_intake = handle.state_at(intake);
    let intake_grievance = at_intake
        .individual_state()
        .disposition()
        .grievance()
        .delta();
    assert!(intake_grievance.abs() < 1e-9);

    // Stage 4: the week before discovery, betrayal-raised dimensions sit below the snapshot
    let week_before = handle.state_at(discovery - Duration::days(7));
    let state = week_before.individual_state();
    let grievance = state.disposition().grievance().delta();
    let interpersonal_hopelessness = state.mental_health().interpersonal_hopelessness().delta();
    let self_hate = state.social_cognition().self_hate().delta();
    let aggression = state.disposition().aggression().delta();
    assert!(
        grievance < 0.0,
        "grievance delta before betrayal: {grievance}"
    );
    assert!(
        interpersonal_hopelessness < 0.0,
        "interpersonal hopelessness delta before betrayal: {interpersonal_hopelessness}"
    );
    assert!(
        self_hate < 0.0,
        "self-hate delta before betrayal: {self_hate}"
    );
    assert!(
        aggression < 0.0,
        "aggression delta before betrayal: {aggression}"
    );

    // Side-effect control: a dimension the betrayal does not touch is unchanged
    let social_capital_before = state.person_characteristics().social_capital_effective();
    let social_capital_intake = at_intake
        .individual_state()
        .person_characteristics()
        .social_capital_effective();
    assert!((social_capital_before - social_capital_intake).abs() < 1e-6);

    // Stage 5: an hour after intake, the betrayal is not applied a second time
    let hour_after = handle.state_at(intake + Duration::hours(1));
    let grievance_after = hour_after
        .individual_state()
        .disposition()
        .grievance()
        .delta();
    assert!(
        grievance_after.abs() < 0.01,
        "grievance an hour after intake stays near the snapshot, got {grievance_after}"
    );
}
