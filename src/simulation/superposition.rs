//! Superposition of declared events and the anchor residual on calendar time.
//!
//! For each `StateValue` and each delta bucket (acute, chronic):
//!
//! ```text
//! events_term(t)   = Σ over declared events with t_e <= t of amount_e × 0.5^((t − t_e) / h)
//! residual         = anchor_delta − events_term(anchor) − other_terms(anchor)
//! delta(t)         = residual × residual_factor(t) + events_term(t) + other_terms(t)
//! base(t)          = anchor_base − permanent_term(anchor) + permanent_term(t)
//! ```
//!
//! `other_terms` are the context and memory-priming terms (acute bucket only),
//! computed on the segment grid by `segment_walk`.
//!
//! The chronic bucket uses its own half-life (acute half-life × 4). Forward,
//! the residual decays. Backward, it is reversed exactly for up to three of its
//! half-lives, then fades out. All sums run in `f64` and are cast to `f32` once.

use crate::enums::{HexacoPath, StatePath};
use crate::event::{AppliedDeltas, EventImpact};
use crate::processor::InterpretedEvent;
use crate::simulation::RegressionQuality;
use crate::state::{
    half_life_decay_factor, IndividualState, SpeciesClock, StateValue, StateValueDimension,
    ALL_STATE_VALUE_DIMENSIONS,
};
use crate::types::{Duration, Timestamp};
use std::collections::BTreeMap;

/// Backward spans up to this many half-lives reverse the residual exactly.
const EXACT_RESIDUAL_REVERSAL_HALF_LIVES: f64 = 3.0;

/// Residuals at or below this size never make a dimension `Approximate`.
const NEGLIGIBLE_RESIDUAL: f64 = 1e-3;

/// Buckets whose half-life is this long in real time (half-life ÷ species time
/// scale) never grow their residual backward (factor capped at 1).
const RESIDUAL_HOLD_HALF_LIFE: Duration = Duration::days(365);

/// Only dimensions whose half-life is at least this long in real time
/// (half-life ÷ species time scale), or that have none, count toward overall quality.
const OVERALL_QUALITY_MIN_HALF_LIFE: Duration = Duration::days(1);

/// What one declared event adds to each dimension, already scaled by its
/// developmental and trust factors.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DeclaredEventEffect {
    pub(crate) timestamp: Timestamp,
    pub(crate) deltas: AppliedDeltas,
}

impl DeclaredEventEffect {
    pub(crate) fn from_interpreted(timestamp: Timestamp, interpreted: &InterpretedEvent) -> Self {
        DeclaredEventEffect {
            timestamp,
            deltas: interpreted.spec_deltas.unwrap_or_default(),
        }
    }
}

/// Which delta bucket of an event feeds a projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeltaBucket {
    Acute,
    Chronic,
}

impl DeltaBucket {
    const BOTH: [DeltaBucket; 2] = [DeltaBucket::Acute, DeltaBucket::Chronic];

    fn impact(self, deltas: &AppliedDeltas) -> &EventImpact {
        match self {
            DeltaBucket::Acute => &deltas.acute,
            DeltaBucket::Chronic => &deltas.chronic,
        }
    }

    fn anchor_delta(self, value: &StateValue) -> f32 {
        match self {
            DeltaBucket::Acute => value.acute_delta(),
            DeltaBucket::Chronic => value.chronic_delta(),
        }
    }

    /// The bucket's own half-life: acute `h`, chronic `4h`.
    pub(crate) fn half_life(self, value: &StateValue) -> Option<Duration> {
        match self {
            DeltaBucket::Acute => usable_half_life(value.decay_half_life()),
            DeltaBucket::Chronic => usable_half_life(value.chronic_decay_half_life()),
        }
    }
}

/// The state at a query time plus how trustworthy each dimension is.
pub(crate) struct StateProjection {
    pub(crate) state: IndividualState,
    pub(crate) quality: QualityReport,
}

/// Overall and per-dimension regression quality for one query.
pub(crate) struct QualityReport {
    pub(crate) overall: RegressionQuality,
    pub(crate) by_dimension: BTreeMap<StatePath, RegressionQuality>,
}

impl QualityReport {
    fn exact_with_no_dimensions() -> Self {
        QualityReport {
            overall: RegressionQuality::Exact,
            by_dimension: BTreeMap::new(),
        }
    }

    /// Marks dimensions `Approximate` (context- or priming-touched dimensions
    /// before the context start); each lowers the overall flag only if it counts overall.
    pub(crate) fn mark_approximate(
        &mut self,
        anchor_state: &IndividualState,
        paths: &[StatePath],
        clock: SpeciesClock,
    ) {
        let mut scratch = anchor_state.clone();
        let dimensions = ALL_STATE_VALUE_DIMENSIONS.iter().filter(|dimension| {
            dimension
                .state_path
                .is_some_and(|path| paths.contains(&path))
        });
        for dimension in dimensions {
            let counts_overall =
                counts_toward_overall_quality((dimension.state_value_mut)(&mut scratch), clock);
            self.record(dimension, RegressionQuality::Approximate, counts_overall);
        }
    }

    /// Records every HEXACO trait: `Approximate` when a declared formative
    /// shift was undone to reach the query (decision 5), else `Exact`. Traits
    /// have no half-life, so an undone trait lowers the overall flag.
    pub(crate) fn record_traits(&mut self, undone_traits: &[HexacoPath]) {
        for trait_path in HexacoPath::all() {
            let quality = quality_from_flag(undone_traits.contains(&trait_path));
            if quality.is_approximate() {
                self.overall = RegressionQuality::Approximate;
            }
            self.by_dimension
                .insert(StatePath::Hexaco(trait_path), quality);
        }
    }

    /// Records one dimension; it lowers the overall flag only if it counts overall.
    fn record(
        &mut self,
        dimension: &StateValueDimension,
        quality: RegressionQuality,
        counts_overall: bool,
    ) {
        if quality.is_approximate() && counts_overall {
            self.overall = RegressionQuality::Approximate;
        }
        if let Some(path) = dimension.state_path {
            self.by_dimension.insert(path, quality);
        }
    }
}

/// Declared events split around the event being scaled (decision T1′).
#[derive(Clone, Copy)]
pub(crate) struct DeclaredEventsAroundEvent<'e> {
    /// Events before this one, at full strength.
    pub(crate) reached: &'e [DeclaredEventEffect],
    /// This event and later ones, at developmental strength.
    pub(crate) not_reached: &'e [DeclaredEventEffect],
}

/// Context and memory-priming terms of every `StateValue` (acute bucket), in
/// `ALL_STATE_VALUE_DIMENSIONS` order, at the anchor and at the query time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NonEventTerms {
    pub(crate) at_anchor: [f64; ALL_STATE_VALUE_DIMENSIONS.len()],
    pub(crate) at_query: [f64; ALL_STATE_VALUE_DIMENSIONS.len()],
}

impl NonEventTerms {
    /// No context or priming anywhere (events and residual only).
    pub(crate) const NONE: NonEventTerms = NonEventTerms {
        at_anchor: [0.0; ALL_STATE_VALUE_DIMENSIONS.len()],
        at_query: [0.0; ALL_STATE_VALUE_DIMENSIONS.len()],
    };
}

/// Seconds from `origin` to `at`; negative when `at` is earlier.
pub(crate) fn signed_seconds_between(origin: Timestamp, at: Timestamp) -> f64 {
    at.signed_seconds_since(origin) as f64
}

/// A zero half-life means "never decays", the same as `StateValue::apply_decay`.
pub(crate) fn usable_half_life(half_life: Option<Duration>) -> Option<Duration> {
    half_life.filter(|half_life| !half_life.is_zero())
}

pub(crate) fn decay_factor_or_hold(elapsed_seconds: f64, half_life: Option<Duration>) -> f64 {
    half_life.map_or(1.0, |half_life| {
        half_life_decay_factor(elapsed_seconds, half_life)
    })
}

/// Residual multiplier for a backward span (seconds, positive).
///
/// Exact reversal (`2^(s/h)`) up to three half-lives, then `8 × 0.5^((s − 3h)/h)`.
/// When `held` (a year-scale half-life) the factor never exceeds 1.
#[must_use]
pub(crate) fn backward_residual_factor(span_seconds: f64, half_life: Duration, held: bool) -> f64 {
    let exact_limit = EXACT_RESIDUAL_REVERSAL_HALF_LIVES * half_life.as_seconds() as f64;
    let factor = if span_seconds <= exact_limit {
        half_life_decay_factor(-span_seconds, half_life)
    } else {
        8.0 * half_life_decay_factor(span_seconds - exact_limit, half_life)
    };
    if held {
        factor.min(1.0)
    } else {
        factor
    }
}

/// Residual multiplier for a signed span (query minus anchor, seconds).
fn residual_factor(signed_span_seconds: f64, decay: BucketDecay) -> f64 {
    match decay.half_life {
        None => 1.0,
        Some(half_life) if signed_span_seconds >= 0.0 => {
            half_life_decay_factor(signed_span_seconds, half_life)
        }
        Some(half_life) => {
            backward_residual_factor(-signed_span_seconds, half_life, decay.holds_residual())
        }
    }
}

fn residual_is_approximate(signed_span_seconds: f64, decay: BucketDecay, residual: f64) -> bool {
    if signed_span_seconds >= 0.0 || residual.abs() <= NEGLIGIBLE_RESIDUAL {
        return false;
    }
    match decay.half_life {
        Some(half_life) if !decay.holds_residual() => {
            -signed_span_seconds
                > EXACT_RESIDUAL_REVERSAL_HALF_LIVES * half_life.as_seconds() as f64
        }
        _ => true,
    }
}

/// Σ amount × 0.5^((at − t_e)/h) over effects at or before `at`, on the species clock.
pub(crate) fn events_term(
    effects: &[DeclaredEventEffect],
    dimension: &StateValueDimension,
    bucket: DeltaBucket,
    at: Timestamp,
    decay: BucketDecay,
) -> f64 {
    effects
        .iter()
        .filter(|effect| effect.timestamp <= at)
        .map(|effect| {
            let amount = f64::from((dimension.event_amount)(bucket.impact(&effect.deltas)));
            amount_left_at(amount, effect.timestamp, at, decay)
        })
        .sum()
}

/// `amount` decayed from `since` to `at` (not before `since`). Most events
/// leave most dimensions alone: 0 × a decay factor in [0, 1] is that same 0
/// (sign kept), so the factor is skipped.
fn amount_left_at(amount: f64, since: Timestamp, at: Timestamp, decay: BucketDecay) -> f64 {
    if amount == 0.0 {
        return amount;
    }
    let elapsed = decay.clock.elapsed(signed_seconds_between(since, at));
    amount * decay_factor_or_hold(elapsed, decay.half_life)
}

/// A bucket's half-life and the species clock it decays on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BucketDecay {
    pub(crate) half_life: Option<Duration>,
    pub(crate) clock: SpeciesClock,
}

impl BucketDecay {
    /// Year-scale in real time: the residual is held, not grown, backward.
    fn holds_residual(self) -> bool {
        self.half_life
            .is_some_and(|half_life| self.clock.real_time_for(half_life) >= RESIDUAL_HOLD_HALF_LIFE)
    }
}

/// Σ permanent amounts over effects at or before `at`.
fn permanent_term(
    effects: &[DeclaredEventEffect],
    dimension: &StateValueDimension,
    at: Timestamp,
) -> f64 {
    effects
        .iter()
        .filter(|effect| effect.timestamp <= at)
        .map(|effect| f64::from((dimension.event_amount)(&effect.deltas.permanent)))
        .sum()
}

/// Time frame of one projection: the anchor, the query time and the species clock.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ProjectionTimes {
    pub(crate) anchor: Timestamp,
    pub(crate) at: Timestamp,
    pub(crate) clock: SpeciesClock,
}

impl ProjectionTimes {
    /// Query minus anchor on the species clock (seconds; negative backward).
    fn signed_span_seconds(self) -> f64 {
        self.clock
            .elapsed(signed_seconds_between(self.anchor, self.at))
    }

    pub(crate) fn decay(self, half_life: Option<Duration>) -> BucketDecay {
        BucketDecay {
            half_life,
            clock: self.clock,
        }
    }
}

/// Context and priming terms of one bucket at the anchor and at the query time.
#[derive(Debug, Clone, Copy)]
struct OtherTerms {
    at_anchor: f64,
    at_query: f64,
}

impl OtherTerms {
    const NONE: OtherTerms = OtherTerms {
        at_anchor: 0.0,
        at_query: 0.0,
    };

    fn of(terms: &NonEventTerms, index: usize) -> Self {
        OtherTerms {
            at_anchor: terms.at_anchor[index],
            at_query: terms.at_query[index],
        }
    }
}

/// What one dimension is projected from: its table entry, the declared
/// effects and the anchor and query times.
#[derive(Clone, Copy)]
struct DimensionProjection<'p> {
    dimension: &'p StateValueDimension,
    effects: &'p [DeclaredEventEffect],
    times: ProjectionTimes,
}

impl<'p> DimensionProjection<'p> {
    fn new(
        dimension: &'p StateValueDimension,
        effects: &'p [DeclaredEventEffect],
        times: ProjectionTimes,
    ) -> Self {
        DimensionProjection {
            dimension,
            effects,
            times,
        }
    }

    /// Projects one delta bucket; returns the value and whether it is `Approximate`.
    fn bucket(&self, value: &StateValue, bucket: DeltaBucket, other: OtherTerms) -> (f64, bool) {
        let half_life = bucket.half_life(value);
        let decay = self.times.decay(half_life);
        let events_at = |at| events_term(self.effects, self.dimension, bucket, at, decay);
        let residual =
            f64::from(bucket.anchor_delta(value)) - events_at(self.times.anchor) - other.at_anchor;
        let span = self.times.signed_span_seconds();
        let projected =
            residual * residual_factor(span, decay) + events_at(self.times.at) + other.at_query;
        (projected, residual_is_approximate(span, decay, residual))
    }

    /// Rewrites one `StateValue` in place; returns its quality. Context and
    /// priming live in the acute bucket.
    fn rewrite(&self, value: &mut StateValue, acute_other: OtherTerms) -> RegressionQuality {
        let (acute, acute_approximate) = self.bucket(value, DeltaBucket::Acute, acute_other);
        let (chronic, chronic_approximate) =
            self.bucket(value, DeltaBucket::Chronic, OtherTerms::NONE);
        let base = project_base(value, self.dimension, self.effects, self.times);
        value.set_base(base as f32);
        value.set_acute_and_chronic_deltas(acute as f32, chronic as f32);
        quality_from_flag(acute_approximate || chronic_approximate)
    }
}

/// Base at the query time. Accumulating dimensions (no half-life, e.g. acquired
/// capability) never drop below their lower bound when declared events are removed.
pub(crate) fn project_base(
    value: &StateValue,
    dimension: &StateValueDimension,
    effects: &[DeclaredEventEffect],
    times: ProjectionTimes,
) -> f64 {
    let base = f64::from(value.base()) - permanent_term(effects, dimension, times.anchor)
        + permanent_term(effects, dimension, times.at);
    if usable_half_life(value.decay_half_life()).is_none() {
        return base.max(f64::from(value.min_bound()));
    }
    base
}

fn quality_from_flag(is_approximate: bool) -> RegressionQuality {
    if is_approximate {
        RegressionQuality::Approximate
    } else {
        RegressionQuality::Exact
    }
}

fn counts_toward_overall_quality(value: &StateValue, clock: SpeciesClock) -> bool {
    usable_half_life(value.decay_half_life())
        .is_none_or(|half_life| clock.real_time_for(half_life) >= OVERALL_QUALITY_MIN_HALF_LIFE)
}

/// Computes every `StateValue` of `anchor_state` at `at` from the anchor, the
/// declared effects and the context and priming terms.
///
/// `effects` must hold every declared event up to `max(anchor, at)`.
#[must_use]
pub(crate) fn project_individual_state(
    anchor_state: &IndividualState,
    effects: &[DeclaredEventEffect],
    times: ProjectionTimes,
    terms: &NonEventTerms,
) -> StateProjection {
    let mut state = anchor_state.clone();
    let mut quality = QualityReport::exact_with_no_dimensions();
    for (index, dimension) in ALL_STATE_VALUE_DIMENSIONS.iter().enumerate() {
        let value = (dimension.state_value_mut)(&mut state);
        let projected = DimensionProjection::new(dimension, effects, times)
            .rewrite(value, OtherTerms::of(terms, index));
        let counts_overall = counts_toward_overall_quality(value, times.clock);
        quality.record(dimension, projected, counts_overall);
    }
    StateProjection { state, quality }
}

/// Every public stored dimension and every HEXACO trait marked `Exact` (the anchor itself).
#[must_use]
pub(crate) fn exact_quality_by_dimension() -> BTreeMap<StatePath, RegressionQuality> {
    let traits = HexacoPath::all().into_iter().map(StatePath::Hexaco);
    ALL_STATE_VALUE_DIMENSIONS
        .iter()
        .filter_map(|dimension| dimension.state_path)
        .chain(traits)
        .map(|path| (path, RegressionQuality::Exact))
        .collect()
}

/// Declared value of one dimension just before an event (decision T1′): base plus
/// declared event effects, **without** the anchor residual.
///
/// `events.reached` (before this event, full strength) supply the base shifts
/// since the anchor and the decayed temporary effects. `events.not_reached` (this
/// event and later, at developmental strength: their trust factor is not known
/// yet) only take their permanent parts at or before the anchor back out of the
/// anchor base. Result is clamped to the dimension's bounds.
#[must_use]
pub(crate) fn declared_value_before_event(
    anchor_value: &StateValue,
    dimension: &StateValueDimension,
    events: DeclaredEventsAroundEvent<'_>,
    times: ProjectionTimes,
) -> f32 {
    let base = declared_base_before_event(anchor_value, dimension, events, times.anchor);
    let temporary = declared_temporary_before_event(anchor_value, dimension, events.reached, times);
    let declared = (base + temporary) as f32;
    declared.clamp(anchor_value.min_bound(), anchor_value.max_bound())
}

fn declared_base_before_event(
    anchor_value: &StateValue,
    dimension: &StateValueDimension,
    events: DeclaredEventsAroundEvent<'_>,
    anchor: Timestamp,
) -> f64 {
    let reached_after_anchor: f64 = events
        .reached
        .iter()
        .filter(|effect| effect.timestamp > anchor)
        .map(|effect| f64::from((dimension.event_amount)(&effect.deltas.permanent)))
        .sum();
    f64::from(anchor_value.base()) + reached_after_anchor
        - permanent_term(events.not_reached, dimension, anchor)
}

/// `times.at` is the event time.
fn declared_temporary_before_event(
    anchor_value: &StateValue,
    dimension: &StateValueDimension,
    reached: &[DeclaredEventEffect],
    times: ProjectionTimes,
) -> f64 {
    DeltaBucket::BOTH
        .iter()
        .map(|bucket| {
            let decay = times.decay(bucket.half_life(anchor_value));
            events_term(reached, dimension, *bucket, times.at, decay)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{DispositionPath, MentalHealthPath, MoodPath, SocialCognitionPath, Species};
    use crate::state::state_value_dimension_for;

    fn human_times(anchor: Timestamp, at: Timestamp) -> ProjectionTimes {
        ProjectionTimes {
            anchor,
            at,
            clock: SpeciesClock::of(&Species::Human),
        }
    }

    fn at(days: u64) -> Timestamp {
        Timestamp::from_ymd_hms(2020, 1, 1, 0, 0, 0) + Duration::days(days)
    }

    fn around<'e>(
        reached: &'e [DeclaredEventEffect],
        not_reached: &'e [DeclaredEventEffect],
    ) -> DeclaredEventsAroundEvent<'e> {
        DeclaredEventsAroundEvent {
            reached,
            not_reached,
        }
    }

    fn dimension(path: StatePath) -> &'static StateValueDimension {
        state_value_dimension_for(path).expect("stored dimension")
    }

    fn value_of(state: &mut IndividualState, path: StatePath) -> StateValue {
        (dimension(path).state_value_mut)(state).clone()
    }

    /// Anchor with acute 0.4 and chronic 0.2 on every dimension.
    fn anchor_with_deltas_everywhere() -> IndividualState {
        let mut state = IndividualState::new();
        for dimension in &ALL_STATE_VALUE_DIMENSIONS {
            (dimension.state_value_mut)(&mut state).set_acute_and_chronic_deltas(0.4, 0.2);
        }
        state
    }

    fn effect_on_loneliness(timestamp: Timestamp, acute: f32, chronic: f32) -> DeclaredEventEffect {
        let mut deltas = AppliedDeltas::default();
        deltas.acute.loneliness = acute;
        deltas.chronic.loneliness = chronic;
        DeclaredEventEffect { timestamp, deltas }
    }

    /// Buckets shorter than a year reverse exactly; year-scale buckets are held
    /// (temporal-dynamics sign-off) and must then be flagged `Approximate`.
    fn assert_bucket_round_trips(before: f32, after: f32, half_life: Option<Duration>) -> bool {
        let reverses_exactly = half_life.is_none_or(|h| h < RESIDUAL_HOLD_HALF_LIFE);
        if reverses_exactly {
            assert!((before - after).abs() < 1e-5);
        }
        reverses_exactly
    }

    #[test]
    fn every_dimension_round_trips_forward_then_backward_within_three_half_lives() {
        let start = at(0);
        let anchor_state = anchor_with_deltas_everywhere();
        for dimension in &ALL_STATE_VALUE_DIMENSIONS {
            let mut original = anchor_state.clone();
            let before = (dimension.state_value_mut)(&mut original).clone();
            let half_life = before.decay_half_life().unwrap_or(Duration::days(1));
            for quarters_of_half_life in [2_u64, 4, 8, 12] {
                let span = Duration::seconds(half_life.as_seconds() * quarters_of_half_life / 4);
                let later = start + span;
                let forward = project_individual_state(
                    &anchor_state,
                    &[],
                    human_times(start, later),
                    &NonEventTerms::NONE,
                );
                let back = project_individual_state(
                    &forward.state,
                    &[],
                    human_times(later, start),
                    &NonEventTerms::NONE,
                );
                let mut returned = back.state.clone();
                let after = (dimension.state_value_mut)(&mut returned);
                let acute_exact = assert_bucket_round_trips(
                    before.acute_delta(),
                    after.acute_delta(),
                    before.decay_half_life(),
                );
                let chronic_exact = assert_bucket_round_trips(
                    before.chronic_delta(),
                    after.chronic_delta(),
                    before.chronic_decay_half_life(),
                );
                assert!((before.base() - after.base()).abs() < 1e-5);
                if let Some(path) = dimension.state_path {
                    // No half-life (acquired capability): held exactly, but an
                    // undeclared residual is always flagged backward.
                    let accumulates = before.decay_half_life().is_none();
                    let flagged = back.quality.by_dimension[&path].is_approximate();
                    let expected = accumulates || !(acute_exact && chronic_exact);
                    assert_eq!(flagged, expected, "{path:?}");
                }
            }
        }
    }

    #[test]
    fn round_trip_is_exact_with_a_declared_event_in_between() {
        let loneliness = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let mut anchor_state = IndividualState::new();
        (dimension(loneliness).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.3, 0.1);
        let effects = [effect_on_loneliness(at(1), 0.25, 0.15)];
        let forward = project_individual_state(
            &anchor_state,
            &effects,
            human_times(at(0), at(2)),
            &NonEventTerms::NONE,
        );
        let back = project_individual_state(
            &forward.state,
            &effects,
            human_times(at(2), at(0)),
            &NonEventTerms::NONE,
        );
        let mut returned = back.state;
        let value = value_of(&mut returned, loneliness);
        assert!((value.acute_delta() - 0.3).abs() < 1e-5);
        assert!((value.chronic_delta() - 0.1).abs() < 1e-5);
    }

    #[test]
    fn backward_residual_factor_is_continuous_at_three_half_lives() {
        let half_life = Duration::days(1);
        let limit = 3.0 * half_life.as_seconds() as f64;
        let just_inside = backward_residual_factor(limit - 0.001, half_life, false);
        let just_outside = backward_residual_factor(limit + 0.001, half_life, false);
        assert!((just_inside - just_outside).abs() < 1e-4);
        assert!((backward_residual_factor(limit, half_life, false) - 8.0).abs() < 1e-5);
        let four = 4.0 * half_life.as_seconds() as f64;
        assert!((backward_residual_factor(four, half_life, false) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn residual_at_three_and_four_half_lives_back() {
        let loneliness = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let mut anchor_state = IndividualState::new();
        (dimension(loneliness).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.01, 0.0);
        let anchor = at(10);

        let three_back = project_individual_state(
            &anchor_state,
            &[],
            human_times(anchor, at(7)),
            &NonEventTerms::NONE,
        );
        let mut three_state = three_back.state;
        assert!((value_of(&mut three_state, loneliness).acute_delta() - 0.08).abs() < 1e-5);
        assert!(three_back.quality.by_dimension[&loneliness].is_exact());

        let four_back = project_individual_state(
            &anchor_state,
            &[],
            human_times(anchor, at(6)),
            &NonEventTerms::NONE,
        );
        let mut four_state = four_back.state;
        assert!((value_of(&mut four_state, loneliness).acute_delta() - 0.04).abs() < 1e-5);
        assert!(four_back.quality.by_dimension[&loneliness].is_approximate());
        assert!(four_back.quality.overall.is_approximate());
    }

    #[test]
    fn short_half_life_dimension_is_flagged_but_not_counted_overall() {
        let valence = StatePath::Mood(MoodPath::Valence);
        let mut anchor_state = IndividualState::new();
        (dimension(valence).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.5, 0.0);
        let projection = project_individual_state(
            &anchor_state,
            &[],
            human_times(at(10), at(9)),
            &NonEventTerms::NONE,
        );
        assert!(projection.quality.by_dimension[&valence].is_approximate());
        assert!(projection.quality.overall.is_exact());
    }

    #[test]
    fn tiny_residual_never_makes_a_dimension_approximate() {
        let loneliness = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let mut anchor_state = IndividualState::new();
        (dimension(loneliness).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.0005, 0.0);
        let projection = project_individual_state(
            &anchor_state,
            &[],
            human_times(at(100), at(0)),
            &NonEventTerms::NONE,
        );
        assert!(projection.quality.overall.is_exact());
    }

    #[test]
    fn chronic_halves_at_four_half_lives_and_acute_at_one() {
        let loneliness = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let mut acute_only = IndividualState::new();
        (dimension(loneliness).state_value_mut)(&mut acute_only)
            .set_acute_and_chronic_deltas(0.4, 0.0);
        let mut after_one = project_individual_state(
            &acute_only,
            &[],
            human_times(at(0), at(1)),
            &NonEventTerms::NONE,
        )
        .state;
        let value = value_of(&mut after_one, loneliness);
        assert!((value.acute_delta() - 0.2).abs() < 1e-6);
        assert!(value.chronic_delta().abs() < 1e-9);

        let mut chronic_only = IndividualState::new();
        (dimension(loneliness).state_value_mut)(&mut chronic_only)
            .set_acute_and_chronic_deltas(0.0, 0.4);
        let mut after_four = project_individual_state(
            &chronic_only,
            &[],
            human_times(at(0), at(4)),
            &NonEventTerms::NONE,
        )
        .state;
        let value = value_of(&mut after_four, loneliness);
        assert!((value.chronic_delta() - 0.2).abs() < 1e-6);
        assert!(value.acute_delta().abs() < 1e-9);
    }

    #[test]
    fn six_hour_dimension_stays_finite_over_long_spans_both_directions() {
        let valence = StatePath::Mood(MoodPath::Valence);
        let mut anchor_state = IndividualState::new();
        (dimension(valence).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.7, 0.3);
        let effects = [DeclaredEventEffect {
            timestamp: at(5),
            deltas: AppliedDeltas::default(),
        }];
        let anchor = at(2600);
        for query in [at(2540), at(2660), at(0), at(2600 + 2500)] {
            let mut state = project_individual_state(
                &anchor_state,
                &effects,
                human_times(anchor, query),
                &NonEventTerms::NONE,
            )
            .state;
            let value = value_of(&mut state, valence);
            assert!(value.acute_delta().is_finite());
            assert!(value.chronic_delta().is_finite());
            assert!(value.effective().is_finite());
        }
    }

    #[test]
    fn events_only_forward_projection_does_not_depend_on_the_anchor_time() {
        let anchor_state = anchor_with_deltas_everywhere();
        let mut effects = Vec::new();
        for day in [3_u64, 11, 19, 40] {
            let mut deltas = AppliedDeltas::default();
            deltas.acute = EventImpact::default().add(&EventImpact {
                valence: -0.3,
                loneliness: 0.2,
                trustor_propensity: -0.1,
                ..EventImpact::default()
            });
            deltas.chronic.depression = 0.15;
            deltas.permanent.self_hate = 0.05;
            effects.push(DeclaredEventEffect {
                timestamp: at(day),
                deltas,
            });
        }
        let first_anchor = at(0);
        let reanchor = at(15);
        let query = at(60);
        let original = project_individual_state(
            &anchor_state,
            &effects,
            human_times(first_anchor, query),
            &NonEventTerms::NONE,
        );
        let reanchored_state = project_individual_state(
            &anchor_state,
            &effects,
            human_times(first_anchor, reanchor),
            &NonEventTerms::NONE,
        )
        .state;
        let reanchored = project_individual_state(
            &reanchored_state,
            &effects,
            human_times(reanchor, query),
            &NonEventTerms::NONE,
        );
        let mut left = original.state;
        let mut right = reanchored.state;
        for dimension in &ALL_STATE_VALUE_DIMENSIONS {
            let a = (dimension.state_value_mut)(&mut left).clone();
            let b = (dimension.state_value_mut)(&mut right).clone();
            assert!((a.acute_delta() - b.acute_delta()).abs() < 1e-6);
            assert!((a.chronic_delta() - b.chronic_delta()).abs() < 1e-6);
            assert!((a.base() - b.base()).abs() < 1e-6);
        }
    }

    #[test]
    fn acquired_capability_residual_is_held_backward_and_flagged() {
        let acquired_capability = StatePath::MentalHealth(MentalHealthPath::AcquiredCapability);
        let mut anchor_state = IndividualState::new();
        (dimension(acquired_capability).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.3, 0.0);
        let projection = project_individual_state(
            &anchor_state,
            &[],
            human_times(at(400), at(0)),
            &NonEventTerms::NONE,
        );
        let mut state = projection.state;
        assert!((value_of(&mut state, acquired_capability).acute_delta() - 0.3).abs() < 1e-6);
        assert!(projection.quality.by_dimension[&acquired_capability].is_approximate());
        assert!(projection.quality.overall.is_approximate());
    }

    #[test]
    fn removing_declared_trauma_floors_acquired_capability_at_its_lower_bound() {
        let acquired_capability = StatePath::MentalHealth(MentalHealthPath::AcquiredCapability);
        let mut anchor_state = IndividualState::new();
        (dimension(acquired_capability).state_value_mut)(&mut anchor_state).set_base(0.2);
        let mut deltas = AppliedDeltas::default();
        deltas.permanent.acquired_capability = 0.5;
        let effects = [DeclaredEventEffect {
            timestamp: at(5),
            deltas,
        }];
        let mut before = project_individual_state(
            &anchor_state,
            &effects,
            human_times(at(10), at(1)),
            &NonEventTerms::NONE,
        )
        .state;
        assert!(value_of(&mut before, acquired_capability).base().abs() < 1e-9);
    }

    #[test]
    fn year_scale_residual_is_held_not_grown_backward() {
        let propensity = StatePath::Disposition(DispositionPath::TrustorPropensity);
        let mut anchor_state = IndividualState::new();
        (dimension(propensity).state_value_mut)(&mut anchor_state)
            .set_acute_and_chronic_deltas(0.1, 0.0);
        let half_year_back = project_individual_state(
            &anchor_state,
            &[],
            human_times(at(365), at(182)),
            &NonEventTerms::NONE,
        );
        let mut state = half_year_back.state;
        assert!((value_of(&mut state, propensity).acute_delta() - 0.1).abs() < 1e-6);
        assert!(half_year_back.quality.by_dimension[&propensity].is_approximate());

        let year_scale = Duration::days(365);
        let six_half_lives = 6.0 * year_scale.as_seconds() as f64;
        assert!((backward_residual_factor(six_half_lives, year_scale, true) - 1.0).abs() < 1e-9);
        let seven_half_lives = 7.0 * year_scale.as_seconds() as f64;
        assert!((backward_residual_factor(seven_half_lives, year_scale, true) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn zero_half_life_means_never_decays() {
        let loneliness = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let mut anchor_state = IndividualState::new();
        let value = (dimension(loneliness).state_value_mut)(&mut anchor_state);
        value.set_decay_half_life(Duration::zero());
        value.set_acute_and_chronic_deltas(0.25, 0.0);
        let mut later = project_individual_state(
            &anchor_state,
            &[],
            human_times(at(0), at(30)),
            &NonEventTerms::NONE,
        )
        .state;
        assert!((value_of(&mut later, loneliness).acute_delta() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn exact_quality_by_dimension_lists_every_public_stored_path_and_trait() {
        let all_exact = exact_quality_by_dimension();
        // 30 stored dimensions + 6 HEXACO traits.
        assert_eq!(all_exact.len(), 36);
        assert!(all_exact.values().all(RegressionQuality::is_exact));
    }

    #[test]
    fn declared_value_ignores_the_anchor_residual() {
        let propensity = StatePath::Disposition(DispositionPath::TrustorPropensity);
        let calm = StateValue::new(0.5).with_decay_half_life(Duration::years(1));
        let swung = StateValue::new(0.5)
            .with_decay_half_life(Duration::years(1))
            .with_delta(-0.45);
        let event_time = at(30);
        let plain = declared_value_before_event(
            &calm,
            dimension(propensity),
            around(&[], &[]),
            human_times(at(0), event_time),
        );
        let with_residual = declared_value_before_event(
            &swung,
            dimension(propensity),
            around(&[], &[]),
            human_times(at(0), event_time),
        );
        assert!((plain - with_residual).abs() < f32::EPSILON);
        assert!((plain - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn declared_value_counts_reached_events_and_removes_later_pre_anchor_permanents() {
        let propensity = StatePath::Disposition(DispositionPath::TrustorPropensity);
        let anchor_value = StateValue::new(0.5).with_decay_half_life(Duration::years(1));
        let mut earlier = AppliedDeltas::default();
        earlier.acute.trustor_propensity = 0.2;
        earlier.permanent.trustor_propensity = 0.1;
        let mut later = AppliedDeltas::default();
        later.permanent.trustor_propensity = 0.05;
        let reached = [
            DeclaredEventEffect {
                timestamp: at(5),
                deltas: earlier,
            },
            DeclaredEventEffect {
                timestamp: at(15),
                deltas: earlier,
            },
        ];
        let not_reached = [DeclaredEventEffect {
            timestamp: at(18),
            deltas: later,
        }];
        // Anchor at day 10: the day-15 permanent part is new since the anchor,
        // the day-18 permanent part is not reached and after the anchor, so it is ignored.
        let value = declared_value_before_event(
            &anchor_value,
            dimension(propensity),
            around(&reached, &not_reached),
            human_times(at(10), at(18)),
        );
        let decay_13 = 0.5_f64.powf(13.0 / 365.0);
        let decay_3 = 0.5_f64.powf(3.0 / 365.0);
        let expected = 0.5 + 0.1 + 0.2 * decay_13 + 0.2 * decay_3;
        assert!((f64::from(value) - expected).abs() < 1e-5);

        let pre_anchor_not_reached = [DeclaredEventEffect {
            timestamp: at(8),
            deltas: later,
        }];
        let before_anchor = declared_value_before_event(
            &anchor_value,
            dimension(propensity),
            around(&[], &pre_anchor_not_reached),
            human_times(at(10), at(8)),
        );
        assert!((before_anchor - 0.45).abs() < 1e-6);
    }

    #[test]
    fn declared_value_is_clamped_to_bounds() {
        let propensity = StatePath::Disposition(DispositionPath::TrustorPropensity);
        let anchor_value = StateValue::new(0.9).with_decay_half_life(Duration::years(1));
        let mut boost = AppliedDeltas::default();
        boost.acute.trustor_propensity = 0.8;
        let reached = [DeclaredEventEffect {
            timestamp: at(1),
            deltas: boost,
        }];
        let value = declared_value_before_event(
            &anchor_value,
            dimension(propensity),
            around(&reached, &[]),
            human_times(at(0), at(2)),
        );
        assert!((value - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn effect_without_spec_deltas_contributes_nothing() {
        let interpreted = InterpretedEvent {
            spec_deltas: None,
            ..crate::processor::interpret_event(
                &crate::event::EventBuilder::new(
                    crate::types::EventId::new("plain").unwrap(),
                    crate::enums::EventType::AchieveGoalMajor,
                )
                .build()
                .unwrap(),
                &crate::entity::EntityBuilder::new()
                    .species(crate::enums::Species::Human)
                    .age(Duration::years(30))
                    .build()
                    .unwrap(),
            )
        };
        let effect = DeclaredEventEffect::from_interpreted(at(0), &interpreted);
        assert_eq!(effect.deltas.acute, EventImpact::default());
    }

    #[test]
    fn dog_event_delta_halves_at_half_life_over_time_scale_and_human_at_half_life() {
        let loneliness =
            state_value_dimension_for(StatePath::SocialCognition(SocialCognitionPath::Loneliness))
                .unwrap();
        let event_time = at(10);
        let effects = [effect_on_loneliness(event_time, 0.4, 0.0)];
        let half_life = Duration::days(1);
        let human = SpeciesClock::of(&Species::Human);
        let dog = SpeciesClock::of(&Species::Dog);
        let decay = |clock| BucketDecay {
            half_life: Some(half_life),
            clock,
        };
        let term = |clock, later: Duration| {
            events_term(
                &effects,
                loneliness,
                DeltaBucket::Acute,
                event_time + later,
                decay(clock),
            )
        };
        assert!((term(human, half_life) - 0.2).abs() < 1e-6);
        let dog_half_life = dog.real_time_for(half_life);
        assert!((term(dog, dog_half_life) - 0.2).abs() < 1e-4);
        assert!(
            term(dog, half_life) < 0.01,
            "a dog is far past one half-life after a human day"
        );
    }

    #[test]
    fn a_dog_does_not_hold_a_dimension_whose_half_life_is_a_year_unscaled() {
        let one_year = Duration::days(365);
        let one_year_back = -(one_year.as_seconds() as f64);
        let dog = BucketDecay {
            half_life: Some(one_year),
            clock: SpeciesClock::of(&Species::Dog),
        };
        let human = BucketDecay {
            half_life: Some(one_year),
            clock: SpeciesClock::of(&Species::Human),
        };
        assert!(!dog.holds_residual());
        assert!((residual_factor(one_year_back, dog) - 2.0).abs() < 1e-9);
        assert!(!residual_is_approximate(one_year_back, dog, 0.5));
        assert!(human.holds_residual());
        assert!((residual_factor(one_year_back, human) - 1.0).abs() < 1e-9);
        assert!(residual_is_approximate(one_year_back, human, 0.5));
    }

    #[test]
    fn overall_quality_threshold_uses_the_species_scaled_half_life() {
        let two_day_half_life = StateValue::new(0.0).with_decay_half_life(Duration::days(2));
        let human = SpeciesClock::of(&Species::Human);
        let dog = SpeciesClock::of(&Species::Dog);
        assert!(counts_toward_overall_quality(&two_day_half_life, human));
        assert!(!counts_toward_overall_quality(&two_day_half_life, dog));
    }
}
