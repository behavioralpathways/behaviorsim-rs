//! Caregiver crisis and recovery - a multi-decade life course showing ITS convergence
//! during midlife caregiving collapse and later recovery through social reconnection.
//!
//! This test models a realistic, multi-phase adult life with early stability,
//! midlife caregiving strain, traumatic loss, and later recovery. It demonstrates
//! that lethal risk only emerges when Thwarted Belongingness, Perceived
//! Burdensomeness, and Acquired Capability are simultaneously present above
//! thresholds, and that recovery can break the convergence even if one factor
//! remains elevated.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, MentalHealthPath, SocialCognitionPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::{MentalHealth, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 20;

fn setup_sim(id: &str, birth_date: Timestamp, reference: Timestamp) -> (Simulation, EntityId) {
    let mut sim = Simulation::new(reference);
    let social_cognition = SocialCognition::new()
        .with_loneliness_base(0.25)
        .with_perceived_reciprocal_caring_base(0.7)
        .with_perceived_liability_base(0.2)
        .with_self_hate_base(0.2);
    let mental_health = MentalHealth::new()
        .with_interpersonal_hopelessness_base(0.1)
        .with_acquired_capability_base(0.05);

    let entity = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .social_cognition(social_cognition)
        .mental_health(mental_health)
        .build()
        .unwrap();

    sim.add_entity(entity, reference);
    let entity_id = EntityId::new(id).unwrap();
    (sim, entity_id)
}

fn add_events(
    sim: &mut Simulation,
    birth_date: Timestamp,
    target: &EntityId,
    events: &[(u64, EventType, f64)],
) {
    for (age_years, event_type, severity) in events {
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), *event_type)
            .target(target.clone())
            .severity(*severity)
            .timestamp(Duration::years(*age_years))
            .build()
            .unwrap();

        let event_time = birth_date + Duration::years(*age_years);
        sim.add_event_recorded(event, event_time);
    }
}

fn state_at_age(
    sim: &Simulation,
    entity_id: &EntityId,
    birth_date: Timestamp,
    age: u64,
) -> ComputedState {
    let handle = sim.entity(entity_id).unwrap();
    let time = birth_date + Duration::years(age);
    handle.state_at_recorded(time)
}


pub fn caregiver_crisis_convergence_recovery() {
    // ========================================================================
    // SETUP - Renee, grounded childhood, becomes a nurse and family anchor
    // ========================================================================
    let birth_date = Timestamp::from_ymd_hms(1975, 6, 1, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let (mut sim, renee) = setup_sim("renee", birth_date, reference);

    // ========================================================================
    // EARLY LIFE - supportive peers, moderate adversity, strong identity
    // ========================================================================
    let early_life_events = [
        (6, EventType::ExperienceInclusionPeer, 0.6),
        (9, EventType::AchieveGoalMajor, 0.6),
        (11, EventType::SufferAbuseChildhood, 0.6),
        (13, EventType::ExperienceConflictFamily, 0.6),
        (15, EventType::ExperienceExclusionPeer, 0.6),
        (18, EventType::ExperienceInclusionPeer, 0.6),
        (22, EventType::AchieveGoalMajor, 0.7),
        (24, EventType::ReceiveSupportEmotional, 0.6),
        (27, EventType::ExperienceInclusionPeer, 0.6),
        (30, EventType::AchieveGoalMajor, 0.7),
        (33, EventType::ExperienceAwarenessMortality, 0.5),
    ];
    add_events(&mut sim, birth_date, &renee, &early_life_events);

    // ========================================================================
    // CAREGIVING COLLAPSE - spouse illness, economic strain, social withdrawal
    // ========================================================================
    let caregiving_events = [
        (36, EventType::DevelopIllnessChronic, 0.6),
        (37, EventType::ExperienceStrainFinancial, 0.7),
        (38, EventType::LoseJobResigned, 0.6),
        (38, EventType::ExperienceIsolationChronic, 0.7),
        (39, EventType::ReceiveFeedbackBurden, 0.7),
        (39, EventType::ExperienceRejectionFamily, 0.6),
        (40, EventType::FaceEvictionHousing, 0.7),
        (40, EventType::ExperienceHumiliationPublic, 0.6),
        (41, EventType::LosePersonSuicide, 0.8),
        (42, EventType::WitnessTraumaSevere, 0.7),
        (43, EventType::ExperienceIsolationChronic, 0.6),
    ];
    add_events(&mut sim, birth_date, &renee, &caregiving_events);

    // ========================================================================
    // RECOVERY - support group, practical help, regained belonging
    // ========================================================================
    let recovery_events = [
        (44, EventType::ReceiveSupportEmotional, 0.7),
        (45, EventType::ReceiveSupportPractical, 0.6),
        (46, EventType::ExperienceInclusionPeer, 0.6),
        (47, EventType::AchieveGoalMajor, 0.6),
        (50, EventType::UndergoRetirementVoluntary, 0.5),
        (52, EventType::ExperienceInclusionPeer, 0.5),
        (55, EventType::AchieveGoalMajor, 0.5),
    ];
    add_events(&mut sim, birth_date, &renee, &recovery_events);

    // ========================================================================
    // CHECKPOINT 1 - caregiving strain without lethal capability convergence
    // ========================================================================
    let strain_state = state_at_age(&sim, &renee, birth_date, 40);
    let strain_convergence = strain_state
        .individual_state()
        .mental_health()
        .its_convergence(strain_state.individual_state().social_cognition());

    assert!(strain_convergence.tb_present);
    assert!(strain_convergence.pb_present);
    assert!(!strain_convergence.ac_present);
    assert!(!strain_convergence.all_factors_present);

    let strain_risk = strain_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(strain_risk < 0.4);

    // ========================================================================
    // CHECKPOINT 2 - post-loss trauma brings full ITS convergence online
    // ========================================================================
    let convergence_state = state_at_age(&sim, &renee, birth_date, 43);
    let convergence = convergence_state
        .individual_state()
        .mental_health()
        .its_convergence(convergence_state.individual_state().social_cognition());

    assert!(convergence.tb_present);
    assert!(convergence.pb_present);
    assert!(convergence.ac_present);
    assert!(convergence.all_factors_present);

    let convergence_risk = convergence_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(convergence_risk >= 0.4);

    // ========================================================================
    // CHECKPOINT 3 - recovery breaks convergence even if sadness lingers
    // ========================================================================
    let recovery_state = state_at_age(&sim, &renee, birth_date, 50);
    let recovery_convergence = recovery_state
        .individual_state()
        .mental_health()
        .its_convergence(recovery_state.individual_state().social_cognition());

    assert!(!recovery_convergence.all_factors_present);

    let recovery_tb = recovery_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));
    let recovery_risk = recovery_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));

    assert!(recovery_tb < 0.6);
    assert!(recovery_risk < 0.4);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/caregiver_crisis_convergence_recovery.rs. Do not edit.
// source-fnv64: 3deb3d70511c4bd9
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
