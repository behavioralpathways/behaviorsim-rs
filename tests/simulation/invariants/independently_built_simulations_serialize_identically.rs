//! Test: two independently built copies of the same simulation produce
//! byte-identical serialized output.
//!
//! Scenario: A nurse with a family, a hospital job and a friend group goes
//! through a hard year (betrayal by a colleague, money strain, a loss) and
//! then recovers with support.
//! Expected: Building the same simulation twice from scratch gives the same
//! JSON for the computed state (memories included) at every query time, and
//! every event memory is named `mem_<event id>`.
//! Several microsystems, relationships, self-efficacy domains, memories and
//! interpretations all feed the output, so any unordered map or random ID
//! would make the two copies differ.

use behaviorsim_rs::context::{
    EcologicalContext, FamilyContext, Microsystem, SocialContext, WorkContext,
};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EfficacyDomain, EventType, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::memory::MemoryTag;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, MemoryId, MicrosystemId, Timestamp};

fn nurse_context() -> EcologicalContext {
    let mut context = EcologicalContext::new();
    let mut family = FamilyContext::default();
    family.warmth = 0.7;
    family.hostility = 0.2;
    let mut work = WorkContext::default();
    work.workload_stress = 0.8;
    work.hostility = 0.4;
    let mut friends = SocialContext::default();
    friends.warmth = 0.8;
    context.add_microsystem(
        MicrosystemId::new("home").unwrap(),
        Microsystem::new_family(family),
    );
    context.add_microsystem(
        MicrosystemId::new("hospital").unwrap(),
        Microsystem::new_work(work),
    );
    context.add_microsystem(
        MicrosystemId::new("book_club").unwrap(),
        Microsystem::new_social(friends),
    );
    context
}

fn add_life_event(
    sim: &mut Simulation,
    event_id: &str,
    event_type: EventType,
    nurse_id: &EntityId,
    source_id: Option<&EntityId>,
    when: Timestamp,
) {
    let mut builder = EventBuilder::new(EventId::new(event_id).unwrap(), event_type)
        .target(nurse_id.clone())
        .severity(0.8);
    if let Some(source) = source_id {
        builder = builder.source(source.clone());
    }
    sim.add_event(builder.build().unwrap(), when);
}

fn build_nurse_simulation(anchor: Timestamp) -> Simulation {
    let mut sim = Simulation::new(anchor);
    let mut nurse = EntityBuilder::new()
        .id("nurse")
        .species(Species::Human)
        .birth_date(anchor - Duration::years(34))
        .age(Duration::years(34))
        .with_context(nurse_context())
        .build()
        .unwrap();
    let characteristics = nurse.individual_state_mut().person_characteristics_mut();
    characteristics.set_self_efficacy(EfficacyDomain::Work, 0.7);
    characteristics.set_self_efficacy(EfficacyDomain::Health, 0.4);
    characteristics.set_self_efficacy(EfficacyDomain::Relationships, 0.6);
    nurse.create_memory(
        MemoryId::new("nursing_school_graduation").unwrap(),
        "Graduated from nursing school",
        vec![],
        vec![MemoryTag::Achievement],
        0.8,
        Some(MicrosystemId::new("hospital").unwrap()),
    );
    nurse.create_memory(
        MemoryId::new("sister_wedding").unwrap(),
        "Sister's wedding",
        vec![],
        vec![MemoryTag::Personal],
        0.6,
        Some(MicrosystemId::new("home").unwrap()),
    );
    sim.add_entity(nurse, anchor);

    for colleague in ["colleague", "best_friend", "sister"] {
        let person = EntityBuilder::new()
            .id(colleague)
            .species(Species::Human)
            .age(Duration::years(35))
            .build()
            .unwrap();
        sim.add_entity(person, anchor);
    }

    let nurse_id = EntityId::new("nurse").unwrap();
    let colleague_id = EntityId::new("colleague").unwrap();
    let friend_id = EntityId::new("best_friend").unwrap();
    let sister_id = EntityId::new("sister").unwrap();
    sim.add_relationship(
        nurse_id.clone(),
        colleague_id.clone(),
        RelationshipSchema::Peer,
        anchor,
    );
    sim.add_relationship(
        nurse_id.clone(),
        friend_id.clone(),
        RelationshipSchema::Peer,
        anchor,
    );
    sim.add_relationship(
        nurse_id.clone(),
        sister_id.clone(),
        RelationshipSchema::Peer,
        anchor,
    );

    let month = |months: u64| anchor + Duration::months(months);
    add_life_event(
        &mut sim,
        "colleague_betrayal",
        EventType::ExperienceBetrayalTrust,
        &nurse_id,
        Some(&colleague_id),
        month(1),
    );
    add_life_event(
        &mut sim,
        "money_strain",
        EventType::ExperienceStrainFinancial,
        &nurse_id,
        None,
        month(2),
    );
    add_life_event(
        &mut sim,
        "father_dies",
        EventType::LosePersonDeath,
        &nurse_id,
        None,
        month(4),
    );
    add_life_event(
        &mut sim,
        "friend_support",
        EventType::ReceiveSupportEmotional,
        &nurse_id,
        Some(&friend_id),
        month(5),
    );
    add_life_event(
        &mut sim,
        "sister_support",
        EventType::ReceiveSupportEmotional,
        &nurse_id,
        Some(&sister_id),
        month(6),
    );
    add_life_event(
        &mut sim,
        "promotion",
        EventType::AchieveGoalMajor,
        &nurse_id,
        None,
        month(9),
    );
    sim
}

#[test]
fn independently_built_simulations_serialize_identically() {
    let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
    let first_copy = build_nurse_simulation(anchor);
    let second_copy = build_nurse_simulation(anchor);
    let nurse_id = EntityId::new("nurse").unwrap();

    let query_times = [
        anchor - Duration::months(6),
        anchor,
        anchor + Duration::months(3),
        anchor + Duration::months(7),
        anchor + Duration::years(2),
    ];

    for query_time in query_times {
        let first_handle = first_copy.entity(&nurse_id).unwrap();
        let second_handle = second_copy.entity(&nurse_id).unwrap();

        let first_state = first_handle.state_at(query_time);
        let second_state = second_handle.state_at(query_time);
        // Fill the lazy alert cache on one copy only: output must not depend on it.
        let _ = first_state.alerts();
        assert_eq!(
            serde_json::to_string(&first_state).unwrap(),
            serde_json::to_string(&second_state).unwrap(),
        );

        // Memory IDs are part of that JSON; event memories are named after their event.
        let first_ids = memory_ids(&first_state);
        assert_eq!(first_ids, memory_ids(&second_state));
        if query_time >= anchor + Duration::years(2) {
            for event_id in ["colleague_betrayal", "father_dies", "promotion"] {
                assert!(first_ids.contains(&format!("mem_{event_id}")));
            }
        }
    }
}

fn memory_ids(state: &behaviorsim_rs::simulation::ComputedState) -> Vec<String> {
    state
        .memories()
        .all_memories()
        .map(|memory| memory.id().to_string())
        .collect()
}
