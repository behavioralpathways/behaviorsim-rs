//! Simulation scenario: medical competence only updates health-domain trust.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventPayload, EventType, LifeDomain, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::relationship::Direction;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};

#[test]
fn medical_competence_is_domain_specific() {
    // ========================================================================
    // SETUP: A patient and a doctor with a clinical relationship.
    // ========================================================================

    let reference = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
    let mut sim = Simulation::new(reference);

    let patient_id = EntityId::new("patient_casey").unwrap();
    let doctor_id = EntityId::new("doctor_park").unwrap();

    let patient = EntityBuilder::new()
        .id(&patient_id)
        .species(Species::Human)
        .age(Duration::years(30))
        .build()
        .unwrap();
    let doctor = EntityBuilder::new()
        .id(&doctor_id)
        .species(Species::Human)
        .age(Duration::years(45))
        .build()
        .unwrap();

    sim.add_entity(patient, reference);
    sim.add_entity(doctor, reference);

    let formed = reference + Duration::days(10);
    let rel_id =
        sim.add_relationship(patient_id.clone(), doctor_id.clone(), RelationshipSchema::Mentor, formed);

    // ========================================================================
    // STAGE: Medical success demonstrates competence.
    // ========================================================================

    let surgery_time = reference + Duration::days(30);
    let surgery = EventBuilder::new(EventId::new("achieve_goal_major_1").unwrap(), EventType::AchieveGoalMajor)
        .source(doctor_id.clone())
        .target(patient_id.clone())
        .severity(0.8)
        .payload(EventPayload::Achievement {
            domain: LifeDomain::Health,
            magnitude: 0.9,
        })
        .build()
        .unwrap();
    sim.add_event(surgery, surgery_time);

    // ========================================================================
    // ASSERTIONS: Health competence rises without contaminating financial trust.
    // ========================================================================

    let rel = sim.get_relationship(&rel_id).unwrap().relationship();
    let trust = rel.trustworthiness(Direction::AToB);

    let health_competence = trust.competence_in(LifeDomain::Health);
    let financial_competence = trust.competence_in(LifeDomain::Financial);

    assert!(health_competence > financial_competence + 0.01);
    assert!(financial_competence < 0.35);
}
