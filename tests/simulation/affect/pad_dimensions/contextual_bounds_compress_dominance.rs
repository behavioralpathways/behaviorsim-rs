//! Simulation scenario: context-dependent PAD bounds compress dominance.

use behaviorsim_rs::context::{EcologicalContext, FamilyContext, Microsystem};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ContextPath, ExosystemPath, MacrosystemPath, MoodPath, Species, StatePath,
};
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, MicrosystemId, Timestamp};

fn build_context(
    family_id: &MicrosystemId,
    threat_level: f64,
    cultural_restrictiveness: f64,
    warmth: f64,
    hostility: f64,
) -> EcologicalContext {
    let mut context = EcologicalContext::new();

    let mut family = FamilyContext::default();
    family.warmth = warmth;
    family.hostility = hostility;
    family.stability = 0.3;
    family.predictability = 0.3;

    context.add_microsystem(family_id.clone(), Microsystem::new_family(family));

    context.set(
        &ContextPath::Exosystem(ExosystemPath::ThreatLevel),
        threat_level,
    );
    context.set(
        &ContextPath::Macrosystem(MacrosystemPath::CulturalRestrictiveness),
        cultural_restrictiveness,
    );

    context
}

#[test]
fn contextual_bounds_compress_dominance() {
    let birth_date = Timestamp::from_ymd_hms(2000, 1, 1, 0, 0, 0);
    let reference = Timestamp::from_ymd_hms(2015, 1, 1, 0, 0, 0);

    let family_id = MicrosystemId::new("family").unwrap();

    let threatened_context = build_context(&family_id, 0.9, 0.8, 0.1, 0.9);
    let safe_context = build_context(&family_id, 0.1, 0.1, 0.8, 0.1);

    let mut simulation = Simulation::new(reference);

    let threatened = EntityBuilder::new()
        .id("threatened")
        .species(Species::Human)
        .age(Duration::years(15))
        .birth_date(birth_date)
        .with_context(threatened_context)
        .build()
        .unwrap();

    let safe = EntityBuilder::new()
        .id("safe")
        .species(Species::Human)
        .age(Duration::years(15))
        .birth_date(birth_date)
        .with_context(safe_context)
        .build()
        .unwrap();

    let threatened_id = simulation.add_entity(threatened, reference);
    let safe_id = simulation.add_entity(safe, reference);
    {
        let threatened_anchor = simulation.get_anchored_entity_mut(&threatened_id).unwrap();
        threatened_anchor
            .entity_mut()
            .individual_state_mut()
            .mood_mut()
            .add_dominance_delta(1.0);
    }
    {
        let safe_anchor = simulation.get_anchored_entity_mut(&safe_id).unwrap();
        safe_anchor
            .entity_mut()
            .individual_state_mut()
            .mood_mut()
            .add_dominance_delta(1.0);
    }

    let threatened_state = simulation.entity(&threatened_id).unwrap().state_at(reference);
    let safe_state = simulation.entity(&safe_id).unwrap().state_at(reference);

    let threatened_dominance =
        threatened_state.get_effective(StatePath::Mood(MoodPath::Dominance));
    let safe_dominance = safe_state.get_effective(StatePath::Mood(MoodPath::Dominance));

    assert!(
        threatened_dominance <= 0.4,
        "threatened context should compress dominance range"
    );
    assert!(
        safe_dominance > threatened_dominance,
        "safe context should allow higher dominance expression"
    );
}
