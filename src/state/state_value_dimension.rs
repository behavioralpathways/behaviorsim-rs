//! Table of every decaying `StateValue` in `IndividualState`.
//!
//! `state_at` superposition walks this table so that every dimension uses the
//! half-life stored on its own `StateValue` (one source of truth for decay).

use crate::enums::{
    DispositionPath, MentalHealthPath, MoodPath, NeedsPath, PersonCharacteristicsPath,
    SocialCognitionPath, StatePath,
};
use crate::event::EventImpact;
use crate::state::{IndividualState, StateValue};

/// One `StateValue` dimension of `IndividualState`.
pub(crate) struct StateValueDimension {
    /// Public path for the dimension, or `None` when the dimension has no `StatePath`
    /// (attachment anxiety/avoidance, recent moral violation flag).
    pub(crate) state_path: Option<StatePath>,
    pub(crate) state_value_mut: fn(&mut IndividualState) -> &mut StateValue,
    /// Amount an event bucket (permanent, acute or chronic) contributes to this dimension.
    pub(crate) event_amount: fn(&EventImpact) -> f32,
}

fn no_event_contribution(_impact: &EventImpact) -> f32 {
    0.0
}

const fn dimension(
    state_path: Option<StatePath>,
    state_value_mut: fn(&mut IndividualState) -> &mut StateValue,
    event_amount: fn(&EventImpact) -> f32,
) -> StateValueDimension {
    StateValueDimension {
        state_path,
        state_value_mut,
        event_amount,
    }
}

/// Every `StateValue` in `IndividualState`. HEXACO traits are plain numbers, not here.
pub(crate) const ALL_STATE_VALUE_DIMENSIONS: [StateValueDimension; 33] = [
    dimension(
        Some(StatePath::Mood(MoodPath::Valence)),
        |s| s.mood_mut().valence_mut(),
        |i| i.valence,
    ),
    dimension(
        Some(StatePath::Mood(MoodPath::Arousal)),
        |s| s.mood_mut().arousal_mut(),
        |i| i.arousal,
    ),
    dimension(
        Some(StatePath::Mood(MoodPath::Dominance)),
        |s| s.mood_mut().dominance_mut(),
        |i| i.dominance,
    ),
    dimension(
        None,
        |s| s.recent_moral_violation_flag_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::Needs(NeedsPath::Fatigue)),
        |s| s.needs_mut().fatigue_mut(),
        |i| i.fatigue,
    ),
    dimension(
        Some(StatePath::Needs(NeedsPath::Stress)),
        |s| s.needs_mut().stress_mut(),
        |i| i.stress,
    ),
    dimension(
        Some(StatePath::Needs(NeedsPath::Purpose)),
        |s| s.needs_mut().purpose_mut(),
        |i| i.purpose,
    ),
    dimension(
        Some(StatePath::SocialCognition(SocialCognitionPath::Loneliness)),
        |s| s.social_cognition_mut().loneliness_mut(),
        |i| i.loneliness,
    ),
    dimension(
        Some(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedReciprocalCaring,
        )),
        |s| s.social_cognition_mut().perceived_reciprocal_caring_mut(),
        |i| i.prc,
    ),
    dimension(
        Some(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedLiability,
        )),
        |s| s.social_cognition_mut().perceived_liability_mut(),
        |i| i.perceived_liability,
    ),
    dimension(
        Some(StatePath::SocialCognition(SocialCognitionPath::SelfHate)),
        |s| s.social_cognition_mut().self_hate_mut(),
        |i| i.self_hate,
    ),
    dimension(
        Some(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedCompetence,
        )),
        |s| s.social_cognition_mut().perceived_competence_mut(),
        |i| i.perceived_competence,
    ),
    dimension(
        None,
        |s| s.attachment_mut().anxiety_mut(),
        no_event_contribution,
    ),
    dimension(
        None,
        |s| s.attachment_mut().avoidance_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::MentalHealth(MentalHealthPath::Depression)),
        |s| s.mental_health_mut().depression_mut(),
        |i| i.depression,
    ),
    dimension(
        Some(StatePath::MentalHealth(MentalHealthPath::SelfWorth)),
        |s| s.mental_health_mut().self_worth_mut(),
        |i| i.self_worth,
    ),
    dimension(
        Some(StatePath::MentalHealth(MentalHealthPath::Hopelessness)),
        |s| s.mental_health_mut().hopelessness_mut(),
        |i| i.hopelessness,
    ),
    dimension(
        Some(StatePath::MentalHealth(
            MentalHealthPath::InterpersonalHopelessness,
        )),
        |s| s.mental_health_mut().interpersonal_hopelessness_mut(),
        |i| i.interpersonal_hopelessness,
    ),
    dimension(
        Some(StatePath::MentalHealth(
            MentalHealthPath::AcquiredCapability,
        )),
        |s| s.mental_health_mut().acquired_capability_mut(),
        |i| i.acquired_capability,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::ImpulseControl)),
        |s| s.disposition_mut().impulse_control_mut(),
        |i| i.impulse_control,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::Empathy)),
        |s| s.disposition_mut().empathy_mut(),
        |i| i.empathy,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::Aggression)),
        |s| s.disposition_mut().aggression_mut(),
        |i| i.aggression,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::Grievance)),
        |s| s.disposition_mut().grievance_mut(),
        |i| i.grievance,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::Reactance)),
        |s| s.disposition_mut().reactance_mut(),
        |i| i.reactance,
    ),
    dimension(
        Some(StatePath::Disposition(DispositionPath::TrustorPropensity)),
        |s| s.disposition_mut().trustor_propensity_mut(),
        |i| i.trustor_propensity,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::CognitiveAbility,
        )),
        |s| s.person_characteristics_mut().cognitive_ability_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::EmotionalRegulationAssets,
        )),
        |s| {
            s.person_characteristics_mut()
                .emotional_regulation_assets_mut()
        },
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::SocialCapital,
        )),
        |s| s.person_characteristics_mut().social_capital_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::MaterialSecurity,
        )),
        |s| s.person_characteristics_mut().material_security_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::ExperienceDiversity,
        )),
        |s| s.person_characteristics_mut().experience_diversity_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::BaselineMotivation,
        )),
        |s| s.person_characteristics_mut().baseline_motivation_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::PersistenceTendency,
        )),
        |s| s.person_characteristics_mut().persistence_tendency_mut(),
        no_event_contribution,
    ),
    dimension(
        Some(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::CuriosityTendency,
        )),
        |s| s.person_characteristics_mut().curiosity_tendency_mut(),
        no_event_contribution,
    ),
];

/// The dimension whose `StatePath` is `path`, if it is a stored `StateValue`.
#[must_use]
pub(crate) fn state_value_dimension_for(path: StatePath) -> Option<&'static StateValueDimension> {
    ALL_STATE_VALUE_DIMENSIONS
        .iter()
        .find(|dimension| dimension.state_path == Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impact_with_every_field_set_to_one() -> EventImpact {
        EventImpact {
            valence: 1.0,
            arousal: 1.0,
            dominance: 1.0,
            fatigue: 1.0,
            stress: 1.0,
            purpose: 1.0,
            loneliness: 1.0,
            prc: 1.0,
            perceived_liability: 1.0,
            self_hate: 1.0,
            perceived_competence: 1.0,
            depression: 1.0,
            self_worth: 1.0,
            hopelessness: 1.0,
            interpersonal_hopelessness: 1.0,
            acquired_capability: 1.0,
            impulse_control: 1.0,
            empathy: 1.0,
            aggression: 1.0,
            grievance: 1.0,
            reactance: 1.0,
            trustor_propensity: 1.0,
        }
    }

    #[test]
    fn every_dimension_reaches_a_distinct_state_value() {
        let mut state = IndividualState::new();
        for (index, dimension) in ALL_STATE_VALUE_DIMENSIONS.iter().enumerate() {
            (dimension.state_value_mut)(&mut state).set_base(100.0 + index as f32);
        }
        for (index, dimension) in ALL_STATE_VALUE_DIMENSIONS.iter().enumerate() {
            let base = (dimension.state_value_mut)(&mut state).base();
            assert!((base - (100.0 + index as f32)).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn dimension_constructor_keeps_its_parts() {
        let built = dimension(
            None,
            |s| s.attachment_mut().anxiety_mut(),
            no_event_contribution,
        );
        assert!(built.state_path.is_none());
        let mut state = IndividualState::new();
        (built.state_value_mut)(&mut state).set_base(0.42);
        assert!((state.attachment().anxiety().base() - 0.42).abs() < f32::EPSILON);
        let impact = impact_with_every_field_set_to_one();
        assert!((built.event_amount)(&impact).abs() < f32::EPSILON);
    }

    #[test]
    fn every_event_impact_field_maps_to_exactly_one_dimension() {
        let impact = impact_with_every_field_set_to_one();
        let mapped: f32 = ALL_STATE_VALUE_DIMENSIONS
            .iter()
            .map(|dimension| (dimension.event_amount)(&impact))
            .sum();
        assert!((mapped - 22.0).abs() < f32::EPSILON);
    }

    #[test]
    fn public_paths_are_unique_and_findable() {
        let paths: Vec<StatePath> = ALL_STATE_VALUE_DIMENSIONS
            .iter()
            .filter_map(|dimension| dimension.state_path)
            .collect();
        assert_eq!(paths.len(), 30);
        for path in paths {
            let found = state_value_dimension_for(path).expect("path is in the table");
            assert_eq!(found.state_path, Some(path));
        }
        let derived = StatePath::MentalHealth(MentalHealthPath::SuicidalDesire);
        assert!(state_value_dimension_for(derived).is_none());
    }
}
