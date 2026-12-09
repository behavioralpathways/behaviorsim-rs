//! Longitudinal scenario: clinical trust, financial recovery, and belonging across decades.
//!
//! A realistic, multi-phase life narrative that exercises health, financial,
//! social, and relationship systems while validating domain-specific trust and
//! thwarted belongingness buffering.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    EventPayload, EventType, LifeDomain, LossType, RelationshipSchema, Species, SupportType,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::relationship::Direction;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::{Disposition, MentalHealth, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

fn add_event(
    sim: &mut Simulation,
    event_type: EventType,
    source: Option<&EntityId>,
    target: &EntityId,
    when: Timestamp,
    severity: f64,
    payload: EventPayload,
) {
    let mut builder = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .target(target.clone())
        .severity(severity)
        .payload(payload);

    if let Some(source_id) = source {
        builder = builder.source(source_id.clone());
    }

    let event = builder.build().unwrap();
    sim.add_event(event, when);
}

#[test]
fn clinical_trust_domain_life_story() {
    // ========================================================================
    // SETUP: A patient, a primary care doctor, and a financial advisor.
    // ========================================================================

    let reference = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
    let mut sim = Simulation::new(reference);

    let patient_id = EntityId::new("patient_lena").unwrap();
    let doctor_id = EntityId::new("doctor_chen").unwrap();
    let advisor_id = EntityId::new("advisor_morales").unwrap();
    let spouse_id = EntityId::new("spouse_ari").unwrap();

    let patient = EntityBuilder::new()
        .id(&patient_id)
        .species(Species::Human)
        .age(Duration::years(18))
        .disposition(Disposition::new().with_trustor_propensity_base(0.45))
        .social_cognition(SocialCognition::new())
        .mental_health(MentalHealth::new())
        .build()
        .unwrap();
    sim.add_entity(patient, reference);

    let doctor = EntityBuilder::new()
        .id(&doctor_id)
        .species(Species::Human)
        .age(Duration::years(42))
        .build()
        .unwrap();
    sim.add_entity(doctor, reference);

    let advisor = EntityBuilder::new()
        .id(&advisor_id)
        .species(Species::Human)
        .age(Duration::years(39))
        .build()
        .unwrap();
    sim.add_entity(advisor, reference);

    let spouse = EntityBuilder::new()
        .id(&spouse_id)
        .species(Species::Human)
        .age(Duration::years(20))
        .build()
        .unwrap();
    sim.add_entity(spouse, reference);

    let relationship_start = reference + Duration::days(30);
    let marriage_start = reference + Duration::years(6);

    let doctor_relationship = sim.add_relationship(
        patient_id.clone(),
        doctor_id.clone(),
        RelationshipSchema::Mentor,
        relationship_start,
    );
    let advisor_relationship = sim.add_relationship(
        patient_id.clone(),
        advisor_id.clone(),
        RelationshipSchema::Workplace,
        relationship_start,
    );
    sim.add_relationship(
        patient_id.clone(),
        spouse_id.clone(),
        RelationshipSchema::Romantic,
        marriage_start,
    );

    // ========================================================================
    // STAGE 1: Late teens (foundation).
    // What we're testing: early social stress with steady support.
    // ========================================================================

    let year_1 = reference + Duration::years(1);
    add_event(
        &mut sim,
        EventType::ExperienceInclusionPeer,
        None,
        &patient_id,
        year_1,
        0.6,
        EventPayload::SocialInclusion { group_id: None },
    );
    add_event(
        &mut sim,
        EventType::ExperienceConflictFamily,
        None,
        &patient_id,
        year_1 + Duration::days(90),
        0.7,
        EventPayload::Conflict {
            verbal: true,
            physical: false,
            resolved: false,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportEmotional,
        Some(&spouse_id),
        &patient_id,
        year_1 + Duration::days(120),
        0.7,
        EventPayload::Support {
            support_type: SupportType::Emotional,
            effectiveness: 0.8,
        },
    );

    // ========================================================================
    // STAGE 2: Early adulthood (financial strain and career rebuilding).
    // What we're testing: financial strain and recovery with external support.
    // ========================================================================

    let year_4 = reference + Duration::years(4);
    add_event(
        &mut sim,
        EventType::LoseJobLayoff,
        None,
        &patient_id,
        year_4,
        0.8,
        EventPayload::Loss { loss_type: LossType::Resource },
    );
    add_event(
        &mut sim,
        EventType::ExperienceStrainFinancial,
        None,
        &patient_id,
        year_4 + Duration::days(40),
        0.75,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportFinancial,
        Some(&advisor_id),
        &patient_id,
        year_4 + Duration::days(80),
        0.7,
        EventPayload::Support {
            support_type: SupportType::Financial,
            effectiveness: 0.9,
        },
    );
    add_event(
        &mut sim,
        EventType::AchieveGoalMajor,
        Some(&advisor_id),
        &patient_id,
        year_4 + Duration::days(140),
        0.8,
        EventPayload::Achievement {
            domain: LifeDomain::Financial,
            magnitude: 0.8,
        },
    );

    // ========================================================================
    // STAGE 3: Mid adulthood (health crisis and medical competence).
    // What we're testing: medical competence affects health-domain trust only.
    // ========================================================================

    let year_9 = reference + Duration::years(9);
    add_event(
        &mut sim,
        EventType::DevelopIllnessChronic,
        None,
        &patient_id,
        year_9,
        0.85,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::UndergoHospitalizationMedical,
        Some(&doctor_id),
        &patient_id,
        year_9 + Duration::days(30),
        0.9,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::AchieveGoalMajor,
        Some(&doctor_id),
        &patient_id,
        year_9 + Duration::days(60),
        0.85,
        EventPayload::Achievement {
            domain: LifeDomain::Health,
            magnitude: 0.9,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportEmotional,
        Some(&spouse_id),
        &patient_id,
        year_9 + Duration::days(120),
        0.7,
        EventPayload::Support {
            support_type: SupportType::Emotional,
            effectiveness: 0.95,
        },
    );

    // ========================================================================
    // STAGE 4: Late adulthood (continued stability with new stressors).
    // What we're testing: belongingness buffering and trust stability.
    // ========================================================================

    let year_18 = reference + Duration::years(18);
    add_event(
        &mut sim,
        EventType::ExperienceIsolationChronic,
        None,
        &patient_id,
        year_18,
        0.7,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportPractical,
        Some(&spouse_id),
        &patient_id,
        year_18 + Duration::days(30),
        0.6,
        EventPayload::Support {
            support_type: SupportType::Practical,
            effectiveness: 0.8,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceInclusionPeer,
        None,
        &patient_id,
        year_18 + Duration::days(120),
        0.65,
        EventPayload::SocialInclusion { group_id: None },
    );

    // ========================================================================
    // STAGE 5: Later years (financial setbacks, recovery, and domain boundaries).
    // What we're testing: financial failure doesn't contaminate medical trust.
    // ========================================================================

    let year_24 = reference + Duration::years(24);
    add_event(
        &mut sim,
        EventType::FailGoalMajor,
        Some(&advisor_id),
        &patient_id,
        year_24,
        0.6,
        EventPayload::Failure {
            domain: LifeDomain::Financial,
            public: false,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportFinancial,
        Some(&advisor_id),
        &patient_id,
        year_24 + Duration::days(60),
        0.7,
        EventPayload::Support {
            support_type: SupportType::Financial,
            effectiveness: 0.85,
        },
    );
    add_event(
        &mut sim,
        EventType::AchieveGoalMajor,
        Some(&advisor_id),
        &patient_id,
        year_24 + Duration::days(120),
        0.75,
        EventPayload::Achievement {
            domain: LifeDomain::Financial,
            magnitude: 0.75,
        },
    );

    // ========================================================================
    // ASSERTIONS: Trust is domain-specific; belongingness buffers TB.
    // ========================================================================

    let doctor_rel = sim.get_relationship(&doctor_relationship).unwrap();
    let advisor_rel = sim.get_relationship(&advisor_relationship).unwrap();

    let doctor_trust = doctor_rel
        .relationship()
        .trustworthiness(Direction::AToB);
    let advisor_trust = advisor_rel
        .relationship()
        .trustworthiness(Direction::AToB);

    // Medical competence should raise Health-domain trust without lifting Financial domain.
    assert!(
        doctor_trust.competence_in(LifeDomain::Health)
            > doctor_trust.competence_in(LifeDomain::Financial) + 0.05
    );

    // Financial competence should raise Financial-domain trust without lifting Health domain.
    assert!(
        advisor_trust.competence_in(LifeDomain::Financial)
            > advisor_trust.competence_in(LifeDomain::Health) + 0.05
    );

    // Thwarted belongingness should remain buffered by strong caring despite isolation.
    let state_late = sim.entity(&patient_id).unwrap().state_at(year_18 + Duration::days(180));
    let tb = state_late
        .individual_state()
        .mental_health()
        .compute_thwarted_belongingness(state_late.individual_state().social_cognition());
    assert!(tb < 0.45, "high caring should buffer TB even with isolation");
}
