//! Longitudinal scenario test using only the public API.

use behaviorsim_rs::context::{EcologicalContext, FamilyContext, FamilyRole, Microsystem, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ContextPath, EventType, ExosystemPath, MacrosystemPath, MicrosystemPath, MoodPath, Species,
    StatePath, WorkPath,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 12;
const END_AGE: u64 = 62;

fn build_threatened_context(family_id: &MicrosystemId, work_id: &MicrosystemId) -> EcologicalContext {
    let mut context = EcologicalContext::new();

    let mut family = FamilyContext::default();
    family.family_role = FamilyRole::Child;
    family.warmth = 0.1;
    family.hostility = 0.9;
    family.caregiving_burden = 0.8;
    family.stability = 0.2;
    family.predictability = 0.2;

    let mut work = WorkContext::default();
    work.warmth = 0.2;
    work.hostility = 0.7;
    work.workload_stress = 0.8;

    context.add_microsystem(family_id.clone(), Microsystem::new_family(family));
    context.add_microsystem(work_id.clone(), Microsystem::new_work(work));

    context
        .set(
            &ContextPath::Exosystem(ExosystemPath::ThreatLevel),
            0.85,
        );
    context
        .set(
            &ContextPath::Macrosystem(MacrosystemPath::CulturalRestrictiveness),
            0.8,
        );

    context
}

fn build_supportive_context(
    family_id: &MicrosystemId,
    work_id: &MicrosystemId,
) -> EcologicalContext {
    let mut context = EcologicalContext::new();

    let mut family = FamilyContext::default();
    family.family_role = FamilyRole::Child;
    family.warmth = 0.8;
    family.hostility = 0.1;
    family.caregiving_burden = 0.2;
    family.stability = 0.8;
    family.predictability = 0.8;

    let mut work = WorkContext::default();
    work.warmth = 0.7;
    work.hostility = 0.1;
    work.workload_stress = 0.4;

    context.add_microsystem(family_id.clone(), Microsystem::new_family(family));
    context.add_microsystem(work_id.clone(), Microsystem::new_work(work));

    context
        .set(
            &ContextPath::Exosystem(ExosystemPath::ThreatLevel),
            0.15,
        );
    context
        .set(
            &ContextPath::Macrosystem(MacrosystemPath::CulturalRestrictiveness),
            0.15,
        );

    context
}

fn setup_simulation(
    id: &str,
    birth_date: Timestamp,
    reference: Timestamp,
    context: EcologicalContext,
) -> (Simulation, EntityId) {
    let mut simulation = Simulation::new(reference);
    let entity = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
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
    simulation.add_event_recorded(event, event_time);
}

fn state_at_age(
    simulation: &Simulation,
    entity_id: &EntityId,
    birth_date: Timestamp,
    age: u64,
) -> ComputedState {
    let handle = simulation.entity(entity_id).unwrap();
    let time = birth_date + Duration::years(age);
    handle.state_at_recorded(time)
}



pub fn contextual_bounds_shape_emotional_expression_over_life() {
    let birth_date = Timestamp::from_ymd_hms(1978, 6, 12, 0, 0, 0);
    let reference = Timestamp::from_ymd_hms(1990, 6, 12, 0, 0, 0);

    let family_id = MicrosystemId::new("family_home").unwrap();
    let work_id = MicrosystemId::new("workplace").unwrap();

    let threatened_context = build_threatened_context(&family_id, &work_id);
    let supportive_context = build_supportive_context(&family_id, &work_id);

    let (mut threatened_simulation, threatened_id) =
        setup_simulation("maya", birth_date, reference, threatened_context);
    let (mut supportive_simulation, supportive_id) =
        setup_simulation("elena", birth_date, reference, supportive_context);

    // ======================================================================
    // STAGE 1: Early childhood adversity in a hostile family climate
    // What we are testing: constrained dominance and muted valence expression.
    // ======================================================================
    let early_events = [
        (5, EventType::SufferAbuseChildhood, 0.9),
        (7, EventType::ExperienceConflictFamily, 0.7),
        (9, EventType::WitnessViolencePhysical, 0.8),
        (11, EventType::ExperienceExclusionPeer, 0.6),
        (12, EventType::ExperienceShamingPublic, 0.6),
    ];

    for (age, event_type, severity) in early_events {
        add_event(
            &mut threatened_simulation,
            birth_date,
            &threatened_id,
            age,
            event_type,
            severity,
            Some(&family_id),
        );
        add_event(
            &mut supportive_simulation,
            birth_date,
            &supportive_id,
            age,
            event_type,
            severity,
            Some(&family_id),
        );
    }

    let threatened_child_state = state_at_age(&threatened_simulation, &threatened_id, birth_date, 13);
    let supportive_child_state = state_at_age(&supportive_simulation, &supportive_id, birth_date, 13);

    let threatened_child_dominance = threatened_child_state
        .individual_state()
        .mood()
        .dominance_effective();
    let supportive_child_dominance = supportive_child_state
        .individual_state()
        .mood()
        .dominance_effective();

    assert!(
        threatened_child_dominance <= 0.4,
        "threatened family climate should cap dominance expression"
    );
    assert!(
        supportive_child_dominance >= threatened_child_dominance - 0.05,
        "supportive context should not further compress dominance expression"
    );

    // ======================================================================
    // STAGE 2: Adolescence with financial strain and social exclusion
    // What we are testing: sustained low valence with cultural restrictiveness
    // compressing the valence range.
    // ======================================================================
    let adolescent_events = [
        (14, EventType::ExperienceStrainFinancial, 0.7),
        (15, EventType::ExperienceRejectionPeer, 0.7),
        (16, EventType::ExperienceIsolationChronic, 0.6),
        (17, EventType::ExperienceAwarenessMortality, 0.5),
        (18, EventType::AchieveGoalMajor, 0.6),
    ];

    for (age, event_type, severity) in adolescent_events {
        add_event(
            &mut threatened_simulation,
            birth_date,
            &threatened_id,
            age,
            event_type,
            severity,
            Some(&family_id),
        );
        add_event(
            &mut supportive_simulation,
            birth_date,
            &supportive_id,
            age,
            event_type,
            severity,
            Some(&family_id),
        );
    }

    let threatened_adolescent_state =
        state_at_age(&threatened_simulation, &threatened_id, birth_date, 19);
    let threatened_adolescent_valence = threatened_adolescent_state
        .individual_state()
        .mood()
        .valence_effective();

    assert!(
        threatened_adolescent_valence >= -0.7 && threatened_adolescent_valence <= 0.7,
        "restrictive culture should compress valence range"
    );

    // ======================================================================
    // STAGE 3: Early adulthood relocation, mentorship, and rising agency
    // What we are testing: dominance grows but remains context-bound in threat.
    // ======================================================================
    let early_adult_events = [
        (20, EventType::UndergoRelocationForced, 0.7),
        (21, EventType::ExperienceRejectionRomantic, 0.6),
        (22, EventType::ReceiveSupportEmotional, 0.7),
        (23, EventType::ExperienceInclusionPeer, 0.7),
        (25, EventType::GainPowerPersonal, 0.8),
        (26, EventType::ExperienceConflictInterpersonal, 0.5),
        (27, EventType::ReceiveSupportPractical, 0.6),
    ];

    for (age, event_type, severity) in early_adult_events {
        add_event(
            &mut threatened_simulation,
            birth_date,
            &threatened_id,
            age,
            event_type,
            severity,
            Some(&work_id),
        );
        add_event(
            &mut supportive_simulation,
            birth_date,
            &supportive_id,
            age,
            event_type,
            severity,
            Some(&work_id),
        );
    }

    let threatened_adult_state = state_at_age(&threatened_simulation, &threatened_id, birth_date, 28);
    let supportive_adult_state = state_at_age(&supportive_simulation, &supportive_id, birth_date, 28);

    let threatened_adult_dominance = threatened_adult_state
        .individual_state()
        .mood()
        .dominance_effective();
    let supportive_adult_dominance = supportive_adult_state
        .individual_state()
        .mood()
        .dominance_effective();

    assert!(
        threatened_adult_dominance <= 0.4,
        "threatened context keeps dominance range compressed despite achievements"
    );
    assert!(
        supportive_adult_dominance >= threatened_adult_dominance - 0.05,
        "supportive context should not further compress dominance expression"
    );

    // ======================================================================
    // STAGE 4: Chronic illness and healthcare disruption in midlife
    // What we are testing: arousal ceiling reduces under health burden.
    // ======================================================================
    let midlife_events = [
        (30, EventType::DevelopIllnessChronic, 0.9),
        (31, EventType::UndergoHospitalizationMedical, 0.8),
        (33, EventType::LoseAccessHealthcare, 0.7),
        (35, EventType::ReceiveSupportFinancial, 0.6),
        (37, EventType::EndRelationshipRomantic, 0.6),
        (40, EventType::AchieveGoalMajor, 0.6),
        (45, EventType::ReceiveSupportEmotional, 0.7),
    ];

    for (age, event_type, severity) in midlife_events {
        add_event(
            &mut threatened_simulation,
            birth_date,
            &threatened_id,
            age,
            event_type,
            severity,
            Some(&work_id),
        );
        add_event(
            &mut supportive_simulation,
            birth_date,
            &supportive_id,
            age,
            event_type,
            severity,
            Some(&work_id),
        );
    }

    let threatened_midlife_state =
        state_at_age(&threatened_simulation, &threatened_id, birth_date, 46);
    let threatened_midlife_arousal = threatened_midlife_state
        .individual_state()
        .mood()
        .arousal_effective();

    assert!(
        threatened_midlife_arousal <= 0.7,
        "chronic illness context should reduce arousal ceiling"
    );

    // ======================================================================
    // STAGE 5: Later life stabilization and meaning-making
    // What we are testing: bounded valence and dominance remain visible in the
    // final psychological picture.
    // ======================================================================
    add_event(
        &mut threatened_simulation,
        birth_date,
        &threatened_id,
        55,
        EventType::UndergoRetirementVoluntary,
        0.6,
        Some(&work_id),
    );
    add_event(
        &mut threatened_simulation,
        birth_date,
        &threatened_id,
        58,
        EventType::LosePersonDeath,
        0.7,
        Some(&family_id),
    );
    add_event(
        &mut threatened_simulation,
        birth_date,
        &threatened_id,
        60,
        EventType::ExperienceAwarenessMortality,
        0.6,
        Some(&family_id),
    );
    add_event(
        &mut threatened_simulation,
        birth_date,
        &threatened_id,
        61,
        EventType::GainPowerPersonal,
        0.95,
        Some(&work_id),
    );
    let near_end_offsets = [7, 3, 1];
    for days_before_end in near_end_offsets {
        let near_end_age = Duration::years(END_AGE) - Duration::days(days_before_end);
        let near_end_event = EventBuilder::new(EventId::new(format!("gain_power_personal_1_{days_before_end}")).unwrap(), EventType::GainPowerPersonal)
            .target(threatened_id.clone())
            .severity(1.0)
            .timestamp(near_end_age)
            .context(work_id.clone())
            .build()
            .unwrap();
        threatened_simulation.add_event_recorded(near_end_event, birth_date + near_end_age);
    }

    let final_state = state_at_age(&threatened_simulation, &threatened_id, birth_date, END_AGE);
    let final_mood = final_state.individual_state().mood();

    assert!(
        final_mood.valence_effective() <= 0.7,
        "late-life valence remains within contextual bounds"
    );
    assert!(
        final_mood.dominance_effective() <= 0.4,
        "late-life dominance remains within contextual bounds"
    );

    // ======================================================================
    // STAGE 6: Context shift sanity check
    // What we are testing: the same internal state looks different after
    // updating context values via the API.
    // ======================================================================
    {
        let threatened_anchor = threatened_simulation
            .get_anchored_entity_mut(&threatened_id)
            .unwrap();
        threatened_anchor.entity_mut().set_context(
            &ContextPath::Exosystem(ExosystemPath::ThreatLevel),
            0.2,
        );
        threatened_anchor.entity_mut().set_context(
            &ContextPath::Macrosystem(MacrosystemPath::CulturalRestrictiveness),
            0.2,
        );
    }

    let shifted_state = state_at_age(&threatened_simulation, &threatened_id, birth_date, END_AGE);

    let shifted_dominance =
        shifted_state.get_effective(StatePath::Mood(MoodPath::Dominance));
    let original_dominance = final_state.get_effective(StatePath::Mood(MoodPath::Dominance));

    assert!(
        shifted_dominance >= original_dominance - 0.01,
        "loosening context should not further suppress dominance expression"
    );

    let shifted_valence = shifted_state.get_effective(StatePath::Mood(MoodPath::Valence));
    let original_valence = final_state.get_effective(StatePath::Mood(MoodPath::Valence));
    assert!(
        shifted_valence.abs() >= original_valence.abs(),
        "less restrictive culture should allow wider valence expression"
    );

    let work_hostility_path =
        ContextPath::Microsystem(work_id.clone(), MicrosystemPath::Work(WorkPath::Hostility));
    let work_hostility = threatened_simulation
        .get_anchored_entity(&threatened_id)
        .unwrap()
        .entity()
        .get_context(&work_hostility_path)
        .unwrap();
    assert!(work_hostility >= 0.0 && work_hostility <= 1.0);
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/contextual_bounds_shape_emotional_expression_over_life.rs. Do not edit.
// source-fnv64: 5cd718f70004a783
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
