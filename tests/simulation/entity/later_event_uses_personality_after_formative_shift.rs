//! Test: an event is read through the personality the person has at the time
//! of the event, including formative shifts declared before it.
//!
//! Scenario: Dana is 24 and calm. In March 2024 she is assaulted, and the
//! assault leaves her lastingly more anxious (a formative rise in
//! neuroticism). A year later she is laid off. Her twin path, "control", has
//! the same life without the assault.
//! Expected: Dana's neuroticism is higher after the assault. A money worry
//! she had in February 2024, before the assault, is remembered with the same
//! weight on both paths. The layoff a year after the assault is remembered
//! with more weight on the assault path: a more anxious person feels it more
//! strongly, so it becomes a more salient memory.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{EventType, HexacoPath, Species, StatePath};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::Hexaco;
use behaviorsim_rs::types::{Duration, EntityId, EventId, MemoryId, Timestamp};

fn when(year: i32, month: u32, day: u32) -> Timestamp {
    Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
}

fn dana_life(with_assault: bool) -> Simulation {
    let anchor = when(2024, 1, 1);
    let mut sim = Simulation::new(anchor);
    let dana = EntityBuilder::new()
        .id("dana")
        .species(Species::Human)
        .birth_date(when(2000, 1, 1))
        .age(Duration::years(24))
        .hexaco(Hexaco::new().with_neuroticism(-0.3))
        .build()
        .unwrap();
    let dana_id = EntityId::new("dana").unwrap();
    sim.add_entity(dana, anchor);

    let money_worry = EventBuilder::new(
        EventId::new("money_worry").unwrap(),
        EventType::ExperienceStrainFinancial,
    )
    .target(dana_id.clone())
    .severity(0.4)
    .build()
    .unwrap();
    sim.add_event(money_worry, when(2024, 2, 1));

    if with_assault {
        let assault = EventBuilder::new(
            EventId::new("assault").unwrap(),
            EventType::SufferViolencePhysical,
        )
        .target(dana_id.clone())
        .severity(0.8)
        .with_base_shift(HexacoPath::Neuroticism, 0.8)
        .build()
        .unwrap();
        sim.add_event(assault, when(2024, 3, 1));
    }

    let layoff = EventBuilder::new(EventId::new("layoff").unwrap(), EventType::LoseJobLayoff)
        .target(dana_id)
        .severity(0.8)
        .build()
        .unwrap();
    sim.add_event(layoff, when(2025, 3, 1));
    sim
}

fn salience_of(state: &ComputedState, event_id: &str) -> f32 {
    let memory_id = MemoryId::new(format!("mem_{event_id}")).unwrap();
    state
        .memories()
        .get_by_id(&memory_id)
        .expect("every declared event leaves a memory")
        .salience()
}

#[test]
fn later_event_uses_personality_after_formative_shift() {
    let dana_id = EntityId::new("dana").unwrap();
    let assault_path = dana_life(true);
    let control_path = dana_life(false);
    let spring_2025 = when(2025, 4, 1);

    // Stage 1: the assault makes Dana lastingly more anxious.
    let assaulted = assault_path.entity(&dana_id).unwrap().state_at(spring_2025);
    let control = control_path.entity(&dana_id).unwrap().state_at(spring_2025);
    let neuroticism = StatePath::Hexaco(HexacoPath::Neuroticism);
    assert!(assaulted.get_effective(neuroticism) > control.get_effective(neuroticism) + 0.1);

    // Stage 2 (side-effect control): the money worry came before the assault,
    // so it was read with the same calm personality on both paths.
    let worry_gap = salience_of(&assaulted, "money_worry") - salience_of(&control, "money_worry");
    assert!(worry_gap.abs() < 1e-6);

    // Stage 3: the layoff came after the assault, so the more anxious Dana
    // remembers it more strongly.
    let assaulted_layoff = salience_of(&assaulted, "layoff");
    let control_layoff = salience_of(&control, "layoff");
    assert!(
        assaulted_layoff > control_layoff + 1e-3,
        "layoff salience: assault path {assaulted_layoff}, control {control_layoff}"
    );
}
