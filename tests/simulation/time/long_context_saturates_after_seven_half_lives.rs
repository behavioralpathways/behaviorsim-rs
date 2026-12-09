//! Test: living in the same surroundings for years settles to a steady level.
//!
//! Scenario: Tomas is 35 and works night shifts in a high-pressure, hostile
//! warehouse. He has no close relationships. Nothing about his life changes
//! for the next fifteen years.
//! Expected: each dimension his surroundings push on settles. The slowest of
//! them (trust in others) halves its distance to the steady level every year,
//! so after 7 years every one has covered at least 7 of its own half-lives.
//! From then on the push is within 1% of where it ends up at 15 years.
//! Dimensions the surroundings never touch do not move at all.

use behaviorsim_rs::context::{EcologicalContext, Microsystem, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    DispositionPath, HexacoPath, MentalHealthPath, MoodPath, NeedsPath, PersonCharacteristicsPath,
    SocialCognitionPath, Species, StatePath,
};
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};

/// Every dimension surroundings can push on.
const PUSHED_BY_SURROUNDINGS: [StatePath; 15] = [
    StatePath::Mood(MoodPath::Valence),
    StatePath::Needs(NeedsPath::Stress),
    StatePath::Needs(NeedsPath::Fatigue),
    StatePath::Needs(NeedsPath::Purpose),
    StatePath::SocialCognition(SocialCognitionPath::Loneliness),
    StatePath::SocialCognition(SocialCognitionPath::PerceivedReciprocalCaring),
    StatePath::SocialCognition(SocialCognitionPath::PerceivedCompetence),
    StatePath::SocialCognition(SocialCognitionPath::SelfHate),
    StatePath::MentalHealth(MentalHealthPath::Hopelessness),
    StatePath::Disposition(DispositionPath::Grievance),
    StatePath::Disposition(DispositionPath::Reactance),
    StatePath::Disposition(DispositionPath::TrustorPropensity),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::EmotionalRegulationAssets),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::CuriosityTendency),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::ExperienceDiversity),
];

#[test]
fn long_context_saturates_after_seven_half_lives() {
    // Stage 1: Tomas on the night shift, snapshot on 1 Mar 2020
    let snapshot_date = Timestamp::from_ymd_hms(2020, 3, 1, 22, 0, 0);
    let night_shift = WorkContext {
        workload_stress: 0.85,
        hostility: 0.6,
        warmth: 0.15,
        role_satisfaction: 0.2,
        ..WorkContext::default()
    };
    let mut surroundings = EcologicalContext::default();
    surroundings.add_microsystem(
        MicrosystemId::new("warehouse").unwrap(),
        Microsystem::new_work(night_shift),
    );
    let tomas = EntityBuilder::new()
        .id("tomas")
        .species(Species::Human)
        .age(Duration::years(35))
        .with_context(surroundings)
        .build()
        .unwrap();
    let tomas_id = EntityId::new("tomas").unwrap();
    let mut sim = Simulation::new(snapshot_date);
    sim.add_entity(tomas, snapshot_date);
    let tomas = sim.entity(&tomas_id).unwrap();

    // Stage 2: how far his surroundings have pushed him, at 7 and at 15 years
    let at_snapshot = tomas.state_at(snapshot_date);
    let after_seven_years = tomas.state_at(snapshot_date + Duration::years(7));
    let after_fifteen_years = tomas.state_at(snapshot_date + Duration::years(15));
    let mut dimensions_pushed = 0;
    for path in PUSHED_BY_SURROUNDINGS {
        let start = at_snapshot.get_effective(path);
        let push_at_seven = after_seven_years.get_effective(path) - start;
        let settled_push = after_fifteen_years.get_effective(path) - start;
        if settled_push.abs() < 1e-3 {
            assert!(push_at_seven.abs() < 1e-3, "{path:?} moved then came back");
            continue;
        }
        dimensions_pushed += 1;

        // Stage 3: at 7 years the push is within 1% of where it settles
        assert!(
            (push_at_seven - settled_push).abs() <= 0.01 * settled_push.abs(),
            "{path:?}: {push_at_seven} at 7 years vs {settled_push} at 15"
        );
    }
    assert!(
        dimensions_pushed >= 3,
        "only {dimensions_pushed} dimensions moved"
    );

    // Stage 4: side-effect control - personality does not drift
    for trait_path in [HexacoPath::Openness, HexacoPath::Agreeableness] {
        let path = StatePath::Hexaco(trait_path);
        assert_eq!(
            after_fifteen_years.get_effective(path),
            at_snapshot.get_effective(path)
        );
    }
}
