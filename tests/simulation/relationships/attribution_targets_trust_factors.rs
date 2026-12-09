//! Simulation scenario: attribution routes trust antecedents to the right factor.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    AttributionType, EventPayload, EventType, LifeDomain, RelationshipSchema, Species,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::relationship::Direction;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};

#[test]
fn attribution_targets_trust_factors() {
    // ========================================================================
    // SETUP: One trustor with three trustees to isolate attribution pathways.
    // ========================================================================

    let reference = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
    let mut sim = Simulation::new(reference);

    let trustor_id = EntityId::new("trustor_jordan").unwrap();
    let ability_id = EntityId::new("trustee_ability").unwrap();
    let benevolence_id = EntityId::new("trustee_benevolence").unwrap();
    let success_id = EntityId::new("trustee_success").unwrap();

    let trustor = EntityBuilder::new()
        .id(&trustor_id)
        .species(Species::Human)
        .age(Duration::years(28))
        .build()
        .unwrap();
    let ability_trustee = EntityBuilder::new()
        .id(&ability_id)
        .species(Species::Human)
        .age(Duration::years(35))
        .build()
        .unwrap();
    let benevolence_trustee = EntityBuilder::new()
        .id(&benevolence_id)
        .species(Species::Human)
        .age(Duration::years(33))
        .build()
        .unwrap();
    let success_trustee = EntityBuilder::new()
        .id(&success_id)
        .species(Species::Human)
        .age(Duration::years(40))
        .build()
        .unwrap();

    sim.add_entity(trustor, reference);
    sim.add_entity(ability_trustee, reference);
    sim.add_entity(benevolence_trustee, reference);
    sim.add_entity(success_trustee, reference);

    let formed = reference + Duration::days(5);
    let ability_rel = sim.add_relationship(
        trustor_id.clone(),
        ability_id.clone(),
        RelationshipSchema::Workplace,
        formed,
    );
    let benevolence_rel = sim.add_relationship(
        trustor_id.clone(),
        benevolence_id.clone(),
        RelationshipSchema::Workplace,
        formed,
    );
    let success_rel = sim.add_relationship(
        trustor_id.clone(),
        success_id.clone(),
        RelationshipSchema::Mentor,
        formed,
    );

    // ========================================================================
    // STAGE 1: The same failure is attributed to ability vs benevolence.
    // ========================================================================

    let failure_time = reference + Duration::days(20);
    let ability_failure = EventBuilder::new(EventId::new("fail_goal_major_1").unwrap(), EventType::FailGoalMajor)
        .source(ability_id.clone())
        .target(trustor_id.clone())
        .severity(0.7)
        .payload(EventPayload::Failure {
            domain: LifeDomain::Work,
            public: false,
        })
        .trust_attribution(AttributionType::Ability)
        .build()
        .unwrap();
    sim.add_event(ability_failure, failure_time);

    let benevolence_failure = EventBuilder::new(EventId::new("fail_goal_major_2").unwrap(), EventType::FailGoalMajor)
        .source(benevolence_id.clone())
        .target(trustor_id.clone())
        .severity(0.7)
        .payload(EventPayload::Failure {
            domain: LifeDomain::Work,
            public: false,
        })
        .trust_attribution(AttributionType::Benevolence)
        .build()
        .unwrap();
    sim.add_event(benevolence_failure, failure_time + Duration::days(2));

    // ========================================================================
    // STAGE 2: A success attributed to competence raises ability.
    // ========================================================================

    let success_time = reference + Duration::days(35);
    let competence_success = EventBuilder::new(EventId::new("achieve_goal_major_1").unwrap(), EventType::AchieveGoalMajor)
        .source(success_id.clone())
        .target(trustor_id.clone())
        .severity(0.8)
        .payload(EventPayload::Achievement {
            domain: LifeDomain::Work,
            magnitude: 0.8,
        })
        .trust_attribution(AttributionType::Ability)
        .build()
        .unwrap();
    sim.add_event(competence_success, success_time);

    // ========================================================================
    // ASSERTIONS: Each attribution targets the intended trust factor.
    // ========================================================================

    let ability_trust = sim.get_relationship(&ability_rel).unwrap().relationship();
    let benevolence_trust = sim
        .get_relationship(&benevolence_rel)
        .unwrap()
        .relationship();
    let success_trust = sim.get_relationship(&success_rel).unwrap().relationship();

    let ability_factors = ability_trust.trustworthiness(Direction::AToB);
    let benevolence_factors = benevolence_trust.trustworthiness(Direction::AToB);
    let success_factors = success_trust.trustworthiness(Direction::AToB);

    let ability_work = ability_factors.competence_in(LifeDomain::Work);
    let ability_financial = ability_factors.competence_in(LifeDomain::Financial);
    assert!(ability_work < ability_financial - 0.01);

    let benevolence_value = benevolence_factors.benevolence_effective();
    let integrity_value = benevolence_factors.integrity_effective();
    assert!(benevolence_value < integrity_value - 0.01);

    let success_work = success_factors.competence_in(LifeDomain::Work);
    let success_financial = success_factors.competence_in(LifeDomain::Financial);
    assert!(success_work > success_financial + 0.01);
}
