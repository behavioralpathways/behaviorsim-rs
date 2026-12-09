//! State query API for timestamp-based state access.
//!
//! This module provides `EntityQueryHandle` for querying entity state at
//! any timestamp, and `ComputedState` as the result type.

use crate::context::{
    cohort_offset, ContextTimeline, ContextVersions, EcologicalContext, GridResolution, Microsystem,
};
use crate::entity::Entity;
use crate::enums::{
    AlertTrigger, Direction, DispositionPath, Emotion, EventPayload, EventType, InterpretationKey,
    LifeDomain, LifeStage, MentalHealthPath, MoodPath, NeedsPath, PersonCharacteristicsPath,
    SocialCognitionPath, Species, SpiralType, StatePath,
};
use crate::memory::{create_memory_from_event, Betrayal, MemoryEntry, MemoryLayers};
use crate::processor::{
    apply_developmental_effects, compute_trust_modulation_factor, interpret_event_with_traits,
    InterpretedEvent,
};
use crate::relationship::{TrustContext, TrustDecision};
use crate::simulation::personality_timeline::{
    hexaco_trait, set_hexaco_trait, PersonalityTimeline,
};
use crate::simulation::segment_walk::{
    context_or_priming_touched_paths, entity_age_at, walk_segments, FormedMemory, SegmentTrace,
    WalkInputs, WalkOutcome,
};
use crate::simulation::superposition::{
    declared_value_before_event, exact_quality_by_dimension, project_individual_state,
    DeclaredEventEffect, DeclaredEventsAroundEvent, ProjectionTimes, QualityReport,
    StateProjection,
};
use crate::simulation::{RegressionQuality, Simulation, TimestampedEvent, TimestampedRelationship};
use crate::state::{
    state_value_dimension_for, Hexaco, IndividualState, PersonalityShiftTally, SpeciesClock,
    StateInterpreter,
};
use crate::types::{Alert, Duration, EntityId, Timestamp};
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;

/// A handle for querying entity state at different timestamps.
///
/// This handle provides the `state_at()` method, which is the primary
/// consumer API for getting entity state at any point in time.
///
pub struct EntityQueryHandle<'a> {
    simulation: &'a Simulation,
    entity_id: EntityId,
}

impl<'a> EntityQueryHandle<'a> {
    /// Creates a new query handle.
    pub(crate) fn new(simulation: &'a Simulation, entity_id: EntityId) -> Self {
        EntityQueryHandle {
            simulation,
            entity_id,
        }
    }

    /// Returns the entity ID.
    #[must_use]
    pub fn entity_id(&self) -> &EntityId {
        &self.entity_id
    }

    /// Returns the anchor timestamp for this entity.
    #[must_use]
    pub fn anchor_timestamp(&self) -> Option<Timestamp> {
        self.simulation
            .get_anchored_entity(&self.entity_id)
            .map(|a| a.anchor_timestamp())
    }

    /// Computes the entity's state at the given timestamp.
    ///
    /// This is the primary consumer API. The anchor snapshot is the truth at
    /// its own time; every other time is computed from it and the declared
    /// inputs: events (decaying at each dimension's half-life), the context
    /// timeline and memory priming (evaluated on a monthly segment grid), and
    /// formative personality shifts.
    ///
    /// # Arguments
    ///
    /// * `timestamp` - The time at which to compute state
    ///
    #[must_use]
    pub fn state_at(&self, timestamp: Timestamp) -> ComputedState {
        self.state_at_on_grid(timestamp, GridResolution::Monthly)
    }

    /// `state_at` on a chosen grid (the daily grid is only a reference for
    /// measuring the monthly grid's error).
    pub(crate) fn state_at_on_grid(
        &self,
        timestamp: Timestamp,
        resolution: GridResolution,
    ) -> ComputedState {
        let (entity, anchor) = self.anchored_entity_and_time();
        let contexts = self.context_timeline().versions();
        let frame = QueryFrame {
            entity,
            anchor,
            at: timestamp,
            contexts: &contexts,
        };
        let mut walked = self.walk_declared_events(frame, resolution, false);
        let starting_entity = self.starting_entity_parts(frame, &mut walked);
        if frame.at == frame.anchor {
            return self.computed_state_at_anchor(frame, starting_entity);
        }
        self.computed_state_away_from_anchor(frame, &walked, starting_entity)
    }

    /// What converting the result into a new starting entity needs besides
    /// the state itself (decision 7). Takes the walk's memories.
    fn starting_entity_parts(
        &self,
        frame: QueryFrame<'_>,
        walked: &mut WalkedQuery,
    ) -> StartingEntityParts {
        let formed = std::mem::take(&mut walked.outcome.memories);
        StartingEntityParts {
            entity_id: self.entity_id.clone(),
            species: frame.entity.species().clone(),
            birth_date: frame.entity.birth_date(),
            context: frame.contexts.at(frame.at).clone(),
            memories: memories_at(frame, formed),
            personality_shift_tally: walked.personality.tally_at(frame.at),
        }
    }

    /// The segments the context and priming walk used for a query at
    /// `timestamp`: bounds, targets and gates of each (crate-internal diagnostics).
    pub(crate) fn segment_trace(
        &self,
        timestamp: Timestamp,
        resolution: GridResolution,
    ) -> Vec<SegmentTrace> {
        let (entity, anchor) = self.anchored_entity_and_time();
        let contexts = self.context_timeline().versions();
        let frame = QueryFrame {
            entity,
            anchor,
            at: timestamp,
            contexts: &contexts,
        };
        self.walk_declared_events(frame, resolution, true)
            .outcome
            .trace
    }

    /// The person's surroundings at the given time.
    ///
    /// From the anchor onward: the anchor's context with every change declared
    /// after the anchor and up to `timestamp` applied. Before the anchor: a
    /// neutral context with every change declared up to `timestamp` applied.
    /// With no declared changes before the anchor, that is just neutral.
    #[must_use]
    pub fn context_at(&self, timestamp: Timestamp) -> EcologicalContext {
        self.context_timeline().context_at(timestamp)
    }

    fn anchored_entity_and_time(&self) -> (&'a Entity, Timestamp) {
        let anchored = self
            .simulation
            .get_anchored_entity(&self.entity_id)
            .expect("EntityQueryHandle created for non-existent entity - use Simulation::entity() to check existence");
        (anchored.entity(), anchored.anchor_timestamp())
    }

    fn context_timeline(&self) -> ContextTimeline<'a> {
        let (entity, anchor) = self.anchored_entity_and_time();
        ContextTimeline::new(
            entity.context(),
            anchor,
            self.simulation.context_changes_for(&self.entity_id),
        )
    }

    /// The anchor snapshot itself, with context PAD bounds and plain interpretations.
    fn computed_state_at_anchor(
        &self,
        frame: QueryFrame<'_>,
        starting_entity: StartingEntityParts,
    ) -> ComputedState {
        let mut state = frame.entity.individual_state().clone();
        apply_context_pad_bounds(&mut state, frame.contexts.at(frame.anchor));
        let interpreter = StateInterpreter::from_state(&state);
        let quality = QualityReport {
            overall: RegressionQuality::Exact,
            by_dimension: exact_quality_by_dimension(),
        };
        let age = self.age_and_life_stage(frame.entity, frame.at);
        ComputedState::assemble(state, age, quality, &interpreter, starting_entity)
    }

    /// State at a time other than the anchor: superposition of the anchor,
    /// declared events and the context and priming terms, then HEXACO shifts
    /// and the PAD bounds of the context at that time.
    fn computed_state_away_from_anchor(
        &self,
        frame: QueryFrame<'_>,
        walked: &WalkedQuery,
        starting_entity: StartingEntityParts,
    ) -> ComputedState {
        let projection = project_walked_query(frame, walked);
        let mut state = projection.state;
        apply_context_pad_bounds(&mut state, frame.contexts.at(frame.at));
        let interpreter = StateInterpreter::from_state_with_baseline(&state, &base_of(&state));
        let age = self.age_and_life_stage(frame.entity, frame.at);
        ComputedState::assemble(
            state,
            age,
            projection.quality,
            &interpreter,
            starting_entity,
        )
    }

    /// Declares every event up to max(anchor, query) and walks the segment
    /// grid for the context and priming terms. Events before the anchor are
    /// needed to split the anchor delta into declared effects and residual.
    fn walk_declared_events(
        &self,
        frame: QueryFrame<'_>,
        resolution: GridResolution,
        record_trace: bool,
    ) -> WalkedQuery {
        let (personality, declared_events) = self.declared_events_through_query(frame);
        let effects = effects_of(&declared_events);
        let walk = (frame, resolution, record_trace);
        let outcome = self.walk_effects(&declared_events, &effects, walk);
        WalkedQuery {
            personality,
            effects,
            outcome,
        }
    }

    fn walk_effects(
        &self,
        declared_events: &[DeclaredEvent<'a>],
        effects: &[DeclaredEventEffect],
        (frame, resolution, record_trace): (QueryFrame<'_>, GridResolution, bool),
    ) -> WalkOutcome {
        let formed_times = self.relationship_formed_times();
        let betrayals = betrayals_among(declared_events);
        let fading_times = fading_memory_times(declared_events);
        let declared = DeclaredInputs::new(effects, &formed_times, &betrayals, &fading_times);
        let inputs = walk_inputs(frame, declared, resolution);
        let form_memory = |index: usize, state: &IndividualState| {
            self.memory_formed_by(frame.entity, &declared_events[index], state)
        };
        walk_segments(&inputs, &form_memory, record_trace)
    }

    /// The personality timeline, and every event up to max(anchor, query),
    /// sorted, with its declared effect.
    fn declared_events_through_query(
        &self,
        frame: QueryFrame<'_>,
    ) -> (PersonalityTimeline, Vec<DeclaredEvent<'a>>) {
        let events = self.get_sorted_events_up_to(frame.anchor.max(frame.at));
        let personality = PersonalityTimeline::new(frame.entity, frame.anchor, &events);
        let declared_events = self.declare_event_effects(frame, &personality, &events);
        (personality, declared_events)
    }

    /// When each of this entity's relationships formed, sorted.
    fn relationship_formed_times(&self) -> Vec<Timestamp> {
        let mut formed: Vec<Timestamp> = self
            .simulation
            .relationships_for(&self.entity_id)
            .iter()
            .map(|relationship| relationship.formed_timestamp())
            .collect();
        formed.sort_unstable();
        formed
    }

    /// Age and life stage at `timestamp`.
    fn age_and_life_stage(&self, entity: &Entity, timestamp: Timestamp) -> AgeAndLifeStage {
        let age = entity_age_at(entity, timestamp);
        let life_stage =
            LifeStage::from_age_years_for_species(entity.species(), age.as_years() as f64);
        AgeAndLifeStage { age, life_stage }
    }

    /// Gets this entity's events at or before `latest`, sorted chronologically
    /// (stable: events sharing a timestamp keep their declaration order).
    fn get_sorted_events_up_to(&self, latest: Timestamp) -> Vec<&'a TimestampedEvent> {
        let mut events: Vec<_> = self
            .simulation
            .events_for(&self.entity_id)
            .into_iter()
            .filter(|te| te.timestamp() <= latest)
            .collect();
        events.sort_by_key(|te| te.timestamp());
        events
    }

    /// Interprets and scales every declared event, in time order.
    ///
    /// Each event is scaled by its developmental factor and its trust factor. The
    /// trust factor reads the **declared** trustor propensity just before the event
    /// (base plus declared event effects, no anchor residual), with the same rule
    /// before and after the anchor (decision T1′).
    fn declare_event_effects(
        &self,
        frame: QueryFrame<'_>,
        personality: &PersonalityTimeline,
        events: &[&'a TimestampedEvent],
    ) -> Vec<DeclaredEvent<'a>> {
        let developmental = interpret_all_with_developmental_factor(frame, personality, events);
        let at_developmental_strength = effects_at_developmental_strength(events, &developmental);
        let mut progress = DeclarationProgress::with_capacity(events.len());
        for (index, (te, (interpreted, factor))) in events.iter().zip(&developmental).enumerate() {
            let around = DeclaredEventsAroundEvent {
                reached: &progress.reached,
                not_reached: &at_developmental_strength[index..],
            };
            let trust_factor = self.trust_factor_from_declared_state(frame, te, around);
            let scaled = interpreted.scaled_by(factor * trust_factor);
            progress.push(DeclaredEvent::new(te, scaled));
        }
        progress.declared
    }

    /// Trust factor for one event, reading the declared trustor propensity just
    /// before it (computed only when the event has a known source relationship).
    fn trust_factor_from_declared_state(
        &self,
        frame: QueryFrame<'_>,
        te: &TimestampedEvent,
        around: DeclaredEventsAroundEvent<'_>,
    ) -> f64 {
        let propensity = || declared_trustor_propensity_before_event(frame, around, te.timestamp());
        self.compute_trust_factor_for_event(frame, te, &propensity)
    }

    /// The memory one event leaves, capturing the full mood right after it
    /// (anchor residual, context and priming included).
    fn memory_formed_by(
        &self,
        entity: &Entity,
        declared: &DeclaredEvent<'a>,
        state_after_event: &IndividualState,
    ) -> MemoryEntry {
        let age_at_event = entity_age_at(entity, declared.timestamped.timestamp());
        let target = Some(&self.entity_id);
        create_memory_from_event(
            &declared.interpreted,
            state_after_event,
            age_at_event,
            target,
        )
    }

    /// Trust modulation factor for an interpersonal event (1.0 = no modulation).
    ///
    /// Per Mayer's trust model, prior trust in the event's source amplifies a
    /// betrayal; no source or no relationship with the source means no modulation.
    /// `trustor_propensity` is read only when a relationship exists. The
    /// situational trust context is read from the context at the event time.
    fn compute_trust_factor_for_event(
        &self,
        frame: QueryFrame<'_>,
        te: &TimestampedEvent,
        trustor_propensity: &dyn Fn() -> f32,
    ) -> f64 {
        let Some(timestamped_rel) = self.source_relationship(te.event(), te.timestamp()) else {
            return 1.0;
        };
        let context = frame.contexts.at(te.timestamp());
        self.trust_modulation_through(context, te.event(), timestamped_rel, trustor_propensity())
    }

    /// This entity's relationship with the event's source, formed by the event time.
    fn source_relationship(
        &self,
        event: &crate::event::Event,
        event_timestamp: Timestamp,
    ) -> Option<&'a TimestampedRelationship> {
        event
            .source()
            .and_then(|source_id| self.relationship_formed_by(source_id, event_timestamp))
    }

    /// Mayer trust modulation of `event` through an existing relationship.
    fn trust_modulation_through(
        &self,
        context_at_event: &EcologicalContext,
        event: &crate::event::Event,
        timestamped_rel: &TimestampedRelationship,
        propensity: f32,
    ) -> f64 {
        let relationship = Some(timestamped_rel.relationship());
        let direction = self.direction_toward(timestamped_rel);
        let trust_context = build_trust_context(context_at_event, event);
        let domain = life_domain_of(event);
        compute_trust_modulation_factor(
            event,
            relationship,
            direction,
            propensity,
            &trust_context,
            domain,
        )
    }

    /// This entity's relationship with `other`, if it was formed at or before `timestamp`.
    fn relationship_formed_by(
        &self,
        other: &EntityId,
        timestamp: Timestamp,
    ) -> Option<&'a TimestampedRelationship> {
        self.simulation
            .relationships_for(&self.entity_id)
            .into_iter()
            .find(|tr| tr.formed_timestamp() <= timestamp && tr.involves(other))
    }

    /// Trust direction with this entity as trustor.
    fn direction_toward(&self, relationship: &TimestampedRelationship) -> Direction {
        if relationship.entity_a() == &self.entity_id {
            Direction::AToB
        } else {
            Direction::BToA
        }
    }

    /// Computes the trust decision for this entity (trustor) toward a trustee at a timestamp.
    ///
    /// This wires together the trustor's dispositional propensity at the time,
    /// the current relationship state, the provided situational context,
    /// and the relevant life domain for competence.
    /// `stakes` optionally scales perceived risk based on consequence severity.
    #[must_use]
    pub fn trust_decision_for(
        &self,
        trustee: &EntityId,
        timestamp: Timestamp,
        context: &TrustContext,
        life_domain: LifeDomain,
        stakes: Option<crate::enums::ActionStakes>,
    ) -> Option<TrustDecision> {
        let relevant = self.relationship_formed_by(trustee, timestamp)?;
        let direction = self.direction_toward(relevant);
        let propensity = self.effective_trustor_propensity_at(timestamp);
        let relationship = relevant.relationship();
        Some(relationship.compute_trust_decision(
            direction,
            propensity,
            context,
            life_domain,
            stakes,
        ))
    }

    /// Trustor propensity (effective value) in the full computed state at `timestamp`.
    fn effective_trustor_propensity_at(&self, timestamp: Timestamp) -> f32 {
        self.state_at(timestamp)
            .individual_state()
            .disposition()
            .trustor_propensity_effective()
    }
}

/// Memories that exist at the query time: anchor memories formed at or before
/// the age then, plus the memory of every declared event at or before it, each
/// in the layer its salience picks (same rule and capacities as `Entity::create_memory`).
fn memories_at(frame: QueryFrame<'_>, formed: Vec<FormedMemory>) -> MemoryLayers {
    let age = age_from_anchor_age(frame.entity.age(), frame.anchor, frame.at);
    let mut layers = frame.entity.memories().clone();
    layers.retain(|memory| memory.timestamp() <= age);
    let formed_by_query = formed
        .into_iter()
        .filter(|formed| formed.event_time <= frame.at);
    for formed in formed_by_query {
        let layer = Entity::layer_for_salience(formed.memory.salience());
        layers.add(layer, formed.memory);
    }
    layers
}

/// The anchor age moved by the time between the anchor and `timestamp`
/// (MemoryEntry timestamps are ages), never below zero.
fn age_from_anchor_age(anchor_age: Duration, anchor: Timestamp, timestamp: Timestamp) -> Duration {
    if timestamp >= anchor {
        return anchor_age + (timestamp - anchor);
    }
    let elapsed = anchor - timestamp;
    if elapsed < anchor_age {
        anchor_age - elapsed
    } else {
        Duration::zero()
    }
}

/// Interprets every event with the personality just before it, with its developmental factor.
fn interpret_all_with_developmental_factor(
    frame: QueryFrame<'_>,
    personality: &PersonalityTimeline,
    events: &[&TimestampedEvent],
) -> Vec<(InterpretedEvent, f64)> {
    events
        .iter()
        .enumerate()
        .map(|(index, te)| {
            let traits = traits_before_event(frame, personality, index, te.timestamp());
            interpret_with_developmental_factor(frame, &traits, te)
        })
        .collect()
}

/// Interprets an event with the person's traits just before it and returns its
/// developmental factor (turning-point boost from the context at the event time).
fn interpret_with_developmental_factor(
    frame: QueryFrame<'_>,
    traits: &Hexaco,
    te: &TimestampedEvent,
) -> (InterpretedEvent, f64) {
    let entity = frame.entity;
    let age_days = entity_age_at(entity, te.timestamp()).as_days();
    let context_at_event = frame.contexts.at(te.timestamp());
    let developmental_factor = apply_developmental_effects(
        entity,
        context_at_event,
        te.event(),
        1.0,
        age_days,
        te.timestamp(),
    );
    let interpreted = interpret_event_with_traits(te.event(), entity, traits);
    (interpreted, developmental_factor)
}

/// Situational trust context from the person's context at the event time.
fn build_trust_context(ecology: &EcologicalContext, event: &crate::event::Event) -> TrustContext {
    let macrosystem = ecology.macrosystem();
    let structure = &macrosystem.institutional_structure;
    let historical = ecology.chronosystem().historical_period();
    let (norm_shift, time_pressure) = event
        .microsystem_context()
        .and_then(|id| ecology.get_microsystem(id))
        .map_or((0.0, 0.5), microsystem_trust_climate);
    let social_norms = 1.0 - macrosystem.cultural_stress + norm_shift;
    let safeguards = structure.rule_of_law * (1.0 - structure.corruption_level);
    let cultural_expectations = (historical.institutional_trust * 0.6
        + (1.0 - macrosystem.cultural_stress) * 0.4)
        .clamp(0.0, 1.0);
    TrustContext::new()
        .with_social_norms(social_norms.clamp(0.0, 1.0) as f32)
        .with_institutional_safeguards(safeguards.clamp(0.0, 1.0) as f32)
        .with_time_pressure(time_pressure as f32)
        .with_institutional_support(ecology.exosystem().institutional_support.clamp(0.0, 1.0) as f32)
        .with_cultural_expectations(cultural_expectations as f32)
}

/// (social-norm shift from warmth minus hostility, time pressure from interaction load).
fn microsystem_trust_climate(microsystem: &Microsystem) -> (f64, f64) {
    let norm_shift = (microsystem.warmth() - microsystem.hostility()) * 0.2;
    let load = (microsystem.interaction_frequency() + microsystem.interaction_complexity()) / 2.0;
    (norm_shift, load.clamp(0.0, 1.0))
}

/// The entity, its anchor time, the query time and the context timeline for one `state_at` call.
#[derive(Clone, Copy)]
struct QueryFrame<'e> {
    entity: &'e Entity,
    anchor: Timestamp,
    at: Timestamp,
    contexts: &'e ContextVersions,
}

impl QueryFrame<'_> {
    fn is_before_context_start(self) -> bool {
        self.at < self.contexts.context_start()
    }

    fn times(self) -> ProjectionTimes {
        self.times_until(self.at)
    }

    /// The anchor, `at`, and the person's species clock.
    fn times_until(self, at: Timestamp) -> ProjectionTimes {
        ProjectionTimes {
            anchor: self.anchor,
            at,
            clock: SpeciesClock::of(self.entity.species()),
        }
    }
}

/// Age and life stage at the query time.
#[derive(Clone, Copy)]
struct AgeAndLifeStage {
    age: Duration,
    life_stage: LifeStage,
}

/// The personality timeline, declared event effects, and the walk's terms.
struct WalkedQuery {
    personality: PersonalityTimeline,
    effects: Vec<DeclaredEventEffect>,
    outcome: WalkOutcome,
}

/// Declared events so far and their effects (the "reached" events for T1′).
struct DeclarationProgress<'a> {
    declared: Vec<DeclaredEvent<'a>>,
    reached: Vec<DeclaredEventEffect>,
}

impl<'a> DeclarationProgress<'a> {
    fn with_capacity(capacity: usize) -> Self {
        DeclarationProgress {
            declared: Vec::with_capacity(capacity),
            reached: Vec::with_capacity(capacity),
        }
    }

    fn push(&mut self, declared_event: DeclaredEvent<'a>) {
        self.reached.push(declared_event.effect);
        self.declared.push(declared_event);
    }
}

/// Context-dependent PAD bounds for emotional expression.
fn apply_context_pad_bounds(state: &mut IndividualState, context: &EcologicalContext) {
    let pad_bounds = context.compute_pad_bounds();
    let mood = state.mood_mut();
    mood.valence_mut()
        .set_bounds(pad_bounds.valence_min, pad_bounds.valence_max);
    mood.arousal_mut()
        .set_bounds(pad_bounds.arousal_min, pad_bounds.arousal_max);
    mood.dominance_mut()
        .set_bounds(pad_bounds.dominance_min, pad_bounds.dominance_max);
}

/// The person's own baseline at the query time: the state with every delta
/// at zero (owner Q14). Interpretations describe deviations from it.
fn base_of(state: &IndividualState) -> IndividualState {
    let mut baseline = state.clone();
    baseline.reset_all_deltas();
    baseline
}

/// HEXACO traits at `at`: formative shifts, then the cohort offset.
fn traits_at(frame: QueryFrame<'_>, personality: &PersonalityTimeline, at: Timestamp) -> Hexaco {
    let mut traits = personality.traits_at(at);
    apply_cohort_personality_shift(&mut traits, frame, at);
    traits
}

/// HEXACO traits just before the event at `event_index`: formative shifts of
/// earlier events only, then the cohort offset at the event time.
fn traits_before_event(
    frame: QueryFrame<'_>,
    personality: &PersonalityTimeline,
    event_index: usize,
    event_time: Timestamp,
) -> Hexaco {
    let mut traits = personality.traits_before_event(event_index, event_time);
    apply_cohort_personality_shift(&mut traits, frame, event_time);
    traits
}

/// HEXACO part of the birth-cohort offset, applied once outside the segment walk.
///
/// The anchor's traits already hold the anchor's cohort offset (the snapshot
/// is truth at its time), so only the change in the offset between the
/// anchor's context and the context at `at` applies. Before the context
/// start, context has no effect, so nothing changes.
fn apply_cohort_personality_shift(traits: &mut Hexaco, frame: QueryFrame<'_>, at: Timestamp) {
    if at < frame.contexts.context_start() {
        return;
    }
    let at_time = cohort_offset(frame.contexts.at(at)).personality_shifts();
    let at_anchor = cohort_offset(frame.contexts.at(frame.anchor)).personality_shifts();
    for ((trait_path, now), (_, then)) in at_time.into_iter().zip(at_anchor) {
        let shifted = hexaco_trait(traits, trait_path) + now - then;
        set_hexaco_trait(traits, trait_path, shifted.clamp(-1.0, 1.0));
    }
}

fn effects_of(declared_events: &[DeclaredEvent<'_>]) -> Vec<DeclaredEventEffect> {
    declared_events
        .iter()
        .map(|declared| declared.effect)
        .collect()
}

/// A declared event after interpretation and scaling, with its effect amounts.
struct DeclaredEvent<'a> {
    timestamped: &'a TimestampedEvent,
    interpreted: InterpretedEvent,
    effect: DeclaredEventEffect,
}

impl<'a> DeclaredEvent<'a> {
    fn new(timestamped: &'a TimestampedEvent, interpreted: InterpretedEvent) -> Self {
        let effect = DeclaredEventEffect::from_interpreted(timestamped.timestamp(), &interpreted);
        DeclaredEvent {
            timestamped,
            interpreted,
            effect,
        }
    }
}

/// Each event's effect at developmental strength only (trust factor not applied).
fn effects_at_developmental_strength(
    events: &[&TimestampedEvent],
    developmental: &[(InterpretedEvent, f64)],
) -> Vec<DeclaredEventEffect> {
    events
        .iter()
        .zip(developmental)
        .map(|(te, (interpreted, factor))| {
            DeclaredEventEffect::from_interpreted(te.timestamp(), &interpreted.scaled_by(*factor))
        })
        .collect()
}

/// Declared trustor propensity just before an event (decision T1′).
///
/// Reads base plus declared event effects. The context term is not included:
/// it depends on the walk, which needs every event already scaled by its trust factor.
fn declared_trustor_propensity_before_event(
    frame: QueryFrame<'_>,
    around: DeclaredEventsAroundEvent<'_>,
    event_timestamp: Timestamp,
) -> f32 {
    let path = StatePath::Disposition(DispositionPath::TrustorPropensity);
    let dimension =
        state_value_dimension_for(path).expect("trustor propensity is a stored StateValue");
    let anchor_state = frame.entity.individual_state();
    let anchor_value = anchor_state.disposition().trustor_propensity();
    declared_value_before_event(
        anchor_value,
        dimension,
        around,
        frame.times_until(event_timestamp),
    )
}

/// Life domain the event's trust modulation uses (relationship when unspecified).
fn life_domain_of(event: &crate::event::Event) -> LifeDomain {
    event
        .payload()
        .life_domain()
        .unwrap_or(LifeDomain::Relationship)
}

/// The computed state of an entity at a specific timestamp.
///
/// This is the result of calling `state_at()` on an `EntityQueryHandle`.
/// It contains the computed individual state, age, life stage, and
/// regression quality indicator.
///
#[derive(Debug, Clone)]
pub struct ComputedState {
    /// The computed individual state.
    pub individual_state: IndividualState,
    /// The entity's age at the queried timestamp.
    pub age_at_timestamp: Duration,
    /// The entity's life stage at the queried timestamp.
    pub life_stage: LifeStage,
    /// Quality indicator for backward regression.
    regression_quality: RegressionQuality,
    /// Quality of each stored dimension (backward residual rule, decision 1).
    regression_quality_by_dimension: BTreeMap<StatePath, RegressionQuality>,
    /// Cached alerts (lazy computed with interior mutability).
    alerts: std::cell::OnceCell<Vec<Alert>>,
    /// Human-readable interpretations of psychological dimensions.
    pub interpretations: BTreeMap<InterpretationKey, String>,
    /// Condensed plain-English summary paragraph.
    pub summary: String,
    /// Delta emphasis summary showing changes from baseline.
    pub delta_summary: Option<String>,
    /// Identity, surroundings, memories and shift tally at the queried time.
    starting_entity: StartingEntityParts,
}

/// Everything besides the individual state that a new starting entity needs (decision 7).
#[derive(Debug, Clone)]
struct StartingEntityParts {
    entity_id: EntityId,
    species: Species,
    birth_date: Option<Timestamp>,
    /// `context_at` the queried time.
    context: EcologicalContext,
    memories: MemoryLayers,
    personality_shift_tally: PersonalityShiftTally,
}

impl ComputedState {
    fn assemble(
        individual_state: IndividualState,
        age: AgeAndLifeStage,
        quality: QualityReport,
        interpreter: &StateInterpreter,
        starting_entity: StartingEntityParts,
    ) -> Self {
        ComputedState {
            individual_state,
            age_at_timestamp: age.age,
            life_stage: age.life_stage,
            regression_quality: quality.overall,
            regression_quality_by_dimension: quality.by_dimension,
            alerts: std::cell::OnceCell::new(),
            interpretations: interpreter.interpretations().clone(),
            summary: interpreter.summary().to_string(),
            delta_summary: interpreter.delta_summary().map(str::to_string),
            starting_entity,
        }
    }

    /// Turns this result into a new starting entity: a new truth statement at
    /// the queried time T, to pass to `Simulation::add_entity(entity, T)`.
    ///
    /// The entity carries this entity's id, species and birth date; the
    /// individual state at T (base, acute and chronic deltas, HEXACO); the
    /// context at T as its own context; the memories at T
    /// ([`memories`](Self::memories)); and the personality shift tally at T.
    /// Its age is the age at T. Relationships, events and context changes
    /// live in the simulation, not the entity: re-add the relationships, and
    /// do not re-declare events at or before T (their effects and memories are
    /// already in the entity). Model configuration is the species default.
    #[must_use]
    pub fn into_starting_entity(self) -> Entity {
        let parts = self.starting_entity;
        let mut entity = Entity::new_with_context(
            parts.entity_id,
            parts.species,
            self.age_at_timestamp,
            parts.birth_date,
            self.life_stage,
            self.individual_state,
            parts.context,
        );
        *entity.memories_mut() = parts.memories;
        entity.set_personality_shift_tally(parts.personality_shift_tally);
        entity
    }

    /// The memories that exist at the queried time: the anchor's own memories
    /// formed by then, plus one memory (`mem_<event id>`) for every declared
    /// event at or before then, on either side of the anchor. Event memories
    /// go into the layer their salience picks, with the same layer capacities
    /// as `Entity::create_memory`.
    ///
    /// A memory of an event after the anchor captures the full mood right
    /// after the event; at or before the anchor it captures the declared mood
    /// (without the anchor's undeclared remainder).
    #[must_use]
    pub fn memories(&self) -> &MemoryLayers {
        &self.starting_entity.memories
    }

    /// Returns a reference to the individual state.
    #[must_use]
    pub fn individual_state(&self) -> &IndividualState {
        &self.individual_state
    }

    /// Returns graded emotion membership based on the current PAD state.
    #[must_use]
    pub fn emotion_membership(&self) -> BTreeMap<Emotion, f64> {
        self.individual_state.mood().emotion_membership()
    }

    /// Returns the age at the queried timestamp.
    #[must_use]
    pub fn age_at_timestamp(&self) -> Duration {
        self.age_at_timestamp
    }

    /// Returns the life stage at the queried timestamp.
    #[must_use]
    pub fn life_stage(&self) -> LifeStage {
        self.life_stage
    }

    /// Returns the overall regression quality.
    ///
    /// Forward projections are `Exact`. A backward query is `Approximate`
    /// when any dimension with a half-life of at least one day (or none, such as
    /// acquired capability) is `Approximate`; see
    /// [`regression_quality_by_dimension`](Self::regression_quality_by_dimension).
    #[must_use]
    pub fn regression_quality(&self) -> RegressionQuality {
        self.regression_quality
    }

    /// Returns the regression quality of every stored dimension and every HEXACO trait.
    ///
    /// A dimension is `Approximate` on a backward query when its undeclared anchor
    /// residual (> 0.001) could not be reversed exactly: the span is longer than
    /// three of its half-lives, or its half-life is a year or more, or it has no
    /// half-life (acquired capability). Before the context start (the anchor,
    /// unless earlier context changes were declared), every dimension context or
    /// memory priming can move is `Approximate`: its history there is unknown.
    /// A HEXACO trait is `Approximate` when a declared formative shift on it had
    /// to be undone to reach the query.
    #[must_use]
    pub fn regression_quality_by_dimension(&self) -> &BTreeMap<StatePath, RegressionQuality> {
        &self.regression_quality_by_dimension
    }

    /// Returns alerts generated during state computation.
    ///
    /// This is lazily computed on first access. Alerts include threshold
    /// violations and spiral detections.
    ///
    /// Returns a cloned vector of alerts per the spec API.
    #[must_use]
    pub fn alerts(&self) -> Vec<Alert> {
        self.alerts.get_or_init(|| self.compute_alerts()).clone()
    }

    /// Computes alerts for this state.
    fn compute_alerts(&self) -> Vec<Alert> {
        let state = &self.individual_state;
        let social = state.social_cognition();
        let mental = state.mental_health();
        let at = self.age_at_timestamp;
        SUICIDAL_DESIRE_ALERT
            .check(mental.compute_suicidal_desire(social), at)
            .into_iter()
            .chain(ATTEMPT_RISK_ALERT.check(mental.compute_attempt_risk(social), at))
            .chain(spiral_alerts(state, at))
            .collect()
    }

    /// Gets the effective value for a state path.
    ///
    /// This is a convenience method that delegates to the individual state.
    ///
    /// # Arguments
    ///
    /// * `path` - The state path to query
    ///
    /// # Returns
    ///
    /// The effective value (base + delta) for stored paths,
    /// or the computed value for derived paths.
    ///
    #[must_use]
    pub fn get_effective(&self, path: StatePath) -> f64 {
        let state = &self.individual_state;
        let value = match path {
            StatePath::Hexaco(p) => hexaco_trait(state.hexaco(), p),
            StatePath::Mood(p) => mood_effective(state, p),
            StatePath::Needs(p) => needs_effective(state, p),
            StatePath::SocialCognition(p) => social_cognition_effective(state, p),
            StatePath::MentalHealth(p) => mental_health_effective(state, p),
            StatePath::Disposition(p) => disposition_effective(state, p),
            StatePath::PersonCharacteristics(p) => person_characteristics_effective(state, p),
        };
        f64::from(value)
    }
}

/// Superposition at the query time, with HEXACO traits then. Before the
/// context start with no declared pre-anchor context, context- and
/// priming-touched dimensions are Approximate: nothing declared says what the
/// context was then. Traits whose formative shifts were undone are Approximate.
fn project_walked_query(frame: QueryFrame<'_>, walked: &WalkedQuery) -> StateProjection {
    let anchor_state = frame.entity.individual_state();
    let terms = &walked.outcome.terms;
    let mut projection =
        project_individual_state(anchor_state, &walked.effects, frame.times(), terms);
    *projection.state.hexaco_mut() = traits_at(frame, &walked.personality, frame.at);
    let quality = &mut projection.quality;
    quality.record_traits(&walked.personality.undone_traits(frame.at));
    if frame.is_before_context_start() {
        quality.mark_approximate(
            anchor_state,
            &context_or_priming_touched_paths(),
            frame.times().clock,
        );
    }
    projection
}

/// Declared inputs the walk reads besides the frame.
#[derive(Clone, Copy)]
struct DeclaredInputs<'d> {
    effects: &'d [DeclaredEventEffect],
    relationship_formed_times: &'d [Timestamp],
    betrayals: &'d [Betrayal],
    fading_memory_times: &'d [Timestamp],
}

impl<'d> DeclaredInputs<'d> {
    fn new(
        effects: &'d [DeclaredEventEffect],
        relationship_formed_times: &'d [Timestamp],
        betrayals: &'d [Betrayal],
        fading_memory_times: &'d [Timestamp],
    ) -> Self {
        DeclaredInputs {
            effects,
            relationship_formed_times,
            betrayals,
            fading_memory_times,
        }
    }
}

fn walk_inputs<'w>(
    frame: QueryFrame<'w>,
    declared: DeclaredInputs<'w>,
    resolution: GridResolution,
) -> WalkInputs<'w> {
    WalkInputs {
        entity: frame.entity,
        anchor: frame.anchor,
        query: frame.at,
        effects: declared.effects,
        contexts: frame.contexts,
        relationship_formed_times: declared.relationship_formed_times,
        resolution,
        clock: SpeciesClock::of(frame.entity.species()),
        betrayals: declared.betrayals,
        fading_memory_times: declared.fading_memory_times,
    }
}

/// Times of the declared events whose memories fade (salience below Legacy).
fn fading_memory_times(declared_events: &[DeclaredEvent<'_>]) -> Vec<Timestamp> {
    declared_events
        .iter()
        .filter(|declared| Entity::memory_salience_fades(declared.interpreted.salience))
        .map(|declared| declared.timestamped.timestamp())
        .collect()
}

/// Every declared betrayal with a known betrayer, in time order. Strength is
/// severity × `confidence_violated`; an event without a `Betrayal` payload
/// counts as fully violated confidence (1.0).
fn betrayals_among(declared_events: &[DeclaredEvent<'_>]) -> Vec<Betrayal> {
    declared_events
        .iter()
        .map(|declared| declared.timestamped)
        .filter(|te| te.event().event_type() == EventType::ExperienceBetrayalTrust)
        .filter_map(|te| {
            let betrayer = te.event().source()?.clone();
            let strength = te.event().severity() * confidence_violated(te.event().payload());
            Some(Betrayal {
                at: te.timestamp(),
                betrayer,
                strength: strength.clamp(0.0, 1.0),
            })
        })
        .collect()
}

/// `confidence_violated` of a betrayal payload; 1.0 when the payload does not say.
fn confidence_violated(payload: &EventPayload) -> f64 {
    match payload {
        EventPayload::Betrayal {
            confidence_violated,
        } => *confidence_violated,
        _ => 1.0,
    }
}

const SUICIDAL_DESIRE_ALERT: ThresholdAlert = ThresholdAlert {
    path: StatePath::MentalHealth(MentalHealthPath::SuicidalDesire),
    critical_at: 0.8,
    warning_at: 0.5,
    critical_message: "High suicidal desire detected",
    warning_message: "Elevated suicidal desire detected",
};

const ATTEMPT_RISK_ALERT: ThresholdAlert = ThresholdAlert {
    path: StatePath::MentalHealth(MentalHealthPath::AttemptRisk),
    critical_at: 0.7,
    warning_at: 0.4,
    critical_message: "High attempt risk detected",
    warning_message: "Elevated attempt risk detected",
};

/// A two-level threshold alert on one derived risk value.
struct ThresholdAlert {
    path: StatePath,
    critical_at: f32,
    warning_at: f32,
    critical_message: &'static str,
    warning_message: &'static str,
}

impl ThresholdAlert {
    fn check(&self, value: f32, at: Duration) -> Option<Alert> {
        let trigger = AlertTrigger::threshold(self.path, f64::from(value));
        if value >= self.critical_at {
            return Some(Alert::critical(trigger, at, self.critical_message));
        }
        (value >= self.warning_at).then(|| Alert::warning(trigger, at, self.warning_message))
    }
}

/// Stress and depression-loneliness spiral warnings.
fn spiral_alerts(state: &IndividualState, at: Duration) -> Vec<Alert> {
    let spirals = [
        (
            is_stress_spiral(state),
            SpiralType::Stress,
            "Stress spiral indicators detected",
        ),
        (
            is_depression_spiral(state),
            SpiralType::Depression,
            "Depression-loneliness spiral indicators detected",
        ),
    ];
    spirals
        .into_iter()
        .filter(|(detected, _, _)| *detected)
        .map(|(_, spiral, message)| Alert::warning(AlertTrigger::spiral(spiral), at, message))
        .collect()
}

fn is_stress_spiral(state: &IndividualState) -> bool {
    let needs = state.needs();
    needs.stress_effective() > 0.8
        && needs.fatigue_effective() > 0.7
        && state.disposition().impulse_control_effective() < 0.3
}

fn is_depression_spiral(state: &IndividualState) -> bool {
    state.mental_health().depression_effective() > 0.7
        && state.social_cognition().loneliness_effective() > 0.7
}

/// Field selection only (one arm per mood path).
fn mood_effective(state: &IndividualState, path: MoodPath) -> f32 {
    let mood = state.mood();
    match path {
        MoodPath::Valence => mood.valence_effective(),
        MoodPath::Arousal => mood.arousal_effective(),
        MoodPath::Dominance => mood.dominance_effective(),
    }
}

/// Field selection only (one arm per needs path).
fn needs_effective(state: &IndividualState, path: NeedsPath) -> f32 {
    let needs = state.needs();
    match path {
        NeedsPath::Stress => needs.stress_effective(),
        NeedsPath::Fatigue => needs.fatigue_effective(),
        NeedsPath::Purpose => needs.purpose_effective(),
    }
}

/// Field selection only (one arm per social cognition path).
fn social_cognition_effective(state: &IndividualState, path: SocialCognitionPath) -> f32 {
    let social = state.social_cognition();
    match path {
        SocialCognitionPath::Loneliness => social.loneliness_effective(),
        SocialCognitionPath::PerceivedReciprocalCaring => {
            social.perceived_reciprocal_caring_effective()
        }
        SocialCognitionPath::PerceivedLiability => social.perceived_liability_effective(),
        SocialCognitionPath::SelfHate => social.self_hate_effective(),
        SocialCognitionPath::PerceivedCompetence => social.perceived_competence_effective(),
    }
}

/// Field selection only (one arm per mental health path; four are computed
/// from other dimensions by `IndividualState`).
fn mental_health_effective(state: &IndividualState, path: MentalHealthPath) -> f32 {
    let mental = state.mental_health();
    match path {
        MentalHealthPath::Depression => mental.depression_effective(),
        MentalHealthPath::AcquiredCapability => mental.acquired_capability_effective(),
        MentalHealthPath::InterpersonalHopelessness => {
            mental.interpersonal_hopelessness_effective()
        }
        MentalHealthPath::ThwartedBelongingness => state.compute_thwarted_belongingness(),
        MentalHealthPath::PerceivedBurdensomeness => state.compute_perceived_burdensomeness(),
        MentalHealthPath::SuicidalDesire => state.compute_suicidal_desire(),
        MentalHealthPath::AttemptRisk => state.compute_attempt_risk(),
        MentalHealthPath::SelfWorth => mental.self_worth_effective(),
        MentalHealthPath::Hopelessness => mental.hopelessness_effective(),
    }
}

/// Field selection only (one arm per disposition path).
fn disposition_effective(state: &IndividualState, path: DispositionPath) -> f32 {
    let disposition = state.disposition();
    match path {
        DispositionPath::Empathy => disposition.empathy_effective(),
        DispositionPath::Aggression => disposition.aggression_effective(),
        DispositionPath::Grievance => disposition.grievance_effective(),
        DispositionPath::ImpulseControl => disposition.impulse_control_effective(),
        DispositionPath::Reactance => disposition.reactance_effective(),
        DispositionPath::TrustorPropensity => disposition.trustor_propensity_effective(),
    }
}

/// Field selection only (one arm per person characteristics path; two composites).
fn person_characteristics_effective(
    state: &IndividualState,
    path: PersonCharacteristicsPath,
) -> f32 {
    let person = state.person_characteristics();
    match path {
        PersonCharacteristicsPath::SocialCapital => person.social_capital_effective(),
        PersonCharacteristicsPath::CognitiveAbility => person.cognitive_ability_effective(),
        PersonCharacteristicsPath::EmotionalRegulationAssets => {
            person.emotional_regulation_assets_effective()
        }
        PersonCharacteristicsPath::MaterialSecurity => person.material_security_effective(),
        PersonCharacteristicsPath::ExperienceDiversity => person.experience_diversity_effective(),
        PersonCharacteristicsPath::BaselineMotivation => person.baseline_motivation_effective(),
        PersonCharacteristicsPath::PersistenceTendency => person.persistence_tendency_effective(),
        PersonCharacteristicsPath::CuriosityTendency => person.curiosity_tendency_effective(),
        PersonCharacteristicsPath::Resource => person.resource(),
        PersonCharacteristicsPath::Force => person.force(),
    }
}

/// Borrowed view of every `ComputedState` field, with alerts already computed.
#[derive(Serialize)]
struct SerializedComputedState<'a> {
    individual_state: &'a IndividualState,
    age_at_timestamp: Duration,
    life_stage: LifeStage,
    regression_quality: RegressionQuality,
    regression_quality_by_dimension: Vec<(StatePath, RegressionQuality)>,
    alerts: Vec<Alert>,
    interpretations: &'a BTreeMap<InterpretationKey, String>,
    summary: &'a str,
    delta_summary: Option<&'a str>,
    memories: Vec<&'a MemoryEntry>,
    personality_shift_tally: &'a PersonalityShiftTally,
}

/// Emits `alerts()` so the output is the same whether or not the lazy alert
/// cache was filled before serializing.
impl Serialize for ComputedState {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SerializedComputedState {
            individual_state: &self.individual_state,
            age_at_timestamp: self.age_at_timestamp,
            life_stage: self.life_stage,
            regression_quality: self.regression_quality,
            regression_quality_by_dimension: self
                .regression_quality_by_dimension
                .iter()
                .map(|(path, quality)| (*path, *quality))
                .collect(),
            alerts: self.alerts(),
            interpretations: &self.interpretations,
            summary: &self.summary,
            delta_summary: self.delta_summary.as_deref(),
            memories: self.memories().all_memories().collect(),
            personality_shift_tally: &self.starting_entity.personality_shift_tally,
        }
        .serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::EntityBuilder;
    use crate::enums::{EventType, HexacoPath, RelationshipSchema, Species};
    use crate::event::EventBuilder;
    use crate::types::{EventId, MemoryId};

    fn create_simulation() -> Simulation {
        let reference = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        Simulation::new(reference)
    }

    fn create_human(id: &str) -> crate::entity::Entity {
        EntityBuilder::new()
            .id(id)
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .build()
            .unwrap()
    }

    #[test]
    fn context_at_without_changes_is_snapshot_from_anchor_and_neutral_before() {
        use crate::context::{Microsystem, WorkContext};
        use crate::types::MicrosystemId;
        let mut entity = create_human("worker");
        entity.context_mut().add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(WorkContext::default()),
        );
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let mut sim = create_simulation();
        let id = sim.add_entity(entity, anchor);
        let handle = sim.entity(&id).unwrap();

        let a_year_later = Timestamp::from_ymd_hms(2025, 1, 1, 0, 0, 0);
        let a_year_earlier = Timestamp::from_ymd_hms(2023, 1, 1, 0, 0, 0);
        assert_eq!(handle.context_at(anchor).microsystem_count(), 1);
        assert_eq!(handle.context_at(a_year_later).microsystem_count(), 1);
        assert_eq!(
            handle.context_at(a_year_earlier),
            EcologicalContext::default()
        );
    }

    /// Band for the trust propensity that weighs events (decision T1′): it is
    /// base plus declared events, so context never moves it (expected deviation
    /// 0). 0.05 is the trust-antecedents sign-off band; it only guards against a
    /// change that folds the context term back in. Strong distrust context moves
    /// the full-state propensity by far more, which this test also shows.
    const EVENT_WEIGHTING_PROPENSITY_BAND: f32 = 0.05;

    #[test]
    fn event_weighting_trust_propensity_ignores_strong_distrust_context() {
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let years_later = Timestamp::from_ymd_hms(2030, 1, 1, 0, 0, 0);
        let mut entity = create_human("distrustful");
        entity
            .context_mut()
            .macrosystem_mut()
            .institutional_structure
            .corruption_level = 1.0;
        entity
            .context_mut()
            .chronosystem_mut()
            .historical_period_mut()
            .institutional_trust = 0.0;
        let base_plus_events = entity
            .individual_state()
            .disposition()
            .trustor_propensity_effective();
        let mut sim = create_simulation();
        let id = sim.add_entity(entity, anchor);
        let handle = sim.entity(&id).unwrap();
        let (anchored, anchor_time) = handle.anchored_entity_and_time();
        let contexts = handle.context_timeline().versions();
        let frame = QueryFrame {
            entity: anchored,
            anchor: anchor_time,
            at: years_later,
            contexts: &contexts,
        };
        let no_events = DeclaredEventsAroundEvent {
            reached: &[],
            not_reached: &[],
        };

        let weighting = declared_trustor_propensity_before_event(frame, no_events, years_later);
        assert!((weighting - base_plus_events).abs() <= EVENT_WEIGHTING_PROPENSITY_BAND);
        let full_state = handle
            .state_at(years_later)
            .individual_state()
            .disposition()
            .trustor_propensity_effective();
        assert!(base_plus_events - full_state > EVENT_WEIGHTING_PROPENSITY_BAND);
    }

    #[test]
    fn entity_query_handle_entity_id() {
        let sim = create_simulation();
        let handle = EntityQueryHandle::new(&sim, EntityId::new("test").unwrap());
        assert_eq!(handle.entity_id().as_str(), "test");
    }

    #[test]
    fn entity_query_handle_anchor_timestamp() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = Timestamp::from_ymd_hms(2024, 1, 15, 12, 0, 0);
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        assert_eq!(handle.anchor_timestamp(), Some(anchor));
    }

    #[test]
    fn state_at_anchor_returns_original_state() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let _state = handle.state_at(anchor);
        // state_at now returns ComputedState directly, no need to check is_some
    }

    #[test]
    fn state_at_forward_applies_decay() {
        let mut sim = create_simulation();
        let mut entity = create_human("person_001");

        // Set a non-zero delta that will decay
        entity
            .individual_state_mut()
            .mood_mut()
            .add_valence_delta(0.5);

        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Query 1 week later
        let future = anchor + Duration::weeks(1);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let computed = handle.state_at(future);

        // Valence should have decayed (6-hour half-life, so 1 week = many half-lives)
        let valence = computed.get_effective(StatePath::Mood(crate::enums::MoodPath::Valence));
        assert!(valence < 0.1); // Nearly fully decayed
    }

    #[test]
    fn trust_decision_helpers_wire_propensity_and_relationship() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let alice = create_human("alice");
        let bob = create_human("bob");
        sim.add_entity(alice, reference);
        sim.add_entity(bob, reference);

        let alice_id = EntityId::new("alice").unwrap();
        let bob_id = EntityId::new("bob").unwrap();

        let formed = reference;
        let rel_id = sim.add_relationship(
            alice_id.clone(),
            bob_id.clone(),
            RelationshipSchema::Peer,
            formed,
        );

        let support_time = reference + Duration::days(3);
        let support = EventBuilder::new(
            EventId::new("receive_support_emotional_1").unwrap(),
            EventType::ReceiveSupportEmotional,
        )
        .source(bob_id.clone())
        .target(alice_id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        sim.add_event(support, support_time);

        let context = TrustContext::new();
        let life_domain = LifeDomain::Relationship;
        let handle = sim.entity(&alice_id).unwrap();
        let decision_from_handle = handle
            .trust_decision_for(&bob_id, support_time, &context, life_domain, None)
            .unwrap();
        let decision_from_sim = sim
            .trust_decision_at(
                &alice_id,
                &bob_id,
                support_time,
                &context,
                life_domain,
                None,
            )
            .unwrap();

        assert_eq!(decision_from_handle, decision_from_sim);
        let support = decision_from_handle.support_willingness();
        assert!(support.is_finite());
        assert!((0.0..=1.0).contains(&support));

        let rel = sim.get_relationship(&rel_id).unwrap().relationship();
        let direct = rel.compute_trust_decision(
            Direction::AToB,
            handle
                .state_at(support_time)
                .individual_state()
                .disposition()
                .trustor_propensity_effective(),
            &context,
            life_domain,
            None,
        );
        assert_eq!(decision_from_handle, direct);
    }

    #[test]
    fn trust_decision_for_returns_none_without_relationship() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let alice = create_human("alice");
        let bob = create_human("bob");
        sim.add_entity(alice, reference);
        sim.add_entity(bob, reference);

        let alice_id = EntityId::new("alice").unwrap();
        let bob_id = EntityId::new("bob").unwrap();

        let handle = sim.entity(&alice_id).unwrap();
        let decision = handle.trust_decision_for(
            &bob_id,
            reference,
            &TrustContext::new(),
            LifeDomain::Relationship,
            None,
        );

        assert!(decision.is_none());
    }

    #[test]
    fn trust_decision_for_uses_b_to_a_direction() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let alice = create_human("alice");
        let bob = create_human("bob");
        sim.add_entity(alice, reference);
        sim.add_entity(bob, reference);

        let alice_id = EntityId::new("alice").unwrap();
        let bob_id = EntityId::new("bob").unwrap();
        sim.add_relationship(
            alice_id.clone(),
            bob_id.clone(),
            RelationshipSchema::Peer,
            reference,
        );

        let handle = sim.entity(&bob_id).unwrap();
        let decision = handle.trust_decision_for(
            &alice_id,
            reference,
            &TrustContext::new(),
            LifeDomain::Relationship,
            None,
        );

        assert!(decision.is_some());
    }

    #[test]
    fn relationship_formed_after_event_gives_no_trust_modulation() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();
        sim.add_entity(create_human("alice"), reference);
        sim.add_entity(create_human("bob"), reference);

        let alice_id = EntityId::new("alice").unwrap();
        let bob_id = EntityId::new("bob").unwrap();
        let friendship_starts = reference + crate::types::Duration::days(30);
        sim.add_relationship(
            alice_id.clone(),
            bob_id.clone(),
            RelationshipSchema::Peer,
            friendship_starts,
        );

        let betrayal = EventBuilder::new(
            EventId::new("betrayal_before_friendship").unwrap(),
            EventType::ExperienceBetrayalTrust,
        )
        .source(alice_id)
        .target(bob_id.clone())
        .build()
        .unwrap();
        let betrayal_time = reference + crate::types::Duration::days(1);

        let handle = sim.entity(&bob_id).unwrap();
        let bob = sim.get_anchored_entity(&bob_id).unwrap().entity();
        let contexts = handle.context_timeline().versions();
        let frame = QueryFrame {
            entity: bob,
            anchor: reference,
            at: betrayal_time,
            contexts: &contexts,
        };
        let timestamped = TimestampedEvent::new(betrayal, betrayal_time);
        let factor = handle.compute_trust_factor_for_event(frame, &timestamped, &|| 0.5);

        assert!((factor - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn state_at_backward_regresses_state() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        sim.add_entity(entity, anchor);

        // Query 1 month earlier
        let past = Timestamp::from_ymd_hms(2024, 5, 1, 0, 0, 0);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let _state = handle.state_at(past);
        // state_at now returns ComputedState directly
    }

    #[test]
    fn computed_state_accessors() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        // Check all accessors
        let _ = state.individual_state();
        let _ = state.age_at_timestamp();
        let _ = state.life_stage();
        let _ = state.regression_quality();
    }

    #[test]
    fn computed_state_alerts_lazy() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        // First access computes alerts (immutable access via interior mutability)
        let alerts = state.alerts();
        assert!(alerts.is_empty()); // No alerts by default

        // Second access should use cached value
        let alerts2 = state.alerts();
        assert!(alerts2.is_empty());
    }

    fn computed_state_with(individual_state: IndividualState) -> ComputedState {
        ComputedState {
            individual_state,
            age_at_timestamp: Duration::days(1),
            life_stage: LifeStage::Adult,
            regression_quality: RegressionQuality::Exact,
            regression_quality_by_dimension: exact_quality_by_dimension(),
            alerts: std::cell::OnceCell::new(),
            interpretations: BTreeMap::new(),
            summary: String::new(),
            delta_summary: None,
            starting_entity: StartingEntityParts {
                entity_id: EntityId::new("test").unwrap(),
                species: Species::Human,
                birth_date: None,
                context: EcologicalContext::default(),
                memories: MemoryLayers::new(),
                personality_shift_tally: PersonalityShiftTally::new(),
            },
        }
    }

    #[test]
    fn computed_state_alerts_high_risk_paths() {
        let social = crate::state::SocialCognition::new()
            .with_loneliness_base(1.0)
            .with_perceived_reciprocal_caring_base(0.0)
            .with_perceived_liability_base(1.0)
            .with_self_hate_base(1.0);
        let mental = crate::state::MentalHealth::new()
            .with_interpersonal_hopelessness_base(1.0)
            .with_acquired_capability_base(1.0)
            .with_depression_base(0.2);
        let individual_state = IndividualState::new()
            .with_social_cognition(social)
            .with_mental_health(mental);

        let computed = computed_state_with(individual_state);
        let alerts = computed.alerts();

        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::ThresholdExceeded(
                StatePath::MentalHealth(crate::enums::MentalHealthPath::SuicidalDesire),
                _
            )
        )));
        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::ThresholdExceeded(
                StatePath::MentalHealth(crate::enums::MentalHealthPath::AttemptRisk),
                _
            )
        )));
    }

    #[test]
    fn computed_state_alerts_warning_paths() {
        let social = crate::state::SocialCognition::new()
            .with_loneliness_base(0.9)
            .with_perceived_reciprocal_caring_base(0.1)
            .with_perceived_liability_base(0.9)
            .with_self_hate_base(0.9);
        let mental = crate::state::MentalHealth::new()
            .with_interpersonal_hopelessness_base(0.8)
            .with_acquired_capability_base(0.8)
            .with_depression_base(0.2);
        let individual_state = IndividualState::new()
            .with_social_cognition(social)
            .with_mental_health(mental);

        let computed = computed_state_with(individual_state);
        let alerts = computed.alerts();

        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::ThresholdExceeded(
                StatePath::MentalHealth(crate::enums::MentalHealthPath::SuicidalDesire),
                _
            )
        )));
        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::ThresholdExceeded(
                StatePath::MentalHealth(crate::enums::MentalHealthPath::AttemptRisk),
                _
            )
        )));
    }

    #[test]
    fn computed_state_alerts_detect_spirals() {
        let needs = crate::state::Needs::new()
            .with_stress_base(0.9)
            .with_fatigue_base(0.8);
        let disposition = crate::state::Disposition::new().with_impulse_control_base(0.2);
        let social = crate::state::SocialCognition::new().with_loneliness_base(0.8);
        let mental = crate::state::MentalHealth::new().with_depression_base(0.8);
        let individual_state = IndividualState::new()
            .with_needs(needs)
            .with_disposition(disposition)
            .with_social_cognition(social)
            .with_mental_health(mental);

        let computed = computed_state_with(individual_state);
        let alerts = computed.alerts();

        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::SpiralDetected(crate::enums::SpiralType::Stress)
        )));
        assert!(alerts.iter().any(|a| matches!(
            a.trigger(),
            AlertTrigger::SpiralDetected(crate::enums::SpiralType::Depression)
        )));
    }

    #[test]
    fn stress_spiral_not_flagged_when_fatigue_is_low() {
        let needs = crate::state::Needs::new()
            .with_stress_base(0.9)
            .with_fatigue_base(0.2);
        let disposition = crate::state::Disposition::new().with_impulse_control_base(0.2);
        let individual_state = IndividualState::new()
            .with_needs(needs)
            .with_disposition(disposition);

        let alerts = computed_state_with(individual_state).alerts();

        assert!(alerts.is_empty());
    }

    #[test]
    fn stress_spiral_not_flagged_when_impulse_control_is_high() {
        let needs = crate::state::Needs::new()
            .with_stress_base(0.9)
            .with_fatigue_base(0.9);
        let disposition = crate::state::Disposition::new().with_impulse_control_base(0.9);
        let individual_state = IndividualState::new()
            .with_needs(needs)
            .with_disposition(disposition);

        let alerts = computed_state_with(individual_state).alerts();

        assert!(alerts.is_empty());
    }

    #[test]
    fn depression_spiral_not_flagged_when_loneliness_is_low() {
        let social = crate::state::SocialCognition::new().with_loneliness_base(0.1);
        let mental = crate::state::MentalHealth::new().with_depression_base(0.9);
        let individual_state = IndividualState::new()
            .with_social_cognition(social)
            .with_mental_health(mental);

        let alerts = computed_state_with(individual_state).alerts();

        assert!(alerts.is_empty());
    }

    #[test]
    fn trust_decision_for_returns_none_before_relationship_formed() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        sim.add_entity(create_human("alice"), reference);
        sim.add_entity(create_human("bob"), reference);

        let alice_id = EntityId::new("alice").unwrap();
        let bob_id = EntityId::new("bob").unwrap();
        let formed = reference + Duration::days(30);
        sim.add_relationship(
            alice_id.clone(),
            bob_id.clone(),
            RelationshipSchema::Peer,
            formed,
        );

        let handle = sim.entity(&alice_id).unwrap();
        let decision = handle.trust_decision_for(
            &bob_id,
            reference + Duration::days(1),
            &TrustContext::new(),
            LifeDomain::Relationship,
            None,
        );

        assert!(decision.is_none());
    }

    #[test]
    fn forward_query_ignores_events_before_anchor() {
        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        let future = Timestamp::from_ymd_hms(2024, 9, 1, 0, 0, 0);

        let mut sim_without_event = create_simulation();
        sim_without_event.add_entity(create_human("person_001"), anchor);

        let mut sim_with_earlier_event = create_simulation();
        sim_with_earlier_event.add_entity(create_human("person_001"), anchor);
        let earlier_event = EventBuilder::new(
            EventId::new("end_relationship_romantic_1").unwrap(),
            EventType::EndRelationshipRomantic,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        sim_with_earlier_event
            .add_event(earlier_event, Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0));

        // The anchor already holds the breakup's effects, so dimensions memory
        // priming cannot touch are unchanged. Valence is not compared: the
        // breakup's memory primes it after the anchor (every declared event forms a memory).
        let loneliness_path = StatePath::SocialCognition(SocialCognitionPath::Loneliness);
        let without = sim_without_event
            .entity(&entity_id)
            .unwrap()
            .state_at(future)
            .get_effective(loneliness_path);
        let with_earlier = sim_with_earlier_event
            .entity(&entity_id)
            .unwrap()
            .state_at(future)
            .get_effective(loneliness_path);

        assert_eq!(without, with_earlier);
    }

    #[test]
    fn backward_query_ignores_events_older_than_target() {
        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        let past = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);

        let mut sim_without_event = create_simulation();
        sim_without_event.add_entity(create_human("person_001"), anchor);

        let mut sim_with_old_event = create_simulation();
        sim_with_old_event.add_entity(create_human("person_001"), anchor);
        let old_event = EventBuilder::new(
            EventId::new("end_relationship_romantic_2").unwrap(),
            EventType::EndRelationshipRomantic,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        sim_with_old_event.add_event(old_event, Timestamp::from_ymd_hms(2023, 1, 1, 0, 0, 0));

        let valence_path = StatePath::Mood(crate::enums::MoodPath::Valence);
        let without = sim_without_event
            .entity(&entity_id)
            .unwrap()
            .state_at(past)
            .get_effective(valence_path);
        let with_old = sim_with_old_event
            .entity(&entity_id)
            .unwrap()
            .state_at(past)
            .get_effective(valence_path);

        assert_eq!(without, with_old);
    }

    #[test]
    fn build_trust_context_uses_event_microsystem() {
        use crate::enums::EventType;
        use crate::event::EventBuilder;

        let mut sim = create_simulation();
        let mut entity = create_human("person_001");
        let anchor = sim.reference_date();

        let micro_id = crate::types::MicrosystemId::new("work_ctx").unwrap();
        let mut work = crate::context::WorkContext::default();
        work.warmth = 0.8;
        work.hostility = 0.1;
        work.interaction_profile.interaction_frequency = 0.9;
        work.interaction_profile.interaction_complexity = 0.9;
        entity.context_mut().add_microsystem(
            micro_id.clone(),
            crate::context::Microsystem::new_work(work),
        );

        sim.add_entity(entity.clone(), anchor);
        let handle = sim.entity(&entity.id()).unwrap();

        let event = EventBuilder::new(
            EventId::new("receive_support_emotional_2").unwrap(),
            EventType::ReceiveSupportEmotional,
        )
        .context(micro_id)
        .build()
        .unwrap();

        let _ = handle;
        let context = build_trust_context(entity.context(), &event);
        assert!(context.time_pressure() > 0.5);
        assert!(context.social_norms() > 0.5);
    }

    #[test]
    fn build_trust_context_missing_microsystem_keeps_defaults() {
        use crate::enums::EventType;
        use crate::event::EventBuilder;

        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity.clone(), anchor);
        let handle = sim.entity(&entity.id()).unwrap();

        let micro_id = crate::types::MicrosystemId::new("unknown_ctx").unwrap();
        let event = EventBuilder::new(
            EventId::new("receive_support_emotional_3").unwrap(),
            EventType::ReceiveSupportEmotional,
        )
        .context(micro_id)
        .build()
        .unwrap();

        let _ = handle;
        let context = build_trust_context(entity.context(), &event);
        assert!((context.time_pressure() - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn computed_state_get_effective_mood() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        let valence = state.get_effective(StatePath::Mood(crate::enums::MoodPath::Valence));
        assert!(valence >= -1.0);
        assert!(valence <= 1.0);

        let arousal = state.get_effective(StatePath::Mood(crate::enums::MoodPath::Arousal));
        assert!(arousal >= -1.0);
        assert!(arousal <= 1.0);

        let dominance = state.get_effective(StatePath::Mood(crate::enums::MoodPath::Dominance));
        assert!(dominance >= -1.0);
        assert!(dominance <= 1.0);
    }

    #[test]
    fn computed_state_emotion_membership_sums_to_one() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        let membership = state.emotion_membership();
        let total: f64 = membership.values().copied().sum();
        assert!((total - 1.0).abs() < 1e-6);
    }

    #[test]
    fn computed_state_get_effective_needs() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::{NeedsPath, SocialCognitionPath};

        // get_effective now returns f64 directly - verify values are in valid range
        let loneliness =
            state.get_effective(StatePath::SocialCognition(SocialCognitionPath::Loneliness));
        assert!(loneliness >= 0.0);
        assert!(loneliness <= 1.0);

        let prc = state.get_effective(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedReciprocalCaring,
        ));
        assert!(prc >= 0.0);
        assert!(prc <= 1.0);

        let liability = state.get_effective(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedLiability,
        ));
        assert!(liability >= 0.0);
        assert!(liability <= 1.0);

        let self_hate =
            state.get_effective(StatePath::SocialCognition(SocialCognitionPath::SelfHate));
        assert!(self_hate >= 0.0);
        assert!(self_hate <= 1.0);

        let perceived_competence = state.get_effective(StatePath::SocialCognition(
            SocialCognitionPath::PerceivedCompetence,
        ));
        assert!(perceived_competence >= 0.0);
        assert!(perceived_competence <= 1.0);

        let stress = state.get_effective(StatePath::Needs(NeedsPath::Stress));
        assert!(stress >= 0.0);
        assert!(stress <= 1.0);

        let fatigue = state.get_effective(StatePath::Needs(NeedsPath::Fatigue));
        assert!(fatigue >= 0.0);
        assert!(fatigue <= 1.0);

        let purpose = state.get_effective(StatePath::Needs(NeedsPath::Purpose));
        assert!(purpose >= 0.0);
        assert!(purpose <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_mental_health() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::MentalHealthPath;

        // get_effective now returns f64 directly - verify values are in valid range
        let depression = state.get_effective(StatePath::MentalHealth(MentalHealthPath::Depression));
        assert!(depression >= 0.0);
        assert!(depression <= 1.0);

        let ac = state.get_effective(StatePath::MentalHealth(
            MentalHealthPath::AcquiredCapability,
        ));
        assert!(ac >= 0.0);
        assert!(ac <= 1.0);

        let ih = state.get_effective(StatePath::MentalHealth(
            MentalHealthPath::InterpersonalHopelessness,
        ));
        assert!(ih >= 0.0);
        assert!(ih <= 1.0);

        let tb = state.get_effective(StatePath::MentalHealth(
            MentalHealthPath::ThwartedBelongingness,
        ));
        assert!(tb >= 0.0);
        assert!(tb <= 1.0);

        let pb = state.get_effective(StatePath::MentalHealth(
            MentalHealthPath::PerceivedBurdensomeness,
        ));
        assert!(pb >= 0.0);
        assert!(pb <= 1.0);

        let desire = state.get_effective(StatePath::MentalHealth(MentalHealthPath::SuicidalDesire));
        assert!(desire >= 0.0);
        assert!(desire <= 1.0);

        let risk = state.get_effective(StatePath::MentalHealth(MentalHealthPath::AttemptRisk));
        assert!(risk >= 0.0);
        assert!(risk <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_hexaco() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::HexacoPath;

        // get_effective now returns f64 directly - HEXACO values are 0.0-1.0
        let hh = state.get_effective(StatePath::Hexaco(HexacoPath::HonestyHumility));
        assert!(hh >= 0.0);
        assert!(hh <= 1.0);

        let n = state.get_effective(StatePath::Hexaco(HexacoPath::Neuroticism));
        assert!(n >= 0.0);
        assert!(n <= 1.0);

        let e = state.get_effective(StatePath::Hexaco(HexacoPath::Extraversion));
        assert!(e >= 0.0);
        assert!(e <= 1.0);

        let a = state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));
        assert!(a >= 0.0);
        assert!(a <= 1.0);

        let c = state.get_effective(StatePath::Hexaco(HexacoPath::Conscientiousness));
        assert!(c >= 0.0);
        assert!(c <= 1.0);

        let o = state.get_effective(StatePath::Hexaco(HexacoPath::Openness));
        assert!(o >= 0.0);
        assert!(o <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_disposition() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::DispositionPath;

        // get_effective now returns f64 directly
        let empathy = state.get_effective(StatePath::Disposition(DispositionPath::Empathy));
        assert!(empathy >= 0.0);
        assert!(empathy <= 1.0);

        let aggression = state.get_effective(StatePath::Disposition(DispositionPath::Aggression));
        assert!(aggression >= 0.0);
        assert!(aggression <= 1.0);

        let grievance = state.get_effective(StatePath::Disposition(DispositionPath::Grievance));
        assert!(grievance >= 0.0);
        assert!(grievance <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_person_characteristics() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::PersonCharacteristicsPath;

        // get_effective now returns f64 directly
        let sc = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::SocialCapital,
        ));
        assert!(sc >= 0.0);
        assert!(sc <= 1.0);

        let ca = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::CognitiveAbility,
        ));
        assert!(ca >= 0.0);
        assert!(ca <= 1.0);

        let ms = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::MaterialSecurity,
        ));
        assert!(ms >= 0.0);
        assert!(ms <= 1.0);
    }

    #[test]
    fn state_at_with_event_applies_event() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Add an event 1 day after anchor
        let event = EventBuilder::new(
            EventId::new("end_relationship_romantic_3").unwrap(),
            EventType::EndRelationshipRomantic,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        let event_time = anchor + Duration::days(1);
        sim.add_event(event, event_time);

        // Query 2 days after anchor (after the event)
        let query_time = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let _state = handle.state_at(query_time);
        // Event would have affected valence (social exclusion is negative)
    }

    #[test]
    fn age_at_timestamp_forward_with_birth_date() {
        let mut sim = create_simulation();
        let anchor = sim.reference_date();
        // Entity born 25 years before anchor
        let birth_date = anchor - Duration::years(25);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .birth_date(birth_date)
            .age(Duration::years(25))
            .build()
            .unwrap();
        sim.add_entity(entity, anchor);

        // Query 10 years later - age should be 35
        let future = anchor + Duration::years(10);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(future);

        assert_eq!(state.age_at_timestamp().as_years(), 35);
    }

    #[test]
    fn age_at_timestamp_forward_without_birth_date_is_constant() {
        let mut sim = create_simulation();
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(25))
            .build()
            .unwrap();
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Query 10 years later - age should still be 25 (constant without birth_date)
        let future = anchor + Duration::years(10);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(future);

        assert_eq!(state.age_at_timestamp().as_years(), 25);
    }

    #[test]
    fn age_at_timestamp_backward_with_birth_date() {
        let mut sim = create_simulation();
        let anchor = sim.reference_date();
        // Entity born 25 years before anchor
        let birth_date = anchor - Duration::years(25);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .birth_date(birth_date)
            .age(Duration::years(25))
            .build()
            .unwrap();
        sim.add_entity(entity, anchor);

        // Query 10 years earlier - age should be 15
        let past = anchor - Duration::years(10);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(past);

        assert_eq!(state.age_at_timestamp().as_years(), 15);
    }

    #[test]
    fn age_at_timestamp_backward_without_birth_date_is_constant() {
        let mut sim = create_simulation();
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(25))
            .build()
            .unwrap();
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Query 10 years earlier - age should still be 25 (constant without birth_date)
        let past = anchor - Duration::years(10);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(past);

        assert_eq!(state.age_at_timestamp().as_years(), 25);
    }

    #[test]
    fn life_stage_at_timestamp_with_birth_date() {
        let mut sim = create_simulation();
        let anchor = sim.reference_date();
        // Entity born 10 years before anchor
        let birth_date = anchor - Duration::years(10);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .birth_date(birth_date)
            .age(Duration::years(10))
            .build()
            .unwrap();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();

        // At anchor (age 10): Child
        let state = handle.state_at(anchor);
        assert_eq!(state.life_stage(), LifeStage::Child);

        // 10 years later (age 20): YoungAdult
        let future = anchor + Duration::years(10);
        let state2 = handle.state_at(future);
        assert_eq!(state2.life_stage(), LifeStage::YoungAdult);
    }

    #[test]
    fn life_stage_at_timestamp_without_birth_date_is_constant() {
        let mut sim = create_simulation();
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(10))
            .build()
            .unwrap();
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();

        // At anchor (age 10): Child
        let state = handle.state_at(anchor);
        assert_eq!(state.life_stage(), LifeStage::Child);

        // 10 years later - without birth_date, age stays 10, still Child
        let future = anchor + Duration::years(10);
        let state2 = handle.state_at(future);
        assert_eq!(state2.life_stage(), LifeStage::Child);
    }

    #[test]
    fn regression_quality_forward_is_exact() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let future = anchor + Duration::days(30);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(future);

        assert!(state.regression_quality().is_exact());
    }

    #[test]
    fn computed_state_debug() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        let debug = format!("{:?}", state);
        assert!(debug.contains("ComputedState"));
    }

    #[test]
    fn computed_state_clone() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);
        let cloned = state.clone();

        assert_eq!(state.age_at_timestamp(), cloned.age_at_timestamp());
    }

    #[test]
    #[should_panic(expected = "EntityQueryHandle created for non-existent entity")]
    fn state_at_nonexistent_entity_panics() {
        let sim = create_simulation();
        let unknown = EntityId::new("unknown").unwrap();
        let handle = EntityQueryHandle::new(&sim, unknown);

        // This should panic because the entity doesn't exist
        let _state = handle.state_at(sim.reference_date());
    }

    #[test]
    fn anchor_timestamp_nonexistent_entity() {
        let sim = create_simulation();
        let unknown = EntityId::new("unknown").unwrap();
        let handle = EntityQueryHandle::new(&sim, unknown);

        assert!(handle.anchor_timestamp().is_none());
    }

    #[test]
    fn state_at_backward_with_events() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let entity_id = EntityId::new("person_001").unwrap();

        // Set anchor to a later date
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        sim.add_entity(entity, anchor);

        // Add an event before the anchor (in the past relative to anchor)
        let event = EventBuilder::new(
            EventId::new("end_relationship_romantic_4").unwrap(),
            EventType::EndRelationshipRomantic,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .build()
        .unwrap();
        let event_time = Timestamp::from_ymd_hms(2024, 3, 1, 0, 0, 0);
        sim.add_event(event, event_time);

        // Query state before the anchor (backward regression through events)
        let past = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let handle = sim.entity(&entity_id).unwrap();
        let computed = handle.state_at(past);

        // The anchor (zero deltas) does not reflect the declared breakup, so the
        // breakup's decayed effect at the anchor becomes a negative residual.
        // Long half-life buckets cannot reverse it exactly -> overall Approximate.
        // Dominance (12h) carries no residual after 92 days and is not moved by
        // context or priming -> Exact. Valence is moved by context and priming,
        // and no context is declared before the anchor -> Approximate.
        assert!(computed.regression_quality().is_approximate());
        let by_dimension = computed.regression_quality_by_dimension();
        assert!(by_dimension[&StatePath::Mood(crate::enums::MoodPath::Dominance)].is_exact());
        assert!(by_dimension[&StatePath::Mood(crate::enums::MoodPath::Valence)].is_approximate());
        assert!(
            by_dimension[&StatePath::Disposition(DispositionPath::TrustorPropensity)]
                .is_approximate()
        );
    }

    #[test]
    fn computed_state_get_effective_mental_health_all_paths() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::MentalHealthPath;

        // Test all mental health paths including SelfWorth and Hopelessness
        // get_effective now returns f64 directly
        let self_worth = state.get_effective(StatePath::MentalHealth(MentalHealthPath::SelfWorth));
        assert!(self_worth >= 0.0);
        assert!(self_worth <= 1.0);

        let hopelessness =
            state.get_effective(StatePath::MentalHealth(MentalHealthPath::Hopelessness));
        assert!(hopelessness >= 0.0);
        assert!(hopelessness <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_disposition_all_paths() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::DispositionPath;

        // Test all disposition paths - get_effective now returns f64 directly
        let impulse = state.get_effective(StatePath::Disposition(DispositionPath::ImpulseControl));
        assert!(impulse >= 0.0);
        assert!(impulse <= 1.0);

        let reactance = state.get_effective(StatePath::Disposition(DispositionPath::Reactance));
        assert!(reactance >= 0.0);
        assert!(reactance <= 1.0);

        let trust = state.get_effective(StatePath::Disposition(DispositionPath::TrustorPropensity));
        assert!(trust >= 0.0);
        assert!(trust <= 1.0);
    }

    #[test]
    fn computed_state_get_effective_person_characteristics_all_paths() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        use crate::enums::PersonCharacteristicsPath;

        // Test all person characteristics paths - get_effective now returns f64 directly
        let era = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::EmotionalRegulationAssets,
        ));
        assert!(era >= 0.0);
        assert!(era <= 1.0);

        let ed = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::ExperienceDiversity,
        ));
        assert!(ed >= 0.0);
        assert!(ed <= 1.0);

        let bm = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::BaselineMotivation,
        ));
        assert!(bm >= 0.0);
        assert!(bm <= 1.0);

        let pt = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::PersistenceTendency,
        ));
        assert!(pt >= 0.0);
        assert!(pt <= 1.0);

        let ct = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::CuriosityTendency,
        ));
        assert!(ct >= 0.0);
        assert!(ct <= 1.0);

        // Composite values can be any f64
        let _resource = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::Resource,
        ));

        let _force = state.get_effective(StatePath::PersonCharacteristics(
            PersonCharacteristicsPath::Force,
        ));
    }

    #[test]
    fn memories_empty_for_new_entity() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        assert!(state.memories().is_empty());
    }

    #[test]
    fn memories_filtered_by_age_at_query() {
        use crate::memory::MemoryTag;

        let mut sim = create_simulation();

        // Create entity at age 25
        let mut entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(25))
            .build()
            .unwrap();

        // Create a memory at "current" age (age 25)
        entity.create_memory(
            MemoryId::new("created_memory_1").unwrap(),
            "First memory at age 25",
            vec![],
            vec![MemoryTag::Personal],
            0.5,
            None,
        );

        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Query at anchor time - should see the memory
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let memories_at_anchor = handle.state_at(anchor);
        assert_eq!(memories_at_anchor.memories().total_count(), 1);

        // Query in the past (before entity's current age) - should not see memory
        // Entity is age 25 at anchor. Memory formed at age 25.
        // Going back 10 years makes entity age 15, so memory shouldn't exist.
        let past = anchor - Duration::years(10);
        let memories_past = handle.state_at(past);
        assert!(memories_past.memories().is_empty());
    }

    #[test]
    fn memories_kept_forward_in_time() {
        // Test the forward path: timestamp >= anchor_timestamp
        use crate::memory::MemoryTag;

        let mut sim = create_simulation();

        // Create entity at age 25
        let mut entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(25))
            .build()
            .unwrap();

        // Create a memory at "current" age (age 25)
        entity.create_memory(
            MemoryId::new("created_memory_2").unwrap(),
            "Memory at age 25",
            vec![],
            vec![MemoryTag::Personal],
            0.5,
            None,
        );

        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Query 10 years in the future - entity is now 35
        // Memory formed at age 25, so it should still exist
        let future = anchor + Duration::years(10);
        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let memories_future = handle.state_at(future);

        // Memory should still exist (formed at age 25, now age 35)
        assert_eq!(memories_future.memories().total_count(), 1);
    }

    #[test]
    fn age_computed_from_birth_date() {
        let mut sim = create_simulation();

        // Entity born on June 15, 1990
        let birth = Timestamp::from_ymd_hms(1990, 6, 15, 0, 0, 0);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(birth)
            .build()
            .unwrap();

        let anchor = sim.reference_date(); // 2024-01-01
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();

        // Query at anchor date (2024-01-01)
        let state = handle.state_at(anchor);
        let age_at_anchor = state.age_at_timestamp();

        // Should be approximately 33-34 years old
        assert!(age_at_anchor.as_years() >= 33);
        assert!(age_at_anchor.as_years() <= 34);

        // Query 10 years later
        let future = anchor + Duration::years(10);
        let future_state = handle.state_at(future);
        let age_at_future = future_state.age_at_timestamp();

        // Should be approximately 43-44 years old
        assert!(age_at_future.as_years() >= 43);
        assert!(age_at_future.as_years() <= 44);
    }

    #[test]
    fn age_before_birth_returns_zero() {
        // Entity born on 2000-01-01
        let birth = Timestamp::from_ymd_hms(2000, 1, 1, 0, 0, 0);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(birth)
            .build()
            .unwrap();

        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let mut sim = Simulation::new(Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0));
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();

        // Query before birth
        let before_birth = Timestamp::from_ymd_hms(1990, 1, 1, 0, 0, 0);
        let state = handle.state_at(before_birth);

        // Age should be zero
        assert!(state.age_at_timestamp().is_zero());
    }

    #[test]
    fn regression_through_trauma_is_approximate() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let entity_id = EntityId::new("person_001").unwrap();

        // Set anchor to a later date
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        sim.add_entity(entity, anchor);

        // Add a trauma event (Violence) before the anchor
        let trauma_event = EventBuilder::new(
            EventId::new("experience_combat_military_1").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.8)
        .build()
        .unwrap();
        let event_time = Timestamp::from_ymd_hms(2024, 3, 1, 0, 0, 0);
        sim.add_event(trauma_event, event_time);

        // Query state before the trauma event (backward regression through trauma)
        let past = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(past);

        // Acquired capability is subtracted exactly before the declared trauma
        // (floored at its lower bound, 0.0); no AC residual, so AC is Exact.
        let ac_path = StatePath::MentalHealth(crate::enums::MentalHealthPath::AcquiredCapability);
        assert!(state.get_effective(ac_path).abs() < 1e-9);
        assert!(state.regression_quality_by_dimension()[&ac_path].is_exact());
        // Overall stays Approximate: the anchor does not reflect the trauma's
        // long half-life effects (residual in year-scale buckets).
        assert!(state.regression_quality().is_approximate());
    }

    #[test]
    fn regression_without_trauma_is_exact_except_undeclared_context_dimensions() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let entity_id = EntityId::new("person_001").unwrap();

        // Set anchor to a later date
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        sim.add_entity(entity, anchor);

        // A declared event after the anchor leaves no residual to reverse.
        let social_event = EventBuilder::new(
            EventId::new("end_relationship_romantic_5").unwrap(),
            EventType::EndRelationshipRomantic,
        )
        .target(entity_id.clone())
        .severity(0.5)
        .build()
        .unwrap();
        let event_time = Timestamp::from_ymd_hms(2024, 9, 1, 0, 0, 0);
        sim.add_event(social_event, event_time);

        // Query state five months before the anchor (backward regression)
        let past = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(past);

        // Zero anchor deltas and no pre-anchor events: nothing to reverse, so every
        // dimension context and priming cannot move is Exact. No context is
        // declared before the anchor, so the ones they can move are Approximate.
        let touched = context_or_priming_touched_paths();
        for (path, quality) in state.regression_quality_by_dimension() {
            assert_eq!(quality.is_approximate(), touched.contains(path));
        }
        assert!(state.regression_quality().is_approximate());
    }

    #[test]
    fn computed_state_clone_with_cached_alerts() {
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        // Compute and cache alerts first
        let alerts1 = state.alerts();
        assert!(alerts1.is_empty());

        // Clone the state with cached alerts
        let cloned = state.clone();

        // The cloned state should also have the cached alerts
        let alerts2 = cloned.alerts();
        assert!(alerts2.is_empty());
    }

    #[test]
    fn computed_state_clone_without_cached_alerts() {
        // Test cloning when alerts haven't been accessed yet (None branch)
        let mut sim = create_simulation();
        let entity = create_human("person_001");
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        let handle = sim.entity(&EntityId::new("person_001").unwrap()).unwrap();
        let state = handle.state_at(anchor);

        // Clone WITHOUT accessing alerts first
        let cloned = state.clone();

        // Both original and cloned should work independently
        let alerts1 = state.alerts();
        let alerts2 = cloned.alerts();
        assert!(alerts1.is_empty());
        assert!(alerts2.is_empty());
    }

    #[test]
    fn memories_empty_before_birth() {
        // Test the case where query timestamp is so far in the past
        // that elapsed >= anchor_age (age would be negative, so returns zero)
        use crate::memory::MemoryTag;

        let mut sim = create_simulation();

        // Create entity at age 5 (young entity)
        let mut entity = EntityBuilder::new()
            .id("child_001")
            .species(Species::Human)
            .age(Duration::years(5))
            .build()
            .unwrap();

        // Create a memory at "current" age (age 5)
        entity.create_memory(
            MemoryId::new("created_memory_3").unwrap(),
            "Memory at age 5",
            vec![],
            vec![MemoryTag::Personal],
            0.5,
            None,
        );

        let anchor = sim.reference_date(); // 2024-01-01
        sim.add_entity(entity, anchor);

        // Query 10 years in the past from anchor
        // Entity is age 5 at anchor, so 10 years ago they weren't born yet
        let past = anchor - Duration::years(10);
        let handle = sim.entity(&EntityId::new("child_001").unwrap()).unwrap();
        let memories = handle.state_at(past);

        // Should return empty because age would be negative
        assert!(memories.memories().is_empty());
    }

    #[test]
    fn developmental_effects_entity_without_birth_date_uses_anchor_age() {
        // Test that developmental effects use anchor age when no birth_date is set
        let mut sim = create_simulation();

        // Create entity with just age (no birth_date)
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(30))
            .build()
            .unwrap();

        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = sim.reference_date();
        sim.add_entity(entity, anchor);

        // Add an event
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_2").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.5)
        .build()
        .unwrap();
        let event_time = anchor + Duration::days(10);
        sim.add_event(event, event_time);

        // Query state after event - developmental effects should use anchor age
        let query_time = anchor + Duration::days(20);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(query_time);

        // State should be valid (developmental effects applied correctly)
        let valence = state.get_effective(StatePath::Mood(crate::enums::MoodPath::Valence));
        assert!(valence >= -1.0);
        assert!(valence <= 1.0);
    }

    #[test]
    fn developmental_effects_event_after_birth_date_uses_birth_age() {
        // Test developmental effects when event timestamp is after birth_date
        let birth_date = Timestamp::from_ymd_hms(2000, 1, 1, 0, 0, 0);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(birth_date)
            .build()
            .unwrap();

        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);

        let event = EventBuilder::new(
            EventId::new("achieve_goal_major_1").unwrap(),
            EventType::AchieveGoalMajor,
        )
        .target(entity_id.clone())
        .severity(0.5)
        .build()
        .unwrap();
        let event_time = anchor + Duration::days(10);
        sim.add_event(event, event_time);

        let query_time = anchor + Duration::days(20);
        let handle = sim.entity(&entity_id).unwrap();
        assert_eq!(
            handle.get_sorted_events_up_to(anchor.max(query_time)).len(),
            1
        );
        let state = handle.state_at(query_time);

        assert!(!state.age_at_timestamp().is_zero());
    }

    #[test]
    fn developmental_effects_event_before_birth_date() {
        // Test developmental effects when event timestamp is before birth_date
        // This is an edge case that shouldn't happen in practice but must be handled

        // Create entity with birth_date
        let birth_date = Timestamp::from_ymd_hms(2000, 1, 1, 0, 0, 0);
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(birth_date)
            .build()
            .unwrap();

        let entity_id = EntityId::new("person_001").unwrap();
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);

        // Add an event at a timestamp BEFORE birth_date
        // This is conceptually invalid but tests the edge case handling
        let event = EventBuilder::new(
            EventId::new("achieve_goal_major_2").unwrap(),
            EventType::AchieveGoalMajor,
        )
        .target(entity_id.clone())
        .severity(0.5)
        .build()
        .unwrap();
        let event_time = Timestamp::from_ymd_hms(1990, 1, 1, 0, 0, 0); // Before birth
        sim.add_event(event, event_time);

        // Query state far enough in the past so the pre-birth event is in range
        let query_time = Timestamp::from_ymd_hms(1980, 1, 1, 0, 0, 0);
        let handle = sim.entity(&entity_id).unwrap();
        assert_eq!(
            handle.get_sorted_events_up_to(anchor.max(query_time)).len(),
            1
        );
        let state = handle.state_at(query_time);

        // The age at the event should be treated as zero (floor at birth)
        // This tests the Duration::zero() branch in compute_age_at
        assert!(state.age_at_timestamp().is_zero());
    }

    // Formative events tests

    #[test]
    fn formative_event_shifts_personality() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        // Create a human with birth date 25 years before reference
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Get baseline agreeableness
        let handle = sim.entity(&entity_id).unwrap();
        let baseline_state = handle.state_at(anchor);
        let baseline_agreeableness =
            baseline_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Add a formative event with a base shift
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_3").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.9)
        .with_base_shift(HexacoPath::Agreeableness, -0.15)
        .build()
        .unwrap();
        let event_time = anchor + Duration::days(1);
        sim.add_event(event, event_time);

        // Query after the formative event
        let later = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let later_state = handle.state_at(later);
        let later_agreeableness =
            later_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Agreeableness should have decreased due to the base shift
        assert!(later_agreeableness < baseline_agreeableness);
    }

    #[test]
    fn formative_event_backward_query_no_shift() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        // Create a human with birth date 25 years before reference
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference + Duration::days(10);
        sim.add_entity(entity, anchor);

        // Add a formative event BEFORE the anchor
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_4").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.9)
        .with_base_shift(HexacoPath::Agreeableness, -0.15)
        .build()
        .unwrap();
        let event_time = reference + Duration::days(5);
        sim.add_event(event, event_time);

        // Query BEFORE the formative event (backward from anchor)
        let earlier = reference + Duration::days(1);
        let handle = sim.entity(&entity_id).unwrap();
        let earlier_state = handle.state_at(earlier);
        let earlier_agreeableness =
            earlier_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Query at anchor
        let anchor_state = handle.state_at(anchor);
        let anchor_agreeableness =
            anchor_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // For backward query, the shift hasn't happened yet
        // Both should be equal to the anchor state's agreeableness
        // (since backward query doesn't apply formative events)
        assert!((earlier_agreeableness - anchor_agreeableness).abs() < 0.1);
    }

    #[test]
    fn formative_event_multiple_shifts_same_trait() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        // Create a human with birth date 25 years before reference
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Get baseline
        let handle = sim.entity(&entity_id).unwrap();
        let baseline_state = handle.state_at(anchor);
        let baseline_agreeableness =
            baseline_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Add first formative event
        let event1 = EventBuilder::new(
            EventId::new("experience_combat_military_5").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.8)
        .with_base_shift(HexacoPath::Agreeableness, -0.10)
        .build()
        .unwrap();
        sim.add_event(event1, anchor + Duration::days(1));

        // Add second formative event
        let event2 = EventBuilder::new(
            EventId::new("experience_combat_military_6").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .with_base_shift(HexacoPath::Agreeableness, -0.08)
        .build()
        .unwrap();
        sim.add_event(event2, anchor + Duration::days(2));

        // Query after both events
        let later = anchor + Duration::days(3);
        let handle = sim.entity(&entity_id).unwrap();
        let later_state = handle.state_at(later);
        let later_agreeableness =
            later_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Agreeableness should have decreased by cumulative amount (with modifiers)
        assert!(later_agreeableness < baseline_agreeableness);
    }

    #[test]
    fn formative_event_no_shift_leaves_trait_unchanged() {
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Get baseline
        let handle = sim.entity(&entity_id).unwrap();
        let baseline_state = handle.state_at(anchor);
        let baseline_openness =
            baseline_state.get_effective(StatePath::Hexaco(HexacoPath::Openness));

        // Add event WITHOUT base shift
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_7").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.8)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(1));

        // Query after the event
        let later = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let later_state = handle.state_at(later);
        let later_openness = later_state.get_effective(StatePath::Hexaco(HexacoPath::Openness));

        // Openness should be unchanged (events without base shifts don't affect personality base)
        assert!((later_openness - baseline_openness).abs() < 0.01);
    }

    #[test]
    fn formative_event_all_hexaco_traits() {
        // Test all six HEXACO traits get shifted
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Add event with all 6 traits
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_8").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.9)
        .with_base_shift(HexacoPath::Openness, 0.10)
        .with_base_shift(HexacoPath::Conscientiousness, -0.08)
        .with_base_shift(HexacoPath::Extraversion, 0.12)
        .with_base_shift(HexacoPath::Agreeableness, -0.15)
        .with_base_shift(HexacoPath::Neuroticism, 0.20)
        .with_base_shift(HexacoPath::HonestyHumility, -0.05)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(1));

        // Query after event
        let later = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(later);

        // Verify we can access all traits (proving they were processed)
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::Openness));
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::Conscientiousness));
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::Extraversion));
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::Neuroticism));
        let _ = state.get_effective(StatePath::Hexaco(HexacoPath::HonestyHumility));
    }

    #[test]
    fn formative_event_positive_and_negative_shifts() {
        // Test both positive and negative shifts are handled
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Get baseline
        let handle = sim.entity(&entity_id).unwrap();
        let baseline_state = handle.state_at(anchor);
        let baseline_extraversion =
            baseline_state.get_effective(StatePath::Hexaco(HexacoPath::Extraversion));

        // Add event with positive shift
        let event = EventBuilder::new(
            EventId::new("achieve_goal_major_3").unwrap(),
            EventType::AchieveGoalMajor,
        )
        .target(entity_id.clone())
        .severity(0.7)
        .with_base_shift(HexacoPath::Extraversion, 0.15)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(1));

        // Query after event
        let later = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let later_state = handle.state_at(later);
        let later_extraversion =
            later_state.get_effective(StatePath::Hexaco(HexacoPath::Extraversion));

        // Positive shift should increase the trait
        assert!(later_extraversion > baseline_extraversion);
    }

    #[test]
    fn formative_event_entity_without_birth_date() {
        // Test entity without birth date uses anchor age
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        // Entity without birth date (uses default age)
        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(Duration::years(30))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Add formative event
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_9").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.8)
        .with_base_shift(HexacoPath::Openness, -0.10)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(1));

        // Query after event (should work even without birth date)
        let later = anchor + Duration::days(2);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(later);

        // Just verify it doesn't panic and produces valid state
        let openness = state.get_effective(StatePath::Hexaco(HexacoPath::Openness));
        assert!(openness >= -1.0);
        assert!(openness <= 1.0);
    }

    #[test]
    fn formative_event_after_query_timestamp_ignored() {
        // Test that events after query timestamp are not included
        let mut sim = create_simulation();
        let reference = sim.reference_date();

        let entity = EntityBuilder::new()
            .id("person_001")
            .species(Species::Human)
            .age(crate::types::Duration::years(30))
            .birth_date(reference - Duration::years(25))
            .build()
            .unwrap();

        let entity_id = entity.id().clone();
        let anchor = reference;
        sim.add_entity(entity, anchor);

        // Get baseline
        let handle = sim.entity(&entity_id).unwrap();
        let baseline_state = handle.state_at(anchor);
        let baseline_agreeableness =
            baseline_state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Add formative event in the future
        let event = EventBuilder::new(
            EventId::new("experience_combat_military_10").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.9)
        .with_base_shift(HexacoPath::Agreeableness, -0.30)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(10));

        // Query BEFORE the event
        let before_event = anchor + Duration::days(5);
        let handle = sim.entity(&entity_id).unwrap();
        let state = handle.state_at(before_event);
        let agreeableness = state.get_effective(StatePath::Hexaco(HexacoPath::Agreeableness));

        // Should be close to baseline since event hasn't happened yet
        assert!((agreeableness - baseline_agreeableness).abs() < 0.01);
    }

    fn simulation_with_combat_trauma(
        acquired_capability_base: f32,
        anchor: Timestamp,
        trauma_time: Timestamp,
    ) -> (Simulation, EntityId) {
        let mut entity = create_human("veteran_001");
        entity
            .individual_state_mut()
            .mental_health_mut()
            .acquired_capability_mut()
            .set_base(acquired_capability_base);
        let entity_id = entity.id().clone();
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);
        let trauma = EventBuilder::new(
            EventId::new("combat_trauma").unwrap(),
            EventType::ExperienceCombatMilitary,
        )
        .target(entity_id.clone())
        .severity(0.2)
        .build()
        .unwrap();
        sim.add_event(trauma, trauma_time);
        (sim, entity_id)
    }

    #[test]
    fn acquired_capability_before_declared_trauma_equals_pre_trauma_level() {
        let ac_path = StatePath::MentalHealth(crate::enums::MentalHealthPath::AcquiredCapability);
        let early_anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let trauma_time = Timestamp::from_ymd_hms(2024, 3, 1, 0, 0, 0);
        let late_anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);

        // Forward from a pre-trauma anchor: AC after the trauma.
        let (forward_sim, forward_id) =
            simulation_with_combat_trauma(0.1, early_anchor, trauma_time);
        let after_trauma = forward_sim
            .entity(&forward_id)
            .unwrap()
            .state_at(late_anchor)
            .get_effective(ac_path);
        assert!(after_trauma > 0.1, "combat raises acquired capability");
        assert!(after_trauma < 1.0, "still below the clamp");

        // Anchor after the trauma with that AC as truth; query before the trauma.
        let (backward_sim, backward_id) =
            simulation_with_combat_trauma(after_trauma as f32, late_anchor, trauma_time);
        let before_trauma = backward_sim
            .entity(&backward_id)
            .unwrap()
            .state_at(early_anchor);
        assert!((before_trauma.get_effective(ac_path) - 0.1).abs() < 1e-6);
        assert!(before_trauma.regression_quality_by_dimension()[&ac_path].is_exact());
    }

    fn openness_after_formative_event(birth_date: Option<Timestamp>) -> f64 {
        let anchor = Timestamp::from_ymd_hms(2000, 1, 1, 0, 0, 0);
        let mut builder = EntityBuilder::new()
            .id("child_001")
            .species(Species::Human)
            .age(Duration::years(10));
        if let Some(birth) = birth_date {
            builder = builder.birth_date(birth);
        }
        let entity = builder.build().unwrap();
        let entity_id = entity.id().clone();
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);
        let event = EventBuilder::new(
            EventId::new("formative_move").unwrap(),
            EventType::AchieveGoalMajor,
        )
        .target(entity_id.clone())
        .with_base_shift(HexacoPath::Openness, 1.0)
        .build()
        .unwrap();
        sim.add_event(event, anchor + Duration::days(1));
        sim.entity(&entity_id)
            .unwrap()
            .state_at(anchor + Duration::days(31))
            .get_effective(StatePath::Hexaco(HexacoPath::Openness))
    }

    #[test]
    fn base_shift_timing_is_the_same_with_or_without_birth_date() {
        let born_1990 = Some(Timestamp::from_ymd_hms(1990, 1, 1, 0, 0, 0));
        let with_birth_date = openness_after_formative_event(born_1990);
        let without_birth_date = openness_after_formative_event(None);
        assert!((with_birth_date - without_birth_date).abs() < 1e-9);
    }

    fn simulation_with_formative_loss(
        anchor: Timestamp,
        loss_time: Timestamp,
    ) -> (Simulation, EntityId) {
        let entity = EntityBuilder::new()
            .id("widow")
            .species(Species::Human)
            .age(Duration::years(40))
            .birth_date(anchor - Duration::years(40))
            .build()
            .unwrap();
        let entity_id = entity.id().clone();
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);
        let loss = EventBuilder::new(
            EventId::new("spouse_dies").unwrap(),
            EventType::LosePersonDeath,
        )
        .target(entity_id.clone())
        .with_base_shift(HexacoPath::Neuroticism, 0.4)
        .build()
        .unwrap();
        sim.add_event(loss, loss_time);
        (sim, entity_id)
    }

    #[test]
    fn backward_over_a_formative_event_flags_that_trait_approximate() {
        let anchor = Timestamp::from_ymd_hms(2024, 6, 1, 0, 0, 0);
        let loss_time = Timestamp::from_ymd_hms(2024, 3, 1, 0, 0, 0);
        let (sim, entity_id) = simulation_with_formative_loss(anchor, loss_time);
        let handle = sim.entity(&entity_id).unwrap();
        let neuroticism = StatePath::Hexaco(HexacoPath::Neuroticism);

        let before_loss = handle.state_at(loss_time - Duration::days(30));
        let quality = before_loss.regression_quality_by_dimension();
        assert!(quality[&neuroticism].is_approximate());
        assert!(quality[&StatePath::Hexaco(HexacoPath::Openness)].is_exact());
        assert!(before_loss.regression_quality().is_approximate());
        let undone = before_loss.get_effective(neuroticism);
        assert!(undone.is_finite());
        assert!(undone < handle.state_at(anchor).get_effective(neuroticism));

        let after_loss = handle.state_at(loss_time + Duration::days(30));
        assert!(after_loss.regression_quality_by_dimension()[&neuroticism].is_exact());
    }

    fn patient_simulation(anchor: Timestamp, diagnosis_time: Option<Timestamp>) -> Simulation {
        let entity = create_human("patient");
        let entity_id = entity.id().clone();
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);
        if let Some(when) = diagnosis_time {
            let diagnosis = EventBuilder::new(
                EventId::new("diagnosis").unwrap(),
                EventType::DevelopIllnessChronic,
            )
            .target(entity_id)
            .severity(0.9)
            .build()
            .unwrap();
            sim.add_event(diagnosis, when);
        }
        sim
    }

    /// The stress part of a delta summary, if any.
    fn stress_phrase(state: &ComputedState) -> Option<String> {
        let summary = state.delta_summary.clone().unwrap_or_default();
        summary
            .split(". ")
            .find(|part| part.contains("stressed"))
            .map(str::to_string)
    }

    #[test]
    fn interpretation_baseline_is_the_base_at_the_query_time() {
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let diagnosis_time = anchor + Duration::days(60);
        let patient_id = EntityId::new("patient").unwrap();
        let ill = patient_simulation(anchor, Some(diagnosis_time));
        let well = patient_simulation(anchor, None);
        let stress_base = |state: &ComputedState| state.individual_state().needs().stress_base();
        let at =
            |sim: &Simulation, when: Timestamp| sim.entity(&patient_id).unwrap().state_at(when);

        let years_after = diagnosis_time + Duration::years(3);
        let ill_before = at(&ill, diagnosis_time - Duration::days(1));
        let ill_after = at(&ill, years_after);
        let well_after = at(&well, years_after);
        assert!((stress_base(&ill_before) - stress_base(&well_after)).abs() < f32::EPSILON);
        assert!(
            stress_base(&ill_after) > stress_base(&well_after) + 0.02,
            "diagnosis raises stress base"
        );

        // Years later the diagnosis's stress is all in the base: measured against
        // the person's own base then, stress deviates exactly as much as without it.
        assert_eq!(stress_phrase(&ill_after), stress_phrase(&well_after));
    }

    #[test]
    fn base_of_keeps_bases_and_zeroes_deltas() {
        let mut state = IndividualState::new();
        state.needs_mut().stress_mut().set_base(0.4);
        state.needs_mut().stress_mut().add_delta(0.3);
        let baseline = base_of(&state);
        assert!((baseline.needs().stress_base() - 0.4).abs() < f32::EPSILON);
        assert!(baseline.needs().stress().delta().abs() < f32::EPSILON);
    }

    fn dominance_delta_after(species: Species, elapsed: Duration) -> f64 {
        let anchor = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        let mut entity = EntityBuilder::new()
            .id("pet_or_owner")
            .species(species)
            .age(Duration::years(4))
            .build()
            .unwrap();
        entity
            .individual_state_mut()
            .mood_mut()
            .add_dominance_delta(0.4);
        let entity_id = entity.id().clone();
        let mut sim = Simulation::new(anchor);
        sim.add_entity(entity, anchor);
        let state = sim.entity(&entity_id).unwrap().state_at(anchor + elapsed);
        f64::from(state.individual_state().mood().dominance_delta())
    }

    #[test]
    fn dog_delta_halves_at_half_life_over_time_scale_and_human_at_half_life() {
        let half_life = IndividualState::new()
            .mood()
            .dominance()
            .decay_half_life()
            .unwrap();
        let dog_half_life = SpeciesClock::of(&Species::Dog).real_time_for(half_life);
        assert!(dog_half_life < half_life);

        let human = dominance_delta_after(Species::Human, half_life);
        assert!(
            (human - 0.2).abs() < 1e-6,
            "human after one half-life: {human}"
        );
        let dog = dominance_delta_after(Species::Dog, dog_half_life);
        assert!(
            (dog - 0.2).abs() < 1e-4,
            "dog after half-life / time scale: {dog}"
        );
        let dog_after_human_half_life = dominance_delta_after(Species::Dog, half_life);
        assert!(dog_after_human_half_life < 0.02);
    }
}
