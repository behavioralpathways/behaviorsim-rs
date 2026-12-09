//! Family discord and withdrawal life course showing how interpersonal hopelessness
//! persists across weeks, how chronic family cohesion loss elevates TB, and how
//! engagement interventions can interrupt withdrawal loops.
//!
//! This scenario follows Nadia from a supported childhood into adult caregiving
//! strain. Repeated family conflict erodes cohesion, brief relief does not dissolve
//! interpersonal hopelessness, and social withdrawal amplifies TB/PB until renewed
//! engagement interrupts the spiral.

use behaviorsim_rs::context::{EcologicalContext, FamilyContext, FamilyRole, Microsystem, SocialContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    ContextPath, EventType, FamilyPath, MentalHealthPath, MicrosystemPath, SocialCognitionPath,
    SocialPath, Species, StatePath,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::{ComputedState, Simulation};
use behaviorsim_rs::state::{MentalHealth, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::types::EventId;

const ANCHOR_AGE: u64 = 24;

fn build_context(family_id: &MicrosystemId, social_id: &MicrosystemId) -> EcologicalContext {
    let mut context = EcologicalContext::new();

    let mut family = FamilyContext::default();
    family.family_role = FamilyRole::Parent;
    family.warmth = 0.6;
    family.hostility = 0.2;
    family.stability = 0.6;
    family.predictability = 0.6;
    family.caregiving_burden = 0.4;
    family.interaction_profile.interaction_frequency = 0.45;
    family.interaction_profile.interaction_complexity = 0.45;
    family.interaction_profile.reciprocity_balance = 0.4;
    family.cohesion = 0.7;

    let mut social = SocialContext::default();
    social.warmth = 0.55;
    social.hostility = 0.25;
    social.group_standing = 0.5;
    social.predictability = 0.55;
    social.interaction_profile.interaction_frequency = 0.45;
    social.interaction_profile.interaction_complexity = 0.45;
    social.interaction_profile.reciprocity_balance = 0.45;

    context.add_microsystem(family_id.clone(), Microsystem::new_family(family));
    context.add_microsystem(social_id.clone(), Microsystem::new_social(social));

    context
}

fn setup_simulation(
    id: &str,
    birth_date: Timestamp,
    reference: Timestamp,
    context: EcologicalContext,
) -> (Simulation, EntityId) {
    let mut simulation = Simulation::new(reference);
    let social_cognition = SocialCognition::new()
        .with_loneliness_base(0.3)
        .with_perceived_reciprocal_caring_base(0.6)
        .with_perceived_liability_base(0.2)
        .with_self_hate_base(0.2);
    let mental_health = MentalHealth::new().with_interpersonal_hopelessness_base(0.4);

    let entity = EntityBuilder::new()
        .id(id)
        .species(Species::Human)
        .age(Duration::years(ANCHOR_AGE))
        .birth_date(birth_date)
        .social_cognition(social_cognition)
        .mental_health(mental_health)
        .with_context(context)
        .build()
        .unwrap();

    simulation.add_entity(entity, reference);
    let entity_id = EntityId::new(id).unwrap();
    (simulation, entity_id)
}

fn add_events(
    simulation: &mut Simulation,
    birth_date: Timestamp,
    target: &EntityId,
    events: &[(Duration, EventType, f64)],
) {
    for (offset, event_type, severity) in events {
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), simulation.all_events().count() + 1)).unwrap(), *event_type)
            .target(target.clone())
            .severity(*severity)
            .timestamp(*offset)
            .build()
            .unwrap();
        simulation.add_event_recorded(event, birth_date + *offset);
    }
}

fn state_at_offset(
    simulation: &Simulation,
    entity_id: &EntityId,
    birth_date: Timestamp,
    offset: Duration,
) -> ComputedState {
    let handle = simulation.entity(entity_id).unwrap();
    let time = birth_date + offset;
    handle.state_at_recorded(time)
}



pub fn family_discord_withdrawal_hopelessness_life_course() {
    // =====================================================================
    // SETUP - Nadia, supportive childhood with steady social scaffolding
    // =====================================================================
    let birth_date = Timestamp::from_ymd_hms(1989, 4, 3, 0, 0, 0);
    let reference = birth_date + Duration::years(ANCHOR_AGE);

    let family_id = MicrosystemId::new("family_primary").unwrap();
    let social_id = MicrosystemId::new("community_circle").unwrap();
    let context = build_context(&family_id, &social_id);

    let (mut simulation, nadia_id) = setup_simulation("nadia", birth_date, reference, context);

    // =====================================================================
    // PHASE 1 - childhood and early adulthood with mixed but buffered stress
    // =====================================================================
    let early_events = [
        (Duration::years(6), EventType::ExperienceInclusionPeer, 0.6),
        (Duration::years(9), EventType::AchieveGoalMajor, 0.6),
        (Duration::years(11), EventType::ExperienceConflictFamily, 0.4),
        (Duration::years(13), EventType::ExperienceInclusionPeer, 0.6),
        (Duration::years(15), EventType::AchieveGoalMajor, 0.7),
        (Duration::years(16), EventType::ExperienceAwarenessMortality, 0.4),
        (Duration::years(18), EventType::ExperienceInclusionPeer, 0.6),
        (Duration::years(20), EventType::AchieveGoalMajor, 0.6),
        (Duration::years(22), EventType::ExperienceInclusionPeer, 0.5),
    ];
    add_events(&mut simulation, birth_date, &nadia_id, &early_events);

    // =====================================================================
    // PHASE 2 - early adult instability, churn, and repeated social friction
    // =====================================================================
    let adult_events = [
        (Duration::years(24), EventType::LoseJobResigned, 0.5),
        (Duration::years(24) + Duration::days(180), EventType::FaceEvictionHousing, 0.6),
        (Duration::years(25), EventType::ReceiveSupportPractical, 0.6),
        (Duration::years(26), EventType::ExperienceExclusionPeer, 0.5),
        (Duration::years(26) + Duration::days(120), EventType::ExperienceHumiliationPublic, 0.6),
        (Duration::years(27), EventType::ReceiveSupportEmotional, 0.6),
        (Duration::years(28), EventType::ExperienceExclusionGroup, 0.6),
        (Duration::years(29), EventType::LoseResourceSignificant, 0.7),
        (Duration::years(30), EventType::ReceiveSupportFinancial, 0.5),
        (Duration::years(31), EventType::ExperienceConflictFamily, 0.5),
        (Duration::years(32), EventType::LosePersonDeath, 0.5),
        (Duration::years(33), EventType::ExperienceConflictFamily, 0.6),
    ];
    add_events(&mut simulation, birth_date, &nadia_id, &adult_events);

    // =====================================================================
    // PHASE 3 - acute family conflict with short-lived relief
    // =====================================================================
    let conflict_window_events = [
        (Duration::years(34), EventType::ExperienceConflictFamily, 0.8),
        (Duration::years(34) + Duration::days(2), EventType::ReceiveSupportEmotional, 0.7),
        (Duration::years(34) + Duration::days(4), EventType::ExperienceInclusionPeer, 0.7),
    ];
    add_events(
        &mut simulation,
        birth_date,
        &nadia_id,
        &conflict_window_events,
    );

    let immediate_state = state_at_offset(
        &simulation,
        &nadia_id,
        birth_date,
        Duration::years(34) + Duration::days(2),
    );
    let immediate_loneliness = immediate_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));

    let delayed_state = state_at_offset(
        &simulation,
        &nadia_id,
        birth_date,
        Duration::years(34) + Duration::days(12),
    );
    let delayed_loneliness = delayed_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));
    let delayed_interpersonal_hopelessness = delayed_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::InterpersonalHopelessness,
    ));

    assert!(
        delayed_loneliness <= immediate_loneliness + 0.05,
        "temporary support should ease loneliness within days"
    );
    assert!(
        delayed_interpersonal_hopelessness >= 0.5,
        "interpersonal hopelessness should persist across weeks, not days"
    );

    // =====================================================================
    // PHASE 4 - chronic cohesion loss makes TB persist after acute relief
    // =====================================================================
    {
        let anchored = simulation.get_anchored_entity_mut(&nadia_id).unwrap();
        anchored.entity_mut().set_context(
            &ContextPath::Microsystem(
                family_id.clone(),
                MicrosystemPath::Family(FamilyPath::Cohesion),
            ),
            0.2,
        );
        anchored.entity_mut().set_context(
            &ContextPath::Microsystem(
                family_id.clone(),
                MicrosystemPath::Family(FamilyPath::Warmth),
            ),
            0.35,
        );
    }

    let cohesion_state = state_at_offset(&simulation, &nadia_id, birth_date, Duration::years(36));
    let cohesion_tb = cohesion_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::ThwartedBelongingness,
    ));
    let cohesion_loneliness = cohesion_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));

    let relief_tb = delayed_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::ThwartedBelongingness,
    ));

    assert!(
        cohesion_tb > relief_tb + 0.05,
        "chronic family cohesion loss should keep TB elevated"
    );

    let pb_present = cohesion_state
        .individual_state()
        .mental_health()
        .is_pb_present(cohesion_state.individual_state().social_cognition());
    assert!(
        pb_present,
        "sustained liability + self-hate should register PB presence"
    );

    // =====================================================================
    // PHASE 5 - engagement intervention interrupts withdrawal loop
    // =====================================================================
    {
        let anchored = simulation.get_anchored_entity_mut(&nadia_id).unwrap();
        anchored.entity_mut().set_context(
            &ContextPath::Microsystem(
                social_id.clone(),
                MicrosystemPath::Social(SocialPath::InteractionFrequency),
            ),
            0.85,
        );
        anchored.entity_mut().set_context(
            &ContextPath::Microsystem(
                social_id.clone(),
                MicrosystemPath::Social(SocialPath::Warmth),
            ),
            0.8,
        );
        anchored.entity_mut().set_context(
            &ContextPath::Microsystem(
                social_id.clone(),
                MicrosystemPath::Social(SocialPath::Predictability),
            ),
            0.75,
        );
    }

    let engagement_state =
        state_at_offset(&simulation, &nadia_id, birth_date, Duration::years(37));
    let engagement_loneliness = engagement_state.get_effective(StatePath::SocialCognition(
        SocialCognitionPath::Loneliness,
    ));
    let engagement_tb = engagement_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::ThwartedBelongingness,
    ));

    assert!(
        engagement_loneliness + 0.05 < cohesion_loneliness,
        "renewed engagement should ease loneliness after withdrawal"
    );
    assert!(
        engagement_tb + 0.03 < cohesion_tb,
        "renewed engagement should reduce TB from chronic discord"
    );

    // =====================================================================
    // SIDE-EFFECT CONTROL - unrelated status gains should not erase hopelessness
    // =====================================================================
    let status_event = [(
        Duration::years(35),
        EventType::GainPowerPersonal,
        0.6,
    )];
    add_events(&mut simulation, birth_date, &nadia_id, &status_event);

    let pre_status_state = state_at_offset(
        &simulation,
        &nadia_id,
        birth_date,
        Duration::years(35) - Duration::days(5),
    );
    let post_status_state = state_at_offset(
        &simulation,
        &nadia_id,
        birth_date,
        Duration::years(35) + Duration::days(10),
    );

    let pre_status_hopelessness = pre_status_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::InterpersonalHopelessness,
    ));
    let post_status_hopelessness = post_status_state.get_effective(StatePath::MentalHealth(
        MentalHealthPath::InterpersonalHopelessness,
    ));

    assert!(
        (post_status_hopelessness - pre_status_hopelessness).abs() < 0.1,
        "status gains should not immediately erase interpersonal hopelessness"
    );
}

// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/family_discord_withdrawal_hopelessness_life_course.rs. Do not edit.
// source-fnv64: 234ddf1c896555a7
#[allow(unused_imports)]
use crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};
