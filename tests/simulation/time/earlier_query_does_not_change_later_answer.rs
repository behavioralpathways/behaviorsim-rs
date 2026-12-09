//! Test: asking about an earlier time never changes a later answer.
//!
//! Scenario: Marcus goes through a divorce, a move and a new job over a year.
//! A clinician asks about his state in December, then looks back at March and
//! at the time before the anchor, then asks about December again.
//! Expected: The December answer is byte-identical before and after the
//! earlier questions (there is no hidden "current time" cursor).

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, Timestamp};

#[test]
fn earlier_query_does_not_change_later_answer() {
    // Stage 1: Marcus's year
    let anchor = Timestamp::from_ymd_hms(2023, 6, 1, 0, 0, 0);
    let mut sim = Simulation::new(anchor);
    let marcus = EntityBuilder::new()
        .id("marcus")
        .species(Species::Human)
        .age(Duration::years(38))
        .build()
        .unwrap();
    let marcus_id = EntityId::new("marcus").unwrap();
    sim.add_entity(marcus, anchor);

    let life_events = [
        (
            "marcus_divorce",
            EventType::EndRelationshipRomantic,
            anchor - Duration::days(60),
        ),
        (
            "marcus_move",
            EventType::UndergoRelocationChosen,
            anchor + Duration::days(30),
        ),
        (
            "marcus_new_job",
            EventType::AchieveGoalMajor,
            anchor + Duration::days(120),
        ),
        (
            "marcus_money",
            EventType::ExperienceStrainFinancial,
            anchor + Duration::days(200),
        ),
    ];
    for (id, event_type, when) in life_events {
        let event = EventBuilder::new(EventId::new(id).unwrap(), event_type)
            .target(marcus_id.clone())
            .severity(0.7)
            .build()
            .unwrap();
        sim.add_event(event, when);
    }

    let handle = sim.entity(&marcus_id).unwrap();
    let december = Timestamp::from_ymd_hms(2023, 12, 15, 0, 0, 0);

    // Stage 2: December first
    let december_first = serde_json::to_string(&handle.state_at(december)).unwrap();

    // Stage 3: look back at March (after the divorce) and before the divorce
    let _march = handle.state_at(Timestamp::from_ymd_hms(2023, 3, 15, 0, 0, 0));
    let _before_divorce = handle.state_at(Timestamp::from_ymd_hms(2023, 1, 1, 0, 0, 0));

    // Stage 4: December again, same handle and a fresh handle
    let december_again = serde_json::to_string(&handle.state_at(december)).unwrap();
    let december_fresh_handle =
        serde_json::to_string(&sim.entity(&marcus_id).unwrap().state_at(december)).unwrap();

    assert_eq!(december_first, december_again);
    assert_eq!(december_first, december_fresh_handle);
}
