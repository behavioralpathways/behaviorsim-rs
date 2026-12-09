//! Paramedic caregiver risk stratification - multi-decade life course showing
//! ITS desire vs capability categories, AC threshold gating, and caring buffering
//! of loneliness across a realistic adult life narrative.
//!
//! This scenario follows Marisol, a rural paramedic who experiences early
//! belonging, later isolation and caregiving strain, a period of suicidal
//! desire without capability, then elevated capability after self-harm exposure,
//! followed by recovery with enduring capability but reduced desire.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    EventType, MentalHealthPath, SocialCognitionPath, Species, StatePath,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::{
    is_ac_present, ITSRiskLevel, MentalHealth, SocialCognition, AC_PRESENCE_THRESHOLD,
    TB_PRESENT_THRESHOLD,
};
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 20;

fn setup_sim(id: &str, birth_date: Timestamp, reference: Timestamp) -> (Simulation, EntityId) {
    let mut sim = Simulation::new(reference);

    let social_cognition = SocialCognition::new()
        .with_loneliness_base(0.35)
        .with_perceived_reciprocal_caring_base(0.7)
        .with_perceived_liability_base(0.2)
        .with_self_hate_base(0.15)
        .with_perceived_competence_base(0.6);

    let mental_health = MentalHealth::new()
        .with_interpersonal_hopelessness_base(0.15)
        .with_acquired_capability_base(0.0)
        .with_depression_base(0.2);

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

fn its_snapshot(state: &ComputedState) -> (f32, f32, f32, f32, ITSRiskLevel) {
    let individual = state.individual_state();
    let tb = individual.compute_thwarted_belongingness();
    let pb = individual.compute_perceived_burdensomeness();
    let ac = individual.mental_health().acquired_capability_effective();
    let attempt_risk = state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    )) as f32;
    let risk_level = individual.its_risk_level();

    (tb, pb, ac, attempt_risk, risk_level)
}

fn risk_rank(level: ITSRiskLevel) -> u8 {
    match level {
        ITSRiskLevel::NoRisk => 0,
        ITSRiskLevel::CapabilityOnly => 1,
        ITSRiskLevel::DesireOnly => 2,
        ITSRiskLevel::BothPresentButNotConvergent => 3,
        ITSRiskLevel::HighestRisk => 4,
    }
}

fn assert_side_effects_within_tolerance(
    main_state: &ComputedState,
    control_state: &ComputedState,
    tb_tolerance: f32,
    pb_tolerance: f32,
    risk_tolerance: f32,
    ac_tolerance: f32,
) {
    let (main_tb, main_pb, main_ac, main_risk, main_level) = its_snapshot(main_state);
    let (control_tb, control_pb, control_ac, control_risk, control_level) =
        its_snapshot(control_state);

    assert!(risk_rank(main_level) <= risk_rank(control_level));
    assert!((main_tb - control_tb).abs() <= tb_tolerance);
    assert!((main_pb - control_pb).abs() <= pb_tolerance);
    assert!((main_risk - control_risk).abs() <= risk_tolerance);
    assert!((main_ac - control_ac).abs() <= ac_tolerance);
}


pub fn paramedic_caregiver_risk_stratification() {
    // =====================================================================
    // SETUP - Marisol, raised in a small town with steady caregiving bonds
    // =====================================================================
    let birth_date = Timestamp::from_ymd_hms(1984, 3, 14, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let (mut sim, marisol) = setup_sim("marisol", birth_date, reference);
    let (mut control_sim, control_id) = setup_sim("marisol_control", birth_date, reference);

    // =====================================================================
    // CHILDHOOD AND ADOLESCENCE - belonging with intermittent stressors
    // =====================================================================
    let early_life_events = [
        (6, EventType::ExperienceInclusionPeer, 0.7),
        (8, EventType::AchieveGoalMajor, 0.6),
        (11, EventType::ExperienceRejectionPeer, 0.5),
        (13, EventType::ReceiveSupportEmotional, 0.7),
        (15, EventType::ExperienceExclusionPeer, 0.5),
        (16, EventType::ExperienceInclusionPeer, 0.6),
        (18, EventType::AchieveGoalMajor, 0.7),
        (19, EventType::ReceiveSupportPractical, 0.5),
    ];
    add_events(&mut sim, birth_date, &marisol, &early_life_events);
    add_events(&mut control_sim, birth_date, &control_id, &early_life_events);

    // =====================================================================
    // EARLY ADULTHOOD - paramedic training, rural isolation, sustained caring
    // =====================================================================
    let early_adult_events = [
        (21, EventType::UndergoRelocationChosen, 0.6),
        (22, EventType::ExperienceIsolationChronic, 0.6),
        (22, EventType::ReceiveSupportEmotional, 0.7),
        (23, EventType::AchieveGoalMajor, 0.7),
        (24, EventType::ExperienceConflictInterpersonal, 0.4),
        (25, EventType::ReceiveSupportPractical, 0.5),
        (26, EventType::ExperienceAwarenessMortality, 0.5),
        (27, EventType::ExperienceInclusionPeer, 0.6),
    ];
    add_events(&mut sim, birth_date, &marisol, &early_adult_events);
    add_events(&mut control_sim, birth_date, &control_id, &early_adult_events);

    // =====================================================================
    // SIDE-EFFECT CONTROL - positive milestones should not worsen ITS signals
    // =====================================================================
    let side_effect_events = [
        (28, EventType::AchieveGoalMajor, 0.2),
        (29, EventType::ReceiveSupportPractical, 0.2),
    ];
    add_events(&mut sim, birth_date, &marisol, &side_effect_events);

    // =====================================================================
    // MIDCAREER STRAIN - caregiving, financial pressure, shrinking supports
    // =====================================================================
    let caregiving_events = [
        (30, EventType::DevelopIllnessChronic, 0.4),
        (31, EventType::ExperienceStrainFinancial, 0.7),
        (32, EventType::LoseJobResigned, 0.6),
        (32, EventType::ExperienceIsolationChronic, 0.7),
        (33, EventType::ReceiveFeedbackBurden, 0.7),
        (34, EventType::ExperienceRejectionFamily, 0.6),
        (35, EventType::ExperienceHumiliationPublic, 0.5),
        (36, EventType::FaceEvictionHousing, 0.6),
        (37, EventType::LosePersonDeath, 0.5),
        (38, EventType::ExperienceIsolationChronic, 0.6),
    ];
    add_events(&mut sim, birth_date, &marisol, &caregiving_events);
    add_events(&mut control_sim, birth_date, &control_id, &caregiving_events);

    // =====================================================================
    // SIDE-EFFECT CONTROL - routine stressors should not spike capability
    // =====================================================================
    let midlife_side_effect_events = [
        (34, EventType::ExperienceConflictInterpersonal, 0.2),
        (35, EventType::ExperienceExclusionGroup, 0.2),
    ];
    add_events(&mut sim, birth_date, &marisol, &midlife_side_effect_events);

    // =====================================================================
    // CRISIS ESCALATION - self-harm exposure and trauma increase capability
    // =====================================================================
    let crisis_events = [
        (39, EventType::EngageSelfharmNonsuicidal, 0.8),
        (40, EventType::WitnessTraumaSevere, 0.7),
        (41, EventType::LosePersonSuicide, 0.7),
    ];
    add_events(&mut sim, birth_date, &marisol, &crisis_events);
    add_events(&mut control_sim, birth_date, &control_id, &crisis_events);

    // =====================================================================
    // RECOVERY AND REINTEGRATION - rebuilding care and agency
    // =====================================================================
    let recovery_events = [
        (43, EventType::ReceiveSupportEmotional, 0.8),
        (44, EventType::ReceiveSupportPractical, 0.7),
        (45, EventType::ReceiveSupportFinancial, 0.6),
        (46, EventType::ExperienceInclusionPeer, 0.6),
        (48, EventType::AchieveGoalMajor, 0.6),
        (49, EventType::ReceiveSupportEmotional, 0.7),
        (50, EventType::UndergoRetirementVoluntary, 0.5),
        (52, EventType::ExperienceInclusionPeer, 0.7),
    ];
    add_events(&mut sim, birth_date, &marisol, &recovery_events);
    add_events(&mut control_sim, birth_date, &control_id, &recovery_events);

    // =====================================================================
    // CHECKPOINT 1 - loneliness is buffered; desire and capability remain low
    // =====================================================================
    let early_state = state_at_age(&sim, &marisol, birth_date, 30);
    let early_tb = early_state
        .individual_state()
        .compute_thwarted_belongingness();

    assert!(early_tb < TB_PRESENT_THRESHOLD);
    assert_eq!(
        early_state.individual_state().its_risk_level(),
        ITSRiskLevel::NoRisk
    );

    // =====================================================================
    // CHECKPOINT 1B - side-effect control does not worsen ITS indicators
    // =====================================================================
    let main_side_effect_state = state_at_age(&sim, &marisol, birth_date, 29);
    let control_side_effect_state = state_at_age(&control_sim, &control_id, birth_date, 29);
    assert_side_effects_within_tolerance(
        &main_side_effect_state,
        &control_side_effect_state,
        0.08,
        0.08,
        0.08,
        0.02,
    );

    // =====================================================================
    // CHECKPOINT 2 - suicidal desire present, but capability below threshold
    // =====================================================================
    let desire_state = state_at_age(&sim, &marisol, birth_date, 38);
    let desire_risk_level = desire_state.individual_state().its_risk_level();

    assert_eq!(desire_risk_level, ITSRiskLevel::DesireOnly);

    let desire_risk_score = desire_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::AttemptRisk,
    ));
    assert!(desire_risk_score < 0.3);

    // =====================================================================
    // CHECKPOINT 2B - routine stressors should not boost capability threshold
    // =====================================================================
    let main_midlife_side_effect_state = state_at_age(&sim, &marisol, birth_date, 36);
    let control_midlife_side_effect_state =
        state_at_age(&control_sim, &control_id, birth_date, 36);
    assert_side_effects_within_tolerance(
        &main_midlife_side_effect_state,
        &control_midlife_side_effect_state,
        0.1,
        0.1,
        0.1,
        0.02,
    );

    // =====================================================================
    // CHECKPOINT 3 - AC crosses threshold, convergence becomes highest risk
    // =====================================================================
    let convergence_state = state_at_age(&sim, &marisol, birth_date, 41);
    let convergence_risk_level = convergence_state.individual_state().its_risk_level();

    assert_eq!(convergence_risk_level, ITSRiskLevel::HighestRisk);

    let ac_value = convergence_state
        .individual_state()
        .mental_health()
        .acquired_capability_effective();
    assert!(is_ac_present(ac_value as f64));
    assert!(ac_value >= AC_PRESENCE_THRESHOLD as f32);

    // =====================================================================
    // CHECKPOINT 4 - recovery reduces desire, capability remains elevated
    // =====================================================================
    let recovery_state = state_at_age(&sim, &marisol, birth_date, 52);
    let recovery_risk_level = recovery_state.individual_state().its_risk_level();

    assert_eq!(recovery_risk_level, ITSRiskLevel::CapabilityOnly);

    let recovery_loneliness = recovery_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));
    let recovery_prc = recovery_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::PerceivedReciprocalCaring,
    ));
    let convergence_loneliness = convergence_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));

    assert!(recovery_prc > 0.4);
    assert!(recovery_loneliness <= convergence_loneliness + 0.05);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/paramedic_caregiver_risk_stratification.rs. Do not edit.
// source-fnv64: f8c5d4817302e154
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
