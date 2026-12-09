//! Test: a computed result can become the starting snapshot of a new simulation.
//!
//! Scenario: Rosa is a 33-year-old teacher with a family and a school job.
//! Her snapshot is taken on 1 Jan 2022. Over the next 20 months her mother
//! dies, a bad car crash leaves her lastingly more anxious (a formative shift),
//! she changes schools, and a colleague supports her. A clinician asks for her
//! state on 1 Sep 2023 (T) and wants to start a fresh simulation from there.
//! Expected: Converting the result at T into a new starting entity and adding
//! it to a new simulation at T gives the same state at T: every numeric value
//! within 1e-6, the same age, life stage and alerts, the same memories, the
//! same surroundings and the same personality shift tally.

use behaviorsim_rs::context::{
    EcologicalContext, FamilyContext, Microsystem, SocialContext, WorkContext,
};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, HexacoPath, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, MicrosystemId, Timestamp};
use behaviorsim_rs::ContextChange;
use serde_json::Value;

fn when(year: i32, month: u32, day: u32) -> Timestamp {
    Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
}

fn rosa_surroundings() -> EcologicalContext {
    let mut context = EcologicalContext::new();
    let family = FamilyContext {
        warmth: 0.7,
        ..FamilyContext::default()
    };
    let school = WorkContext {
        workload_stress: 0.6,
        ..WorkContext::default()
    };
    context.add_microsystem(
        MicrosystemId::new("home").unwrap(),
        Microsystem::new_family(family),
    );
    context.add_microsystem(
        MicrosystemId::new("first_school").unwrap(),
        Microsystem::new_work(school),
    );
    context
}

fn rosa_first_twenty_months(snapshot_date: Timestamp) -> Simulation {
    let mut sim = Simulation::new(snapshot_date);
    let rosa = EntityBuilder::new()
        .id("rosa")
        .species(Species::Human)
        .birth_date(when(1989, 1, 1))
        .age(Duration::years(33))
        .with_context(rosa_surroundings())
        .build()
        .unwrap();
    let colleague = EntityBuilder::new()
        .id("colleague")
        .species(Species::Human)
        .age(Duration::years(45))
        .build()
        .unwrap();
    let rosa_id = EntityId::new("rosa").unwrap();
    let colleague_id = EntityId::new("colleague").unwrap();
    sim.add_entity(rosa, snapshot_date);
    sim.add_entity(colleague, snapshot_date);
    sim.add_relationship(
        rosa_id.clone(),
        colleague_id.clone(),
        RelationshipSchema::Peer,
        snapshot_date,
    );

    let mother_dies = EventBuilder::new(
        EventId::new("mother_dies").unwrap(),
        EventType::LosePersonDeath,
    )
    .target(rosa_id.clone())
    .severity(0.8)
    .build()
    .unwrap();
    sim.add_event(mother_dies, when(2022, 4, 10));
    let car_crash = EventBuilder::new(
        EventId::new("car_crash").unwrap(),
        EventType::SufferInjuryAccidental,
    )
    .target(rosa_id.clone())
    .severity(0.8)
    .with_base_shift(HexacoPath::Neuroticism, 0.6)
    .build()
    .unwrap();
    sim.add_event(car_crash, when(2022, 11, 2));
    let support = EventBuilder::new(
        EventId::new("colleague_support").unwrap(),
        EventType::ReceiveSupportEmotional,
    )
    .source(colleague_id)
    .target(rosa_id.clone())
    .severity(0.7)
    .build()
    .unwrap();
    sim.add_event(support, when(2023, 8, 20));

    let new_school = WorkContext {
        workload_stress: 0.3,
        ..WorkContext::default()
    };
    sim.add_context_change(
        rosa_id.clone(),
        ContextChange::LeaveMicrosystem {
            id: MicrosystemId::new("first_school").unwrap(),
        },
        when(2023, 2, 1),
    );
    sim.add_context_change(
        rosa_id,
        ContextChange::EnterMicrosystem {
            id: MicrosystemId::new("second_school").unwrap(),
            microsystem: Microsystem::new_work(new_school),
        },
        when(2023, 2, 1),
    );
    let book_club = SocialContext {
        warmth: 0.8,
        ..SocialContext::default()
    };
    sim.add_context_change(
        EntityId::new("rosa").unwrap(),
        ContextChange::EnterMicrosystem {
            id: MicrosystemId::new("book_club").unwrap(),
            microsystem: Microsystem::new_social(book_club),
        },
        when(2023, 5, 1),
    );
    sim
}

/// Every number in `a` is within 1e-6 of the number at the same place in `b`.
fn numbers_match(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() < 1e-6, "{path}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: field count");
            for (key, value) in x {
                numbers_match(value, &y[key], &format!("{path}.{key}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (index, (left, right)) in x.iter().zip(y).enumerate() {
                numbers_match(left, right, &format!("{path}[{index}]"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn result_becomes_new_starting_entity() {
    // Stage 1: twenty months of Rosa's life, asked about at T
    let snapshot_date = when(2022, 1, 1);
    let t = when(2023, 9, 1);
    let rosa_id = EntityId::new("rosa").unwrap();
    let colleague_id = EntityId::new("colleague").unwrap();
    let original = rosa_first_twenty_months(snapshot_date);
    let original_handle = original.entity(&rosa_id).unwrap();
    let rosa_at_t = original_handle.state_at(t);
    let surroundings_at_t = original_handle.context_at(t);
    assert!(
        rosa_at_t.memories().total_count() >= 3,
        "one memory per declared event"
    );

    // Stage 2: the result becomes the starting snapshot of a new simulation at T.
    // The relationship is re-added; the events before T are not re-declared.
    let starting_rosa = rosa_at_t.clone().into_starting_entity();
    let shift_tally = starting_rosa.personality_shift_tally().clone();
    assert!(shift_tally.upward_total(HexacoPath::Neuroticism) > 0.0);
    let mut fresh = Simulation::new(t);
    fresh.add_entity(starting_rosa, t);
    let colleague = original
        .get_anchored_entity(&colleague_id)
        .unwrap()
        .entity()
        .clone();
    fresh.add_entity(colleague, t);
    fresh.add_relationship(rosa_id.clone(), colleague_id, RelationshipSchema::Peer, t);
    let fresh_handle = fresh.entity(&rosa_id).unwrap();
    let fresh_at_t = fresh_handle.state_at(t);

    // Stage 3: the same person at T, number for number
    let original_state = serde_json::to_value(rosa_at_t.individual_state()).unwrap();
    let fresh_state = serde_json::to_value(fresh_at_t.individual_state()).unwrap();
    numbers_match(&original_state, &fresh_state, "individual_state");
    assert_eq!(rosa_at_t.age_at_timestamp(), fresh_at_t.age_at_timestamp());
    assert_eq!(rosa_at_t.life_stage(), fresh_at_t.life_stage());
    let original_alerts = serde_json::to_value(rosa_at_t.alerts()).unwrap();
    let fresh_alerts = serde_json::to_value(fresh_at_t.alerts()).unwrap();
    numbers_match(&original_alerts, &fresh_alerts, "alerts");

    // Stage 4: same memories, surroundings and shift tally
    assert_eq!(
        rosa_at_t.memories().total_count(),
        fresh_at_t.memories().total_count()
    );
    assert_eq!(rosa_at_t.memories(), fresh_at_t.memories());
    assert_eq!(fresh_handle.context_at(t), surroundings_at_t);
    let fresh_tally = fresh
        .get_anchored_entity(&rosa_id)
        .unwrap()
        .entity()
        .personality_shift_tally();
    assert_eq!(fresh_tally, &shift_tally);
}
