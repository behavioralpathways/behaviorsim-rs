//! The segment walk: context and memory-priming terms on the segment grid.
//!
//! Both terms are 0 at the context start S. The walk steps from S through
//! every cut of the grid (`context::segment_cuts`) to `max(anchor, query)`.
//! At each cut it:
//!
//! 1. decays the declared events term and relaxes the context and priming
//!    terms toward the targets frozen at the previous cut, at each dimension's
//!    own half-life, then adds the events declared at the cut. Every declared
//!    event forms a memory of the mood right after it: the full mood after the
//!    anchor, the declared mood (no anchor residual, which is not known until
//!    the walk reaches the anchor) at or before it. Events at or before S form
//!    theirs before the walk starts, from base and events alone;
//! 2. computes new targets from the context in force, the calendar time, the
//!    relationships active, and the **declared** state
//!    (base + events + context + priming, no anchor residual);
//! 3. records the terms if the anchor or the query time falls in the segment.
//!
//! The cohort offset of the birth era is a one-shot constant outside the loop:
//! it is added to the recorded terms, never stepped.

use crate::context::{
    cohort_offset, segment_cuts, ContextDimension, ContextGates, ContextTarget, ContextTargetCache,
    ContextTargetInputs, ContextVersions, EcologicalContext, GridResolution, PadBounds,
    SegmentGridInputs, CULTURAL_SHIFT_RAMP_DAYS,
};
use crate::entity::Entity;
use crate::enums::{LifeStage, MoodPath, StatePath};
use crate::event::AppliedDeltas;
use crate::memory::{
    Betrayal, MemoryEntry, MemoryFade, PrimingDeltas, PrimingSums,
    BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS, DEFAULT_SALIENCE_HALF_LIFE_DAYS,
};
use crate::simulation::superposition::{
    decay_factor_or_hold, events_term, project_base, signed_seconds_between, DeclaredEventEffect,
    DeltaBucket, NonEventTerms, ProjectionTimes,
};
use crate::state::{
    IndividualState, SpeciesClock, StateValue, StateValueDimension, ALL_STATE_VALUE_DIMENSIONS,
};
use crate::types::{CountedTimestamp, Duration, Timestamp};

/// Everything one walk reads.
pub(crate) struct WalkInputs<'a> {
    pub(crate) entity: &'a Entity,
    pub(crate) anchor: Timestamp,
    pub(crate) query: Timestamp,
    /// Every declared event up to `max(anchor, query)`, in time order.
    pub(crate) effects: &'a [DeclaredEventEffect],
    pub(crate) contexts: &'a ContextVersions,
    /// Formation times of this entity's relationships, sorted.
    pub(crate) relationship_formed_times: &'a [Timestamp],
    pub(crate) resolution: GridResolution,
    /// The person's species clock: every decay and relaxation runs on it.
    pub(crate) clock: SpeciesClock,
    /// Declared betrayals up to `max(anchor, query)`; each sours earlier
    /// memories of its betrayer in priming.
    pub(crate) betrayals: &'a [Betrayal],
    /// Times of the declared events whose memories fade (not Legacy), sorted.
    pub(crate) fading_memory_times: &'a [Timestamp],
}

/// Forms the memory that the declared event at `effects[index]` leaves, given
/// the state right after it (only mood is read).
pub(crate) type MemoryFormer<'f> = &'f dyn Fn(usize, &IndividualState) -> MemoryEntry;

/// A memory left by a declared event, with the event's time.
#[derive(Debug, Clone)]
pub(crate) struct FormedMemory {
    pub(crate) event_time: Timestamp,
    pub(crate) memory: MemoryEntry,
}

/// One segment of the grid as the walk saw it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SegmentTrace {
    pub(crate) start: Timestamp,
    pub(crate) end: Timestamp,
    pub(crate) context_target: ContextTarget,
    pub(crate) priming_target: PrimingDeltas,
    /// PAD bounds of the context in force at the segment start.
    pub(crate) pad_bounds: PadBounds,
    pub(crate) gates: ContextGates,
}

/// A threshold gate that changed state at a segment start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateFlip {
    /// The segment start where the gate's state differs from the segment before.
    pub at: Timestamp,
    /// Which gate.
    pub gate: FlippedGate,
}

/// Which gate flipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlippedGate {
    /// The averaged proximal-process gate with reciprocity.
    Reciprocity,
    /// Withdrawal feedback switched on or off.
    Withdrawal,
    /// A microsystem's own proximal-process gate (the set of open ones changed).
    Microsystem,
}

/// Context plus priming terms at the anchor and the query, the memory of every
/// declared event, and (when asked) the trace.
pub(crate) struct WalkOutcome {
    pub(crate) terms: NonEventTerms,
    /// One per declared event, in time order.
    pub(crate) memories: Vec<FormedMemory>,
    pub(crate) trace: Vec<SegmentTrace>,
}

/// Runs the walk. `record_trace` keeps one `SegmentTrace` per segment.
pub(crate) fn walk_segments(
    inputs: &WalkInputs<'_>,
    form_memory: MemoryFormer<'_>,
    record_trace: bool,
) -> WalkOutcome {
    let mut walk = Walk::start(inputs, form_memory, record_trace);
    walk.form_memories_before_start();
    let cuts: Vec<CountedTimestamp> = segment_cuts(&grid_inputs(inputs, &walk.declared_times()))
        .into_iter()
        .map(CountedTimestamp::new)
        .collect();
    for (index, cut) in cuts.iter().enumerate() {
        if index > 0 {
            walk.advance_to(cuts[index - 1], *cut);
        }
        let next_cut = cuts.get(index + 1).copied();
        walk.at_segment_start(*cut, next_cut);
    }
    walk.into_outcome()
}

/// Gate flips between consecutive segments of a trace.
pub(crate) fn gate_flips(trace: &[SegmentTrace]) -> Vec<GateFlip> {
    trace
        .windows(2)
        .flat_map(|pair| flips_between(&pair[0].gates, &pair[1].gates, pair[1].start))
        .collect()
}

fn flips_between(before: &ContextGates, after: &ContextGates, at: Timestamp) -> Vec<GateFlip> {
    let reciprocity = before.reciprocity_gate_open != after.reciprocity_gate_open;
    let withdrawal = before.withdrawal_active != after.withdrawal_active;
    let microsystem = before.microsystem_gates_open != after.microsystem_gates_open;
    [
        (reciprocity, FlippedGate::Reciprocity),
        (withdrawal, FlippedGate::Withdrawal),
        (microsystem, FlippedGate::Microsystem),
    ]
    .into_iter()
    .filter(|(flipped, _)| *flipped)
    .map(|(_, gate)| GateFlip { at, gate })
    .collect()
}

/// Paths of every dimension context or memory priming can move. Before the
/// context start these are `Approximate` (their history there is unknown).
pub(crate) fn context_or_priming_touched_paths() -> Vec<StatePath> {
    ContextDimension::ALL
        .iter()
        .map(|dimension| dimension.state_path())
        .chain([StatePath::Mood(MoodPath::Arousal)])
        .collect()
}

/// Age at `timestamp`: from `birth_date` (zero before birth), else the anchor age.
pub(crate) fn entity_age_at(entity: &Entity, timestamp: Timestamp) -> Duration {
    entity
        .birth_date()
        .map_or_else(|| entity.age(), |birth_date| timestamp - birth_date)
}

/// Relationship quality from how many relationships are active: 0.3 with
/// none, else 0.5 + 0.1 per relationship up to five.
///
/// model-choice (placeholder): no theory source gives these numbers.
pub(crate) fn relationship_quality_with(active_relationships: usize) -> f64 {
    if active_relationships == 0 {
        return 0.3;
    }
    0.5 + 0.1 * (active_relationships as f64).min(5.0)
}

fn grid_inputs<'g>(
    inputs: &'g WalkInputs<'_>,
    declared_times: &'g [Timestamp],
) -> SegmentGridInputs<'g> {
    SegmentGridInputs {
        start: inputs.contexts.context_start(),
        end: inputs.anchor.max(inputs.query),
        declared_times,
        birth_date: inputs.entity.birth_date(),
        species: inputs.entity.species(),
        critical_periods: inputs
            .contexts
            .at(inputs.anchor)
            .chronosystem()
            .critical_periods(),
        resolution: inputs.resolution,
    }
}

/// One dimension's declared parts, carried in `f64` from cut to cut.
///
/// Base and events are carried only for dimensions whose declared value is
/// read (`tracks_events`); context and priming are carried for all.
#[derive(Debug, Clone, Copy)]
struct DimensionCarry {
    tracks_events: bool,
    acute_half_life: Option<Duration>,
    chronic_half_life: Option<Duration>,
    base: f64,
    events_acute: f64,
    events_chronic: f64,
    context: f64,
    context_target: f64,
    priming: f64,
    priming_target: f64,
}

/// Decay factors for the current gap, one per distinct half-life: many
/// carries share a half-life, so each factor is computed once per gap, and
/// kept while consecutive gaps are equal (e.g. the daily mood settle cuts).
#[derive(Debug)]
struct GapDecayFactors {
    gap_seconds: f64,
    factor_by_half_life: Vec<(Option<Duration>, f64)>,
}

impl GapDecayFactors {
    fn new() -> Self {
        GapDecayFactors {
            gap_seconds: f64::NAN,
            factor_by_half_life: Vec::new(),
        }
    }

    fn set_gap(&mut self, gap_seconds: f64) {
        if self.gap_seconds != gap_seconds {
            self.gap_seconds = gap_seconds;
            self.factor_by_half_life.clear();
        }
    }

    /// Same value as `decay_factor_or_hold(gap_seconds, half_life)`.
    fn factor(&mut self, half_life: Option<Duration>) -> f64 {
        let known = self
            .factor_by_half_life
            .iter()
            .find(|(known, _)| *known == half_life);
        if let Some(&(_, factor)) = known {
            return factor;
        }
        let factor = decay_factor_or_hold(self.gap_seconds, half_life);
        self.factor_by_half_life.push((half_life, factor));
        factor
    }
}

impl DimensionCarry {
    /// The carry at S, with or without its declared base and events.
    fn start(
        anchor_value: &StateValue,
        dimension: &StateValueDimension,
        inputs: &WalkInputs<'_>,
        tracks_events: bool,
    ) -> Self {
        if !tracks_events {
            return DimensionCarry::without_events(anchor_value);
        }
        let times = ProjectionTimes {
            anchor: inputs.anchor,
            at: inputs.contexts.context_start(),
            clock: inputs.clock,
        };
        DimensionCarry::with_events(anchor_value, dimension, inputs.effects, times)
    }

    /// Declared base and events at `times.at` (S); context and priming start at 0.
    fn with_events(
        anchor_value: &StateValue,
        dimension: &StateValueDimension,
        effects: &[DeclaredEventEffect],
        times: ProjectionTimes,
    ) -> Self {
        let mut carry = DimensionCarry::without_events(anchor_value);
        let events = |bucket, half_life| {
            events_term(effects, dimension, bucket, times.at, times.decay(half_life))
        };
        carry.tracks_events = true;
        carry.base = project_base(anchor_value, dimension, effects, times);
        carry.events_acute = events(DeltaBucket::Acute, carry.acute_half_life);
        carry.events_chronic = events(DeltaBucket::Chronic, carry.chronic_half_life);
        carry
    }

    /// Decays the events term and relaxes context and priming toward their
    /// targets over the gap `decay` is set to. Skips the arithmetic when
    /// nothing would change.
    fn advance(&mut self, decay: &mut GapDecayFactors) {
        if self.events_acute == 0.0
            && self.events_chronic == 0.0
            && self.context == self.context_target
            && self.priming == self.priming_target
        {
            return;
        }
        let acute = decay.factor(self.acute_half_life);
        self.events_acute *= acute;
        self.context = relax(self.context, self.context_target, acute);
        self.priming = relax(self.priming, self.priming_target, acute);
        self.events_chronic *= decay.factor(self.chronic_half_life);
    }

    /// A carry for a dimension whose declared value is never read: context and priming only.
    fn without_events(anchor_value: &StateValue) -> Self {
        DimensionCarry {
            tracks_events: false,
            acute_half_life: DeltaBucket::Acute.half_life(anchor_value),
            chronic_half_life: DeltaBucket::Chronic.half_life(anchor_value),
            base: 0.0,
            events_acute: 0.0,
            events_chronic: 0.0,
            context: 0.0,
            context_target: 0.0,
            priming: 0.0,
            priming_target: 0.0,
        }
    }

    fn add_event(&mut self, dimension: &StateValueDimension, deltas: &AppliedDeltas) {
        if !self.tracks_events {
            return;
        }
        self.events_acute += f64::from((dimension.event_amount)(&deltas.acute));
        self.events_chronic += f64::from((dimension.event_amount)(&deltas.chronic));
        self.base += f64::from((dimension.event_amount)(&deltas.permanent));
    }

    /// Context plus priming after `gap_seconds` more relaxation.
    fn other_terms_after(&self, gap_seconds: f64) -> f64 {
        let factor = decay_factor_or_hold(gap_seconds, self.acute_half_life);
        relax(self.context, self.context_target, factor)
            + relax(self.priming, self.priming_target, factor)
    }

    /// Full (acute, chronic) delta: residual moved `since_anchor` forward plus
    /// the declared parts.
    fn full_deltas(&self, residual: Residual, since_anchor: f64) -> (f64, f64) {
        let acute_residual =
            residual.acute * decay_factor_or_hold(since_anchor, self.acute_half_life);
        let chronic_residual =
            residual.chronic * decay_factor_or_hold(since_anchor, self.chronic_half_life);
        let acute = acute_residual + self.events_acute + self.context + self.priming;
        (acute, chronic_residual + self.events_chronic)
    }

    fn write_declared_into(&self, value: &mut StateValue) {
        value.set_base(self.base as f32);
        let acute = self.events_acute + self.context + self.priming;
        value.set_acute_and_chronic_deltas(acute as f32, self.events_chronic as f32);
    }
}

/// `target + (term − target) × factor`; exact (no arithmetic) once term equals target.
fn relax(term: f64, target: f64, factor: f64) -> f64 {
    if term == target {
        return term;
    }
    target + (term - target) * factor
}

/// The anchor residual of one dimension (undeclared part of the anchor delta).
#[derive(Debug, Clone, Copy, Default)]
struct Residual {
    acute: f64,
    chronic: f64,
}

/// Positions of the dimensions the walk addresses by name, in `ALL_STATE_VALUE_DIMENSIONS`.
struct DimensionIndices {
    context: [usize; ContextDimension::COUNT],
    valence: usize,
    arousal: usize,
    mood: [usize; 3],
    /// Mood and context dimensions, each once (valence is both), ascending.
    mood_or_context: Vec<usize>,
}

impl DimensionIndices {
    fn find() -> Self {
        let index_of = |path: StatePath| {
            ALL_STATE_VALUE_DIMENSIONS
                .iter()
                .position(|dimension| dimension.state_path == Some(path))
                .expect("every context and mood path is a stored StateValue")
        };
        let mood = |path: MoodPath| index_of(StatePath::Mood(path));
        let context = ContextDimension::ALL.map(|dimension| index_of(dimension.state_path()));
        let moods = [MoodPath::Valence, MoodPath::Arousal, MoodPath::Dominance].map(mood);
        DimensionIndices {
            context,
            valence: mood(MoodPath::Valence),
            arousal: mood(MoodPath::Arousal),
            mood: moods,
            mood_or_context: distinct_ascending(moods.iter().chain(&context)),
        }
    }
}

fn distinct_ascending<'i>(indices: impl Iterator<Item = &'i usize>) -> Vec<usize> {
    let mut distinct: Vec<usize> = indices.copied().collect();
    distinct.sort_unstable();
    distinct.dedup();
    distinct
}

/// Memories formed so far and their running priming sums.
struct MemoryPriming<'a> {
    sums: PrimingSums,
    /// The anchor entity's memories, oldest first, each with how its pull fades.
    anchor_memories_by_age: Vec<(&'a MemoryEntry, MemoryFade)>,
    anchor_memories_added: usize,
    entity: &'a Entity,
    anchor: Timestamp,
    betrayals: &'a [Betrayal],
}

impl<'a> MemoryPriming<'a> {
    fn new(inputs: &WalkInputs<'a>) -> Self {
        let layers = inputs.entity.memories();
        let mut anchor_memories_by_age: Vec<(&MemoryEntry, MemoryFade)> = layers
            .all_memories()
            .map(|memory| {
                let layer = layers.find_layer(memory.id()).expect("a stored memory");
                (memory, MemoryFade::of_layer(layer))
            })
            .collect();
        anchor_memories_by_age.sort_by_key(|(memory, _)| memory.timestamp());
        MemoryPriming {
            sums: PrimingSums::default(),
            anchor_memories_by_age,
            anchor_memories_added: 0,
            entity: inputs.entity,
            anchor: inputs.anchor,
            betrayals: inputs.betrayals,
        }
    }

    /// Adds the anchor memories formed at or before `age`.
    fn add_anchor_memories_formed_by(&mut self, age: Duration) {
        while let Some(&(memory, fade)) =
            self.anchor_memories_by_age.get(self.anchor_memories_added)
        {
            if memory.timestamp() > age {
                return;
            }
            let formed_at = anchor_memory_formed_at(self.entity, self.anchor, memory);
            self.add(memory, formed_at, fade);
            self.anchor_memories_added += 1;
        }
    }

    /// Adds a memory formed at `formed_at`, its pull fading from then as
    /// `fade` says; every later betrayal by one of its participants sours it.
    fn add(&mut self, memory: &MemoryEntry, formed_at: Timestamp, fade: MemoryFade) {
        self.sums.add_fading(memory, formed_at, fade);
        let fades_from = Some((formed_at, fade));
        let souring: Vec<&Betrayal> = self
            .betrayals
            .iter()
            .filter(|betrayal| {
                betrayal.at > formed_at && memory.involves_participant(&betrayal.betrayer)
            })
            .collect();
        if !souring.is_empty() {
            self.sums.sour(memory, &souring, fades_from);
        }
    }
}

/// When an anchor memory formed: birth date plus its age stamp, else the
/// anchor moved by the age difference.
fn anchor_memory_formed_at(entity: &Entity, anchor: Timestamp, memory: &MemoryEntry) -> Timestamp {
    if let Some(birth_date) = entity.birth_date() {
        return birth_date + memory.timestamp();
    }
    let anchor_age = entity.age();
    if memory.timestamp() <= anchor_age {
        return anchor - (anchor_age - memory.timestamp());
    }
    anchor + (memory.timestamp() - anchor_age)
}

/// Where context targets come from, and whether they read every declared dimension.
struct TargetSource {
    /// Every dimension's declared value feeds context targets only when some
    /// context has microsystems (person shaping and withdrawal read state).
    reads_full_declared_state: bool,
    cache: ContextTargetCache,
}

impl TargetSource {
    fn for_contexts(contexts: &ContextVersions) -> Self {
        TargetSource {
            reads_full_declared_state: contexts.contexts().any(|context| !context.is_empty()),
            cache: ContextTargetCache::default(),
        }
    }
}

struct Walk<'w, 'a> {
    inputs: &'w WalkInputs<'a>,
    form_memory: MemoryFormer<'w>,
    indices: DimensionIndices,
    carries: Vec<DimensionCarry>,
    residuals: Vec<Residual>,
    /// Declared state at the current cut (anchor clone; HEXACO is the anchor's).
    declared: IndividualState,
    /// Full state right after an event, for the memory it forms.
    after_event: IndividualState,
    targets: TargetSource,
    memories: MemoryPriming<'a>,
    formed_memories: Vec<FormedMemory>,
    gap_decay: GapDecayFactors,
    next_effect: usize,
    age: AgeClock,
    terms: NonEventTerms,
    trace: Option<Vec<SegmentTrace>>,
}

/// The person's age at the current cut, stepped by each gap so the walk does
/// not redo calendar arithmetic at every cut. Same values as `entity_age_at`.
struct AgeClock {
    age_without_birth_date: Duration,
    seconds_since_birth: Option<i64>,
}

impl AgeClock {
    fn at(entity: &Entity, start: Timestamp) -> Self {
        AgeClock {
            age_without_birth_date: entity.age(),
            seconds_since_birth: entity
                .birth_date()
                .map(|birth_date| start.signed_seconds_since(birth_date)),
        }
    }

    fn advance(&mut self, gap_seconds: i64) {
        if let Some(seconds) = self.seconds_since_birth.as_mut() {
            *seconds += gap_seconds;
        }
    }

    fn age(&self) -> Duration {
        self.seconds_since_birth
            .map_or(self.age_without_birth_date, |seconds| {
                Duration::seconds(seconds.max(0).unsigned_abs())
            })
    }
}

impl<'w, 'a> Walk<'w, 'a> {
    fn start(inputs: &'w WalkInputs<'a>, form_memory: MemoryFormer<'w>, trace: bool) -> Self {
        let targets = TargetSource::for_contexts(inputs.contexts);
        Walk {
            inputs,
            form_memory,
            indices: DimensionIndices::find(),
            carries: start_carries(inputs, targets.reads_full_declared_state),
            residuals: vec![Residual::default(); ALL_STATE_VALUE_DIMENSIONS.len()],
            declared: inputs.entity.individual_state().clone(),
            after_event: inputs.entity.individual_state().clone(),
            targets,
            memories: MemoryPriming::new(inputs),
            formed_memories: Vec::with_capacity(inputs.effects.len()),
            gap_decay: GapDecayFactors::new(),
            next_effect: first_effect_after(inputs.effects, inputs.contexts.context_start()),
            age: AgeClock::at(inputs.entity, inputs.contexts.context_start()),
            terms: NonEventTerms::NONE,
            trace: trace.then(Vec::new),
        }
    }

    /// Declared times that are cuts: anchor, events (and the mood settle cuts
    /// after each), context versions, relationship formations, turning
    /// points (and the boost cuts after each), cultural shifts (and cuts
    /// along each one's ramp), betrayals (and the souring cuts after each)
    /// and the salience-fade cuts after each event's memory.
    fn declared_times(&self) -> Vec<Timestamp> {
        let inputs = self.inputs;
        let turning_points = inputs.contexts.contexts().flat_map(|context| {
            let chronosystem = context.chronosystem();
            let shifts = chronosystem.cultural_shifts().iter();
            let points = chronosystem.turning_points().iter();
            points
                .flat_map(|point| turning_point_cuts(point.timestamp))
                .chain(shifts.flat_map(|shift| cultural_shift_cuts(shift.start_timestamp)))
        });
        std::iter::once(inputs.anchor)
            .chain(inputs.effects.iter().map(|effect| effect.timestamp))
            .chain(mood_settle_cuts(inputs, inputs.effects))
            .chain(inputs.contexts.start_times())
            .chain(inputs.relationship_formed_times.iter().copied())
            .chain(turning_points)
            .chain(betrayal_cuts(inputs))
            .chain(memory_fade_cuts(inputs))
            .collect()
    }

    /// Steps every carry from `previous` to `cut` and adds the events at `cut`.
    fn advance_to(&mut self, previous: CountedTimestamp, cut: CountedTimestamp) {
        let gap = cut.signed_seconds_since(previous);
        self.age.advance(gap);
        self.gap_decay
            .set_gap(self.inputs.clock.elapsed(gap as f64));
        self.advance_carries();
        while self.next_effect < self.inputs.effects.len()
            && self.inputs.effects[self.next_effect].timestamp == cut.timestamp()
        {
            self.add_effect(self.next_effect);
            self.next_effect += 1;
        }
    }

    /// Steps every carry that can move over the current gap. When targets
    /// read the full declared state every carry tracks events; otherwise only
    /// mood (events and priming) and context dimensions can move, and every
    /// other carry stays all zero, so stepping it would change nothing.
    fn advance_carries(&mut self) {
        if self.targets.reads_full_declared_state {
            for carry in &mut self.carries {
                carry.advance(&mut self.gap_decay);
            }
            return;
        }
        for &index in &self.indices.mood_or_context {
            self.carries[index].advance(&mut self.gap_decay);
        }
    }

    fn add_effect(&mut self, effect_index: usize) {
        let effect = self.inputs.effects[effect_index];
        for (carry, dimension) in self.carries.iter_mut().zip(&ALL_STATE_VALUE_DIMENSIONS) {
            carry.add_event(dimension, &effect.deltas);
        }
        self.form_memory_after(effect_index);
    }

    /// Forms the memory of an event with the mood right after it. Before the
    /// anchor is reached the residuals are still 0, so that mood is the declared one.
    fn form_memory_after(&mut self, effect_index: usize) {
        let event_time = self.inputs.effects[effect_index].timestamp;
        let since_anchor = signed_seconds_between(self.inputs.anchor, event_time);
        let since_anchor = self.inputs.clock.elapsed(since_anchor);
        for index in self.indices.mood {
            let carry = &self.carries[index];
            let (acute, chronic) = carry.full_deltas(self.residuals[index], since_anchor);
            let value = (ALL_STATE_VALUE_DIMENSIONS[index].state_value_mut)(&mut self.after_event);
            value.set_base(carry.base as f32);
            value.set_acute_and_chronic_deltas(acute as f32, chronic as f32);
        }
        self.keep_memory_of(effect_index);
    }

    fn keep_memory_of(&mut self, effect_index: usize) {
        let memory = (self.form_memory)(effect_index, &self.after_event);
        let event_time = self.inputs.effects[effect_index].timestamp;
        let fade = MemoryFade::of_layer(Entity::layer_for_salience(memory.salience()));
        self.memories.add(&memory, event_time, fade);
        self.formed_memories
            .push(FormedMemory { event_time, memory });
    }

    /// Memories of the events at or before S (folded into the starting carries):
    /// each with the declared mood right after it, from base and events alone
    /// (context and priming are 0 before S).
    fn form_memories_before_start(&mut self) {
        let Some(first) = self.inputs.effects.first() else {
            return;
        };
        let before_first = first.timestamp - Duration::seconds(1);
        let mut mood_carries = self.mood_carries_at(before_first);
        let mut previous = before_first;
        for effect_index in 0..self.next_effect {
            let effect = self.inputs.effects[effect_index];
            let gap = effect.timestamp.signed_seconds_since(previous) as f64;
            let gap = self.inputs.clock.elapsed(gap);
            previous = effect.timestamp;
            self.add_effect_to_mood_carries(&mut mood_carries, &effect, gap);
            self.keep_memory_of(effect_index);
        }
    }

    /// Steps the mood carries by `gap` seconds, adds `effect`, and writes the
    /// declared mood after it into `after_event`.
    fn add_effect_to_mood_carries(
        &mut self,
        mood_carries: &mut [DimensionCarry; 3],
        effect: &DeclaredEventEffect,
        gap: f64,
    ) {
        for (carry, index) in mood_carries.iter_mut().zip(self.indices.mood) {
            let dimension = &ALL_STATE_VALUE_DIMENSIONS[index];
            self.gap_decay.set_gap(gap);
            carry.advance(&mut self.gap_decay);
            carry.add_event(dimension, &effect.deltas);
            carry.write_declared_into((dimension.state_value_mut)(&mut self.after_event));
        }
    }

    fn into_outcome(self) -> WalkOutcome {
        WalkOutcome {
            terms: self.terms,
            memories: self.formed_memories,
            trace: self.trace.unwrap_or_default(),
        }
    }

    /// Declared base and events of the three mood dimensions at `at`.
    fn mood_carries_at(&self, at: Timestamp) -> [DimensionCarry; 3] {
        let mut scratch = self.inputs.entity.individual_state().clone();
        let times = ProjectionTimes {
            anchor: self.inputs.anchor,
            at,
            clock: self.inputs.clock,
        };
        self.indices.mood.map(|index| {
            let dimension = &ALL_STATE_VALUE_DIMENSIONS[index];
            let anchor_value = (dimension.state_value_mut)(&mut scratch);
            DimensionCarry::with_events(anchor_value, dimension, self.inputs.effects, times)
        })
    }

    /// Records the anchor, retargets, and records the query if it falls in
    /// `[cut, next_cut)` (or after the last cut).
    fn at_segment_start(&mut self, cut: CountedTimestamp, next_cut: Option<CountedTimestamp>) {
        if cut.timestamp() == self.inputs.anchor {
            self.record_anchor();
        }
        let age = self.age.age();
        self.memories.add_anchor_memories_formed_by(age);
        let end = || CountedTimestamp::new(self.inputs.anchor.max(self.inputs.query));
        self.retarget(cut.timestamp(), age, next_cut.unwrap_or_else(end));
        let (cut, query) = (cut.timestamp(), self.inputs.query);
        if cut <= query && next_cut.is_none_or(|next| query < next.timestamp()) {
            let gap = self
                .inputs
                .clock
                .elapsed(signed_seconds_between(cut, query));
            self.record_query(gap);
        }
    }

    /// Terms at the anchor, and the residuals that memories after it need.
    fn record_anchor(&mut self) {
        let anchor_state = self.inputs.entity.individual_state();
        let mut scratch = anchor_state.clone();
        for (index, dimension) in ALL_STATE_VALUE_DIMENSIONS.iter().enumerate() {
            let carry = &self.carries[index];
            let anchor_value = (dimension.state_value_mut)(&mut scratch);
            self.terms.at_anchor[index] = carry.context + carry.priming;
            self.residuals[index] = Residual {
                acute: f64::from(anchor_value.acute_delta())
                    - carry.events_acute
                    - self.terms.at_anchor[index],
                chronic: f64::from(anchor_value.chronic_delta()) - carry.events_chronic,
            };
        }
        let cohort = cohort_terms(self.inputs.contexts.at(self.inputs.anchor));
        add_into(&mut self.terms.at_anchor, &cohort);
    }

    fn record_query(&mut self, gap_seconds: f64) {
        for (index, carry) in self.carries.iter().enumerate() {
            self.terms.at_query[index] = carry.other_terms_after(gap_seconds);
        }
        let cohort = cohort_terms(self.inputs.contexts.at(self.inputs.query));
        add_into(&mut self.terms.at_query, &cohort);
    }

    /// New context and priming targets at `cut`, read from the declared state.
    /// A state change mid-segment reaches the context gates only at the next segment start.
    fn retarget(&mut self, cut: Timestamp, age: Duration, segment_end: CountedTimestamp) {
        self.write_declared_state();
        let context = self.inputs.contexts.at(cut);
        let inputs = target_inputs(self.inputs, &self.declared, context, (cut, age));
        let result = self.targets.cache.target_for(&inputs);
        self.set_context_targets(&result.target);
        let priming_target = self.retarget_priming(segment_end);
        if let Some(trace) = self.trace.as_mut() {
            trace.push(SegmentTrace {
                start: cut,
                end: segment_end.timestamp(),
                context_target: result.target,
                priming_target,
                pad_bounds: context.compute_pad_bounds(),
                gates: result.gates,
            });
        }
    }

    fn set_context_targets(&mut self, target: &ContextTarget) {
        for dimension in ContextDimension::ALL {
            let carry = &mut self.carries[self.indices.context[dimension as usize]];
            carry.context_target = target.level(dimension);
        }
    }

    /// Priming targets from the memories formed so far and the declared mood.
    /// An undeclared low mood at the anchor (residual) does not prime (owner Q6).
    /// Memory fading and souring are read at the segment's end. Priming relaxes
    /// at the mood half-life (hours), so it tracks its target; inside a segment
    /// the fades move smoothly (events are cuts), and the end is where the
    /// segment is observed (the next cut or the query). Reading them at the
    /// start would lag a slow drift by a whole segment.
    ///
    /// `segment_end` is never before the segment's start: every cut lies in
    /// `[S, end]` and the last segment ends at `end`.
    fn retarget_priming(&mut self, segment_end: CountedTimestamp) -> PrimingDeltas {
        let valence = self.declared.mood().valence_effective();
        let priming = self
            .memories
            .sums
            .deltas_at_time(valence, segment_end, self.inputs.clock);
        self.carries[self.indices.valence].priming_target = f64::from(priming.valence_delta);
        self.carries[self.indices.arousal].priming_target = f64::from(priming.arousal_delta);
        priming
    }

    /// Writes the declared dimensions the targets read: valence for priming,
    /// and every dimension when context targets read the whole state.
    fn write_declared_state(&mut self) {
        if !self.targets.reads_full_declared_state {
            self.write_declared_dimension(self.indices.valence);
            return;
        }
        for index in 0..ALL_STATE_VALUE_DIMENSIONS.len() {
            self.write_declared_dimension(index);
        }
    }

    fn write_declared_dimension(&mut self, index: usize) {
        let value = (ALL_STATE_VALUE_DIMENSIONS[index].state_value_mut)(&mut self.declared);
        self.carries[index].write_declared_into(value);
    }
}

/// Chronic mood half-lives after an event during which the declared mood the
/// priming target reads is still moving (2^-10 is about 1e-3 of the event's hit).
const MOOD_SETTLE_HALF_LIVES: u32 = 10;

/// Cuts at each chronic mood half-life (in real time on the species clock)
/// for `MOOD_SETTLE_HALF_LIVES` after every event, so the priming target
/// follows the mood as it settles instead of staying frozen at the post-event
/// mood until the next month start.
fn mood_settle_cuts<'e>(
    inputs: &WalkInputs<'_>,
    effects: &'e [DeclaredEventEffect],
) -> impl Iterator<Item = Timestamp> + 'e {
    let valence = inputs.entity.individual_state().mood().valence();
    let step = valence
        .chronic_decay_half_life()
        .map(|half_life| inputs.clock.real_time_for(half_life));
    step.into_iter().flat_map(move |step| {
        effects.iter().flat_map(move |effect| {
            (1..=MOOD_SETTLE_HALF_LIVES)
                .map(move |count| effect.timestamp + step * u64::from(count))
        })
    })
}

/// Gap in days from a turning point to the first cut after it.
const TURNING_POINT_FIRST_GAP_DAYS: f64 = 2.0;
/// Half-life of the turning-point plasticity boost
/// (`ChronosystemContext::turning_point_plasticity_boost`).
const TURNING_POINT_BOOST_HALF_LIFE_DAYS: f64 = 180.0;
/// Gaps this long or longer are left to the month-start cuts.
const TURNING_POINT_LONGEST_GAP_DAYS: f64 = 28.0;

/// A turning point and cuts after it. The boost fades by half every 180 days,
/// so how fast it changes halves too; each gap doubles every 180 days after
/// the turning point, which keeps the change within one segment about the same.
fn turning_point_cuts(turning_point: Timestamp) -> Vec<Timestamp> {
    fading_input_cuts(
        turning_point,
        TURNING_POINT_FIRST_GAP_DAYS,
        TURNING_POINT_BOOST_HALF_LIFE_DAYS,
    )
}

/// `start` and cuts after it for an input that fades by half every
/// `half_life_days`: the first gap is `first_gap_days` and each gap doubles
/// every half-life, up to the month-start cuts (`TURNING_POINT_LONGEST_GAP_DAYS`).
fn fading_input_cuts(start: Timestamp, first_gap_days: f64, half_life_days: f64) -> Vec<Timestamp> {
    let mut cuts = vec![start];
    let mut offset_days = 0.0_f64;
    loop {
        let gap_days = first_gap_days * (offset_days / half_life_days).exp2();
        if gap_days >= TURNING_POINT_LONGEST_GAP_DAYS {
            return cuts;
        }
        offset_days += gap_days;
        cuts.push(days_after(start, offset_days));
    }
}

/// `start` plus `days` (fractional), rounded to the second.
fn days_after(start: Timestamp, days: f64) -> Timestamp {
    start + Duration::seconds((days * 86_400.0).round() as u64)
}

/// Gap in days (species clock) from a betrayal to the first souring cut after it.
const BETRAYAL_FIRST_GAP_DAYS: f64 = 2.0;

/// Each betrayal and cuts after it while its souring of earlier memories
/// (reappraisal half-life, real time on the species clock) still moves.
fn betrayal_cuts<'i>(inputs: &'i WalkInputs<'_>) -> impl Iterator<Item = Timestamp> + 'i {
    let clock = inputs.clock;
    let half_life_days = clock.real_elapsed(BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS);
    let first_gap_days = clock.real_elapsed(BETRAYAL_FIRST_GAP_DAYS);
    inputs
        .betrayals
        .iter()
        .flat_map(move |betrayal| fading_input_cuts(betrayal.at, first_gap_days, half_life_days))
}

/// Gap in days (species clock) from an event to the first salience-fade cut after it.
const MEMORY_FADE_FIRST_GAP_DAYS: f64 = 1.0;

/// Cuts after each event whose memory fades, while its salience still fades
/// fast (`DEFAULT_SALIENCE_HALF_LIFE_DAYS`, real time on the species clock).
fn memory_fade_cuts<'i>(inputs: &'i WalkInputs<'_>) -> impl Iterator<Item = Timestamp> + 'i {
    let clock = inputs.clock;
    let half_life_days = clock.real_elapsed(f64::from(DEFAULT_SALIENCE_HALF_LIFE_DAYS));
    let first_gap_days = clock.real_elapsed(MEMORY_FADE_FIRST_GAP_DAYS);
    inputs
        .fading_memory_times
        .iter()
        .flat_map(move |&formed_at| fading_input_cuts(formed_at, first_gap_days, half_life_days))
}

/// Gap in days between cuts along a cultural shift's linear ramp.
const CULTURAL_SHIFT_GAP_DAYS: f64 = 14.0;

/// A cultural shift's start, evenly spaced cuts along its ramp, and its end:
/// the macrosystem moves linearly the whole time, so the target read at each
/// cut must not be held for a whole month.
fn cultural_shift_cuts(start: Timestamp) -> Vec<Timestamp> {
    let gaps = (CULTURAL_SHIFT_RAMP_DAYS / CULTURAL_SHIFT_GAP_DAYS).ceil() as u64;
    (0..=gaps)
        .map(|count| {
            let offset_days =
                (count as f64 * CULTURAL_SHIFT_GAP_DAYS).min(CULTURAL_SHIFT_RAMP_DAYS);
            days_after(start, offset_days)
        })
        .collect()
}

/// Inputs of the context target at `cut`, where the person is `age` old.
fn target_inputs<'t>(
    inputs: &WalkInputs<'_>,
    declared_state: &'t IndividualState,
    context: &'t EcologicalContext,
    (cut, age): (Timestamp, Duration),
) -> ContextTargetInputs<'t> {
    let entity = inputs.entity;
    let age_years = age.as_years() as f64;
    let active = inputs
        .relationship_formed_times
        .partition_point(|formed| *formed <= cut);
    ContextTargetInputs {
        context,
        declared_state,
        relationship_quality: relationship_quality_with(active),
        life_stage: LifeStage::from_age_years_for_species(entity.species(), age_years),
        age_years,
        timestamp: cut,
    }
}

/// Carries at S. Events are carried for the mood dimensions (memories read
/// the mood after each event) and, when targets read the whole declared state,
/// for every dimension.
fn start_carries(inputs: &WalkInputs<'_>, reads_full_declared_state: bool) -> Vec<DimensionCarry> {
    let mut scratch = inputs.entity.individual_state().clone();
    ALL_STATE_VALUE_DIMENSIONS
        .iter()
        .map(|dimension| {
            let anchor_value = (dimension.state_value_mut)(&mut scratch);
            let is_mood = matches!(dimension.state_path, Some(StatePath::Mood(_)));
            let tracks_events = is_mood || reads_full_declared_state;
            DimensionCarry::start(anchor_value, dimension, inputs, tracks_events)
        })
        .collect()
}

/// Index of the first effect after `start` (effects at or before it are in the starting carries).
fn first_effect_after(effects: &[DeclaredEventEffect], start: Timestamp) -> usize {
    effects.partition_point(|effect| effect.timestamp <= start)
}

/// The cohort offset's attachment part, per dimension (HEXACO is handled by the caller).
fn cohort_terms(context: &EcologicalContext) -> [f64; ALL_STATE_VALUE_DIMENSIONS.len()] {
    let offset = cohort_offset(context);
    let mut scratch = IndividualState::new();
    scratch
        .attachment_mut()
        .add_anxiety_delta(offset.attachment_anxiety);
    scratch
        .attachment_mut()
        .add_avoidance_delta(offset.attachment_avoidance);
    let mut terms = [0.0; ALL_STATE_VALUE_DIMENSIONS.len()];
    for (term, dimension) in terms.iter_mut().zip(&ALL_STATE_VALUE_DIMENSIONS) {
        *term = f64::from((dimension.state_value_mut)(&mut scratch).acute_delta());
    }
    terms
}

fn add_into(
    terms: &mut [f64; ALL_STATE_VALUE_DIMENSIONS.len()],
    extra: &[f64; ALL_STATE_VALUE_DIMENSIONS.len()],
) {
    for (term, more) in terms.iter_mut().zip(extra) {
        *term += more;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::segment_grid::next_month_start;
    use crate::context::{ContextChange, Microsystem, WorkContext};
    use crate::entity::EntityBuilder;
    use crate::enums::{ContextPath, MacrosystemPath, Species};
    use crate::memory::{EmotionalSnapshot, MemoryLayer, MemoryTag};
    use crate::simulation::Simulation;
    use crate::types::{MemoryId, MicrosystemId};

    fn at(year: i32, month: u32, day: u32) -> Timestamp {
        Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
    }

    fn worker(id: &str) -> Entity {
        let mut entity = EntityBuilder::new()
            .id(id)
            .species(Species::Human)
            .age(Duration::years(30))
            .build()
            .unwrap();
        entity.context_mut().add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(WorkContext::default()),
        );
        entity
    }

    fn trace_of(entity: Entity, anchor: Timestamp, query: Timestamp) -> Vec<SegmentTrace> {
        let mut sim = Simulation::new(anchor);
        let id = sim.add_entity(entity, anchor);
        sim.entity(&id)
            .unwrap()
            .segment_trace(query, GridResolution::Monthly)
    }

    #[test]
    fn six_hundred_monthly_relaxations_match_the_closed_form() {
        let half_life_seconds = 90.0 * 86_400.0;
        let target = 0.37;
        let start = at(2000, 1, 1);
        let mut term = 0.0;
        let mut previous = start;
        let mut cut = start;
        for _ in 0..600 {
            cut = next_month_start(cut);
            let gap = signed_seconds_between(previous, cut);
            term = relax(term, target, 0.5_f64.powf(gap / half_life_seconds));
            previous = cut;
        }
        let total = signed_seconds_between(start, cut);
        let closed_form = target * (1.0 - 0.5_f64.powf(total / half_life_seconds));
        assert!((term - closed_form).abs() < 1e-5);
    }

    #[test]
    fn relax_holds_a_term_that_already_equals_its_target() {
        assert_eq!(relax(0.25, 0.25, 0.5), 0.25);
        assert!((relax(0.0, 0.4, 0.5) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn context_targets_read_declared_state_not_the_anchor_residual() {
        let anchor = at(2024, 1, 1);
        let query = at(2026, 1, 1);
        let plain = worker("plain");
        let mut with_residual = worker("plain");
        let needs = with_residual.individual_state_mut().needs_mut();
        needs.add_stress_delta(0.4);
        with_residual
            .individual_state_mut()
            .social_cognition_mut()
            .add_loneliness_delta(0.3);

        let plain_trace = trace_of(plain, anchor, query);
        let residual_trace = trace_of(with_residual, anchor, query);
        assert!(plain_trace.len() > 20);
        assert_eq!(plain_trace, residual_trace);
    }

    #[test]
    fn anchor_memories_prime_only_from_the_age_they_formed() {
        let anchor = at(2024, 1, 1);
        let mut entity = EntityBuilder::new()
            .id("rememberer")
            .species(Species::Human)
            .birth_date(at(1994, 1, 1))
            .age(Duration::years(30))
            .build()
            .unwrap();
        entity.context_mut().add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(WorkContext::default()),
        );
        let grief = MemoryEntry::new(
            MemoryId::new("loss").unwrap(),
            anchor - at(1994, 1, 1),
            "loss",
        )
        .with_tags(vec![MemoryTag::Betrayal])
        .with_emotional_snapshot(EmotionalSnapshot::new(-0.8, 0.6, -0.4))
        .with_salience(0.9);
        entity.memories_mut().add(MemoryLayer::LongTerm, grief);
        let mut sim = Simulation::new(anchor);
        let id = sim.add_entity(entity, anchor);
        let earlier = at(2023, 1, 1);
        let path = ContextPath::Macrosystem(MacrosystemPath::CulturalStress);
        sim.add_context_change(
            id.clone(),
            ContextChange::SetValue { path, value: 0.6 },
            earlier,
        );
        let trace = sim
            .entity(&id)
            .unwrap()
            .segment_trace(at(2024, 6, 1), GridResolution::Monthly);

        let before_anchor = trace
            .iter()
            .find(|segment| segment.start == earlier)
            .unwrap();
        let from_anchor = trace
            .iter()
            .find(|segment| segment.start == anchor)
            .unwrap();
        assert_eq!(before_anchor.priming_target.valence_delta, 0.0);
        assert!(from_anchor.priming_target.valence_delta < 0.0);
    }

    #[test]
    fn joining_a_setting_mid_walk_is_a_microsystem_gate_flip_at_that_time() {
        let anchor = at(2024, 1, 1);
        let joined = at(2024, 7, 15);
        let mut sim = Simulation::new(anchor);
        let id = sim.add_entity(worker("joiner"), anchor);
        let club = ContextChange::EnterMicrosystem {
            id: MicrosystemId::new("club").unwrap(),
            microsystem: Microsystem::new_work(WorkContext::default()),
        };
        sim.add_context_change(id.clone(), club, joined);
        let trace = sim
            .entity(&id)
            .unwrap()
            .segment_trace(at(2025, 1, 1), GridResolution::Monthly);

        let flips = gate_flips(&trace);
        assert!(flips.contains(&GateFlip {
            at: joined,
            gate: FlippedGate::Microsystem
        }));
        assert!(flips.iter().all(|flip| flip.at == joined));
    }

    #[test]
    fn events_before_the_anchor_are_walked_and_mood_settles_on_daily_cuts_after_each() {
        let anchor = at(2024, 1, 1);
        let quarrel = Timestamp::from_ymd_hms(2023, 6, 10, 15, 0, 0);
        let mut sim = Simulation::new(anchor);
        let id = sim.add_entity(worker("settler"), anchor);
        let path = ContextPath::Macrosystem(MacrosystemPath::CulturalStress);
        let earlier = at(2023, 1, 1);
        sim.add_context_change(
            id.clone(),
            ContextChange::SetValue { path, value: 0.6 },
            earlier,
        );
        let event = crate::event::EventBuilder::new(
            crate::types::EventId::new("quarrel").unwrap(),
            crate::enums::EventType::ExperienceConflictFamily,
        )
        .target(id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        sim.add_event(event, quarrel);
        let trace = sim
            .entity(&id)
            .unwrap()
            .segment_trace(at(2024, 3, 1), GridResolution::Monthly);

        let starts: Vec<Timestamp> = trace.iter().map(|segment| segment.start).collect();
        assert!(starts.contains(&quarrel));
        let chronic_mood_half_life = Duration::days(1);
        for count in 1..=u64::from(MOOD_SETTLE_HALF_LIVES) {
            assert!(starts.contains(&(quarrel + chronic_mood_half_life * count)));
        }
        let eleventh = quarrel + chronic_mood_half_life * (u64::from(MOOD_SETTLE_HALF_LIVES) + 1);
        assert!(!starts.contains(&eleventh));
    }

    #[test]
    fn turning_point_cuts_widen_as_the_boost_fades_until_months_take_over() {
        let turning_point = at(2012, 5, 2);
        let cuts = turning_point_cuts(turning_point);
        assert_eq!(cuts[0], turning_point);
        assert_eq!(cuts[1], turning_point + Duration::days(2));
        assert_eq!(cuts.len(), 1 + 122);
        let gaps: Vec<i64> = cuts
            .windows(2)
            .map(|pair| pair[1].signed_seconds_since(pair[0]))
            .collect();
        assert!(gaps.windows(2).all(|pair| pair[1] >= pair[0]));
        assert!(*gaps.last().unwrap() < 28 * 86_400);
    }

    #[test]
    fn cultural_shift_cuts_span_the_whole_ramp_evenly() {
        let start = at(2010, 5, 2);
        let cuts = cultural_shift_cuts(start);
        assert_eq!(cuts[0], start);
        assert_eq!(cuts[1], start + Duration::days(14));
        assert_eq!(*cuts.last().unwrap(), start + Duration::days(1825));
        assert_eq!(cuts.len(), 132);
    }

    #[test]
    fn declared_turning_points_and_cultural_shifts_add_their_cuts_to_the_walk() {
        use crate::context::{CulturalShift, TurningPoint, TurningPointDomain};
        let anchor = at(2024, 1, 1);
        let turning_point = at(2024, 2, 10);
        let shift_start = at(2024, 3, 7);
        let mut entity = worker("changer");
        let chronosystem = entity.context_mut().chronosystem_mut();
        chronosystem.add_turning_point(TurningPoint {
            event_id: crate::types::EventId::new("new_start").unwrap(),
            timestamp: turning_point,
            domain: TurningPointDomain::Identity,
            magnitude: 1.0,
        });
        chronosystem.add_cultural_shift(
            CulturalShift::new(shift_start).with_target(MacrosystemPath::PowerDistance, 0.3),
        );
        let starts: Vec<Timestamp> = trace_of(entity, anchor, at(2025, 1, 1))
            .iter()
            .map(|segment| segment.start)
            .collect();
        assert!(starts.contains(&(turning_point + Duration::days(2))));
        assert!(starts.contains(&(shift_start + Duration::days(14))));
    }

    #[test]
    fn every_gate_that_changes_between_two_segments_is_listed() {
        let closed = ContextGates {
            reciprocity_gate_open: false,
            withdrawal_active: false,
            microsystem_gates_open: vec![false],
        };
        let open = ContextGates {
            reciprocity_gate_open: true,
            withdrawal_active: true,
            microsystem_gates_open: vec![true],
        };
        let when = at(2024, 2, 1);
        let gates: Vec<FlippedGate> = flips_between(&closed, &open, when)
            .into_iter()
            .map(|flip| flip.gate)
            .collect();
        assert_eq!(
            gates,
            vec![
                FlippedGate::Reciprocity,
                FlippedGate::Withdrawal,
                FlippedGate::Microsystem
            ]
        );
        assert!(flips_between(&open, &open, when).is_empty());
    }

    #[test]
    fn touched_paths_are_every_context_dimension_and_arousal() {
        let paths = context_or_priming_touched_paths();
        assert_eq!(paths.len(), ContextDimension::ALL.len() + 1);
        assert!(paths.contains(&StatePath::Mood(MoodPath::Arousal)));
    }

    #[test]
    fn relationship_quality_rises_with_relationships_up_to_five() {
        assert!((relationship_quality_with(0) - 0.3).abs() < 1e-12);
        assert!((relationship_quality_with(1) - 0.6).abs() < 1e-12);
        assert!((relationship_quality_with(9) - 1.0).abs() < 1e-12);
    }

    fn memory_at_age(years: u64) -> MemoryEntry {
        MemoryEntry::new(
            MemoryId::new("first_job").unwrap(),
            Duration::years(years),
            "First job",
        )
    }

    #[test]
    fn anchor_memory_formed_at_uses_birth_date_when_known() {
        let entity = EntityBuilder::new()
            .id("born")
            .species(Species::Human)
            .age(Duration::years(30))
            .birth_date(at(1994, 1, 1))
            .build()
            .unwrap();
        let formed = anchor_memory_formed_at(&entity, at(2024, 1, 1), &memory_at_age(20));
        assert_eq!(formed, at(1994, 1, 1) + Duration::years(20));
    }

    #[test]
    fn anchor_memory_formed_at_moves_from_the_anchor_without_birth_date() {
        let entity = worker("no_birth_date");
        let anchor = at(2024, 1, 1);
        let earlier = anchor_memory_formed_at(&entity, anchor, &memory_at_age(20));
        assert_eq!(earlier, anchor - Duration::years(10));
        let later = anchor_memory_formed_at(&entity, anchor, &memory_at_age(32));
        assert_eq!(later, anchor + Duration::years(2));
    }

    #[test]
    fn betrayal_cuts_follow_the_reappraisal_half_life_on_the_species_clock() {
        let start = at(2024, 3, 1);
        let human = fading_input_cuts(start, BETRAYAL_FIRST_GAP_DAYS, 30.0);
        assert_eq!(human[0], start);
        assert_eq!(human[1], start + Duration::days(2));
        let longest_gap = human
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .max()
            .unwrap();
        assert!(longest_gap < Duration::days(28));
    }

    /// Forty years of one good and one bad event a year, age 25 to 65: peer
    /// inclusion each March and peer rejection each September. The pair is
    /// balanced in valence: both are non-chronic with the same valence
    /// permanence (0.06), and rejection's severity is set so its valence
    /// impact matches inclusion's (0.38 × 0.645 ≈ 0.35 × 0.7). So the priming
    /// `state_at` applies (the walk's priming target) should not sit at the
    /// ±0.2 cap. Replaces the integration test that read
    /// `compute_priming_deltas`, a path `state_at` does not use, and an
    /// unbalanced event mix (ledger: B1 both times).
    #[test]
    fn long_mixed_life_does_not_pin_priming() {
        use crate::enums::EventType;
        use crate::event::EventBuilder;
        use crate::types::{EntityId, EventId};
        let inclusion_severity = 0.7;
        let rejection_severity = inclusion_severity * 0.35 / 0.38;
        let snapshot = at(1985, 1, 1);
        let mut sim = Simulation::new(snapshot);
        let ruth = EntityBuilder::new()
            .id("ruth")
            .species(Species::Human)
            .birth_date(at(1960, 1, 1))
            .age(Duration::years(25))
            .build()
            .unwrap();
        let ruth_id = sim.add_entity(ruth, snapshot);
        for year in 1985..2025 {
            let kinds = [
                (
                    EventType::ExperienceInclusionPeer,
                    "included",
                    3,
                    inclusion_severity,
                ),
                (
                    EventType::ExperienceRejectionPeer,
                    "rejected",
                    9,
                    rejection_severity,
                ),
            ];
            for (kind, label, month, severity) in kinds {
                let event =
                    EventBuilder::new(EventId::new(format!("{label}_{year}")).unwrap(), kind)
                        .target(EntityId::new("ruth").unwrap())
                        .severity(severity)
                        .build()
                        .unwrap();
                sim.add_event(event, at(year, month, 1));
            }
        }

        let handle = sim.entity(&ruth_id).unwrap();
        let priming_by_decade: Vec<(i32, f32)> = [1995, 2005, 2015, 2025]
            .into_iter()
            .map(|decade_end| {
                let trace = handle.segment_trace(at(decade_end, 1, 1), GridResolution::Monthly);
                let last_segment = trace.last().expect("a segment before the query");
                (decade_end, last_segment.priming_target.valence_delta)
            })
            .collect();
        let pinned = priming_by_decade
            .iter()
            .any(|(_, valence)| valence.abs() >= 0.9 * 0.2);
        assert!(!pinned, "priming by decade: {priming_by_decade:?}");
    }
}
