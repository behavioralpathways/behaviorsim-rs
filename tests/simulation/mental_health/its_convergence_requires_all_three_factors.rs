//! Test: ITS convergence requires TB + PB + AC together
//!
//! Scenario: High TB and high AC without PB should not produce convergence.
//! Then add burden feedback to raise PB and verify convergence and risk.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, MentalHealthPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::{MentalHealth, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

/// ITS convergence requires all three factors simultaneously.
///
/// Stage 1: High TB and AC, low PB -> no convergence, no risk.
/// Stage 2: Burden feedback raises PB -> convergence and non-zero risk.
#[test]
#[ignore]
fn its_convergence_requires_all_three_factors() {
    // Stage 1: Setup - high TB, high AC, low PB
    let reference = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
    let birth_date = reference - Duration::years(30);
    let mut sim = Simulation::new(reference);

    let social_cognition = SocialCognition::new()
        .with_loneliness_base(0.85)
        .with_perceived_reciprocal_caring_base(0.1)
        .with_perceived_liability_base(0.2)
        .with_self_hate_base(0.2);
    let mental_health = MentalHealth::new()
        .with_interpersonal_hopelessness_base(0.7)
        .with_acquired_capability_base(0.6);

    let entity = EntityBuilder::new()
        .id("person_its")
        .species(Species::Human)
        .birth_date(birth_date)
        .age(Duration::years(30))
        .social_cognition(social_cognition)
        .mental_health(mental_health)
        .build()
        .unwrap();

    sim.add_entity(entity, reference);
    let entity_id = EntityId::new("person_its").unwrap();
    let baseline_state = {
        let handle = sim.entity(&entity_id).unwrap();
        handle.state_at(reference)
    };
    let baseline_convergence = baseline_state
        .individual_state()
        .mental_health()
        .its_convergence(baseline_state.individual_state().social_cognition());

    assert!(baseline_convergence.tb_present);
    assert!(baseline_convergence.ac_present);
    assert!(!baseline_convergence.pb_present);
    assert!(!baseline_convergence.all_factors_present);

    let baseline_risk = baseline_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(baseline_risk.abs() < 0.001);

    // Stage 2: Burden feedback raises PB
    let event_age = Duration::years(30) + Duration::days(1);
    let event_time = birth_date + event_age;
    let event = EventBuilder::new(EventId::new("receive_feedback_burden_1").unwrap(), EventType::ReceiveFeedbackBurden)
        .target(entity_id.clone())
        .severity(0.9)
        .timestamp(event_age)
        .build()
        .unwrap();
    sim.add_event(event, event_time);

    let post_event_state = {
        let handle = sim.entity(&entity_id).unwrap();
        handle.state_at(event_time)
    };
    let post_event_convergence = post_event_state
        .individual_state()
        .mental_health()
        .its_convergence(post_event_state.individual_state().social_cognition());

    assert!(post_event_convergence.tb_present);
    assert!(post_event_convergence.pb_present);
    assert!(post_event_convergence.ac_present);
    assert!(post_event_convergence.all_factors_present);

    let post_event_risk = post_event_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(post_event_risk > 0.0);
}
