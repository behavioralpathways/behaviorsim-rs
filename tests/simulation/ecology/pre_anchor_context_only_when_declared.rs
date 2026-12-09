//! Test: before the snapshot, surroundings act only when they were declared.
//!
//! Scenario: Priya is a 36-year-old trader on a hostile, high-pressure desk
//! when her snapshot is taken on 1 Jan 2024. A clinician asks how she was
//! six months earlier, in July 2023.
//! - Version 1: nothing is declared about her life before the snapshot.
//! - Version 2: we know that on 1 Jan 2023 she was working a calm library job.
//! - Version 3: we know that on 1 Jan 2023 she was already on the hostile desk.
//! Expected: in version 1 the model does not invent a past. July 2023 gets no
//! push from her surroundings, and every dimension they could move is marked
//! approximate. In versions 2 and 3 the declared job shapes July 2023: the calm
//! job leaves her less stressed and less tired than the hostile desk, having
//! no close relationships now weighs on her in July too, and the "unknown
//! past" flag is gone. Dimensions
//! surroundings never touch are exact, and personality is identical, in every
//! version.

use behaviorsim_rs::context::{EcologicalContext, Microsystem, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    HexacoPath, MoodPath, NeedsPath, PersonCharacteristicsPath, SocialCognitionPath, Species,
    StatePath,
};
use behaviorsim_rs::simulation::{ComputedState, RegressionQuality, Simulation};
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::ContextChange;

const STRESS: StatePath = StatePath::Needs(NeedsPath::Stress);
const FATIGUE: StatePath = StatePath::Needs(NeedsPath::Fatigue);
const LONELINESS: StatePath = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
const EMOTIONAL_RESOURCES: StatePath =
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::EmotionalRegulationAssets);
const SURROUNDINGS_CAN_MOVE: [StatePath; 5] = [
    STRESS,
    FATIGUE,
    LONELINESS,
    EMOTIONAL_RESOURCES,
    StatePath::Mood(MoodPath::Arousal),
];
/// Slow enough (or untouched by the snapshot) that the snapshot alone never
/// makes them approximate six months back. Fast ones like stress can still be
/// approximate there when the snapshot disagrees with the declared history.
const KNOWN_ONCE_DECLARED: [StatePath; 3] = [
    EMOTIONAL_RESOURCES,
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::ExperienceDiversity),
    StatePath::Mood(MoodPath::Arousal),
];
const SURROUNDINGS_NEVER_MOVE: StatePath = StatePath::Mood(MoodPath::Dominance);
const OPENNESS: StatePath = StatePath::Hexaco(HexacoPath::Openness);

fn hostile_desk() -> WorkContext {
    WorkContext {
        workload_stress: 0.9,
        hostility: 0.8,
        warmth: 0.1,
        ..WorkContext::default()
    }
}

fn calm_library() -> WorkContext {
    WorkContext {
        workload_stress: 0.1,
        hostility: 0.0,
        warmth: 0.9,
        role_satisfaction: 0.9,
        ..WorkContext::default()
    }
}

/// Priya's state in July 2023, with an optional declared job from 1 Jan 2023.
fn priya_in_july_2023(declared_earlier_job: Option<WorkContext>) -> (ComputedState, ComputedState) {
    let snapshot_date = Timestamp::from_ymd_hms(2024, 1, 1, 9, 0, 0);
    let desk = MicrosystemId::new("trading_desk").unwrap();
    let mut surroundings = EcologicalContext::default();
    surroundings.add_microsystem(desk.clone(), Microsystem::new_work(hostile_desk()));
    let priya = EntityBuilder::new()
        .id("priya")
        .species(Species::Human)
        .age(Duration::years(36))
        .with_context(surroundings)
        .build()
        .unwrap();
    let priya_id = EntityId::new("priya").unwrap();
    let mut sim = Simulation::new(snapshot_date);
    sim.add_entity(priya, snapshot_date);
    if let Some(job) = declared_earlier_job {
        sim.add_context_change(
            priya_id.clone(),
            ContextChange::EnterMicrosystem {
                id: desk,
                microsystem: Microsystem::new_work(job),
            },
            snapshot_date - Duration::years(1),
        );
    }
    let handle = sim.entity(&priya_id).unwrap();
    let july_2023 = snapshot_date - Duration::days(183);
    (handle.state_at(july_2023), handle.state_at(snapshot_date))
}

#[test]
fn pre_anchor_context_only_when_declared() {
    // Stage 1: nothing declared before the snapshot - no invented past
    let (undeclared_july, undeclared_snapshot) = priya_in_july_2023(None);
    let quality = undeclared_july.regression_quality_by_dimension();
    for path in SURROUNDINGS_CAN_MOVE {
        assert_eq!(quality[&path], RegressionQuality::Approximate, "{path:?}");
        assert_eq!(
            undeclared_july.get_effective(path),
            undeclared_snapshot.get_effective(path),
            "{path:?} got a push from surroundings nobody declared"
        );
    }
    assert_eq!(quality[&SURROUNDINGS_NEVER_MOVE], RegressionQuality::Exact);

    // Stage 2: a calm library job declared from 1 Jan 2023
    let (calm_july, _) = priya_in_july_2023(Some(calm_library()));
    // Stage 3: the hostile desk declared from 1 Jan 2023
    let (hostile_july, _) = priya_in_july_2023(Some(hostile_desk()));

    // Stage 4: the declared job shapes July 2023
    assert!(calm_july.get_effective(STRESS) < hostile_july.get_effective(STRESS) - 0.2);
    assert!(calm_july.get_effective(FATIGUE) < hostile_july.get_effective(FATIGUE) - 0.1);
    // Once her past is declared, having no close relationships weighs on her
    // in July too; with nothing declared, nothing weighs on her then.
    let undeclared_loneliness = undeclared_july.get_effective(LONELINESS);
    assert!(calm_july.get_effective(LONELINESS) > undeclared_loneliness + 0.1);
    assert!(hostile_july.get_effective(LONELINESS) > undeclared_loneliness + 0.1);

    // Stage 5: with a declared past, the "unknown past" flag is gone
    for july in [&calm_july, &hostile_july] {
        let quality = july.regression_quality_by_dimension();
        for path in KNOWN_ONCE_DECLARED {
            assert_eq!(quality[&path], RegressionQuality::Exact, "{path:?}");
        }
        assert_eq!(quality[&SURROUNDINGS_NEVER_MOVE], RegressionQuality::Exact);
    }

    // Stage 6: side-effect control - personality is the same in every version
    let openness = undeclared_july.get_effective(OPENNESS);
    assert_eq!(calm_july.get_effective(OPENNESS), openness);
    assert_eq!(hostile_july.get_effective(OPENNESS), openness);
}
