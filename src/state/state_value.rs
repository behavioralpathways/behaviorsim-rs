//! StateValue implementation for psychological state dimensions.
//!
//! StateValue represents a single psychological dimension with:
//! - A stable base value (personality/trait)
//! - A delta value (current deviation from events)
//! - An optional decay half-life (how quickly delta returns to zero)
//! - Optional bounds (min/max for the effective value)

use crate::enums::Species;
use crate::types::Duration;
use serde::{Deserialize, Serialize};

/// Chronic deltas decay more slowly than acute deltas.
const CHRONIC_HALF_LIFE_MULTIPLIER: u64 = 4;

/// A species' psychological clock (owner Q1): every decay runs on
/// `elapsed × Species::time_scale()` (80 / lifespan in years; exactly 1.0 for
/// humans), so a dog's deltas halve in `half_life / time_scale` of real time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SpeciesClock {
    time_scale: f64,
}

impl SpeciesClock {
    /// The clock of `species` (the one source of the time scale).
    #[must_use]
    pub(crate) fn of(species: &Species) -> Self {
        SpeciesClock {
            time_scale: f64::from(species.time_scale()),
        }
    }

    /// Real elapsed time as the species experiences it, in the unit given.
    /// The one place decay time is scaled.
    #[must_use]
    pub(crate) fn elapsed(self, real_elapsed: f64) -> f64 {
        real_elapsed * self.time_scale
    }

    /// Real time the species takes to live through `experienced` (the inverse
    /// of [`elapsed`](Self::elapsed)), to the second.
    #[must_use]
    pub(crate) fn real_time_for(self, experienced: Duration) -> Duration {
        let real_seconds = self.real_elapsed(experienced.as_seconds() as f64);
        Duration::seconds(real_seconds.round() as u64)
    }

    /// [`real_time_for`](Self::real_time_for) in any unit, unrounded.
    #[must_use]
    pub(crate) fn real_elapsed(self, experienced: f64) -> f64 {
        experienced / self.time_scale
    }
}

/// Fraction of a delta left after `elapsed_seconds`: `0.5^(elapsed / half_life)`.
///
/// The one decay formula used by forward decay and by `state_at` superposition.
/// Negative `elapsed_seconds` gives growth (exact reversal of decay).
#[must_use]
pub(crate) fn half_life_decay_factor(elapsed_seconds: f64, half_life: Duration) -> f64 {
    0.5_f64.powf(elapsed_seconds / half_life.as_seconds() as f64)
}

/// A psychological state value with base, delta, and decay behavior.
///
/// The effective value is `base + delta`, clamped to bounds if set.
/// Delta decays toward zero over time based on the half-life.
///
/// The decay half-life is stored in raw form (species-agnostic).
/// Time scaling is applied at processing time, not at construction.
///
/// A `None` value for `decay_half_life` means the delta never decays.
/// This is used for dimensions like Acquired Capability that are
/// trait-like and accumulate over time without returning to baseline.
///
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateValue {
    /// The stable baseline value (personality/trait).
    base: f32,

    /// Current deviation from base (acute events).
    delta: f32,

    /// Persistent deviation from base (chronic patterns).
    chronic_delta: f32,

    /// Half-life for delta decay (raw, not scaled).
    /// None means no decay - delta is permanent.
    decay_half_life: Option<Duration>,

    /// Minimum bound for effective value.
    min_bound: f32,

    /// Maximum bound for effective value.
    max_bound: f32,
}

impl StateValue {
    /// Creates a new StateValue with the specified base value.
    ///
    /// Default bounds are 0.0 to 1.0, and default decay half-life is 7 days.
    ///
    /// # Arguments
    ///
    /// * `base` - The stable baseline value
    ///
    #[must_use]
    pub fn new(base: f32) -> Self {
        StateValue {
            base,
            delta: 0.0,
            chronic_delta: 0.0,
            decay_half_life: Some(Duration::days(7)),
            min_bound: 0.0,
            max_bound: 1.0,
        }
    }

    /// Creates a new StateValue that never decays.
    ///
    /// This is used for trait-like dimensions such as Acquired Capability
    /// that accumulate over time and do not return to baseline.
    ///
    /// # Arguments
    ///
    /// * `base` - The stable baseline value
    ///
    #[must_use]
    pub fn new_no_decay(base: f32) -> Self {
        StateValue {
            base,
            delta: 0.0,
            chronic_delta: 0.0,
            decay_half_life: None,
            min_bound: 0.0,
            max_bound: 1.0,
        }
    }

    /// Sets the bounds for the effective value.
    ///
    /// The effective value will be clamped to these bounds.
    ///
    /// # Arguments
    ///
    /// * `min` - Minimum allowed value
    /// * `max` - Maximum allowed value
    ///
    #[must_use]
    pub fn with_bounds(mut self, min: f32, max: f32) -> Self {
        self.min_bound = min;
        self.max_bound = max;
        self
    }

    /// Sets the bounds for the effective value.
    ///
    /// If min > max, the values are swapped.
    pub fn set_bounds(&mut self, min: f32, max: f32) {
        if min <= max {
            self.min_bound = min;
            self.max_bound = max;
        } else {
            self.min_bound = max;
            self.max_bound = min;
        }
    }

    /// Sets the decay half-life for delta.
    ///
    /// This is the raw half-life, not scaled by species time scale.
    /// Time scaling is applied at processing time.
    ///
    /// # Arguments
    ///
    /// * `half_life` - The duration for delta to decay by half
    ///
    #[must_use]
    pub fn with_decay_half_life(mut self, half_life: Duration) -> Self {
        self.decay_half_life = Some(half_life);
        self
    }

    /// Updates the decay half-life for delta.
    ///
    /// This overrides any existing half-life value.
    pub fn set_decay_half_life(&mut self, half_life: Duration) {
        self.decay_half_life = Some(half_life);
    }

    /// Removes the decay half-life, making this value never decay.
    ///
    /// This is equivalent to creating with `new_no_decay()` but can be
    /// used to convert an existing StateValue to non-decaying.
    ///
    #[must_use]
    pub fn with_no_decay(mut self) -> Self {
        self.decay_half_life = None;
        self
    }

    /// Sets the initial delta value.
    ///
    /// # Arguments
    ///
    /// * `delta` - The initial delta value
    ///
    #[must_use]
    pub fn with_delta(mut self, delta: f32) -> Self {
        self.delta = delta;
        self.chronic_delta = 0.0;
        self
    }

    /// Returns the base value.
    #[must_use]
    pub fn base(&self) -> f32 {
        self.base
    }

    /// Returns the current delta value (acute + chronic).
    #[must_use]
    pub fn delta(&self) -> f32 {
        self.delta + self.chronic_delta
    }

    /// Returns the decay half-life, or None if this value never decays.
    #[must_use]
    pub fn decay_half_life(&self) -> Option<Duration> {
        self.decay_half_life
    }

    /// Returns true if this value decays over time.
    #[must_use]
    pub fn decays(&self) -> bool {
        self.decay_half_life.is_some()
    }

    /// Returns the effective value (base + delta), clamped to bounds.
    ///
    #[must_use]
    pub fn effective(&self) -> f32 {
        let total_delta = self.delta + self.chronic_delta;
        (self.base + total_delta).clamp(self.min_bound, self.max_bound)
    }

    /// Returns the raw (unclamped) effective value.
    ///
    /// This is useful for checking if the value would exceed bounds.
    #[must_use]
    pub fn effective_raw(&self) -> f32 {
        self.base + self.delta + self.chronic_delta
    }

    /// Sets the base value.
    ///
    /// This is typically only done at entity creation.
    pub fn set_base(&mut self, base: f32) {
        self.base = base;
    }

    /// Shifts the base value by adding an amount.
    ///
    /// This is used for permanent changes from events (e.g., trauma
    /// permanently shifting baseline affect).
    ///
    /// # Arguments
    ///
    /// * `amount` - The amount to add to the base (can be negative)
    pub fn shift_base(&mut self, amount: f32) {
        self.base += amount;
    }

    /// Returns the chronic delta value.
    #[must_use]
    pub fn chronic_delta(&self) -> f32 {
        self.chronic_delta
    }

    /// Adds to the delta value.
    ///
    /// Delta accumulates from acute events.
    ///
    /// # Arguments
    ///
    /// * `amount` - The amount to add to delta (can be negative)
    ///
    pub fn add_delta(&mut self, amount: f32) {
        self.delta += amount;
    }

    /// Adds to the chronic delta value.
    ///
    /// Chronic deltas decay more slowly than acute deltas.
    pub fn add_chronic_delta(&mut self, amount: f32) {
        self.chronic_delta += amount;
    }

    /// Sets the delta value directly.
    ///
    /// Use `add_delta` for accumulating changes from events.
    pub fn set_delta(&mut self, delta: f32) {
        self.delta = delta;
        self.chronic_delta = 0.0;
    }

    /// Returns the acute part of delta (excludes the chronic part).
    #[must_use]
    pub(crate) fn acute_delta(&self) -> f32 {
        self.delta
    }

    /// Half-life of the chronic part: the acute half-life times the chronic multiplier.
    #[must_use]
    pub(crate) fn chronic_decay_half_life(&self) -> Option<Duration> {
        self.decay_half_life
            .map(|half_life| half_life * CHRONIC_HALF_LIFE_MULTIPLIER)
    }

    /// Lower bound applied to the effective value.
    #[must_use]
    pub(crate) fn min_bound(&self) -> f32 {
        self.min_bound
    }

    /// Upper bound applied to the effective value.
    #[must_use]
    pub(crate) fn max_bound(&self) -> f32 {
        self.max_bound
    }

    /// Replaces both delta buckets without touching base or bounds.
    pub(crate) fn set_acute_and_chronic_deltas(&mut self, acute: f32, chronic: f32) {
        self.delta = acute;
        self.chronic_delta = chronic;
    }

    /// Resets delta to zero.
    pub fn reset_delta(&mut self) {
        self.delta = 0.0;
        self.chronic_delta = 0.0;
    }
}

impl Default for StateValue {
    fn default() -> Self {
        StateValue::new(0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_returns_base_plus_delta() {
        let value = StateValue::new(0.5).with_delta(0.3);
        let effective = value.effective();
        assert!((effective - 0.8).abs() < f32::EPSILON);
    }

    #[test]
    fn current_clamps_to_max() {
        let value = StateValue::new(0.8).with_delta(0.5);
        let effective = value.effective();
        assert!((effective - 1.0).abs() < f32::EPSILON);

        // Check raw value isn't clamped
        assert!((value.effective_raw() - 1.3).abs() < f32::EPSILON);
    }

    #[test]
    fn current_clamps_to_min() {
        let value = StateValue::new(0.2).with_delta(-0.5);
        let effective = value.effective();
        assert!(effective.abs() < f32::EPSILON);
    }

    #[test]
    fn add_delta_accumulates() {
        let mut value = StateValue::new(0.5);

        value.add_delta(0.1);
        assert!((value.delta() - 0.1).abs() < f32::EPSILON);

        value.add_delta(0.2);
        assert!((value.delta() - 0.3).abs() < f32::EPSILON);

        value.add_delta(-0.1);
        assert!((value.delta() - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn add_chronic_delta_accumulates() {
        let mut value = StateValue::new(0.5);
        value.add_chronic_delta(0.3);
        assert!((value.delta() - 0.3).abs() < f32::EPSILON);

        value.add_chronic_delta(0.2);
        assert!((value.delta() - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn state_value_decay_is_species_independent() {
        // This test verifies that StateValue stores raw half-life
        // and does NOT apply time scaling internally.

        let value1 = StateValue::new(0.5)
            .with_delta(0.4)
            .with_decay_half_life(Duration::days(3));

        let value2 = StateValue::new(0.5)
            .with_delta(0.4)
            .with_decay_half_life(Duration::days(3));

        // Both should have the same decay half-life, regardless of
        // what species they might belong to. Time scaling is applied
        // at processing time, not at StateValue level.
        assert_eq!(value1.decay_half_life(), value2.decay_half_life());

        // The half-life stored is raw days, not scaled
        assert_eq!(value1.decay_half_life().unwrap().as_days(), 3);
    }

    #[test]
    fn reset_delta() {
        let mut value = StateValue::new(0.5).with_delta(0.4);
        value.reset_delta();
        assert!(value.delta().abs() < f32::EPSILON);
    }

    #[test]
    fn set_base() {
        let mut value = StateValue::new(0.5);
        value.set_base(0.7);
        assert!((value.base() - 0.7).abs() < f32::EPSILON);
    }

    #[test]
    fn custom_bounds() {
        let value = StateValue::new(0.0).with_bounds(-1.0, 1.0).with_delta(0.5);

        assert!((value.effective() - 0.5).abs() < f32::EPSILON);

        let negative = StateValue::new(0.0).with_bounds(-1.0, 1.0).with_delta(-0.5);

        assert!((negative.effective() - (-0.5)).abs() < f32::EPSILON);
    }

    #[test]
    fn set_bounds_updates_limits() {
        let mut value = StateValue::new(0.0).with_bounds(-1.0, 1.0).with_delta(2.0);
        assert!((value.effective() - 1.0).abs() < f32::EPSILON);

        value.set_bounds(-0.2, 0.2);
        assert!((value.effective() - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn set_bounds_swaps_when_min_exceeds_max() {
        let mut value = StateValue::new(0.0).with_delta(0.5);
        value.set_bounds(0.3, -0.3);
        assert!((value.effective() - 0.3).abs() < f32::EPSILON);
    }

    #[test]
    fn default_state_value() {
        let value = StateValue::default();
        assert!((value.base() - 0.5).abs() < f32::EPSILON);
        assert!(value.delta().abs() < f32::EPSILON);
    }

    #[test]
    fn clone_and_equality() {
        let value1 = StateValue::new(0.5).with_delta(0.2);
        let value2 = value1.clone();
        assert_eq!(value1, value2);
    }

    #[test]
    fn set_delta_directly() {
        let mut value = StateValue::new(0.5);
        value.set_delta(0.3);
        assert!((value.delta() - 0.3).abs() < f32::EPSILON);

        value.set_delta(-0.2);
        assert!((value.delta() - (-0.2)).abs() < f32::EPSILON);
    }

    #[test]
    fn effective_raw_not_clamped() {
        let value = StateValue::new(0.9).with_delta(0.5);
        // Effective should be clamped to 1.0
        assert!((value.effective() - 1.0).abs() < f32::EPSILON);
        // Raw should not be clamped
        assert!((value.effective_raw() - 1.4).abs() < f32::EPSILON);
    }

    #[test]
    fn decay_half_life_accessor() {
        let value = StateValue::new(0.5).with_decay_half_life(Duration::days(5));
        assert_eq!(value.decay_half_life().unwrap().as_days(), 5);
    }

    #[test]
    fn with_no_decay_removes_half_life() {
        let value = StateValue::new(0.5)
            .with_decay_half_life(Duration::days(7))
            .with_no_decay();

        assert!(value.decay_half_life().is_none());
        assert!(!value.decays());
    }

    #[test]
    fn decays_returns_true_for_decaying_value() {
        let value = StateValue::new(0.5);
        assert!(value.decays());
        assert!(value.decay_half_life().is_some());
    }

    #[test]
    fn negative_delta() {
        let value = StateValue::new(0.5).with_delta(-0.2);
        assert!((value.effective() - 0.3).abs() < f32::EPSILON);
    }

    #[test]
    fn debug_format() {
        let value = StateValue::new(0.5);
        let debug = format!("{:?}", value);
        assert!(debug.contains("StateValue"));
    }

    #[test]
    fn base_accessor() {
        let value = StateValue::new(0.7);
        assert!((value.base() - 0.7).abs() < f32::EPSILON);
    }

    #[test]
    fn set_decay_half_life() {
        let mut value = StateValue::new_no_decay(0.5);
        assert!(value.decay_half_life().is_none());

        value.set_decay_half_life(Duration::days(5));
        assert_eq!(value.decay_half_life().unwrap().as_days(), 5);
        assert!(value.decays());
    }

    #[test]
    fn species_clock_scales_elapsed_time_by_species_time_scale() {
        let human = SpeciesClock::of(&Species::Human);
        let dog = SpeciesClock::of(&Species::Dog);
        assert!((human.elapsed(3600.0) - 3600.0).abs() < f64::EPSILON);
        let dog_scale = f64::from(Species::Dog.time_scale());
        assert!((dog.elapsed(3600.0) - 3600.0 * dog_scale).abs() < 1e-9);
        assert_eq!(
            human.real_time_for(Duration::hours(12)),
            Duration::hours(12)
        );
        let dog_real = dog.real_time_for(Duration::hours(12)).as_seconds() as f64;
        assert!((dog_real - 43_200.0 / dog_scale).abs() <= 0.5);
    }

}
