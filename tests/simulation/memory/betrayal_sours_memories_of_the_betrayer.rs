//! Test: a betrayal sours the person's earlier memories of the betrayer.
//!
//! Scenario: Maya, 30, had a hard 2023. Six times a friend sat with her and
//! helped. Her clinic snapshot is taken on 1 Jan 2024. On 1 Mar 2024 her best
//! friend Rachel shares her secrets with others. On the "betrayer" path the
//! six times of help came from Rachel. On the twin path the same help came
//! from her sister Lena, who did nothing wrong. Everything else is the same.
//! Expected: Up to the betrayal the two paths match: the help is remembered
//! the same way. After it, the warm memories of Rachel stop lifting Maya's
//! mood and start pulling it down, so on the betrayer path she feels worse
//! than her twin, more so after three months than after one week. Stress,
//! which memories do not move, is the same on both paths.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, MoodPath, NeedsPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, EventId, Timestamp};

const VALENCE: StatePath = StatePath::Mood(MoodPath::Valence);
const STRESS: StatePath = StatePath::Needs(NeedsPath::Stress);

fn when(year: i32, month: u32, day: u32) -> Timestamp {
    Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
}

fn maya_life(helper: &str) -> Simulation {
    let snapshot = when(2024, 1, 1);
    let mut sim = Simulation::new(snapshot);
    let maya = EntityBuilder::new()
        .id("maya")
        .species(Species::Human)
        .birth_date(when(1994, 1, 1))
        .age(Duration::years(30))
        .build()
        .unwrap();
    sim.add_entity(maya, snapshot);
    for person in ["rachel", "lena"] {
        let other = EntityBuilder::new()
            .id(person)
            .species(Species::Human)
            .age(Duration::years(31))
            .build()
            .unwrap();
        sim.add_entity(other, snapshot);
    }
    let maya_id = EntityId::new("maya").unwrap();
    let helper_id = EntityId::new(helper).unwrap();
    for month in 1..=6 {
        let help = EventBuilder::new(
            EventId::new(format!("help_{month}")).unwrap(),
            EventType::ReceiveSupportEmotional,
        )
        .source(helper_id.clone())
        .target(maya_id.clone())
        .severity(0.8)
        .build()
        .unwrap();
        sim.add_event(help, when(2023, month * 2 - 1, 15));
    }
    let betrayal = EventBuilder::new(
        EventId::new("secrets_shared").unwrap(),
        EventType::ExperienceBetrayalTrust,
    )
    .source(EntityId::new("rachel").unwrap())
    .target(maya_id)
    .severity(0.9)
    .build()
    .unwrap();
    sim.add_event(betrayal, when(2024, 3, 1));
    sim
}

#[test]
fn betrayal_sours_memories_of_the_betrayer() {
    let maya_id = EntityId::new("maya").unwrap();
    let betrayer_helped = maya_life("rachel");
    let sister_helped = maya_life("lena");
    let at = |sim: &Simulation, time: Timestamp, path: StatePath| {
        sim.entity(&maya_id)
            .unwrap()
            .state_at(time)
            .get_effective(path)
    };

    // Stage 1: before the betrayal the help is remembered the same way
    let february = when(2024, 2, 20);
    let gap_before =
        at(&betrayer_helped, february, VALENCE) - at(&sister_helped, february, VALENCE);
    assert!(gap_before.abs() < 1e-9, "before the betrayal: {gap_before}");

    // Stage 2: after it, memories of Rachel pull Maya's mood down, and more so with time
    let week_after = when(2024, 3, 8);
    let months_after = when(2024, 6, 1);
    let gap_week =
        at(&betrayer_helped, week_after, VALENCE) - at(&sister_helped, week_after, VALENCE);
    let gap_months =
        at(&betrayer_helped, months_after, VALENCE) - at(&sister_helped, months_after, VALENCE);
    assert!(gap_week < 0.0, "a week after: {gap_week}");
    assert!(
        gap_months < gap_week - 1e-3,
        "three months after: {gap_months} vs {gap_week}"
    );

    // Side-effect control: stress is not moved by memories
    let stress_gap =
        at(&betrayer_helped, months_after, STRESS) - at(&sister_helped, months_after, STRESS);
    assert!(stress_gap.abs() < 1e-9, "stress: {stress_gap}");
}
