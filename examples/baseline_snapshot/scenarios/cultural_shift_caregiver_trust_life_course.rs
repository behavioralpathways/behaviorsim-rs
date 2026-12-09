//! Longitudinal scenario: Cultural shift, caregiving, and trust under stakes.
//!
//! Two sisters grow up in a high power-distance, collectivist setting with
//! strong family warmth but different interaction quality. One sister (Amina)
//! has frequent, complex engagement in family and community systems; the other
//! (Nadia) lives in low-frequency, low-complexity contexts despite similar
//! warmth. In early adulthood they experience a societal cultural shift toward
//! individualism, a migration turning point, and high-stakes medical decisions.
//!
//! This narrative validates that:
//! - Proximal process gating blocks developmental effects when interactions are
//!   too infrequent or low in complexity.
//! - Cultural shifts interpolate macrosystem effects over five years.
//! - Power distance modulation and individualism/collectivism weights shape
//!   loneliness and stress trajectories.
//! - Turning point plasticity decays exponentially across months.
//! - Trust decisions scale perceived risk by action stakes.

use behaviorsim_rs::context::{
    ContextChange, CulturalShift, EcologicalContext, FamilyContext, Microsystem, SocialContext,
    TurningPoint, TurningPointDomain, WorkContext,
};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ActionStakes, EventType, LifeDomain, RelationshipSchema, Species,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::relationship::TrustContext;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::Disposition;
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 18;



pub fn cultural_shift_caregiver_trust_life_course() {
    let birth_date = Timestamp::from_ymd_hms(1990, 5, 2, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let mut sim = Simulation::new(reference);

    let engaged_context = build_context(0.85, 0.75, 0.75, 0.7);
    let isolated_context = build_context(0.2, 0.2, 0.25, 0.2);

    let amina_id = add_person(
        &mut sim,
        "amina",
        birth_date,
        reference,
        engaged_context.clone(),
        0.55,
    );
    let nadia_id = add_person(
        &mut sim,
        "nadia",
        birth_date,
        reference,
        isolated_context.clone(),
        0.55,
    );

    let mentor_id = add_person(
        &mut sim,
        "mentor_santos",
        birth_date - Duration::years(14),
        reference,
        build_context(0.7, 0.7, 0.6, 0.6),
        0.5,
    );

    let relationship_formed = birth_date + Duration::years(20);
    sim.add_relationship(
        amina_id.clone(),
        mentor_id.clone(),
        RelationshipSchema::Mentor,
        relationship_formed,
    );

    // The snapshot at 18 is the truth then; the family and community each
    // sister grew up in are declared from early childhood, so they shape the
    // years before the snapshot too.
    let childhood_start = birth_date + Duration::years(4);
    declare_childhood_settings(&mut sim, &amina_id, &engaged_context, childhood_start);
    declare_childhood_settings(&mut sim, &nadia_id, &isolated_context, childhood_start);

    add_shared_life_events(&mut sim, &amina_id, birth_date);
    add_shared_life_events(&mut sim, &nadia_id, birth_date);

    let cultural_shift_start = birth_date + Duration::years(20);
    let shift_targets = CulturalShift::new(cultural_shift_start)
        .with_target(behaviorsim_rs::enums::MacrosystemPath::IndividualismCollectivism, 0.7)
        .with_target(behaviorsim_rs::enums::MacrosystemPath::PowerDistance, 0.3);
    apply_cultural_shift(&mut sim, &amina_id, shift_targets.clone());
    apply_cultural_shift(&mut sim, &nadia_id, shift_targets);

    let turning_point_time = birth_date + Duration::years(22);
    add_turning_point(&mut sim, &amina_id, turning_point_time);

    let certification_time = turning_point_time + Duration::days(30);
    add_event(
        &mut sim,
        &amina_id,
        certification_time,
        EventType::AchieveGoalMajor,
        0.7,
        None,
    );

    let later_certification_time = turning_point_time + Duration::days(400);
    add_event(
        &mut sim,
        &amina_id,
        later_certification_time,
        EventType::AchieveGoalMajor,
        0.7,
        None,
    );

    let mentor_support_time = birth_date + Duration::years(21);
    add_event(
        &mut sim,
        &amina_id,
        mentor_support_time,
        EventType::ReceiveSupportEmotional,
        0.6,
        Some(&mentor_id),
    );

    // ======================================================================
    // STAGE 1: Adolescence - proximal process gate differentiates sisters.
    // ======================================================================
    let adolescence_time = birth_date + Duration::years(16);
    let amina_adolescent = sim.entity(&amina_id).unwrap().state_at_recorded(adolescence_time);
    let nadia_adolescent = sim.entity(&nadia_id).unwrap().state_at_recorded(adolescence_time);

    assert!(
        amina_adolescent
            .individual_state()
            .social_cognition()
            .perceived_reciprocal_caring_effective()
            > nadia_adolescent
                .individual_state()
                .social_cognition()
                .perceived_reciprocal_caring_effective()
                + 0.02,
        "High-frequency, high-complexity contexts should produce stronger reciprocal caring"
    );

    // ======================================================================
    // STAGE 2: Cultural shift interpolates macrosystem effects over 5 years.
    // ======================================================================
    let early_shift = cultural_shift_start + Duration::days(7);
    let mid_shift = cultural_shift_start + Duration::days(913);
    let late_shift = cultural_shift_start + Duration::days(1825);

    let early_state = sim.entity(&amina_id).unwrap().state_at_recorded(early_shift);
    let mid_state = sim.entity(&amina_id).unwrap().state_at_recorded(mid_shift);
    let late_state = sim.entity(&amina_id).unwrap().state_at_recorded(late_shift);

    assert!(
        early_state
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            < mid_state
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                + 0.01,
        "Loneliness should rise as individualism increases and belonging weight softens"
    );
    assert!(
        mid_state
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            < late_state
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                + 0.01,
        "Loneliness should continue rising until the five-year shift completes"
    );

    // ======================================================================
    // STAGE 3: Turning point plasticity amplifies near-term achievements.
    // ======================================================================
    let pre_cert = sim
        .entity(&amina_id)
        .unwrap()
        .state_at_recorded(certification_time - Duration::days(1));
    let post_cert = sim
        .entity(&amina_id)
        .unwrap()
        .state_at_recorded(certification_time + Duration::days(7));

    let pre_late_cert = sim
        .entity(&amina_id)
        .unwrap()
        .state_at_recorded(later_certification_time - Duration::days(1));
    let post_late_cert = sim
        .entity(&amina_id)
        .unwrap()
        .state_at_recorded(later_certification_time + Duration::days(7));

    let early_purpose_gain = post_cert.individual_state().needs().purpose_effective()
        - pre_cert.individual_state().needs().purpose_effective();
    let late_purpose_gain = post_late_cert.individual_state().needs().purpose_effective()
        - pre_late_cert
            .individual_state()
            .needs()
            .purpose_effective();

    assert!(
        early_purpose_gain > late_purpose_gain + 0.01,
        "Turning point plasticity should amplify near-term achievement effects"
    );

    // ======================================================================
    // STAGE 4: Trust decisions shift with action stakes.
    // ======================================================================
    let trust_context = TrustContext::default().with_institutional_support(0.7);
    let low_stakes_decision = sim.trust_decision_at_recorded(
        &amina_id,
        &mentor_id,
        mentor_support_time,
        &trust_context,
        LifeDomain::Health,
        Some(ActionStakes::Low),
    );
    let high_stakes_decision = sim.trust_decision_at_recorded(
        &amina_id,
        &mentor_id,
        mentor_support_time,
        &trust_context,
        LifeDomain::Health,
        Some(ActionStakes::High),
    );

    let low_stakes = low_stakes_decision.expect("low stakes decision should resolve");
    let high_stakes = high_stakes_decision.expect("high stakes decision should resolve");

    assert!(
        low_stakes.support_willingness() > high_stakes.support_willingness() + 0.05,
        "Higher stakes should suppress support willingness even with the same trust history"
    );

    // ======================================================================
    // STAGE 5: Side-effect control - Nadia remains buffered from Amina's gains.
    // ======================================================================
    let nadia_mid = sim.entity(&nadia_id).unwrap().state_at_recorded(mid_shift);
    assert!(
        nadia_mid
            .individual_state()
            .social_cognition()
            .perceived_reciprocal_caring_effective()
            < amina_adolescent
                .individual_state()
                .social_cognition()
                .perceived_reciprocal_caring_effective()
                + 0.01,
        "Side-effect control: Nadia should not inherit Amina's relational gains"
    );
}

fn build_context(
    family_frequency: f64,
    family_complexity: f64,
    social_frequency: f64,
    social_complexity: f64,
) -> EcologicalContext {
    let mut context = EcologicalContext::default();

    context
        .macrosystem_mut()
        .cultural_orientation
        .individualism_collectivism = -0.6;
    context.macrosystem_mut().cultural_orientation.power_distance = 0.85;
    context.macrosystem_mut().cultural_stress = 0.25;

    let family_id = MicrosystemId::new("family_core").unwrap();
    let mut family = FamilyContext::default();
    family.warmth = 0.85;
    family.cohesion = 0.7;
    family.interaction_profile =
        behaviorsim_rs::context::InteractionProfile::with_values(family_frequency, family_complexity);
    context.add_microsystem(family_id, Microsystem::new_family(family));

    let social_id = MicrosystemId::new("community_group").unwrap();
    let mut social = SocialContext::default();
    social.warmth = 0.75;
    social.interaction_profile =
        behaviorsim_rs::context::InteractionProfile::with_values(social_frequency, social_complexity);
    context.add_microsystem(social_id, Microsystem::new_social(social));

    let work_id = MicrosystemId::new("apprenticeship").unwrap();
    let mut work = WorkContext::default();
    work.warmth = 0.6;
    work.role_satisfaction = 0.6;
    context.add_microsystem(work_id, Microsystem::new_work(work));

    context
}

fn add_person(
    sim: &mut Simulation,
    id: &str,
    birth_date: Timestamp,
    reference: Timestamp,
    context: EcologicalContext,
    trustor_propensity: f32,
) -> EntityId {
    let disposition = Disposition::new().with_trustor_propensity_base(trustor_propensity);
    let entity = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .disposition(disposition)
        .with_context(context)
        .build()
        .unwrap();

    sim.add_entity(entity, reference)
}

/// Declares the family and community settings of `context` from `from` on.
fn declare_childhood_settings(
    sim: &mut Simulation,
    person: &EntityId,
    context: &EcologicalContext,
    from: Timestamp,
) {
    for setting in ["family_core", "community_group"] {
        let id = MicrosystemId::new(setting).unwrap();
        let microsystem = context.get_microsystem(&id).unwrap().clone();
        let change = ContextChange::EnterMicrosystem { id, microsystem };
        sim.add_context_change(person.clone(), change, from);
    }
}

fn add_shared_life_events(sim: &mut Simulation, target: &EntityId, birth_date: Timestamp) {
    let events = [
        (8, EventType::ReceiveSupportEmotional, 0.5),
        (12, EventType::ExperienceConflictFamily, 0.4),
        (15, EventType::ExperienceStrainFinancial, 0.6),
        (19, EventType::AchieveGoalMajor, 0.5),
    ];

    for (age, event_type, severity) in events {
        let event_time = birth_date + Duration::years(age);
        add_event(sim, target, event_time, event_type, severity, None);
    }
}

fn add_turning_point(sim: &mut Simulation, target: &EntityId, timestamp: Timestamp) {
    let Some(anchored) = sim.get_anchored_entity_mut(target) else {
        return;
    };

    anchored.entity_mut().context_mut().chronosystem_mut().add_turning_point(
        TurningPoint {
            event_id: behaviorsim_rs::types::EventId::new("turning_point_move").unwrap(),
            timestamp,
            domain: TurningPointDomain::Location,
            magnitude: 0.8,
        },
    );
}

fn apply_cultural_shift(sim: &mut Simulation, target: &EntityId, shift: CulturalShift) {
    let Some(anchored) = sim.get_anchored_entity_mut(target) else {
        return;
    };

    anchored
        .entity_mut()
        .context_mut()
        .chronosystem_mut()
        .add_cultural_shift(shift);
}

fn add_event(
    sim: &mut Simulation,
    target: &EntityId,
    timestamp: Timestamp,
    event_type: EventType,
    severity: f64,
    source: Option<&EntityId>,
) {
    let mut builder = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .target(target.clone())
        .severity(severity);

    if let Some(source_id) = source {
        builder = builder.source(source_id.clone());
    }

    let event = builder.build().unwrap();
    sim.add_event_recorded(event, timestamp);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/cultural_shift_caregiver_trust_life_course.rs. Do not edit.
// source-fnv64: c7cc4d3602f86d9c
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
