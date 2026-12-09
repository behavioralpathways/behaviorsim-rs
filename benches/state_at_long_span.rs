//! Timing harness: one `state_at` query at the end of a 40-year human life
//! with 100 mixed events spread evenly across it.
//!
//! Run: `cargo bench --bench state_at_long_span`
//! Prints the median of `ITERATIONS` timed queries (after warm-up).
//!
//! Setup: born 1980-01-01, anchored at 1981-01-01 (age 1), one event every
//! ~142 days from the anchor to 2019, query at 2020-01-01 (age 40).

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use std::hint::black_box;
use std::time::Instant;
use behaviorsim_rs::types::EventId;

const EVENT_COUNT: u64 = 100;
const WARM_UP_ITERATIONS: usize = 3;
const ITERATIONS: usize = 30;

const MIXED_EVENT_TYPES: [(EventType, f64); 10] = [
    (EventType::ExperienceInclusionPeer, 0.6),
    (EventType::ExperienceExclusionPeer, 0.6),
    (EventType::ExperienceConflictFamily, 0.7),
    (EventType::ExperienceBetrayalTrust, 0.5),
    (EventType::AchieveGoalMajor, 0.6),
    (EventType::ExperienceHumiliationPublic, 0.7),
    (EventType::ExperienceStrainFinancial, 0.7),
    (EventType::ExperienceIsolationChronic, 0.8),
    (EventType::DevelopIllnessChronic, 0.7),
    (EventType::ExperienceAwarenessMortality, 0.7),
];

fn build_forty_year_life() -> (Simulation, EntityId, Timestamp) {
    let birth_date = Timestamp::from_ymd_hms(1980, 1, 1, 0, 0, 0);
    let anchor_time = Timestamp::from_ymd_hms(1981, 1, 1, 0, 0, 0);
    let query_time = Timestamp::from_ymd_hms(2020, 1, 1, 0, 0, 0);
    let person_id = EntityId::new("bench_person").unwrap();

    let mut simulation = Simulation::new(anchor_time);
    let person = EntityBuilder::new()
        .id("bench_person")
        .species(Species::Human)
        .age(Duration::years(1))
        .birth_date(birth_date)
        .build()
        .unwrap();
    simulation.add_entity(person, anchor_time);

    let days_between_events = (39 * 365) / EVENT_COUNT;
    for event_index in 0..EVENT_COUNT {
        let (event_type, severity) = MIXED_EVENT_TYPES[(event_index % 10) as usize];
        let days_after_anchor = 1 + event_index * days_between_events;
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), simulation.all_events().count() + 1)).unwrap(), event_type)
            .target(person_id.clone())
            .severity(severity)
            .build()
            .unwrap();
        simulation.add_event(event, anchor_time + Duration::days(days_after_anchor));
    }
    (simulation, person_id, query_time)
}

fn main() {
    let (simulation, person_id, query_time) = build_forty_year_life();
    let handle = simulation.entity(&person_id).unwrap();

    for _ in 0..WARM_UP_ITERATIONS {
        black_box(handle.state_at(black_box(query_time)));
    }

    let mut timings_microseconds: Vec<f64> = (0..ITERATIONS)
        .map(|_| {
            let started = Instant::now();
            black_box(handle.state_at(black_box(query_time)));
            started.elapsed().as_secs_f64() * 1_000_000.0
        })
        .collect();
    timings_microseconds.sort_by(f64::total_cmp);

    let median = timings_microseconds[ITERATIONS / 2];
    println!(
        "state_at_long_span: {EVENT_COUNT} events over 40 years, {ITERATIONS} iterations: \
         median {median:.1} us, min {:.1} us, max {:.1} us",
        timings_microseconds[0],
        timings_microseconds[ITERATIONS - 1]
    );
}
