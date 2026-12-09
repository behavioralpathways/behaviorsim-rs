//! Longitudinal scenario: Multi-phase life narrative with trust, betrayal, and repair.
//!
//! Two people, Elena and Marcus, experience a long life course with shared
//! stressors but different developmental inputs and relational buffers.
//! Elena has higher dispositional trust and receives consistent support.
//! Marcus has lower trust propensity and accumulates more social adversity.
//!
//! A mentor betrayal occurs in young adulthood for both. Elena experiences a
//! sharper immediate trust decline (greater vulnerability), but long-term
//! recovery is supported by a stable partner and supportive network. Marcus
//! has weaker buffers and shows a more pessimistic long-term profile.
//!
//! This scenario exercises the full system: developmental events, interpersonal
//! trust modulation, mental health trajectories, and needs/social cognition over decades.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, Species, RelationshipSchema};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::Disposition;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 5;
const END_AGE: u64 = 45;



pub fn life_course_trust_betrayal_and_repair() {
    let birth_date = Timestamp::from_ymd_hms(1985, 1, 1, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let (mut elena_sim, elena, elena_parent, elena_mentor, elena_partner) =
        setup_person("elena", 0.65, birth_date, reference);
    let (mut marcus_sim, marcus, _marcus_parent, marcus_mentor, _marcus_partner) =
        setup_person("marcus", 0.35, birth_date, reference);

    // --- Childhood (6-12): divergence begins ---
    add_event_target(&mut elena_sim, birth_date, &elena, 6, EventType::ExperienceInclusionPeer, 0.6);
    add_event_source(&mut elena_sim, birth_date, &elena_parent, &elena, 7, EventType::ReceiveSupportEmotional, 0.6);
    add_event_source(&mut elena_sim, birth_date, &elena_parent, &elena, 9, EventType::ReceiveSupportEmotional, 0.6);
    add_event_target(&mut elena_sim, birth_date, &elena, 11, EventType::AchieveGoalMajor, 0.6);

    add_event_target(&mut marcus_sim, birth_date, &marcus, 6, EventType::SufferAbuseChildhood, 0.7);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 8, EventType::ExperienceConflictFamily, 0.7);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 10, EventType::ExperienceExclusionPeer, 0.6);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 12, EventType::ExperienceHumiliationPublic, 0.6);

    // --- Adolescence (13-18): mentor enters, some support ---
    add_event_source(&mut elena_sim, birth_date, &elena_mentor, &elena, 16, EventType::ReceiveSupportPractical, 0.55);
    add_event_source(&mut elena_sim, birth_date, &elena_mentor, &elena, 17, EventType::ReceiveSupportEmotional, 0.6);
    add_event_target(&mut elena_sim, birth_date, &elena, 18, EventType::AchieveGoalMajor, 0.7);

    add_event_target(&mut marcus_sim, birth_date, &marcus, 14, EventType::ExperienceIsolationChronic, 0.7);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 16, EventType::ExperienceRejectionPeer, 0.6);
    add_event_source(&mut marcus_sim, birth_date, &marcus_mentor, &marcus, 17, EventType::ReceiveSupportEmotional, 0.45);

    // --- Early adulthood (20-27): shared stress, different buffers ---
    add_event_target(&mut elena_sim, birth_date, &elena, 21, EventType::AchieveGoalMajor, 0.7);
    add_event_target(&mut elena_sim, birth_date, &elena, 24, EventType::ExperienceStrainFinancial, 0.55);
    add_event_source(&mut elena_sim, birth_date, &elena_mentor, &elena, 25, EventType::ReceiveSupportPractical, 0.55);

    add_event_target(&mut marcus_sim, birth_date, &marcus, 22, EventType::ExperienceStrainFinancial, 0.7);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 23, EventType::LoseJobLayoff, 0.7);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 25, EventType::ExperienceConflictInterpersonal, 0.6);

    // --- Betrayal by mentor (age 28) ---
    let betrayal_time = birth_date + Duration::years(28);
    let pre_betrayal = betrayal_time - Duration::days(1);
    let one_week_after = betrayal_time + Duration::days(7);

    add_event_source_at_time(
        &mut elena_sim,
        &elena_mentor,
        &elena,
        betrayal_time,
        EventType::ExperienceBetrayalTrust,
        0.85,
    );
    add_event_source_at_time(
        &mut marcus_sim,
        &marcus_mentor,
        &marcus,
        betrayal_time,
        EventType::ExperienceBetrayalTrust,
        0.85,
    );

    // --- Repair phase (29-33): partner support for Elena, sparse for Marcus ---
    add_event_source(&mut elena_sim, birth_date, &elena_partner, &elena, 29, EventType::ReceiveSupportEmotional, 0.6);
    add_event_source(&mut elena_sim, birth_date, &elena_partner, &elena, 31, EventType::ReceiveSupportEmotional, 0.6);
    add_event_source(&mut elena_sim, birth_date, &elena_partner, &elena, 33, EventType::ReceiveSupportPractical, 0.55);

    add_event_target(&mut marcus_sim, birth_date, &marcus, 30, EventType::ExperienceIsolationChronic, 0.7);

    // --- Midlife (35-45): health/economic pressures ---
    add_event_target(&mut elena_sim, birth_date, &elena, 40, EventType::DevelopIllnessChronic, 0.55);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 38, EventType::FaceChargesLegal, 0.6);
    add_event_target(&mut marcus_sim, birth_date, &marcus, 39, EventType::UndergoIncarcerationPrison, 0.6);

    // --- Short-term betrayal impact (propensity-weighted willingness) ---
    let elena_before = elena_sim.entity(&elena).unwrap().state_at_recorded(pre_betrayal);
    let marcus_before = marcus_sim.entity(&marcus).unwrap().state_at_recorded(pre_betrayal);
    let elena_after = elena_sim.entity(&elena).unwrap().state_at_recorded(one_week_after);
    let marcus_after = marcus_sim.entity(&marcus).unwrap().state_at_recorded(one_week_after);

    let elena_pre_propensity = elena_before
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let marcus_pre_propensity = marcus_before
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let elena_post_propensity = elena_after
        .individual_state()
        .disposition()
        .trustor_propensity_effective();
    let marcus_post_propensity = marcus_after
        .individual_state()
        .disposition()
        .trustor_propensity_effective();

    let elena_short_term_drop = elena_pre_propensity - elena_post_propensity;
    let marcus_short_term_drop = marcus_pre_propensity - marcus_post_propensity;

    assert!(
        elena_short_term_drop > marcus_short_term_drop,
        "Higher trust propensity should yield a sharper immediate trust decline after betrayal"
    );

    // --- Long-term outcomes (age 45) ---
    let end_time = birth_date + Duration::years(END_AGE);
    let elena_end = elena_sim.entity(&elena).unwrap().state_at_recorded(end_time);
    let marcus_end = marcus_sim.entity(&marcus).unwrap().state_at_recorded(end_time);

    let elena_mh = elena_end.individual_state().mental_health();
    let marcus_mh = marcus_end.individual_state().mental_health();
    let elena_needs = elena_end.individual_state().needs();
    let marcus_needs = marcus_end.individual_state().needs();
    let elena_social = elena_end.individual_state().social_cognition();
    let marcus_social = marcus_end.individual_state().social_cognition();
    let elena_disp = elena_end.individual_state().disposition();
    let marcus_disp = marcus_end.individual_state().disposition();

    assert!(
        elena_disp.trustor_propensity_effective() > marcus_disp.trustor_propensity_effective() + 0.05,
        "Elena should retain higher trust propensity after supportive recovery"
    );
    assert!(
        elena_mh.depression_effective() < marcus_mh.depression_effective() - 0.05,
        "Elena should show lower depression after long-term support"
    );
    assert!(
        elena_needs.stress_effective() < marcus_needs.stress_effective() - 0.05,
        "Elena should have lower chronic stress than Marcus"
    );
    assert!(
        elena_social.loneliness_effective() < marcus_social.loneliness_effective() - 0.05,
        "Elena should feel less loneliness in midlife"
    );
    assert!(
        elena_social.perceived_reciprocal_caring_effective()
            > marcus_social.perceived_reciprocal_caring_effective() + 0.05,
        "Elena should retain stronger beliefs that others care"
    );
}

fn setup_person(
    id: &str,
    trustor_propensity: f32,
    birth_date: Timestamp,
    reference: Timestamp,
) -> (Simulation, EntityId, EntityId, EntityId, EntityId) {
    let mut sim = Simulation::new(reference);

    let disposition = Disposition::new().with_trustor_propensity_base(trustor_propensity);
    let person = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .disposition(disposition)
        .build()
        .unwrap();
    sim.add_entity(person, reference);

    let parent_id = format!("{}_parent", id);
    let mentor_id = format!("{}_mentor", id);
    let partner_id = format!("{}_partner", id);

    let parent = EntityBuilder::new()
        .id(&parent_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE + 25))
        .birth_date(birth_date - Duration::years(25))
        .build()
        .unwrap();
    sim.add_entity(parent, reference);

    let mentor = EntityBuilder::new()
        .id(&mentor_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE + 30))
        .birth_date(birth_date - Duration::years(30))
        .build()
        .unwrap();
    sim.add_entity(mentor, reference);

    let partner = EntityBuilder::new()
        .id(&partner_id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE + 2))
        .birth_date(birth_date - Duration::years(2))
        .build()
        .unwrap();
    sim.add_entity(partner, reference);

    let person_id = EntityId::new(id).unwrap();
    let parent_id = EntityId::new(&parent_id).unwrap();
    let mentor_id = EntityId::new(&mentor_id).unwrap();
    let partner_id = EntityId::new(&partner_id).unwrap();

    sim.add_relationship(
        person_id.clone(),
        parent_id.clone(),
        RelationshipSchema::Family,
        birth_date,
    );
    sim.add_relationship(
        person_id.clone(),
        mentor_id.clone(),
        RelationshipSchema::Mentor,
        birth_date + Duration::years(16),
    );
    sim.add_relationship(
        person_id.clone(),
        partner_id.clone(),
        RelationshipSchema::Romantic,
        birth_date + Duration::years(26),
    );

    (sim, person_id, parent_id, mentor_id, partner_id)
}

fn add_event_target(
    sim: &mut Simulation,
    birth_date: Timestamp,
    target: &EntityId,
    age_years: u64,
    event_type: EventType,
    severity: f64,
) {
    let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .target(target.clone())
        .severity(severity)
        .timestamp(Duration::years(age_years))
        .build()
        .unwrap();
    let event_time = birth_date + Duration::years(age_years);
    sim.add_event_recorded(event, event_time);
}

fn add_event_source(
    sim: &mut Simulation,
    birth_date: Timestamp,
    source: &EntityId,
    target: &EntityId,
    age_years: u64,
    event_type: EventType,
    severity: f64,
) {
    let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .source(source.clone())
        .target(target.clone())
        .severity(severity)
        .timestamp(Duration::years(age_years))
        .build()
        .unwrap();
    let event_time = birth_date + Duration::years(age_years);
    sim.add_event_recorded(event, event_time);
}

fn add_event_source_at_time(
    sim: &mut Simulation,
    source: &EntityId,
    target: &EntityId,
    event_time: Timestamp,
    event_type: EventType,
    severity: f64,
) {
    let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .source(source.clone())
        .target(target.clone())
        .severity(severity)
        .build()
        .unwrap();
    sim.add_event_recorded(event, event_time);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/life_course_trust_repair.rs. Do not edit.
// source-fnv64: 98970ad4250ed176
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
