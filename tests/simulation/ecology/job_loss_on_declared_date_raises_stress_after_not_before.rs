//! Test: losing a job on a declared date raises stress from that date, not before.
//!
//! Scenario: Daniel is a 42-year-old machinist with a steady job. His snapshot
//! is taken on 1 Jan 2024. On 14 May 2024 the plant closes: he leaves the job
//! and the household income drops. A twin simulation, identical except that
//! the plant never closes, is the control.
//! Expected: up to the day before the closure Daniel matches his twin. From
//! the closure on, his stress and loneliness rise above the twin's and his
//! emotional resources fall. Traits that context does not touch stay identical.

use behaviorsim_rs::context::{EcologicalContext, Microsystem, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ContextPath, ExosystemPath, HexacoPath, NeedsPath, PersonCharacteristicsPath,
    SocialCognitionPath, Species, StatePath,
};
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::ContextChange;

const STRESS: StatePath = StatePath::Needs(NeedsPath::Stress);
const LONELINESS: StatePath = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
const EMOTIONAL_RESOURCES: StatePath =
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::EmotionalRegulationAssets);
const CONSCIENTIOUSNESS: StatePath = StatePath::Hexaco(HexacoPath::Conscientiousness);

fn daniel_with_steady_job(plant: &MicrosystemId) -> behaviorsim_rs::Entity {
    let steady_job = WorkContext {
        workload_stress: 0.4,
        role_satisfaction: 0.7,
        stability: 0.8,
        ..WorkContext::default()
    };
    let mut surroundings = EcologicalContext::default();
    surroundings.add_microsystem(plant.clone(), Microsystem::new_work(steady_job));
    EntityBuilder::new()
        .id("daniel")
        .species(Species::Human)
        .age(Duration::years(42))
        .with_context(surroundings)
        .build()
        .unwrap()
}

#[test]
fn job_loss_on_declared_date_raises_stress_after_not_before() {
    // Stage 1: Daniel, and his twin whose plant never closes
    let snapshot_date = Timestamp::from_ymd_hms(2024, 1, 1, 9, 0, 0);
    let plant_closes = Timestamp::from_ymd_hms(2024, 5, 14, 9, 0, 0);
    let plant = MicrosystemId::new("riverside_plant").unwrap();
    let daniel_id = EntityId::new("daniel").unwrap();
    let mut loses_job = Simulation::new(snapshot_date);
    loses_job.add_entity(daniel_with_steady_job(&plant), snapshot_date);
    let mut keeps_job = Simulation::new(snapshot_date);
    keeps_job.add_entity(daniel_with_steady_job(&plant), snapshot_date);

    // Stage 2: the closure, declared with its date
    loses_job.add_context_change(
        daniel_id.clone(),
        ContextChange::LeaveMicrosystem { id: plant.clone() },
        plant_closes,
    );
    loses_job.add_context_change(
        daniel_id.clone(),
        ContextChange::SetValue {
            path: ContextPath::Exosystem(ExosystemPath::ResourceAvailability),
            value: 0.1,
        },
        plant_closes,
    );
    let daniel = loses_job.entity(&daniel_id).unwrap();
    let twin = keeps_job.entity(&daniel_id).unwrap();
    let gap = |path: StatePath, when: Timestamp| {
        daniel.state_at(when).get_effective(path) - twin.state_at(when).get_effective(path)
    };

    // Stage 3: before the closure, Daniel is his twin
    for days_before in [120, 30, 1] {
        let before = plant_closes - Duration::days(days_before);
        for path in [STRESS, LONELINESS, EMOTIONAL_RESOURCES, CONSCIENTIOUSNESS] {
            assert!(
                gap(path, before).abs() < 1e-9,
                "{path:?} {days_before} days before"
            );
        }
    }

    // Stage 4: from the closure on, stress and loneliness rise and resources fall
    let three_months_on = plant_closes + Duration::days(90);
    assert!(gap(STRESS, three_months_on) > 0.05);
    assert!(gap(LONELINESS, three_months_on) > 0.15);
    assert!(gap(EMOTIONAL_RESOURCES, three_months_on) < -0.15);

    // Stage 5: a trait context does not touch is the same in both lives
    assert!(gap(CONSCIENTIOUSNESS, three_months_on).abs() < 1e-9);
}
