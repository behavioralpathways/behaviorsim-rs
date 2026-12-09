//! Test: a declared event before the anchor leaves a memory, like one after it.
//!
//! Scenario: Leah, 40, comes to a clinic on 1 June 2024 (the anchor). Her
//! intake record holds one memory she reported herself (her graduation at 22). The
//! clinician also declares that her father died on 1 March 2024, before the
//! intake, and that she lost her job on 1 August 2024, after it.
//! Expected: Before the death there is only the graduation memory. From the
//! death on there is a memory of it, named after the event and dated at her
//! age then. At the intake and later both event memories are there next to
//! the graduation, and the graduation memory is untouched.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::memory::{MemoryEntry, MemoryLayer, MemoryTag};
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::types::{Duration, EntityId, EventId, MemoryId, Timestamp};

fn when(year: i32, month: u32, day: u32) -> Timestamp {
    Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
}

fn memory_ids(state: &ComputedState) -> Vec<String> {
    let mut ids: Vec<String> = state
        .memories()
        .all_memories()
        .map(|memory| memory.id().to_string())
        .collect();
    ids.sort();
    ids
}

#[test]
fn declared_event_before_anchor_creates_memory() {
    // Stage 1: intake record with one self-reported memory
    let intake = when(2024, 6, 1);
    let birth = when(1984, 6, 1);
    let mut sim = Simulation::new(intake);
    let mut leah = EntityBuilder::new()
        .id("leah")
        .species(Species::Human)
        .birth_date(birth)
        .age(Duration::years(40))
        .build()
        .unwrap();
    let graduation = MemoryEntry::new(
        MemoryId::new("graduation").unwrap(),
        Duration::years(22),
        "Graduated from college",
    )
    .with_tags(vec![MemoryTag::Achievement])
    .with_salience(0.6);
    leah.memories_mut().add(MemoryLayer::LongTerm, graduation);
    let leah_id = EntityId::new("leah").unwrap();
    sim.add_entity(leah, intake);

    // Stage 2: the clinician's declared events, one on each side of the intake
    let father_dies_at = when(2024, 3, 1);
    let father_dies = EventBuilder::new(
        EventId::new("father_dies").unwrap(),
        EventType::LosePersonDeath,
    )
    .target(leah_id.clone())
    .severity(0.8)
    .build()
    .unwrap();
    sim.add_event(father_dies, father_dies_at);
    let job_loss = EventBuilder::new(EventId::new("job_loss").unwrap(), EventType::LoseJobLayoff)
        .target(leah_id.clone())
        .severity(0.6)
        .build()
        .unwrap();
    sim.add_event(job_loss, when(2024, 8, 1));

    let handle = sim.entity(&leah_id).unwrap();

    // Stage 3: before the death only the graduation exists
    let winter = handle.state_at(when(2024, 1, 15));
    assert_eq!(memory_ids(&winter), vec!["graduation"]);

    // Stage 4: from the death on, the death is remembered, at her age then
    let spring = handle.state_at(when(2024, 4, 1));
    assert_eq!(memory_ids(&spring), vec!["graduation", "mem_father_dies"]);
    let death_memory = spring
        .memories()
        .get_by_id(&MemoryId::new("mem_father_dies").unwrap())
        .unwrap();
    assert_eq!(death_memory.timestamp(), father_dies_at - birth);

    // Stage 5: at the intake and after it, both event memories sit next to the graduation
    let at_intake = handle.state_at(intake);
    assert_eq!(
        memory_ids(&at_intake),
        vec!["graduation", "mem_father_dies"]
    );
    let autumn = handle.state_at(when(2024, 10, 1));
    assert_eq!(
        memory_ids(&autumn),
        vec!["graduation", "mem_father_dies", "mem_job_loss"]
    );

    // Side-effect control: the self-reported memory is unchanged by the declared events
    let graduation_id = MemoryId::new("graduation").unwrap();
    let graduation_then = winter.memories().get_by_id(&graduation_id).unwrap();
    let graduation_later = autumn.memories().get_by_id(&graduation_id).unwrap();
    assert_eq!(graduation_then, graduation_later);
}
