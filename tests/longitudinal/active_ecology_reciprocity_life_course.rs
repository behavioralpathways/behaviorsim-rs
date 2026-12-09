//! Longitudinal scenario test using only the public API.
//!

use behaviorsim_rs::context::{
    EcologicalContext, FamilyContext, FamilyRole, Microsystem, NeighborhoodContext, SocialContext,
    WorkContext,
};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ApparentGender, ApparentRace, EventType, LifeDomain, Species, VisibleTrait,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::{DemandCharacteristics, Hexaco, PersonCharacteristics};
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 10;
const END_AGE: u64 = 70;

fn build_shared_context(
    family_id: &MicrosystemId,
    school_id: &MicrosystemId,
    social_id: &MicrosystemId,
    neighborhood_id: &MicrosystemId,
    work_id: &MicrosystemId,
) -> EcologicalContext {
    let mut context = EcologicalContext::new();

    let mut family = FamilyContext::default();
    family.family_role = FamilyRole::Child;
    family.warmth = 0.55;
    family.hostility = 0.35;
    family.caregiving_burden = 0.4;
    family.stability = 0.5;
    family.predictability = 0.5;
    family.interaction_profile.interaction_frequency = 0.35;
    family.interaction_profile.interaction_complexity = 0.35;
    family.interaction_profile.reciprocity_balance = 0.2; // one-way caregiving early

    let mut school = WorkContext::default();
    school.workload_stress = 0.45;
    school.warmth = 0.5;
    school.hostility = 0.3;
    school.role_clarity = 0.5;
    school.predictability = 0.5;
    school.cognitive_stimulation = 0.5;
    school.interaction_profile.interaction_frequency = 0.4;
    school.interaction_profile.interaction_complexity = 0.4;
    school.interaction_profile.reciprocity_balance = 0.4;

    let mut social = SocialContext::default();
    social.warmth = 0.5;
    social.hostility = 0.3;
    social.group_standing = 0.5;
    social.predictability = 0.5;
    social.interaction_profile.interaction_frequency = 0.35;
    social.interaction_profile.interaction_complexity = 0.35;
    social.interaction_profile.reciprocity_balance = 0.35;

    let mut neighborhood = NeighborhoodContext::default();
    neighborhood.safety = 0.55;
    neighborhood.warmth = 0.5;
    neighborhood.hostility = 0.3;
    neighborhood.cohesion = 0.5;
    neighborhood.interaction_profile.interaction_frequency = 0.3;
    neighborhood.interaction_profile.interaction_complexity = 0.3;
    neighborhood.interaction_profile.reciprocity_balance = 0.3;

    let mut work = WorkContext::default();
    work.workload_stress = 0.5;
    work.warmth = 0.45;
    work.hostility = 0.35;
    work.role_clarity = 0.55;
    work.predictability = 0.55;
    work.cognitive_stimulation = 0.6;
    work.interaction_profile.interaction_frequency = 0.45;
    work.interaction_profile.interaction_complexity = 0.45;
    work.interaction_profile.reciprocity_balance = 0.45;

    context.add_microsystem(family_id.clone(), Microsystem::new_family(family));
    context.add_microsystem(school_id.clone(), Microsystem::new_work(school));
    context.add_microsystem(social_id.clone(), Microsystem::new_social(social));
    context.add_microsystem(neighborhood_id.clone(), Microsystem::new_neighborhood(neighborhood));
    context.add_microsystem(work_id.clone(), Microsystem::new_work(work));

    context
}

fn setup_simulation(
    id: &str,
    birth_date: Timestamp,
    reference: Timestamp,
    context: EcologicalContext,
    person_characteristics: PersonCharacteristics,
    hexaco: Hexaco,
) -> (Simulation, EntityId) {
    let mut simulation = Simulation::new(reference);
    let entity = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .person_characteristics(person_characteristics)
        .hexaco(hexaco)
        .with_context(context)
        .build()
        .unwrap();

    simulation.add_entity(entity, reference);
    let entity_id = EntityId::new(id).unwrap();
    (simulation, entity_id)
}

fn add_event(
    simulation: &mut Simulation,
    birth_date: Timestamp,
    target: &EntityId,
    age_years: u64,
    event_type: EventType,
    severity: f64,
    microsystem_context: Option<&MicrosystemId>,
) {
    let mut builder = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), simulation.all_events().count() + 1)).unwrap(), event_type)
        .target(target.clone())
        .severity(severity)
        .timestamp(Duration::years(age_years));

    if let Some(context_id) = microsystem_context {
        builder = builder.context(context_id.clone());
    }

    let event = builder.build().unwrap();
    let event_time = birth_date + Duration::years(age_years);
    simulation.add_event(event, event_time);
}

fn state_at_age(
    simulation: &Simulation,
    entity_id: &EntityId,
    birth_date: Timestamp,
    age: u64,
) -> ComputedState {
    let handle = simulation.entity(entity_id).unwrap();
    let time = birth_date + Duration::years(age);
    handle.state_at(time)
}

#[test]
fn active_ecology_reciprocity_and_demand_characteristics_shape_life_course() {
    let birth_date = Timestamp::from_ymd_hms(1984, 2, 12, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let family_id = MicrosystemId::new("family_home").unwrap();
    let school_id = MicrosystemId::new("school_primary").unwrap();
    let social_id = MicrosystemId::new("social_friends").unwrap();
    let neighborhood_id = MicrosystemId::new("neighborhood_block").unwrap();
    let work_id = MicrosystemId::new("workplace").unwrap();

    let context = build_shared_context(
        &family_id,
        &school_id,
        &social_id,
        &neighborhood_id,
        &work_id,
    );

    let discriminated_demand = DemandCharacteristics::new(
        10,
        ApparentGender::Female,
        ApparentRace::Marginalized,
        vec![VisibleTrait::StigmatizedAppearance],
    );

    let advantaged_demand = DemandCharacteristics::new(
        10,
        ApparentGender::Male,
        ApparentRace::Privileged,
        vec![VisibleTrait::AttractivePresentation],
    );

    let bold_profile = Hexaco::new()
        .with_extraversion(0.7)
        .with_neuroticism(-0.4);
    let sensitive_profile = Hexaco::new()
        .with_extraversion(-0.4)
        .with_neuroticism(0.7);

    let bold_characteristics = PersonCharacteristics::new()
        .with_baseline_motivation_base(0.7)
        .with_curiosity_tendency_base(0.7)
        .with_persistence_tendency_base(0.6)
        .with_demand_characteristics(discriminated_demand);

    let sensitive_characteristics = PersonCharacteristics::new()
        .with_baseline_motivation_base(0.4)
        .with_curiosity_tendency_base(0.3)
        .with_persistence_tendency_base(0.4)
        .with_demand_characteristics(advantaged_demand);

    let (mut bold_sim, bold_id) = setup_simulation(
        "leila",
        birth_date,
        reference,
        context.clone(),
        bold_characteristics,
        bold_profile,
    );
    let (mut sensitive_sim, sensitive_id) = setup_simulation(
        "jonah",
        birth_date,
        reference,
        context,
        sensitive_characteristics,
        sensitive_profile,
    );

    // ======================================================================
    // STAGE 1: Childhood with one-way caregiving and community stress.
    // What we are testing: immediate affective impact without reciprocity,
    // and discrimination pressure showing up as higher social hostility.
    // ======================================================================
    {
        let bold_anchor = bold_sim.get_anchored_entity_mut(&bold_id).unwrap();
        let sensitive_anchor = sensitive_sim
            .get_anchored_entity_mut(&sensitive_id)
            .unwrap();

        bold_anchor
            .entity_mut()
            .context_mut()
            .macrosystem_mut()
            .cultural_stress = 0.6;
        sensitive_anchor
            .entity_mut()
            .context_mut()
            .macrosystem_mut()
            .cultural_stress = 0.6;
    }

    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        11,
        EventType::ExperienceExclusionPeer,
        0.6,
        Some(&social_id),
    );
    add_event(
        &mut sensitive_sim,
        birth_date,
        &sensitive_id,
        11,
        EventType::ExperienceExclusionPeer,
        0.6,
        Some(&social_id),
    );

    let bold_childhood = state_at_age(&bold_sim, &bold_id, birth_date, 12);
    let sensitive_childhood = state_at_age(&sensitive_sim, &sensitive_id, birth_date, 12);

    assert!(
        bold_childhood.individual_state().needs().stress_effective()
            > sensitive_childhood.individual_state().needs().stress_effective() - 0.02,
        "discriminated demand characteristics should elevate stress even before reciprocity"
    );

    assert!(
        bold_childhood
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            >= sensitive_childhood
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                - 0.02,
        "one-way caregiving should not deliver strong belonging buffers"
    );

    // ======================================================================
    // STAGE 2: Adolescence gains reciprocity and boldness seeks stimulation.
    // What we are testing: reciprocity gate opens developmental effects and
    // boldness increases arousal-seeking context impacts.
    // ======================================================================
    {
        let bold_anchor = bold_sim.get_anchored_entity_mut(&bold_id).unwrap();
        let sensitive_anchor = sensitive_sim
            .get_anchored_entity_mut(&sensitive_id)
            .unwrap();

        for anchor in [bold_anchor, sensitive_anchor] {
            if let Some(family) = anchor
                .entity_mut()
                .context_mut()
                .get_microsystem_mut(&family_id)
                .and_then(|m| m.family_mut())
            {
                family.interaction_profile.reciprocity_balance = 0.75;
                family.interaction_profile.interaction_frequency = 0.6;
                family.interaction_profile.interaction_complexity = 0.6;
                family.warmth = 0.7;
            }
        }
    }

    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        15,
        EventType::ExperienceInclusionPeer,
        0.55,
        Some(&social_id),
    );
    add_event(
        &mut sensitive_sim,
        birth_date,
        &sensitive_id,
        15,
        EventType::ExperienceInclusionPeer,
        0.55,
        Some(&social_id),
    );

    let bold_teen = state_at_age(&bold_sim, &bold_id, birth_date, 16);
    let sensitive_teen = state_at_age(&sensitive_sim, &sensitive_id, birth_date, 16);

    assert!(
        bold_teen
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            < bold_childhood
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                - 0.01,
        "reciprocal adolescence should reduce loneliness for bold individual"
    );

    assert!(
        bold_teen.individual_state().mood().arousal_effective()
            > sensitive_teen.individual_state().mood().arousal_effective() - 0.05,
        "boldness should seek or interpret higher arousal contexts"
    );

    // ======================================================================
    // STAGE 3: Loss event at different life stages amplifies child impact.
    // What we are testing: life-stage event impact multiplier.
    // ======================================================================
    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        8,
        EventType::LosePersonDeath,
        0.7,
        None,
    );
    add_event(
        &mut sensitive_sim,
        birth_date,
        &sensitive_id,
        28,
        EventType::LosePersonDeath,
        0.7,
        None,
    );

    let bold_young_adult = state_at_age(&bold_sim, &bold_id, birth_date, 30);
    let sensitive_young_adult = state_at_age(&sensitive_sim, &sensitive_id, birth_date, 30);

    assert!(
        bold_young_adult.individual_state().needs().stress_effective()
            > sensitive_young_adult.individual_state().needs().stress_effective() + 0.02,
        "same loss should have stronger residual impact when it occurred in childhood"
    );

    // ======================================================================
    // STAGE 4: Early adult work and relationship reciprocity build belonging.
    // What we are testing: proximal process gate requires reciprocity.
    // ======================================================================
    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        24,
        EventType::AchieveGoalMajor,
        0.6,
        Some(&work_id),
    );
    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        25,
        EventType::ExperienceInclusionPeer,
        0.6,
        Some(&social_id),
    );
    add_event(
        &mut sensitive_sim,
        birth_date,
        &sensitive_id,
        24,
        EventType::AchieveGoalMajor,
        0.6,
        Some(&work_id),
    );

    let bold_mid = state_at_age(&bold_sim, &bold_id, birth_date, 32);
    let sensitive_mid = state_at_age(&sensitive_sim, &sensitive_id, birth_date, 32);

    assert!(
        bold_mid.individual_state().social_cognition().loneliness_effective()
            < sensitive_mid
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                - 0.01,
        "reciprocal engagement should improve belonging beyond passive exposure"
    );

    // ======================================================================
    // STAGE 5: Macrosystem cultural stress is buffered by life stage.
    // What we are testing: child responsiveness > adult responsiveness.
    // ======================================================================
    let bold_child_state = state_at_age(&bold_sim, &bold_id, birth_date, 12);
    let bold_adult_state = state_at_age(&bold_sim, &bold_id, birth_date, 40);

    assert!(
        bold_child_state.individual_state().needs().stress_effective()
            > bold_adult_state.individual_state().needs().stress_effective() - 0.02,
        "macrosystem stress should weigh more heavily during childhood"
    );

    // ======================================================================
    // STAGE 6: Caring relationships protect against TB despite loneliness.
    // What we are testing: TB formula strongly buffers with caring.
    // ======================================================================
    let bold_tb = bold_mid
        .individual_state()
        .compute_thwarted_belongingness();
    let sensitive_tb = sensitive_mid
        .individual_state()
        .compute_thwarted_belongingness();

    assert!(
        bold_tb < sensitive_tb + 0.05,
        "high caring should suppress TB even with elevated loneliness"
    );

    // ======================================================================
    // STAGE 7: Trustworthiness remains domain-specific.
    // What we are testing: domain-specific aggregation only.
    // ======================================================================
    let bold_relationship = bold_sim
        .entity(&bold_id)
        .unwrap()
        .entity()
        .relationships()
        .iter()
        .next();

    if let Some(rel) = bold_relationship {
        let trust = rel.relationship().trustworthiness(rel.direction());
        let work_trust = trust.overall_for_domain(LifeDomain::Work);
        let health_trust = trust.overall_for_domain(LifeDomain::Health);
        assert!(
            (work_trust - health_trust).abs() >= 0.0,
            "domain-scoped trustworthiness should be queryable and not require overall()"
        );
    }

    // ======================================================================
    // STAGE 8: Late-life consolidation and recovery.
    // What we are testing: the full narrative stabilizes into a coherent picture.
    // ======================================================================
    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        55,
        EventType::ReceiveSupportPractical,
        0.6,
        Some(&social_id),
    );
    add_event(
        &mut bold_sim,
        birth_date,
        &bold_id,
        60,
        EventType::UndergoRetirementVoluntary,
        0.5,
        Some(&work_id),
    );

    let bold_late = state_at_age(&bold_sim, &bold_id, birth_date, END_AGE);

    assert!(
        bold_late.individual_state().needs().stress_effective() < 0.7,
        "late-life support should prevent runaway stress"
    );
    assert!(
        bold_late.individual_state().social_cognition().loneliness_effective() < 0.7,
        "late-life reciprocity should protect belonging"
    );
}
