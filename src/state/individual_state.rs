//! Individual state aggregate container.
//!
//! IndividualState composes all the individual psychological state components:
//! - Hexaco (personality)
//! - Mood (PAD dimensions)
//! - Recent moral violation flag (disgust gating)
//! - Needs (physiological and psychological)
//! - SocialCognition (interpersonal beliefs)
//! - AttachmentStyle (attachment anxiety and avoidance)
//! - MentalHealth (ITS factors)
//! - Disposition (behavioral tendencies)
//! - PersonCharacteristics (PPCT factors)
//!
//! This is the primary container for an entity's internal state.

use crate::state::{
    AttachmentStyle, Disposition, EntityModelConfig, Hexaco, MentalHealth, Mood, Needs,
    PersonCharacteristics, SocialCognition, StateValue,
};
use crate::types::Duration;
use serde::{Deserialize, Serialize};

/// Aggregate container for all individual psychological state.
///
/// This struct composes all state components that define who an entity
/// is and how they currently feel. It provides unified access to all
/// state dimensions.
///
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndividualState {
    /// HEXACO personality factors.
    hexaco: Hexaco,

    /// PAD mood dimensions.
    mood: Mood,

    /// Recent moral violation flag (gates disgust derivation).
    recent_moral_violation_flag: StateValue,

    /// Physiological and psychological needs.
    needs: Needs,

    /// Social cognition (interpersonal beliefs).
    social_cognition: SocialCognition,

    /// Attachment style (anxiety and avoidance).
    attachment: AttachmentStyle,

    /// Mental health / ITS factors.
    mental_health: MentalHealth,

    /// Behavioral dispositions.
    disposition: Disposition,

    /// PPCT person characteristics.
    person_characteristics: PersonCharacteristics,

    /// Entity model configuration.
    config: EntityModelConfig,
}

impl IndividualState {
    /// Creates a new IndividualState with default components.
    ///
    #[must_use]
    pub fn new() -> Self {
        IndividualState {
            hexaco: Hexaco::default(),
            mood: Mood::default(),
            recent_moral_violation_flag: StateValue::new(0.0)
                .with_decay_half_life(Duration::hours(24)),
            needs: Needs::default(),
            social_cognition: SocialCognition::default(),
            attachment: AttachmentStyle::default(),
            mental_health: MentalHealth::default(),
            disposition: Disposition::default(),
            person_characteristics: PersonCharacteristics::default(),
            config: EntityModelConfig::default(),
        }
    }

    // Builder methods

    /// Sets the Hexaco personality.
    #[must_use]
    pub fn with_hexaco(mut self, hexaco: Hexaco) -> Self {
        self.hexaco = hexaco;
        self
    }

    /// Sets the Mood state.
    #[must_use]
    pub fn with_mood(mut self, mood: Mood) -> Self {
        self.mood = mood;
        self
    }

    /// Sets the Needs state.
    #[must_use]
    pub fn with_needs(mut self, needs: Needs) -> Self {
        self.needs = needs;
        self
    }

    /// Sets the SocialCognition state.
    #[must_use]
    pub fn with_social_cognition(mut self, social_cognition: SocialCognition) -> Self {
        self.social_cognition = social_cognition;
        self
    }

    /// Sets the AttachmentStyle state.
    #[must_use]
    pub fn with_attachment(mut self, attachment: AttachmentStyle) -> Self {
        self.attachment = attachment;
        self
    }

    /// Sets the MentalHealth state.
    #[must_use]
    pub fn with_mental_health(mut self, mental_health: MentalHealth) -> Self {
        self.mental_health = mental_health;
        self
    }

    /// Sets the Disposition state.
    #[must_use]
    pub fn with_disposition(mut self, disposition: Disposition) -> Self {
        self.disposition = disposition;
        self
    }

    /// Sets the PersonCharacteristics.
    #[must_use]
    pub fn with_person_characteristics(mut self, pc: PersonCharacteristics) -> Self {
        self.person_characteristics = pc;
        self
    }

    /// Sets the EntityModelConfig.
    #[must_use]
    pub fn with_config(mut self, config: EntityModelConfig) -> Self {
        self.config = config;
        self
    }

    // Accessors (immutable)

    /// Returns a reference to the Hexaco personality.
    #[must_use]
    pub fn hexaco(&self) -> &Hexaco {
        &self.hexaco
    }

    /// Returns a reference to the Mood state.
    #[must_use]
    pub fn mood(&self) -> &Mood {
        &self.mood
    }

    /// Returns the recent moral violation flag (0.0 to 1.0).
    #[must_use]
    pub fn recent_moral_violation_flag(&self) -> f32 {
        self.recent_moral_violation_flag.effective()
    }

    /// Returns a reference to the Needs state.
    #[must_use]
    pub fn needs(&self) -> &Needs {
        &self.needs
    }

    /// Returns a reference to the SocialCognition state.
    #[must_use]
    pub fn social_cognition(&self) -> &SocialCognition {
        &self.social_cognition
    }

    /// Returns a reference to the AttachmentStyle state.
    #[must_use]
    pub fn attachment(&self) -> &AttachmentStyle {
        &self.attachment
    }

    /// Returns a reference to the MentalHealth state.
    #[must_use]
    pub fn mental_health(&self) -> &MentalHealth {
        &self.mental_health
    }

    /// Returns a reference to the Disposition state.
    #[must_use]
    pub fn disposition(&self) -> &Disposition {
        &self.disposition
    }

    /// Returns a reference to the PersonCharacteristics.
    #[must_use]
    pub fn person_characteristics(&self) -> &PersonCharacteristics {
        &self.person_characteristics
    }

    /// Returns a reference to the EntityModelConfig.
    #[must_use]
    pub fn config(&self) -> &EntityModelConfig {
        &self.config
    }

    // Accessors (mutable)

    /// Returns a mutable reference to the Hexaco personality.
    pub fn hexaco_mut(&mut self) -> &mut Hexaco {
        &mut self.hexaco
    }

    /// Returns a mutable reference to the Mood state.
    pub fn mood_mut(&mut self) -> &mut Mood {
        &mut self.mood
    }

    /// Sets the recent moral violation flag (0.0 to 1.0).
    pub fn set_recent_moral_violation_flag(&mut self, value: f32) {
        self.recent_moral_violation_flag
            .set_delta(value.clamp(0.0, 1.0));
    }

    /// Returns the recent moral violation flag as a `StateValue` for crate-internal decay math.
    pub(crate) fn recent_moral_violation_flag_mut(&mut self) -> &mut StateValue {
        &mut self.recent_moral_violation_flag
    }

    /// Returns a mutable reference to the Needs state.
    pub fn needs_mut(&mut self) -> &mut Needs {
        &mut self.needs
    }

    /// Returns a mutable reference to the SocialCognition state.
    pub fn social_cognition_mut(&mut self) -> &mut SocialCognition {
        &mut self.social_cognition
    }

    /// Returns a mutable reference to the AttachmentStyle state.
    pub fn attachment_mut(&mut self) -> &mut AttachmentStyle {
        &mut self.attachment
    }

    /// Returns a mutable reference to the MentalHealth state.
    pub fn mental_health_mut(&mut self) -> &mut MentalHealth {
        &mut self.mental_health
    }

    /// Returns a mutable reference to the Disposition state.
    pub fn disposition_mut(&mut self) -> &mut Disposition {
        &mut self.disposition
    }

    /// Returns a mutable reference to the PersonCharacteristics.
    pub fn person_characteristics_mut(&mut self) -> &mut PersonCharacteristics {
        &mut self.person_characteristics
    }

    /// Returns a mutable reference to the EntityModelConfig.
    pub fn config_mut(&mut self) -> &mut EntityModelConfig {
        &mut self.config
    }

    // Unified operations

    /// Resets all deltas across all components.
    ///
    /// Note: Acquired Capability delta is not reset (permanent accumulation).
    pub fn reset_all_deltas(&mut self) {
        self.mood.reset_deltas();
        self.recent_moral_violation_flag.reset_delta();
        self.needs.reset_deltas();
        self.social_cognition.reset_deltas();
        self.attachment.reset_deltas();
        self.mental_health.reset_deltas();
        self.disposition.reset_deltas();
        self.person_characteristics.reset_deltas();
    }

    // ITS computation convenience methods

    /// Computes Thwarted Belongingness from current social cognition.
    #[must_use]
    pub fn compute_thwarted_belongingness(&self) -> f32 {
        self.mental_health
            .compute_thwarted_belongingness(&self.social_cognition)
    }

    /// Computes Perceived Burdensomeness from current social cognition.
    #[must_use]
    pub fn compute_perceived_burdensomeness(&self) -> f32 {
        self.mental_health
            .compute_perceived_burdensomeness(&self.social_cognition)
    }

    /// Computes suicidal desire from current state.
    #[must_use]
    pub fn compute_suicidal_desire(&self) -> f32 {
        self.mental_health
            .compute_suicidal_desire(&self.social_cognition)
    }

    /// Computes attempt risk from current state.
    #[must_use]
    pub fn compute_attempt_risk(&self) -> f32 {
        self.mental_health
            .compute_attempt_risk(&self.social_cognition)
    }

    /// Computes ITS convergence across TB, PB, and AC.
    #[must_use]
    pub fn its_convergence(&self) -> crate::state::ITSConvergence {
        self.mental_health.its_convergence(&self.social_cognition)
    }

    /// Computes categorical ITS risk level from current state.
    #[must_use]
    pub fn its_risk_level(&self) -> crate::state::ITSRiskLevel {
        self.mental_health.its_risk_level(&self.social_cognition)
    }
}

impl Default for IndividualState {
    fn default() -> Self {
        IndividualState::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::PersonalityProfile;

    #[test]
    fn individual_state_composes_all_components() {
        let state = IndividualState::new();

        // All components should be accessible
        let _ = state.hexaco();
        let _ = state.mood();
        let _ = state.recent_moral_violation_flag();
        let _ = state.needs();
        let _ = state.mental_health();
        let _ = state.disposition();
        let _ = state.person_characteristics();
        let _ = state.attachment();
        let _ = state.config();
    }

    #[test]
    fn new_creates_default_components() {
        let state = IndividualState::new();

        // Mood should be neutral
        assert!(state.mood().valence_effective().abs() < 0.1);

        // Moral violation flag should be clear
        assert!(state.recent_moral_violation_flag().abs() < f32::EPSILON);

        // Social cognition should be healthy
        assert!(state.social_cognition().loneliness_effective() < 0.5);

        // Mental health should be healthy
        assert!(state.mental_health().depression_effective() < 0.3);

        // Disposition should be healthy
        assert!(state.disposition().empathy_effective() > 0.5);

        // Attachment should be secure by default
        assert!(state.attachment().anxiety_effective() < 0.5);
        assert!(state.attachment().avoidance_effective() < 0.5);
    }

    #[test]
    fn builder_methods_set_components() {
        let hexaco = Hexaco::from_profile(PersonalityProfile::Leader);
        let mood = Mood::new().with_valence_base(0.5);

        let state = IndividualState::new()
            .with_hexaco(hexaco.clone())
            .with_mood(mood.clone());

        assert_eq!(state.hexaco(), &hexaco);
        assert_eq!(state.mood(), &mood);
    }

    #[test]
    fn builder_sets_social_cognition() {
        let social = SocialCognition::default();
        let state = IndividualState::new().with_social_cognition(social.clone());

        assert_eq!(state.social_cognition(), &social);
    }

    #[test]
    fn mutable_references_work() {
        let mut state = IndividualState::new();

        state.mood_mut().add_valence_delta(0.3);
        assert!((state.mood().valence_delta() - 0.3).abs() < f32::EPSILON);

        state.needs_mut().add_stress_delta(0.2);
        assert!((state.needs().stress().delta() - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn reset_all_deltas_clears_components() {
        let mut state = IndividualState::new();

        state.mood_mut().add_valence_delta(0.5);
        state.social_cognition_mut().add_loneliness_delta(0.3);
        state.disposition_mut().add_aggression_delta(0.2);
        state.attachment_mut().add_avoidance_delta(0.2);

        state.reset_all_deltas();

        assert!(state.mood().valence_delta().abs() < f32::EPSILON);
        assert!(state.social_cognition().loneliness().delta().abs() < f32::EPSILON);
        assert!(state.disposition().aggression().delta().abs() < f32::EPSILON);
        assert!(state.attachment().avoidance().delta().abs() < f32::EPSILON);
    }

    #[test]
    fn its_convenience_methods_work() {
        let mut state = IndividualState::new();

        // Set up high risk state
        state.social_cognition_mut().loneliness_mut().set_base(0.9);
        state
            .social_cognition_mut()
            .perceived_reciprocal_caring_mut()
            .set_base(0.1);
        state
            .social_cognition_mut()
            .perceived_liability_mut()
            .set_base(0.9);
        state.social_cognition_mut().self_hate_mut().set_base(0.9);
        state
            .mental_health_mut()
            .interpersonal_hopelessness_mut()
            .set_base(0.7);
        state
            .mental_health_mut()
            .acquired_capability_mut()
            .set_base(0.8);

        // Compute TB and PB
        let tb = state.compute_thwarted_belongingness();
        let pb = state.compute_perceived_burdensomeness();

        assert!(tb > 0.6);
        assert!(pb > 0.7);

        // Compute desire and risk
        let desire = state.compute_suicidal_desire();
        let risk = state.compute_attempt_risk();

        assert!(desire > 0.0);
        assert!(risk > 0.0);
    }

    #[test]
    fn its_convergence_and_risk_level_use_current_state() {
        let mut state = IndividualState::new();

        state.social_cognition_mut().loneliness_mut().set_base(0.9);
        state
            .social_cognition_mut()
            .perceived_reciprocal_caring_mut()
            .set_base(0.1);
        state
            .social_cognition_mut()
            .perceived_liability_mut()
            .set_base(0.9);
        state.social_cognition_mut().self_hate_mut().set_base(0.9);
        state
            .mental_health_mut()
            .interpersonal_hopelessness_mut()
            .set_base(0.7);
        state
            .mental_health_mut()
            .acquired_capability_mut()
            .set_base(0.8);

        let convergence = state.its_convergence();
        let risk_level = state.its_risk_level();

        assert!(convergence.all_factors_present);
        assert_eq!(risk_level, crate::state::ITSRiskLevel::HighestRisk);
    }

    #[test]
    fn default_is_new() {
        let state = IndividualState::default();
        assert!(state.social_cognition().loneliness_effective() < 0.5);
    }

    #[test]
    fn clone_and_equality() {
        let state1 = IndividualState::new();
        let state2 = state1.clone();
        assert_eq!(state1, state2);
    }

    #[test]
    fn debug_format() {
        let state = IndividualState::new();
        let debug = format!("{:?}", state);
        assert!(debug.contains("IndividualState"));
    }

    #[test]
    fn config_builder_and_accessor() {
        let config = EntityModelConfig::animal_simple();
        let state = IndividualState::new().with_config(config.clone());

        assert_eq!(state.config(), &config);
    }

    #[test]
    fn config_mutable() {
        let mut state = IndividualState::new();
        state.config_mut().set_mental_health_enabled(false);
        assert!(!state.config().mental_health_enabled());
    }

    #[test]
    fn all_builder_methods() {
        let hexaco = Hexaco::default();
        let mood = Mood::default();
        let needs = Needs::default();
        let mental_health = MentalHealth::default();
        let disposition = Disposition::default();
        let pc = PersonCharacteristics::default();
        let attachment = AttachmentStyle::default();
        let config = EntityModelConfig::default();

        let state = IndividualState::new()
            .with_hexaco(hexaco.clone())
            .with_mood(mood.clone())
            .with_needs(needs.clone())
            .with_mental_health(mental_health.clone())
            .with_disposition(disposition.clone())
            .with_person_characteristics(pc.clone())
            .with_attachment(attachment.clone())
            .with_config(config.clone());

        assert_eq!(state.hexaco(), &hexaco);
        assert_eq!(state.mood(), &mood);
        assert_eq!(state.needs(), &needs);
        assert_eq!(state.mental_health(), &mental_health);
        assert_eq!(state.disposition(), &disposition);
        assert_eq!(state.person_characteristics(), &pc);
        assert_eq!(state.attachment(), &attachment);
        assert_eq!(state.config(), &config);
    }

    #[test]
    fn all_mutable_refs() {
        let mut state = IndividualState::new();

        state.hexaco_mut().set_openness(0.5);
        state.disposition_mut().add_empathy_delta(0.1);
        state
            .person_characteristics_mut()
            .social_capital_mut()
            .add_delta(0.2);
        state.attachment_mut().add_anxiety_delta(0.1);

        assert!((state.hexaco().openness() - 0.5).abs() < f32::EPSILON);
        assert!((state.disposition().empathy().delta() - 0.1).abs() < f32::EPSILON);
        assert!(
            (state.person_characteristics().social_capital().delta() - 0.2).abs() < f32::EPSILON
        );
        assert!((state.attachment().anxiety().delta() - 0.1).abs() < f32::EPSILON);
    }

    #[test]
    fn recent_moral_violation_flag_clamps_bounds() {
        let mut state = IndividualState::new();
        state.set_recent_moral_violation_flag(1.5);
        assert!((state.recent_moral_violation_flag() - 1.0).abs() < f32::EPSILON);

        state.set_recent_moral_violation_flag(-0.5);
        assert!((state.recent_moral_violation_flag() - 0.0).abs() < f32::EPSILON);
    }

    /// Moved from tests/integration/state/individual_state.rs (mechanical).
    #[test]
    fn individual_state_builder_pattern_composes_components() {
        let hexaco = Hexaco::from_profile(PersonalityProfile::Leader);
        let mood = Mood::new().with_valence_base(0.7).with_arousal_base(0.6);
        let needs = Needs::new().with_fatigue_base(0.4).with_stress_base(0.5);
        let mental_health = MentalHealth::new()
            .with_depression_base(0.2)
            .with_self_worth_base(0.8);
        let disposition = Disposition::new()
            .with_aggression_base(0.1)
            .with_empathy_base(0.9);
        let person_characteristics = PersonCharacteristics::new()
            .with_social_capital_base(0.7)
            .with_material_security_base(0.8);
        let config = EntityModelConfig::animal_simple();

        let state = IndividualState::new()
            .with_hexaco(hexaco.clone())
            .with_mood(mood.clone())
            .with_needs(needs.clone())
            .with_mental_health(mental_health.clone())
            .with_disposition(disposition.clone())
            .with_person_characteristics(person_characteristics.clone())
            .with_config(config.clone());

        assert_eq!(state.hexaco(), &hexaco, "Hexaco should match the set value");
        assert_eq!(state.mood(), &mood, "Mood should match the set value");
        assert_eq!(state.needs(), &needs, "Needs should match the set value");
        assert_eq!(
            state.mental_health(),
            &mental_health,
            "MentalHealth should match the set value"
        );
        assert_eq!(
            state.disposition(),
            &disposition,
            "Disposition should match the set value"
        );
        assert_eq!(
            state.person_characteristics(),
            &person_characteristics,
            "PersonCharacteristics should match the set value"
        );
        assert_eq!(
            state.config(),
            &config,
            "EntityModelConfig should match the set value"
        );

        // Leader profile has high extraversion (0.8 in 0-1 scale = 0.6 in -1 to 1 scale)
        assert!(
            state.hexaco().extraversion() > 0.5,
            "Leader profile should have high extraversion"
        );
        assert!(
            (state.mood().valence_base() - 0.7).abs() < f32::EPSILON,
            "Mood valence base should be 0.7"
        );
        assert!(
            (state.needs().fatigue_base() - 0.4).abs() < f32::EPSILON,
            "Needs fatigue base should be 0.4"
        );
        assert!(
            (state.mental_health().depression().base() - 0.2).abs() < f32::EPSILON,
            "MentalHealth depression base should be 0.2"
        );
        assert!(
            (state.disposition().empathy().base() - 0.9).abs() < f32::EPSILON,
            "Disposition empathy base should be 0.9"
        );
        assert!(
            (state.person_characteristics().social_capital().base() - 0.7).abs() < f32::EPSILON,
            "PersonCharacteristics social_capital base should be 0.7"
        );

        let state_reversed = IndividualState::new()
            .with_config(config.clone())
            .with_person_characteristics(person_characteristics.clone())
            .with_disposition(disposition.clone())
            .with_mental_health(mental_health.clone())
            .with_needs(needs.clone())
            .with_mood(mood.clone())
            .with_hexaco(hexaco.clone());

        assert_eq!(
            state, state_reversed,
            "Builder order should not affect final state"
        );

        let mut mutable_state = IndividualState::new()
            .with_hexaco(hexaco.clone())
            .with_mood(mood.clone())
            .with_needs(needs.clone());

        mutable_state.mood_mut().add_valence_delta(0.2);

        assert!(
            (mutable_state.mood().valence_delta() - 0.2).abs() < f32::EPSILON,
            "Mood valence delta should be 0.2"
        );
        assert_eq!(
            mutable_state.hexaco(),
            &hexaco,
            "Hexaco should be unchanged after mood modification"
        );
        assert!(
            mutable_state.needs().fatigue().delta().abs() < f32::EPSILON,
            "Needs fatigue delta should be unchanged"
        );
    }
}
