//! Longitudinal scenario: Trust propensity shapes betrayal impact over time
//!
//! Two adults (Maya and Clara) experience betrayal by a mentor who provided
//! consistent support. The only difference is their dispositional trust
//! propensity: Maya is high-trust, Clara is guarded. The relationship history
//! and events are identical.
//!
//! This scenario validates that dispositional trust propensity alters the
//! willingness-to-trust calculation, which in turn modulates the psychological
//! impact of interpersonal betrayal. The high-propensity trustor should show
//! deeper and longer-lasting damage to interpersonal outlook.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::Disposition;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 32;



pub fn trustor_propensity_modulates_betrayal() {
    let birth_date = Timestamp::from_ymd_hms(1992, 4, 10, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let (mut high_sim, maya_id, mentor_id) = setup_simulation(
        birth_date,
        reference,
        "maya",
        0.55,
        "mentor",
        "friend",
    );
    let (mut low_sim, clara_id, mentor2_id) = setup_simulation(
        birth_date,
        reference,
        "clara",
        0.35,
        "mentor2",
        "friend2",
    );

    let betrayal_time = reference + Duration::days(400);

    add_shared_life_events(&mut high_sim, &maya_id, reference);
    add_shared_life_events(&mut low_sim, &clara_id, reference);

    build_trust_history(&mut high_sim, &maya_id, &mentor_id, betrayal_time);
    build_trust_history(&mut low_sim, &clara_id, &mentor2_id, betrayal_time);

    let betrayal = EventBuilder::new(EventId::new("experience_betrayal_trust_1").unwrap(), EventType::ExperienceBetrayalTrust)
        .source(mentor_id.clone())
        .target(maya_id.clone())
        .severity(0.85)
        .build()
        .unwrap();
    high_sim.add_event_recorded(betrayal, betrayal_time);

    let betrayal_low = EventBuilder::new(EventId::new("experience_betrayal_trust_2").unwrap(), EventType::ExperienceBetrayalTrust)
        .source(mentor2_id.clone())
        .target(clara_id.clone())
        .severity(0.85)
        .build()
        .unwrap();
    low_sim.add_event_recorded(betrayal_low, betrayal_time);

    add_repair_support(&mut high_sim, &maya_id, &mentor_id, betrayal_time);
    add_repair_support(&mut low_sim, &clara_id, &mentor2_id, betrayal_time);

    let pre_betrayal = betrayal_time - Duration::days(1);
    let one_week = betrayal_time + Duration::days(7);
    let two_years = betrayal_time + Duration::years(2);

    let maya_before = high_sim.entity(&maya_id).unwrap().state_at_recorded(pre_betrayal);
    let clara_before = low_sim.entity(&clara_id).unwrap().state_at_recorded(pre_betrayal);
    let maya_state = high_sim.entity(&maya_id).unwrap().state_at_recorded(one_week);
    let clara_state = low_sim.entity(&clara_id).unwrap().state_at_recorded(one_week);

    let maya_pre_propensity = maya_before
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let clara_pre_propensity = clara_before
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let maya_post_propensity = maya_state
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let clara_post_propensity = clara_state
        .individual_state()
        .disposition()
        .trustor_propensity_effective();

    let maya_drop = maya_pre_propensity - maya_post_propensity;
    let clara_drop = clara_pre_propensity - clara_post_propensity;
    assert!(
        maya_drop > clara_drop,
        "High propensity trustor should show larger trust propensity drop: maya_drop={}, clara_drop={}",
        maya_drop,
        clara_drop
    );

    let maya_later = high_sim.entity(&maya_id).unwrap().state_at_recorded(two_years);
    let clara_later = low_sim.entity(&clara_id).unwrap().state_at_recorded(two_years);

    let maya_propensity_later = maya_later
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let clara_propensity_later = clara_later
        .individual_state()
        .disposition()
        .trustor_propensity_effective();

    let maya_long_term_trustor_propensity_drop = maya_pre_propensity - maya_propensity_later;
    let clara_long_term_trustor_propensity_drop = clara_pre_propensity - clara_propensity_later;

    assert!(
        maya_long_term_trustor_propensity_drop > clara_long_term_trustor_propensity_drop,
        "Long-term trust propensity drop should persist for higher propensity trustor: maya_drop={}, clara_drop={}",
        maya_long_term_trustor_propensity_drop,
        clara_long_term_trustor_propensity_drop
    );
}

fn setup_simulation(
    birth_date: Timestamp,
    reference: Timestamp,
    trustor_id: &str,
    trustor_propensity: f32,
    mentor_id: &str,
    friend_id: &str,
) -> (Simulation, EntityId, EntityId) {
    let mut sim = Simulation::new(reference);

    let trustor_disposition = Disposition::new().with_trustor_propensity_base(trustor_propensity);
    let trustor = EntityBuilder::new()
        .id(trustor_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .disposition(trustor_disposition)
        .build()
        .unwrap();
    sim.add_entity(trustor, reference);

    let mentor = EntityBuilder::new()
        .id(mentor_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE + 5))
        .birth_date(birth_date - Duration::years(5))
        .build()
        .unwrap();
    sim.add_entity(mentor, reference);

    let friend = EntityBuilder::new()
        .id(friend_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .build()
        .unwrap();
    sim.add_entity(friend, reference);

    let trustor_entity = EntityId::new(trustor_id).unwrap();
    let mentor_entity = EntityId::new(mentor_id).unwrap();
    let friend_entity = EntityId::new(friend_id).unwrap();

    let formed = birth_date + Duration::years(ANCHOR_AGE - 4);
    sim.add_relationship(
        trustor_entity.clone(),
        mentor_entity.clone(),
        RelationshipSchema::Mentor,
        formed,
    );
    sim.add_relationship(
        trustor_entity.clone(),
        friend_entity.clone(),
        RelationshipSchema::Peer,
        formed,
    );

    (sim, trustor_entity, mentor_entity)
}

fn build_trust_history(sim: &mut Simulation, trustor: &EntityId, mentor: &EntityId, betrayal_time: Timestamp) {
    let support_events = [
        (200, EventType::ReceiveSupportEmotional, 0.4),
        (120, EventType::ReceiveSupportPractical, 0.35),
        (60, EventType::ReceiveSupportEmotional, 0.4),
        (14, EventType::ReceiveSupportEmotional, 0.4),
    ];

    for (days_before, event_type, severity) in support_events {
        let event_time = betrayal_time - Duration::days(days_before);
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
            .source(mentor.clone())
            .target(trustor.clone())
            .severity(severity)
            .build()
            .unwrap();
        sim.add_event_recorded(event, event_time);
    }
}

fn add_shared_life_events(sim: &mut Simulation, trustor: &EntityId, reference: Timestamp) {
    let events = [
        (90, EventType::AchieveGoalMajor, 0.6),
        (240, EventType::LoseJobLayoff, 0.7),
        (400, EventType::ExperienceStrainFinancial, 0.6),
        (520, EventType::UndergoRelocationChosen, 0.5),
    ];

    for (days_after_anchor, event_type, severity) in events {
        let event_time = reference + Duration::days(days_after_anchor);
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
            .target(trustor.clone())
            .severity(severity)
            .build()
            .unwrap();
        sim.add_event_recorded(event, event_time);
    }
}

fn add_repair_support(sim: &mut Simulation, trustor: &EntityId, mentor: &EntityId, betrayal_time: Timestamp) {
    let repair_events = [
        (30, EventType::ReceiveSupportEmotional, 0.6),
        (180, EventType::ReceiveSupportEmotional, 0.7),
        (360, EventType::ReceiveSupportEmotional, 0.6),
    ];

    for (days_after, event_type, severity) in repair_events {
        let event_time = betrayal_time + Duration::days(days_after);
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
            .source(mentor.clone())
            .target(trustor.clone())
            .severity(severity)
            .build()
            .unwrap();
        sim.add_event_recorded(event, event_time);
    }
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/trustor_propensity_modulates_betrayal.rs. Do not edit.
// source-fnv64: 91078a91ee87353f
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
