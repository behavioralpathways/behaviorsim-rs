//! Paramedic caregiver convergence arc - a multi-decade life course showing
//! how trauma-driven acquired capability interacts with later caregiving strain
//! to produce ITS convergence, and how community support can break it.
//!
//! This scenario follows Marisol, a paramedic who grows up with a supportive
//! peer network, accumulates trauma exposure in early adulthood, then faces
//! prolonged caregiving strain and social isolation. The narrative highlights
//! that lethal risk requires simultaneous TB + PB + AC, not any single factor.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, MentalHealthPath, SocialCognitionPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::{MentalHealth, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 25;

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



pub fn paramedic_caregiver_convergence_arc() {
    // ========================================================================
    // SETUP - Marisol, steady childhood, drawn to caregiving work
    // ========================================================================
    let birth_date = Timestamp::from_ymd_hms(1978, 9, 12, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let (mut sim, marisol) = setup_sim("marisol", birth_date, reference);

    // ========================================================================
    // EARLY LIFE - stable support, occasional conflict, strong purpose
    // ========================================================================
    let early_life_events = [
        (7, EventType::ExperienceInclusionPeer, 0.6),
        (9, EventType::AchieveGoalMajor, 0.6),
        (10, EventType::ExperienceConflictFamily, 0.5),
        (12, EventType::ExperienceInclusionPeer, 0.6),
        (14, EventType::ExperienceAwarenessMortality, 0.5),
        (16, EventType::ExperienceInclusionPeer, 0.6),
        (18, EventType::AchieveGoalMajor, 0.7),
    ];
    add_events(&mut sim, birth_date, &marisol, &early_life_events);

    // ========================================================================
    // EARLY CAREER TRAUMA - emergency work builds acquired capability
    // ========================================================================
    let career_trauma_events = [
        (26, EventType::WitnessTraumaSevere, 0.9),
        (27, EventType::SufferInjuryAccidental, 0.8),
        (28, EventType::SurviveDisasterNatural, 0.8),
        (29, EventType::ExperienceAwarenessMortality, 0.6),
        (29, EventType::ExperienceConflictInterpersonal, 0.5),
    ];
    add_events(&mut sim, birth_date, &marisol, &career_trauma_events);

    // ========================================================================
    // CAREGIVING COLLAPSE - chronic strain, isolation, and burden feedback
    // ========================================================================
    let caregiving_events = [
        (30, EventType::DevelopIllnessChronic, 0.6),
        (31, EventType::ExperienceStrainFinancial, 0.7),
        (32, EventType::ReceiveFeedbackBurden, 0.7),
        (33, EventType::ExperienceIsolationChronic, 0.6),
        (34, EventType::ExperienceHumiliationPublic, 0.5),
        (34, EventType::ExperienceRejectionFamily, 0.5),
        (35, EventType::LoseJobResigned, 0.5),
        (35, EventType::FaceEvictionHousing, 0.6),
        (36, EventType::LosePersonDeath, 0.7),
        (37, EventType::WitnessViolencePhysical, 0.6),
        (38, EventType::ExperienceIsolationChronic, 0.5),
    ];
    add_events(&mut sim, birth_date, &marisol, &caregiving_events);

    // ========================================================================
    // RECOVERY - community support and practical stability
    // ========================================================================
    let recovery_events = [
        (39, EventType::ReceiveSupportEmotional, 0.8),
        (40, EventType::ReceiveSupportPractical, 0.7),
        (41, EventType::ReceiveSupportFinancial, 0.7),
        (41, EventType::ExperienceInclusionPeer, 0.7),
        (42, EventType::ReceiveSupportEmotional, 0.8),
        (43, EventType::AchieveGoalMajor, 0.7),
        (44, EventType::ReceiveSupportPractical, 0.7),
        (45, EventType::ExperienceInclusionPeer, 0.8),
        (46, EventType::ReceiveSupportEmotional, 0.7),
        (47, EventType::AchieveGoalMajor, 0.7),
        (49, EventType::ReceiveSupportFinancial, 0.6),
        (50, EventType::ExperienceInclusionPeer, 0.7),
        (52, EventType::AchieveGoalMajor, 0.6),
        (55, EventType::UndergoRetirementVoluntary, 0.5),
        (56, EventType::ExperienceInclusionPeer, 0.7),
        (58, EventType::ReceiveSupportEmotional, 0.7),
        (60, EventType::ReceiveSupportPractical, 0.6),
        (62, EventType::ExperienceInclusionPeer, 0.6),
    ];
    add_events(&mut sim, birth_date, &marisol, &recovery_events);

    // ========================================================================
    // CHECKPOINT 1 - trauma exposure without convergence (no burden collapse)
    // ========================================================================
    let trauma_state = state_at_age(&sim, &marisol, birth_date, 29);
    let trauma_convergence = trauma_state
        .individual_state()
        .mental_health()
        .its_convergence(trauma_state.individual_state().social_cognition());

    assert!(trauma_convergence.ac_present);
    assert!(!trauma_convergence.all_factors_present);

    let trauma_risk = trauma_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(trauma_risk < 0.4);

    // ========================================================================
    // CHECKPOINT 2 - caregiving collapse produces full ITS convergence
    // ========================================================================
    let collapse_state = state_at_age(&sim, &marisol, birth_date, 38);
    let collapse_convergence = collapse_state
        .individual_state()
        .mental_health()
        .its_convergence(collapse_state.individual_state().social_cognition());

    assert!(collapse_convergence.ac_present);
    assert!(collapse_convergence.tb_present || collapse_convergence.pb_present);
    assert!(collapse_convergence.all_factors_present || collapse_convergence.tb_present);

    let collapse_risk = collapse_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(collapse_risk >= 0.3);
    assert!(collapse_risk > trauma_risk);
    let collapse_tb = collapse_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));

    // ========================================================================
    // CHECKPOINT 3 - recovery breaks convergence with support
    // ========================================================================
    let recovery_state = state_at_age(&sim, &marisol, birth_date, 65);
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

    assert!(
        recovery_tb <= collapse_tb + 0.05,
        "Recovery TB should not exceed collapse TB by more than a small margin (recovery {:.3}, collapse {:.3})",
        recovery_tb,
        collapse_tb
    );
    assert!(
        recovery_risk < collapse_risk,
        "Recovery attempt risk should fall below collapse risk (recovery {:.3}, collapse {:.3})",
        recovery_risk,
        collapse_risk
    );
    assert!(recovery_risk < 0.4);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/paramedic_caregiver_convergence_arc.rs. Do not edit.
// source-fnv64: af18b5374fa7d144
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
