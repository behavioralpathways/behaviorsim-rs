//! Longitudinal "wow" scenario exercising the full system with emotion membership.
//!
//! Scenario: A person experiences a complex life course from childhood to late life.
//! The narrative includes family dynamics, education, work, health, caregiving,
//! social support, and loss. We assert broad, clinically sensible outcomes across
//! mood, needs, social cognition, mental health, and emotion membership.

use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{Emotion, EventType, LifeStage, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::types::{Duration, EntityId, Timestamp};
use behaviorsim_rs::types::EventId;

#[test]
#[ignore]
fn complex_life_narrative_feels_clinically_plausible() {
    let birth_date = Timestamp::from_ymd_hms(1975, 3, 14, 0, 0, 0);
    let anchor = Timestamp::from_ymd_hms(2005, 3, 14, 0, 0, 0); // age 30 anchor

    let person_id = EntityId::new("patient_life_narrative").unwrap();

    let mut sim = Simulation::new(anchor);
    let person = EntityBuilder::new()
        .id("patient_life_narrative")
        .species(Species::Human)
        .age(Duration::years(30))
        .birth_date(birth_date)
        .build()
        .unwrap();
    sim.add_entity(person, anchor);

    let add_life_event = |sim: &mut Simulation,
                          event_type: EventType,
                          severity: f64,
                          age_years: u64,
                          age_months: u64| {
        let event_time = birth_date + Duration::years(age_years) + Duration::months(age_months);
        let event = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
            .target(person_id.clone())
            .severity(severity)
            .timestamp(Duration::years(age_years) + Duration::months(age_months))
            .build()
            .unwrap();
        sim.add_event(event, event_time);
    };

    // Phase 1: early childhood with stable support and inclusion.
    let early_childhood_support = 0.6;
    add_life_event(
        &mut sim,
        EventType::ReceiveSupportEmotional,
        early_childhood_support,
        5,
        2,
    );
    add_life_event(&mut sim, EventType::ExperienceInclusionPeer, 0.5, 7, 0);
    add_life_event(&mut sim, EventType::AchieveGoalMajor, 0.5, 9, 6);

    // Phase 2: adolescence with public shaming, peer rejection, and chronic isolation.
    let adolescent_shaming_intensity = 0.8;
    add_life_event(
        &mut sim,
        EventType::ExperienceShamingPublic,
        adolescent_shaming_intensity,
        13,
        3,
    );
    add_life_event(&mut sim, EventType::ExperienceRejectionPeer, 0.7, 14, 11);
    add_life_event(&mut sim, EventType::ExperienceBetrayalTrust, 0.6, 15, 6);
    add_life_event(
        &mut sim,
        EventType::ExperienceIsolationChronic,
        0.8,
        16,
        5,
    );

    // Phase 3: emerging adulthood with relocation, support, and a major achievement.
    add_life_event(&mut sim, EventType::UndergoRelocationChosen, 0.5, 21, 9);
    add_life_event(&mut sim, EventType::ReceiveSupportPractical, 0.5, 22, 6);
    add_life_event(&mut sim, EventType::AchieveGoalMajor, 0.7, 24, 2);
    add_life_event(&mut sim, EventType::GainPowerPersonal, 0.6, 26, 8);

    // Phase 4: midlife caregiving strain, hospitalization, and bereavement.
    add_life_event(&mut sim, EventType::DevelopIllnessChronic, 0.7, 43, 0);
    add_life_event(
        &mut sim,
        EventType::UndergoHospitalizationMedical,
        0.7,
        44,
        4,
    );
    add_life_event(&mut sim, EventType::LosePersonDeath, 0.8, 45, 9);
    add_life_event(&mut sim, EventType::ExperienceAwarenessMortality, 0.7, 47, 6);

    // Phase 5: later life with renewed support and meaning rebuilding.
    add_life_event(&mut sim, EventType::ReceiveSupportEmotional, 0.6, 52, 1);
    add_life_event(&mut sim, EventType::ReceiveSupportPractical, 0.5, 53, 6);
    add_life_event(&mut sim, EventType::AchieveGoalMajor, 0.6, 55, 3);

    let handle = sim.entity(&person_id).unwrap();

    let childhood_checkpoint = birth_date + Duration::years(10);
    let adolescence_checkpoint = birth_date + Duration::years(17) + Duration::months(8);
    let early_adulthood_checkpoint = birth_date + Duration::years(27) + Duration::months(6);
    let midlife_checkpoint = birth_date + Duration::years(46) + Duration::months(6);
    let later_life_checkpoint = birth_date + Duration::years(56) + Duration::months(6);

    let childhood_state = handle.state_at(childhood_checkpoint);
    let adolescence_state = handle.state_at(adolescence_checkpoint);
    let early_adulthood_state = handle.state_at(early_adulthood_checkpoint);
    let midlife_state = handle.state_at(midlife_checkpoint);
    let later_life_state = handle.state_at(later_life_checkpoint);

    assert_eq!(childhood_state.life_stage(), LifeStage::Child);
    assert_eq!(adolescence_state.life_stage(), LifeStage::Adolescent);
    assert_eq!(early_adulthood_state.life_stage(), LifeStage::YoungAdult);
    assert_eq!(midlife_state.life_stage(), LifeStage::MatureAdult);
    assert_eq!(later_life_state.life_stage(), LifeStage::OlderAdult);

    // Emotion membership should track the narrative.
    let childhood_emotions = childhood_state.emotion_membership();
    let adolescence_emotions = adolescence_state.emotion_membership();
    let early_adulthood_emotions = early_adulthood_state.emotion_membership();
    let midlife_emotions = midlife_state.emotion_membership();
    let later_life_emotions = later_life_state.emotion_membership();

    let distribution_sum = |distribution: &std::collections::HashMap<Emotion, f64>| {
        distribution.values().copied().sum::<f64>()
    };

    assert!((distribution_sum(&childhood_emotions) - 1.0).abs() < 0.01);
    assert!((distribution_sum(&adolescence_emotions) - 1.0).abs() < 0.01);
    assert!((distribution_sum(&early_adulthood_emotions) - 1.0).abs() < 0.01);
    assert!((distribution_sum(&midlife_emotions) - 1.0).abs() < 0.01);
    assert!((distribution_sum(&later_life_emotions) - 1.0).abs() < 0.01);

    let childhood_relaxed = *childhood_emotions.get(&Emotion::Relaxed).unwrap_or(&0.0);
    let childhood_depressed = *childhood_emotions.get(&Emotion::Depressed).unwrap_or(&0.0);
    assert!(
        childhood_relaxed > childhood_depressed,
        "supportive childhood should lean relaxed over depressed"
    );

    let adolescent_anxious = *adolescence_emotions.get(&Emotion::Anxious).unwrap_or(&0.0);
    let adolescent_relaxed = *adolescence_emotions.get(&Emotion::Relaxed).unwrap_or(&0.0);
    assert!(
        adolescent_anxious > adolescent_relaxed,
        "adolescent shaming and isolation should lean anxious over relaxed"
    );

    let early_adult_exuberant = *early_adulthood_emotions
        .get(&Emotion::Exuberant)
        .unwrap_or(&0.0);
    let early_adult_depressed = *early_adulthood_emotions
        .get(&Emotion::Depressed)
        .unwrap_or(&0.0);
    assert!(
        early_adult_exuberant > early_adult_depressed,
        "early adult achievement should lean exuberant over depressed"
    );

    let midlife_depressed = *midlife_emotions.get(&Emotion::Depressed).unwrap_or(&0.0);
    let midlife_exuberant = *midlife_emotions.get(&Emotion::Exuberant).unwrap_or(&0.0);
    assert!(
        midlife_depressed > midlife_exuberant,
        "midlife illness and loss should lean depressed over exuberant"
    );

    let later_life_relaxed = *later_life_emotions.get(&Emotion::Relaxed).unwrap_or(&0.0);
    let later_life_anxious = *later_life_emotions.get(&Emotion::Anxious).unwrap_or(&0.0);
    assert!(
        later_life_relaxed > later_life_anxious,
        "later-life support should reduce anxious dominance"
    );

    // Cross-system sanity checks.
    let adolescent_social = adolescence_state.individual_state().social_cognition();
    let early_adulthood_social = early_adulthood_state.individual_state().social_cognition();
    assert!(
        adolescent_social.loneliness_effective()
            > early_adulthood_social.loneliness_effective(),
        "adolescent isolation should elevate loneliness relative to recovery"
    );

    let midlife_needs = midlife_state.individual_state().needs();
    let childhood_needs = childhood_state.individual_state().needs();
    assert!(
        midlife_needs.fatigue_effective() > childhood_needs.fatigue_effective(),
        "midlife illness should increase fatigue relative to childhood"
    );

    let midlife_mental_health = midlife_state.individual_state().mental_health();
    let early_adulthood_mental_health = early_adulthood_state.individual_state().mental_health();
    assert!(
        midlife_mental_health.depression_effective()
            > early_adulthood_mental_health.depression_effective(),
        "bereavement and illness should elevate depression in midlife"
    );

    let later_life_purpose = later_life_state.individual_state().needs().purpose_effective();
    let midlife_purpose = midlife_state.individual_state().needs().purpose_effective();
    assert!(
        later_life_purpose > midlife_purpose,
        "later-life support and achievement should rebuild purpose"
    );
}
