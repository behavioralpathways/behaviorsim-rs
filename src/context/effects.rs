//! Context targets for state evolution.
//!
//! Each ecological layer (microsystem through chronosystem) pulls some
//! dimensions of a person's state toward a **target level**. `state_at` walks
//! a monthly segment grid: at each segment start it reads the context then,
//! the calendar time and the person's declared state, computes the target
//! with [`compute_context_target`], and relaxes the context term toward it at
//! each dimension's own half-life.
//!
//! Every effect below is written as a monthly amount; the target level is
//! that amount times [`CONTEXT_TARGET_MONTHS`].

use crate::context::mesosystem::{
    passes_proximal_process_gate, passes_proximal_process_gate_with_reciprocity, MesosystemState,
    INTERACTION_COMPLEXITY_THRESHOLD, INTERACTION_FREQUENCY_THRESHOLD,
    INTERACTION_RECIPROCITY_THRESHOLD,
};
use crate::context::{
    EcologicalContext, EducationContext, FamilyContext, HealthcareContext, MacrosystemContext,
    Microsystem, NeighborhoodContext, ReligiousContext, SocialContext, WorkContext,
};
use crate::enums::{
    BirthEra, DispositionPath, HexacoPath, LifeStage, MentalHealthPath, MoodPath, NeedsPath,
    PersonCharacteristicsPath, SocialCognitionPath, StatePath,
};
use crate::state::IndividualState;
use crate::types::Timestamp;
use std::borrow::Cow;

/// Months of monthly context effect that make up the target level.
///
/// model-choice: the target equals the 12-month cap of the old one-shot
/// context lump, so long-run levels stay the same; only the approach changes
/// (each dimension's own half-life instead of a linear ramp). No theory
/// source gives this number.
pub(crate) const CONTEXT_TARGET_MONTHS: f64 = 12.0;

const WITHDRAWAL_THRESHOLD: f32 = 0.4;
const WITHDRAWAL_FREQUENCY_REDUCTION: f64 = 0.3;
const LOW_ENGAGEMENT_THRESHOLD: f64 = 0.35;

/// A state dimension that context can pull toward a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ContextDimension {
    Valence,
    Stress,
    Fatigue,
    Purpose,
    Loneliness,
    PerceivedReciprocalCaring,
    PerceivedCompetence,
    SelfHate,
    Hopelessness,
    Grievance,
    Reactance,
    TrustorPropensity,
    EmotionalRegulationAssets,
    CuriosityTendency,
    ExperienceDiversity,
}

/// State path of each `ContextDimension`, in declaration order.
const CONTEXT_DIMENSION_PATHS: [StatePath; ContextDimension::COUNT] = [
    StatePath::Mood(MoodPath::Valence),
    StatePath::Needs(NeedsPath::Stress),
    StatePath::Needs(NeedsPath::Fatigue),
    StatePath::Needs(NeedsPath::Purpose),
    StatePath::SocialCognition(SocialCognitionPath::Loneliness),
    StatePath::SocialCognition(SocialCognitionPath::PerceivedReciprocalCaring),
    StatePath::SocialCognition(SocialCognitionPath::PerceivedCompetence),
    StatePath::SocialCognition(SocialCognitionPath::SelfHate),
    StatePath::MentalHealth(MentalHealthPath::Hopelessness),
    StatePath::Disposition(DispositionPath::Grievance),
    StatePath::Disposition(DispositionPath::Reactance),
    StatePath::Disposition(DispositionPath::TrustorPropensity),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::EmotionalRegulationAssets),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::CuriosityTendency),
    StatePath::PersonCharacteristics(PersonCharacteristicsPath::ExperienceDiversity),
];

impl ContextDimension {
    pub(crate) const COUNT: usize = 15;

    pub(crate) const ALL: [ContextDimension; ContextDimension::COUNT] = [
        ContextDimension::Valence,
        ContextDimension::Stress,
        ContextDimension::Fatigue,
        ContextDimension::Purpose,
        ContextDimension::Loneliness,
        ContextDimension::PerceivedReciprocalCaring,
        ContextDimension::PerceivedCompetence,
        ContextDimension::SelfHate,
        ContextDimension::Hopelessness,
        ContextDimension::Grievance,
        ContextDimension::Reactance,
        ContextDimension::TrustorPropensity,
        ContextDimension::EmotionalRegulationAssets,
        ContextDimension::CuriosityTendency,
        ContextDimension::ExperienceDiversity,
    ];

    pub(crate) fn state_path(self) -> StatePath {
        CONTEXT_DIMENSION_PATHS[self as usize]
    }
}

/// The level each context dimension is pulled toward (0 = no pull).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct ContextTarget {
    levels: [f64; ContextDimension::COUNT],
}

impl ContextTarget {
    /// Adds a monthly effect; the target holds `CONTEXT_TARGET_MONTHS` of it.
    fn add_monthly(&mut self, dimension: ContextDimension, monthly_amount: f64) {
        self.levels[dimension as usize] += monthly_amount * CONTEXT_TARGET_MONTHS;
    }

    pub(crate) fn level(&self, dimension: ContextDimension) -> f64 {
        self.levels[dimension as usize]
    }
}

/// On/off threshold gates evaluated for one target (listed in the segment trace).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ContextGates {
    /// Averaged proximal-process gate with reciprocity: developmental and
    /// mesosystem effects are on only when it is open.
    pub(crate) reciprocity_gate_open: bool,
    /// Withdrawal feedback is reducing family and social contact.
    pub(crate) withdrawal_active: bool,
    /// Each microsystem's own proximal-process gate, in microsystem ID order.
    pub(crate) microsystem_gates_open: Vec<bool>,
}

/// Everything one context target reads.
pub(crate) struct ContextTargetInputs<'a> {
    /// The context in force at the segment start.
    pub(crate) context: &'a EcologicalContext,
    /// Declared state at the segment start (no anchor residual).
    pub(crate) declared_state: &'a IndividualState,
    /// Quality of relationships active at the segment start (0 to 1).
    pub(crate) relationship_quality: f64,
    pub(crate) life_stage: LifeStage,
    pub(crate) age_years: f64,
    pub(crate) timestamp: Timestamp,
}

/// A target and the gate states it was computed under.
#[derive(Debug, Clone)]
pub(crate) struct ContextTargetResult {
    pub(crate) target: ContextTarget,
    pub(crate) gates: ContextGates,
}

/// Target level of every context dimension for one segment.
///
/// The person shapes their settings first (personality, demand
/// characteristics, withdrawal), read from the declared state; then each
/// layer adds its monthly effects.
#[must_use]
pub(crate) fn compute_context_target(inputs: &ContextTargetInputs<'_>) -> ContextTargetResult {
    let shaped = shaped_context(inputs.context, inputs.declared_state);
    let metrics = InteractionMetrics::of(&shaped);
    let gates = context_gates(&shaped, &metrics, inputs.declared_state);
    let mut target = ContextTarget::default();
    add_microsystem_layer_targets(&mut target, &shaped, &metrics, inputs);
    add_exosystem_targets(&mut target, &shaped, inputs.life_stage);
    add_macrosystem_targets(&mut target, &shaped, inputs);
    add_chronosystem_targets(&mut target, &shaped, inputs);
    ContextTargetResult { target, gates }
}

/// Reuses the last target while nothing it depends on has changed.
///
/// Without microsystems a target never reads the declared state (shaping and
/// withdrawal only touch microsystems), so it is a pure function of the
/// inputs in `StateFreeTargetKey`; with microsystems it is always recomputed.
#[derive(Default)]
pub(crate) struct ContextTargetCache {
    last: Option<(StateFreeTargetKey, ContextTargetResult)>,
}

impl ContextTargetCache {
    pub(crate) fn target_for(&mut self, inputs: &ContextTargetInputs<'_>) -> ContextTargetResult {
        let key = StateFreeTargetKey::of(inputs);
        if let (Some(key), Some((last_key, last))) = (&key, &self.last) {
            if key == last_key {
                return last.clone();
            }
        }
        let result = compute_context_target(inputs);
        self.last = key.map(|key| (key, result.clone()));
        result
    }
}

/// Everything a target without microsystems depends on. Calendar inputs are
/// included only when the context has something that reads them.
#[derive(Debug, PartialEq)]
struct StateFreeTargetKey {
    /// Identity of the context version (versions live for the whole query).
    context: *const EcologicalContext,
    relationship_quality: u64,
    life_stage: LifeStage,
    critical_period_sensitivity: u64,
    year: Option<i32>,
    timestamp: Option<Timestamp>,
}

impl StateFreeTargetKey {
    fn of(inputs: &ContextTargetInputs<'_>) -> Option<Self> {
        let context = inputs.context;
        if !context.microsystems.is_empty() {
            return None;
        }
        let chronosystem = context.chronosystem();
        let reads_year = !chronosystem.non_normative_events().is_empty();
        let reads_time =
            !chronosystem.cultural_shifts().is_empty() || !chronosystem.turning_points().is_empty();
        Some(StateFreeTargetKey {
            context: std::ptr::from_ref(context),
            relationship_quality: inputs.relationship_quality.to_bits(),
            life_stage: inputs.life_stage,
            critical_period_sensitivity: critical_period_sensitivity(context, inputs.age_years)
                .to_bits(),
            year: reads_year.then(|| inputs.timestamp.year()),
            timestamp: reads_time.then_some(inputs.timestamp),
        })
    }
}

/// The context as the person experiences it: settings shaped by their
/// personality, demand characteristics and withdrawal. Shaping only touches
/// microsystems, so a context without any is used as is.
fn shaped_context<'c>(
    context: &'c EcologicalContext,
    state: &IndividualState,
) -> Cow<'c, EcologicalContext> {
    if context.microsystems.is_empty() {
        return Cow::Borrowed(context);
    }
    let mut shaped = context.clone();
    shaped.invalidate_mesosystem_cache();
    apply_person_shaping(&mut shaped, state);
    apply_demand_shaping(&mut shaped, state);
    apply_withdrawal_feedback(&mut shaped, state);
    Cow::Owned(shaped)
}

/// Gates as evaluated for this target. Withdrawal acts only on microsystems,
/// so without any it is never active.
fn context_gates(
    context: &EcologicalContext,
    metrics: &InteractionMetrics,
    state: &IndividualState,
) -> ContextGates {
    ContextGates {
        reciprocity_gate_open: metrics.passes_reciprocity_gate(),
        withdrawal_active: metrics.has_microsystems && withdrawal_signal(state) > 0.0,
        microsystem_gates_open: context
            .microsystems_iter()
            .map(|(_, microsystem)| passes_own_proximal_gate(microsystem))
            .collect(),
    }
}

/// Average interaction frequency, complexity and reciprocity over all microsystems.
struct InteractionMetrics {
    frequency: f64,
    complexity: f64,
    reciprocity: f64,
    has_microsystems: bool,
}

impl InteractionMetrics {
    fn of(context: &EcologicalContext) -> Self {
        let (frequency, complexity, reciprocity) = compute_aggregate_interaction_metrics(context);
        InteractionMetrics {
            frequency,
            complexity,
            reciprocity,
            has_microsystems: !context.microsystems.is_empty(),
        }
    }

    fn passes_reciprocity_gate(&self) -> bool {
        passes_proximal_process_gate_with_reciprocity(
            self.frequency,
            self.complexity,
            self.reciprocity,
            INTERACTION_FREQUENCY_THRESHOLD,
            INTERACTION_COMPLEXITY_THRESHOLD,
            INTERACTION_RECIPROCITY_THRESHOLD,
        )
        .is_ok()
    }
}

fn compute_aggregate_interaction_metrics(context: &EcologicalContext) -> (f64, f64, f64) {
    let count = context.microsystems.len() as f64;
    if count == 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let (frequency, complexity, reciprocity) = context.microsystems_iter().fold(
        (0.0, 0.0, 0.0),
        |(frequency, complexity, reciprocity), (_, microsystem)| {
            (
                frequency + microsystem.interaction_frequency(),
                complexity + microsystem.interaction_complexity(),
                reciprocity + microsystem.interaction_reciprocity(),
            )
        },
    );
    (frequency / count, complexity / count, reciprocity / count)
}

fn passes_own_proximal_gate(microsystem: &Microsystem) -> bool {
    passes_proximal_process_gate(
        microsystem.interaction_frequency(),
        microsystem.interaction_complexity(),
        INTERACTION_FREQUENCY_THRESHOLD,
        INTERACTION_COMPLEXITY_THRESHOLD,
    )
    .is_ok()
}

// --- Person shaping and withdrawal (state feedback, read at segment start) ---

fn withdrawal_signal(state: &IndividualState) -> f32 {
    let social = state.social_cognition();
    let mental_health = state.mental_health();
    let tb = mental_health.compute_thwarted_belongingness(social);
    let pb = mental_health.compute_perceived_burdensomeness(social);
    ((tb.max(pb) - WITHDRAWAL_THRESHOLD) / (1.0 - WITHDRAWAL_THRESHOLD)).clamp(0.0, 1.0)
}

fn apply_withdrawal_feedback(context: &mut EcologicalContext, state: &IndividualState) {
    let withdrawal_signal = withdrawal_signal(state);
    if withdrawal_signal <= 0.0 {
        return;
    }

    let reduction = WITHDRAWAL_FREQUENCY_REDUCTION * f64::from(withdrawal_signal);

    for microsystem in context.microsystems.values_mut() {
        if let Some(family) = microsystem.family_mut() {
            withdraw_from(&mut family.interaction_profile, reduction);
        }

        if let Some(social) = microsystem.social_mut() {
            withdraw_from(&mut social.interaction_profile, reduction);
        }
    }
}

fn withdraw_from(profile: &mut crate::context::InteractionProfile, reduction: f64) {
    profile.interaction_frequency = (profile.interaction_frequency - reduction).max(0.0);
    profile.reciprocity_balance = (profile.reciprocity_balance - reduction * 0.4).max(0.0);
}

fn apply_person_shaping(context: &mut EcologicalContext, state: &IndividualState) {
    let hexaco = state.hexaco();
    let grievance = state.disposition().grievance_effective();
    context.apply_person_to_context_shaping(
        hexaco.extraversion(),
        hexaco.conscientiousness(),
        hexaco.agreeableness(),
        hexaco.neuroticism(),
        grievance,
    );
    let person = state.person_characteristics();
    let boldness = (hexaco.extraversion() + person.curiosity_tendency_effective()) / 2.0;
    let sensitivity =
        (hexaco.neuroticism() + (1.0 - person.emotional_regulation_assets_effective())) / 2.0;
    let sociability = (hexaco.extraversion() + person.social_capital_effective()) / 2.0;
    context.apply_person_to_context_modulation(boldness, sensitivity, sociability);
}

fn apply_demand_shaping(context: &mut EcologicalContext, state: &IndividualState) {
    let demand = state.person_characteristics().demand_characteristics();
    context.apply_demand_characteristics_shaping(demand);
}

// --- Microsystem and mesosystem layer ---

fn add_microsystem_layer_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    metrics: &InteractionMetrics,
    inputs: &ContextTargetInputs<'_>,
) {
    add_engagement_isolation_targets(target, metrics);
    for (_, microsystem) in context.microsystems_iter() {
        add_microsystem_immediate_targets(target, microsystem);
    }
    add_context_to_person_targets(target, context, inputs.relationship_quality);
    if !metrics.passes_reciprocity_gate() {
        return;
    }
    let mesosystem = MesosystemState::compute(&context.microsystems);
    let multiplier = mesosystem.microsystem_influence_weight;
    add_microsystem_developmental_targets(target, context, multiplier);
    add_mesosystem_spillover_targets(target, context, &mesosystem, multiplier);
}

fn add_context_to_person_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    relationship_quality: f64,
) {
    let (stress, loneliness) = context.compute_context_to_person_effects(relationship_quality);
    target.add_monthly(ContextDimension::Stress, f64::from(stress));
    target.add_monthly(ContextDimension::Loneliness, f64::from(loneliness));
}

fn add_engagement_isolation_targets(target: &mut ContextTarget, metrics: &InteractionMetrics) {
    if !metrics.has_microsystems || metrics.frequency >= LOW_ENGAGEMENT_THRESHOLD {
        return;
    }
    let deficit = (LOW_ENGAGEMENT_THRESHOLD - metrics.frequency).clamp(0.0, 1.0);
    target.add_monthly(ContextDimension::Loneliness, deficit * 0.08);
    target.add_monthly(ContextDimension::PerceivedReciprocalCaring, -deficit * 0.05);
}

fn add_microsystem_immediate_targets(target: &mut ContextTarget, microsystem: &Microsystem) {
    add_work_immediate_targets(target, microsystem.work());
    add_family_support_targets(target, microsystem.family());
    add_family_load_targets(target, microsystem.family());
    add_social_immediate_targets(target, microsystem.social());
    add_education_immediate_targets(target, microsystem.education());
    add_healthcare_immediate_targets(target, microsystem.healthcare());
    add_religious_immediate_targets(target, microsystem.religious());
    add_neighborhood_immediate_targets(target, microsystem.neighborhood());
}

fn add_work_immediate_targets(target: &mut ContextTarget, work: Option<&WorkContext>) {
    let Some(work) = work else {
        return;
    };
    let workload_excess = (work.workload_stress - 0.7).max(0.0);
    target.add_monthly(ContextDimension::Stress, workload_excess * 0.15);
    target.add_monthly(ContextDimension::Fatigue, workload_excess * 0.1);
}

fn add_family_support_targets(target: &mut ContextTarget, family: Option<&FamilyContext>) {
    let Some(family) = family else {
        return;
    };
    let role_multiplier = family.family_role.effect_multiplier();
    let support_level = (family.family_satisfaction + family.warmth) / 2.0;
    let support_buffer = (support_level - 0.6).max(0.0) * 0.1 * role_multiplier;
    target.add_monthly(ContextDimension::Stress, -support_buffer);
    target.add_monthly(ContextDimension::Loneliness, -support_buffer);
    let warmth_boost = (family.warmth - 0.5).max(0.0) * 0.05 * role_multiplier;
    target.add_monthly(ContextDimension::Valence, warmth_boost);
}

fn add_family_load_targets(target: &mut ContextTarget, family: Option<&FamilyContext>) {
    let Some(family) = family else {
        return;
    };
    let role_multiplier = family.family_role.effect_multiplier();
    let caregiving_load = (family.caregiving_burden - 0.5).max(0.0) * role_multiplier;
    target.add_monthly(ContextDimension::Stress, caregiving_load * 0.1);
    target.add_monthly(ContextDimension::Fatigue, caregiving_load * 0.08);
    let hostility_load = (family.hostility - 0.5).max(0.0) * role_multiplier;
    target.add_monthly(ContextDimension::Stress, hostility_load * 0.05);
}

fn add_social_immediate_targets(target: &mut ContextTarget, social: Option<&SocialContext>) {
    let Some(social) = social else {
        return;
    };
    let support = (social.warmth - social.hostility).max(0.0);
    target.add_monthly(ContextDimension::Loneliness, -support * 0.08);
    let hostility_excess = (social.hostility - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Stress, hostility_excess * 0.06);
    let standing_boost = (social.group_standing - 0.5).max(0.0);
    target.add_monthly(ContextDimension::PerceivedCompetence, standing_boost * 0.05);
    let unpredictability = (0.5 - social.predictability).max(0.0);
    target.add_monthly(ContextDimension::Stress, unpredictability * 0.05);
}

fn add_education_immediate_targets(
    target: &mut ContextTarget,
    education: Option<&EducationContext>,
) {
    let Some(education) = education else {
        return;
    };
    let demand = (education.cognitive_demand - 0.6).max(0.0);
    target.add_monthly(ContextDimension::Stress, demand * 0.08);
    target.add_monthly(ContextDimension::Fatigue, demand * 0.06);
    let support = (education.competence_support - 0.5).max(0.0);
    target.add_monthly(ContextDimension::PerceivedCompetence, support * 0.1);
    let warmth_boost = (education.warmth - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Valence, warmth_boost * 0.04);
    let hostility_excess = (education.hostility - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Stress, hostility_excess * 0.07);
    target.add_monthly(ContextDimension::SelfHate, hostility_excess * 0.05);
}

fn add_healthcare_immediate_targets(
    target: &mut ContextTarget,
    healthcare: Option<&HealthcareContext>,
) {
    let Some(healthcare) = healthcare else {
        return;
    };
    let access_deficit = (0.5 - healthcare.access_frequency).max(0.0);
    target.add_monthly(ContextDimension::Stress, access_deficit * 0.08);
    target.add_monthly(ContextDimension::Hopelessness, access_deficit * 0.04);
    let responsiveness = (healthcare.responsiveness - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Stress, -responsiveness * 0.05);
    let warmth_boost = (healthcare.warmth - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Valence, warmth_boost * 0.03);
    let hostility_excess = (healthcare.hostility - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Stress, hostility_excess * 0.06);
}

fn add_religious_immediate_targets(
    target: &mut ContextTarget,
    religious: Option<&ReligiousContext>,
) {
    let Some(religious) = religious else {
        return;
    };
    target.add_monthly(ContextDimension::Purpose, religious.ritual_frequency * 0.04);
    let warmth_boost = (religious.warmth - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Loneliness, -warmth_boost * 0.05);
    let hostility_excess = (religious.hostility - 0.5).max(0.0);
    target.add_monthly(ContextDimension::SelfHate, hostility_excess * 0.05);
}

fn add_neighborhood_immediate_targets(
    target: &mut ContextTarget,
    neighborhood: Option<&NeighborhoodContext>,
) {
    let Some(neighborhood) = neighborhood else {
        return;
    };
    let safety_deficit = (0.6 - neighborhood.safety).max(0.0);
    target.add_monthly(ContextDimension::Stress, safety_deficit * 0.08);
    let cohesion_boost = (neighborhood.cohesion - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Loneliness, -cohesion_boost * 0.05);
    let warmth_boost = (neighborhood.warmth - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Valence, warmth_boost * 0.04);
    let hostility_excess = (neighborhood.hostility - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Stress, hostility_excess * 0.05);
}

/// Developmental effects of each microsystem whose own proximal gate is open.
fn add_microsystem_developmental_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    microsystem_multiplier: f64,
) {
    let open_microsystems = context
        .microsystems_iter()
        .map(|(_, microsystem)| microsystem)
        .filter(|microsystem| passes_own_proximal_gate(microsystem));
    for microsystem in open_microsystems {
        add_developmental_targets_of(target, microsystem, microsystem_multiplier);
    }
}

fn add_developmental_targets_of(
    target: &mut ContextTarget,
    microsystem: &Microsystem,
    multiplier: f64,
) {
    add_demand_developmental_targets(target, microsystem, multiplier);
    if let Some(family) = microsystem.family() {
        add_family_developmental_targets(target, family, multiplier);
    }
    if let Some(social) = microsystem.social() {
        let warmth_boost = (social.warmth - 0.6).max(0.0);
        let caring = warmth_boost * 0.03 * multiplier;
        target.add_monthly(ContextDimension::PerceivedReciprocalCaring, caring);
    }
}

/// Chronic stress from heavy workload and demanding schooling.
fn add_demand_developmental_targets(
    target: &mut ContextTarget,
    microsystem: &Microsystem,
    multiplier: f64,
) {
    if let Some(work) = microsystem.work() {
        let workload_excess = (work.workload_stress - 0.7).max(0.0);
        target.add_monthly(
            ContextDimension::Stress,
            workload_excess * 0.04 * multiplier,
        );
    }
    if let Some(education) = microsystem.education() {
        let demand = (education.cognitive_demand - 0.6).max(0.0);
        target.add_monthly(ContextDimension::Stress, demand * 0.02 * multiplier);
    }
}

fn add_family_developmental_targets(
    target: &mut ContextTarget,
    family: &FamilyContext,
    multiplier: f64,
) {
    let warmth_boost = (family.warmth - 0.6).max(0.0);
    let warmth_caring = warmth_boost * 0.04 * multiplier;
    target.add_monthly(ContextDimension::PerceivedReciprocalCaring, warmth_caring);
    let cohesion_deficit = (0.5 - family.cohesion).max(0.0);
    let loneliness = cohesion_deficit * 0.06 * multiplier;
    target.add_monthly(ContextDimension::Loneliness, loneliness);
    let deficit_caring = cohesion_deficit * 0.04 * multiplier;
    target.add_monthly(ContextDimension::PerceivedReciprocalCaring, -deficit_caring);
}

fn add_mesosystem_spillover_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    mesosystem: &MesosystemState,
    multiplier: f64,
) {
    let shared_membership_benefit = (mesosystem.shared_membership_strength * 0.5).clamp(0.0, 1.0);
    let shared_membership_multiplier = 1.0 - shared_membership_benefit;
    for (from_id, to_id) in context.list_linkages() {
        let total_spillover =
            context.get_spillover(&from_id, &to_id) + context.get_spillover(&to_id, &from_id);
        let stress = total_spillover * 0.1 * shared_membership_multiplier * multiplier;
        target.add_monthly(ContextDimension::Stress, stress);
    }
    add_mesosystem_balance_targets(target, context, mesosystem, multiplier);
}

fn add_mesosystem_balance_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    mesosystem: &MesosystemState,
    multiplier: f64,
) {
    let role_conflict = compute_role_conflict(context);
    target.add_monthly(ContextDimension::Stress, role_conflict * 0.1 * multiplier);
    let family_support = mesosystem.family_social_support.max(0.0) * 0.06 * multiplier;
    target.add_monthly(ContextDimension::Stress, -family_support);
    target.add_monthly(ContextDimension::Loneliness, -family_support);
    let work_social_conflict = mesosystem.work_social_conflict.max(0.0);
    target.add_monthly(
        ContextDimension::Stress,
        work_social_conflict * 0.06 * multiplier,
    );
    let inconsistency = (1.0 - mesosystem.mesosystem_consistency).max(0.0);
    target.add_monthly(ContextDimension::Stress, inconsistency * 0.05 * multiplier);
}

fn compute_role_conflict(context: &EcologicalContext) -> f64 {
    let demanding_jobs = context
        .microsystems_iter()
        .filter_map(|(_, microsystem)| microsystem.work())
        .filter(|work| work.workload_stress > 0.6)
        .count();
    let caregiving_families = context
        .microsystems_iter()
        .filter_map(|(_, microsystem)| microsystem.family())
        .filter(|family| family.caregiving_burden > 0.4)
        .count();
    let conflict = 0.3 * (demanding_jobs * caregiving_families) as f64;
    conflict.clamp(0.0, 1.0)
}

// --- Exosystem layer ---

fn add_exosystem_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    life_stage: LifeStage,
) {
    let rule_of_law = context.macrosystem().institutional_structure.rule_of_law;
    let reliability = 1.0 + (1.0 - rule_of_law);
    add_exosystem_service_targets(target, context, reliability);
    add_exosystem_resource_targets(target, context, reliability);
    if matches!(life_stage, LifeStage::Child | LifeStage::Adolescent) {
        add_parent_capacity_targets(target, context);
    }
}

fn add_exosystem_service_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    reliability: f64,
) {
    let exosystem = context.exosystem();
    let health_access = exosystem.health_system_access;
    let health_deficit = (0.5 - health_access).max(0.0) * reliability;
    target.add_monthly(ContextDimension::Stress, health_deficit * 0.08);
    target.add_monthly(ContextDimension::Hopelessness, health_deficit * 0.04);
    let health_bonus = (health_access - 0.7).max(0.0) * 0.05;
    target.add_monthly(ContextDimension::Stress, -health_bonus);
    let education = exosystem.educational_system_quality;
    let education_bonus = (education - 0.7).max(0.0) * 0.06;
    let education_deficit = (0.4 - education).max(0.0) * 0.08 * reliability;
    let competence = education_bonus - education_deficit;
    target.add_monthly(ContextDimension::PerceivedCompetence, competence);
    add_community_service_targets(target, context, reliability);
}

fn add_community_service_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    reliability: f64,
) {
    let services = context.exosystem().community_services_availability;
    let services_deficit = (0.4 - services).max(0.0) * 0.08 * reliability;
    let services_bonus = (services - 0.7).max(0.0) * 0.05;
    let loneliness = services_deficit - services_bonus;
    target.add_monthly(ContextDimension::Loneliness, loneliness);
    target.add_monthly(ContextDimension::Stress, services_deficit);
}

fn add_exosystem_resource_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    reliability: f64,
) {
    let exosystem = context.exosystem();
    let deficit = (0.5 - exosystem.resource_availability).max(0.0) * reliability;
    target.add_monthly(ContextDimension::EmotionalRegulationAssets, -deficit * 0.1);
    target.add_monthly(ContextDimension::Stress, deficit * 0.1);
    target.add_monthly(ContextDimension::Loneliness, deficit * 0.05);
    let pressure = (0.4 - exosystem.institutional_support).max(0.0) * 0.5 * reliability;
    target.add_monthly(ContextDimension::Reactance, pressure * 0.05);
}

fn add_parent_capacity_targets(target: &mut ContextTarget, context: &EcologicalContext) {
    let Some(capacity) = context.exosystem().parent_capacity() else {
        return;
    };
    let deficit = (0.5 - capacity).max(0.0);
    target.add_monthly(ContextDimension::PerceivedReciprocalCaring, -deficit * 0.02);
    target.add_monthly(ContextDimension::Loneliness, deficit * 0.03);
}

// --- Macrosystem layer ---

fn add_macrosystem_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    inputs: &ContextTargetInputs<'_>,
) {
    let macrosystem = context
        .macrosystem()
        .interpolate_for_timestamp(context.chronosystem(), inputs.timestamp);
    let stage = life_stage_macrosystem_multiplier(inputs.life_stage);
    add_macrosystem_value_targets(target, &macrosystem, stage);
    add_macrosystem_structure_targets(target, &macrosystem, stage, inputs.relationship_quality);
    add_uncertainty_avoidance_targets(target, context, &macrosystem, stage);
}

fn add_macrosystem_value_targets(
    target: &mut ContextTarget,
    macrosystem: &MacrosystemContext,
    stage: f64,
) {
    let belonging = (1.0 - macrosystem.belonging_need_weight()) * 0.05 * stage;
    target.add_monthly(ContextDimension::Loneliness, belonging);
    let autonomy = (macrosystem.autonomy_need_weight() - 1.0) * 0.05 * stage;
    target.add_monthly(ContextDimension::Purpose, autonomy);
    target.add_monthly(
        ContextDimension::Stress,
        macrosystem.cultural_stress * 0.05 * stage,
    );
    let trauma = (macrosystem.collective_trauma - 0.3).max(0.0);
    target.add_monthly(ContextDimension::Stress, trauma * 0.08 * stage);
    target.add_monthly(ContextDimension::Hopelessness, trauma * 0.05 * stage);
    let inequality = (macrosystem.economic_inequality - 0.6).max(0.0);
    target.add_monthly(ContextDimension::Grievance, inequality * 0.08 * stage);
    target.add_monthly(ContextDimension::Stress, inequality * 0.05 * stage);
}

fn add_macrosystem_structure_targets(
    target: &mut ContextTarget,
    macrosystem: &MacrosystemContext,
    stage: f64,
    relationship_quality: f64,
) {
    let structure = &macrosystem.institutional_structure;
    let mobility_deficit = (0.4 - structure.social_mobility).max(0.0) * 0.08 * stage;
    target.add_monthly(ContextDimension::Hopelessness, mobility_deficit);
    target.add_monthly(ContextDimension::PerceivedCompetence, -mobility_deficit);
    let corruption = (structure.corruption_level - 0.5).max(0.0);
    let distrust = corruption * 0.08 * stage;
    target.add_monthly(ContextDimension::TrustorPropensity, -distrust);
    target.add_monthly(ContextDimension::Stress, corruption * 0.04 * stage);
    add_hierarchy_enforcement_targets(target, macrosystem, stage, relationship_quality);
}

/// Stress from hierarchy norms enforced on people with weak relationships.
fn add_hierarchy_enforcement_targets(
    target: &mut ContextTarget,
    macrosystem: &MacrosystemContext,
    stage: f64,
    relationship_quality: f64,
) {
    let constraints = macrosystem.constraint_set();
    let hierarchy_penalty = constraints.hierarchy_violation_penalty.max(0.0);
    let violation_factor = (1.0 - relationship_quality).max(0.0);
    let enforcement = hierarchy_penalty * violation_factor * 0.05 * stage;
    target.add_monthly(ContextDimension::Stress, enforcement);
}

fn add_uncertainty_avoidance_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    macrosystem: &MacrosystemContext,
    stage: f64,
) {
    let Some(average) = average_work_predictability(context) else {
        return;
    };
    let avoidance = macrosystem.cultural_orientation.uncertainty_avoidance;
    let stress = (avoidance - average).max(0.0) * 0.05 * stage;
    target.add_monthly(ContextDimension::Stress, stress);
}

fn average_work_predictability(context: &EcologicalContext) -> Option<f64> {
    let predictabilities: Vec<f64> = context
        .microsystems_iter()
        .filter_map(|(_, microsystem)| microsystem.work())
        .map(|work| work.predictability)
        .collect();
    let count = predictabilities.len() as f64;
    (count > 0.0).then(|| predictabilities.iter().sum::<f64>() / count)
}

fn life_stage_macrosystem_multiplier(stage: LifeStage) -> f64 {
    match stage {
        LifeStage::Child => 0.7,
        LifeStage::Adolescent => 0.9,
        LifeStage::YoungAdult => 0.6,
        LifeStage::Adult | LifeStage::MatureAdult | LifeStage::Elder => 0.5,
    }
}

// --- Chronosystem layer ---

fn add_chronosystem_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    inputs: &ContextTargetInputs<'_>,
) {
    let chronosystem = context.chronosystem();
    let sensitivity = critical_period_sensitivity(context, inputs.age_years);
    let off_time = chronosystem.total_off_time_stress() * 0.1 * sensitivity;
    target.add_monthly(ContextDimension::Stress, off_time);
    add_historical_period_targets(target, context, sensitivity);
    add_non_normative_event_targets(target, context, inputs.timestamp, sensitivity);
    add_cohort_stress_targets(target, context, sensitivity);
    let plasticity_boost = chronosystem.turning_point_plasticity_boost(inputs.timestamp);
    let boost = plasticity_boost * 0.05 * sensitivity;
    target.add_monthly(ContextDimension::CuriosityTendency, boost);
    target.add_monthly(ContextDimension::ExperienceDiversity, boost);
}

/// Largest amplification of the critical periods active at this age (1 = none).
pub(crate) fn critical_period_sensitivity(context: &EcologicalContext, age_years: f64) -> f64 {
    context
        .chronosystem()
        .critical_periods()
        .iter()
        .filter(|period| period.is_active(age_years))
        .map(|period| period.amplification)
        .fold(1.0_f64, f64::max)
}

fn add_historical_period_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    sensitivity: f64,
) {
    let historical = context.chronosystem().historical_period();
    let instability = (0.5 - historical.stability_level).max(0.0);
    target.add_monthly(ContextDimension::Stress, instability * 0.03 * sensitivity);
    let scarcity = (historical.resource_scarcity - 0.5).max(0.0);
    target.add_monthly(ContextDimension::Grievance, scarcity * 0.02 * sensitivity);
    let distrust = (0.5 - historical.institutional_trust).max(0.0);
    target.add_monthly(
        ContextDimension::TrustorPropensity,
        -distrust * 0.05 * sensitivity,
    );
}

fn add_non_normative_event_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    timestamp: Timestamp,
    sensitivity: f64,
) {
    let current_year = timestamp.year();
    let events = context.chronosystem().non_normative_events();
    let active_events = events.iter().filter(|event| {
        let end_year = event.end_year.unwrap_or(current_year);
        current_year >= event.start_year && current_year <= end_year
    });
    for event in active_events {
        let severity = event.severity * sensitivity;
        target.add_monthly(ContextDimension::Stress, severity * 0.05);
        target.add_monthly(ContextDimension::Hopelessness, severity * 0.03);
    }
}

/// Stress from the person's birth cohort living through the current era.
fn add_cohort_stress_targets(
    target: &mut ContextTarget,
    context: &EcologicalContext,
    sensitivity: f64,
) {
    let chronosystem = context.chronosystem();
    let birth_era = chronosystem.cohort_effects().birth_era;
    let historical = chronosystem.historical_period();
    if birth_era == BirthEra::Unknown {
        return;
    }
    if birth_era == BirthEra::Crisis && historical.stability_level < 0.7 {
        target.add_monthly(ContextDimension::Stress, 0.1 * sensitivity);
    }
    if historical.era != birth_era {
        let cultural_stress = context.macrosystem().cultural_stress;
        let stress = (cultural_stress * 0.8 - cultural_stress) * 0.05 * sensitivity;
        target.add_monthly(ContextDimension::Stress, stress);
    }
}

/// One-shot personality and attachment offset from the person's birth cohort.
///
/// Applied once per query, outside the segment loop.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct CohortOffset {
    pub(crate) neuroticism: f32,
    pub(crate) openness: f32,
    pub(crate) conscientiousness: f32,
    pub(crate) extraversion: f32,
    pub(crate) attachment_anxiety: f32,
    pub(crate) attachment_avoidance: f32,
}

impl CohortOffset {
    /// The HEXACO part, one entry per trait it can move.
    pub(crate) fn personality_shifts(&self) -> [(HexacoPath, f32); 4] {
        [
            (HexacoPath::Neuroticism, self.neuroticism),
            (HexacoPath::Openness, self.openness),
            (HexacoPath::Conscientiousness, self.conscientiousness),
            (HexacoPath::Extraversion, self.extraversion),
        ]
    }
}

/// Cohort offset for the birth era in `context`, weighted by whether the
/// current era matches it.
#[must_use]
pub(crate) fn cohort_offset(context: &EcologicalContext) -> CohortOffset {
    let chronosystem = context.chronosystem();
    let weight = chronosystem.cohort_effect_weight(chronosystem.historical_period().era) as f32;
    let birth_era = chronosystem.cohort_effects().birth_era;
    let [neuroticism, openness, conscientiousness, extraversion, anxiety, avoidance] =
        cohort_shift_per_unit_weight(birth_era).map(|shift| shift * weight);
    CohortOffset {
        neuroticism,
        openness,
        conscientiousness,
        extraversion,
        attachment_anxiety: anxiety,
        attachment_avoidance: avoidance,
    }
}

/// Shifts per unit cohort weight: neuroticism, openness, conscientiousness,
/// extraversion, attachment anxiety, attachment avoidance.
fn cohort_shift_per_unit_weight(birth_era: BirthEra) -> [f32; 6] {
    match birth_era {
        BirthEra::Crisis => [0.1, 0.0, 0.0, 0.0, 0.1, 0.0],
        BirthEra::Stability => [0.0, 0.05, 0.0, 0.0, 0.0, -0.1],
        BirthEra::Scarcity => [0.0, 0.0, 0.1, 0.0, 0.0, 0.0],
        BirthEra::Expansion => [0.0, 0.1, 0.0, 0.05, 0.0, 0.0],
        BirthEra::Unknown => [0.0; 6],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{
        CriticalPeriod, EcologicalContext, EducationContext, FamilyContext, FamilyRole,
        HealthcareContext, Microsystem, NeighborhoodContext, NonNormativeEvent, ParentWorkQuality,
        ReligiousContext, SocialContext, TurningPoint, TurningPointDomain, WorkContext,
    };
    use crate::enums::{BirthEra, LifeStage};
    use crate::state::{half_life_decay_factor, state_value_dimension_for};
    use crate::types::{Duration, EventId, MicrosystemId, Timestamp};

    const TEST_AGE_DAYS: u64 = 365 * 30;

    fn test_timestamp() -> Timestamp {
        Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0) + Duration::days(TEST_AGE_DAYS)
    }

    fn age_years_for_stage(stage: LifeStage) -> f64 {
        match stage {
            LifeStage::Child => 8.0,
            LifeStage::Adolescent => 15.0,
            LifeStage::YoungAdult => 24.0,
            LifeStage::Adult => 40.0,
            LifeStage::MatureAdult => 62.0,
            LifeStage::Elder => 70.0,
        }
    }

    fn apply_context_effects_test(
        state: IndividualState,
        context: &EcologicalContext,
        relationship_quality: f64,
        duration: Duration,
        life_stage: LifeStage,
        current_timestamp: Timestamp,
    ) -> IndividualState {
        let inputs = ContextTargetInputs {
            context,
            declared_state: &state,
            relationship_quality,
            life_stage,
            age_years: age_years_for_stage(life_stage),
            timestamp: current_timestamp,
        };
        let target = compute_context_target(&inputs).target;
        relax_toward_target(state, &target, duration)
    }

    /// The state after its context term relaxes from 0 toward `target` for
    /// `duration`, each dimension at its own half-life (one segment of the walk).
    fn relax_toward_target(
        mut state: IndividualState,
        target: &ContextTarget,
        duration: Duration,
    ) -> IndividualState {
        for dimension in ContextDimension::ALL {
            let table_entry = state_value_dimension_for(dimension.state_path()).unwrap();
            let value = (table_entry.state_value_mut)(&mut state);
            let half_life = value.decay_half_life().unwrap();
            let remaining = half_life_decay_factor(duration.as_seconds() as f64, half_life);
            value.add_delta((target.level(dimension) * (1.0 - remaining)) as f32);
        }
        state
    }

    fn add_levels_into(state: &mut IndividualState, target: &ContextTarget) {
        for dimension in ContextDimension::ALL {
            let table_entry = state_value_dimension_for(dimension.state_path()).unwrap();
            (table_entry.state_value_mut)(state).add_delta(target.level(dimension) as f32);
        }
    }

    fn mesosystem_spillover_test(state: &mut IndividualState, context: &EcologicalContext) {
        let mut target = ContextTarget::default();
        let mesosystem = MesosystemState::compute(&context.microsystems);
        add_mesosystem_spillover_targets(&mut target, context, &mesosystem, 1.0);
        add_levels_into(state, &target);
    }

    fn exosystem_test(state: &mut IndividualState, context: &EcologicalContext, stage: LifeStage) {
        let mut target = ContextTarget::default();
        add_exosystem_targets(&mut target, context, stage);
        add_levels_into(state, &target);
    }

    fn microsystem_developmental_test(
        state: &mut IndividualState,
        context: &EcologicalContext,
        multiplier: f64,
    ) {
        let mut target = ContextTarget::default();
        add_microsystem_developmental_targets(&mut target, context, multiplier);
        add_levels_into(state, &target);
    }

    fn gated_family_context(frequency: f64, complexity: f64) -> EcologicalContext {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.warmth = 0.85;
        family.cohesion = 0.7;
        family.interaction_profile.interaction_frequency = frequency;
        family.interaction_profile.interaction_complexity = complexity;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let social_id = MicrosystemId::new("social").unwrap();
        let mut social = SocialContext::default();
        social.warmth = 0.5;
        social.hostility = 0.5;
        social.interaction_profile.interaction_frequency = 0.8;
        social.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(social_id, Microsystem::new_social(social));

        context
    }

    #[test]
    fn low_family_cohesion_increases_loneliness() {
        let family_id = MicrosystemId::new("family").unwrap();

        let mut low_context = EcologicalContext::default();
        let mut low_family = FamilyContext::default();
        low_family.cohesion = 0.2;
        low_family.interaction_profile.interaction_frequency = 0.8;
        low_family.interaction_profile.interaction_complexity = 0.8;
        low_context.add_microsystem(family_id.clone(), Microsystem::new_family(low_family));

        let mut high_context = EcologicalContext::default();
        let mut high_family = FamilyContext::default();
        high_family.cohesion = 0.8;
        high_family.interaction_profile.interaction_frequency = 0.8;
        high_family.interaction_profile.interaction_complexity = 0.8;
        high_context.add_microsystem(family_id, Microsystem::new_family(high_family));

        let state = IndividualState::new();
        let low_result = apply_context_effects_test(
            state.clone(),
            &low_context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let high_result = apply_context_effects_test(
            state,
            &high_context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            low_result.social_cognition().loneliness().delta()
                > high_result.social_cognition().loneliness().delta() + 0.01
        );
    }

    #[test]
    fn withdrawal_loop_amplifies_loneliness() {
        let social_id = MicrosystemId::new("social").unwrap();
        let mut context = EcologicalContext::default();
        let mut social = SocialContext::default();
        social.warmth = 0.5;
        social.hostility = 0.5;
        social.predictability = 0.5;
        social.interaction_profile.interaction_frequency = 0.4;
        social.interaction_profile.interaction_complexity = 0.4;
        social.interaction_profile.reciprocity_balance = 0.4;
        context.add_microsystem(social_id, Microsystem::new_social(social));

        let mut high_state = IndividualState::new();
        high_state
            .social_cognition_mut()
            .loneliness_mut()
            .set_base(0.9);
        high_state
            .social_cognition_mut()
            .perceived_reciprocal_caring_mut()
            .set_base(0.1);
        high_state
            .social_cognition_mut()
            .perceived_liability_mut()
            .set_base(0.9);
        high_state.social_cognition_mut().self_hate_mut().set_base(0.9);

        let mut low_state = IndividualState::new();
        low_state
            .social_cognition_mut()
            .loneliness_mut()
            .set_base(0.1);
        low_state
            .social_cognition_mut()
            .perceived_reciprocal_caring_mut()
            .set_base(0.9);
        low_state
            .social_cognition_mut()
            .perceived_liability_mut()
            .set_base(0.1);
        low_state.social_cognition_mut().self_hate_mut().set_base(0.1);

        let high_result = apply_context_effects_test(
            high_state,
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let low_result = apply_context_effects_test(
            low_state,
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            high_result.social_cognition().loneliness().delta()
                > low_result.social_cognition().loneliness().delta() + 0.01
        );
    }

    #[test]
    fn high_family_support_buffers_stress() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.family_satisfaction = 0.9;
        family.warmth = 0.9;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() < 0.0);
        assert!(result.social_cognition().loneliness().delta() < 0.0);
    }

    #[test]
    fn zero_duration_returns_unchanged_state() {
        let context = EcologicalContext::default();
        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.5,
            Duration::zero(),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result, state);
    }

    #[test]
    fn aggregate_metrics_empty_context() {
        let context = EcologicalContext::default();
        let (frequency, complexity, reciprocity) = compute_aggregate_interaction_metrics(&context);
        assert!((frequency - 0.0).abs() < f64::EPSILON);
        assert!((complexity - 0.0).abs() < f64::EPSILON);
        assert!((reciprocity - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn work_stress_spills_to_home() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work").unwrap();
        let family_id = MicrosystemId::new("family").unwrap();

        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work_id.clone(), Microsystem::new_work(work));

        let mut family = FamilyContext::default();
        family.predictability = 0.3;
        family.stability = 0.3;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id.clone(), Microsystem::new_family(family));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn mesosystem_spillover_applies_between_work_and_family() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let work_id = MicrosystemId::new("work").unwrap();
        let family_id = MicrosystemId::new("family").unwrap();

        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let mut family = FamilyContext::default();
        family.predictability = 0.2;
        family.stability = 0.2;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn mesosystem_spillover_applies_between_family_and_work() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let alpha_id = MicrosystemId::new("alpha").unwrap();
        let beta_id = MicrosystemId::new("beta").unwrap();

        let mut placeholder_a = WorkContext::default();
        placeholder_a.interaction_profile.interaction_frequency = 0.8;
        placeholder_a.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(alpha_id.clone(), Microsystem::new_work(placeholder_a));

        let mut placeholder_b = WorkContext::default();
        placeholder_b.interaction_profile.interaction_frequency = 0.8;
        placeholder_b.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(beta_id.clone(), Microsystem::new_work(placeholder_b));

        let linkages = context.list_linkages();
        assert_eq!(linkages.len(), 1);
        let (from_id, to_id) = (linkages[0].0.clone(), linkages[0].1.clone());

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.9;
        family.hostility = 0.6;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;

        let mut work = WorkContext::default();
        work.predictability = 0.2;
        work.stability = 0.2;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;

        context.add_microsystem(from_id.clone(), Microsystem::new_family(family));
        context.add_microsystem(to_id.clone(), Microsystem::new_work(work));

        let updated_linkages = context.list_linkages();
        assert_eq!(updated_linkages.len(), 1);
        assert_eq!(updated_linkages[0].0, from_id);
        assert_eq!(updated_linkages[0].1, to_id);

        let mut state = IndividualState::new();
        mesosystem_spillover_test(&mut state, &context);

        assert!(state.needs().stress().delta() > 0.0);
    }

    #[test]
    fn mesosystem_spillover_applies_to_non_work_family_linkages() {
        let mut context = EcologicalContext::default();

        let social_id = MicrosystemId::new("social").unwrap();
        let education_id = MicrosystemId::new("education").unwrap();

        let mut social = SocialContext::default();
        social.hostility = 0.8;
        social.group_standing = 0.2;
        social.interaction_profile.interaction_frequency = 0.8;
        social.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(social_id.clone(), Microsystem::new_social(social));

        let mut education = EducationContext::default();
        education.cognitive_demand = 0.7;
        education.hostility = 0.7;
        education.interaction_profile.interaction_frequency = 0.8;
        education.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(education_id.clone(), Microsystem::new_education(education));

        assert_eq!(context.list_linkages().len(), 1);
        assert!(context.get_spillover(&social_id, &education_id) > 0.0);

        let mut state = IndividualState::new();
        mesosystem_spillover_test(&mut state, &context);

        assert!(state.needs().stress().delta() > 0.0);
    }

    #[test]
    fn mesosystem_role_conflict_adds_stress() {
        let mut baseline = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.workload_stress = 0.7;
        work.role_clarity = 0.5;
        work.predictability = 0.5;
        work.warmth = 0.5;
        work.hostility = 0.2;
        work.interaction_profile.interaction_frequency = 0.0;

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.role_clarity = 0.5;
        family.predictability = 0.5;
        family.warmth = 0.5;
        family.hostility = 0.2;
        family.interaction_profile.interaction_frequency = 0.0;

        baseline.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work),
        );
        baseline.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family),
        );

        let mut baseline_state = IndividualState::new();
        mesosystem_spillover_test(&mut baseline_state, &baseline);

        let mut conflict = baseline.clone();
        let family = conflict
            .get_microsystem_mut(&MicrosystemId::new("family").unwrap())
            .and_then(Microsystem::family_mut)
            .expect("family microsystem missing");
        family.caregiving_burden = 0.6;

        let mut conflict_state = IndividualState::new();
        mesosystem_spillover_test(&mut conflict_state, &conflict);

        assert!(conflict_state.needs().stress().delta() > baseline_state.needs().stress().delta());
    }

    #[test]
    fn compute_role_conflict_increases_when_work_and_family_demands_overlap() {
        let mut context = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.workload_stress = 0.8;
        context.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work),
        );

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.6;
        context.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family),
        );

        assert!(compute_role_conflict(&context) > 0.0);
    }

    #[test]
    fn mesosystem_consistency_buffers_stress() {
        let mut consistent = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.workload_stress = 0.4;
        work.role_clarity = 0.7;
        work.predictability = 0.7;
        work.warmth = 0.6;
        work.hostility = 0.1;
        work.interaction_profile.interaction_frequency = 0.0;

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.role_clarity = 0.7;
        family.predictability = 0.7;
        family.warmth = 0.6;
        family.hostility = 0.1;
        family.interaction_profile.interaction_frequency = 0.0;

        let mut social = SocialContext::default();
        social.predictability = 0.7;
        social.warmth = 0.6;
        social.hostility = 0.1;
        social.interaction_profile.interaction_frequency = 0.0;

        consistent.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work),
        );
        consistent.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family),
        );
        consistent.add_microsystem(
            MicrosystemId::new("social").unwrap(),
            Microsystem::new_social(social),
        );

        let mut consistent_state = IndividualState::new();
        mesosystem_spillover_test(&mut consistent_state, &consistent);

        let mut inconsistent = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.workload_stress = 0.4;
        work.role_clarity = 0.2;
        work.predictability = 0.2;
        work.warmth = 0.2;
        work.hostility = 0.7;
        work.interaction_profile.interaction_frequency = 0.0;

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.role_clarity = 0.9;
        family.predictability = 0.9;
        family.warmth = 0.9;
        family.hostility = 0.1;
        family.interaction_profile.interaction_frequency = 0.0;

        let mut social = SocialContext::default();
        social.predictability = 0.1;
        social.warmth = 0.9;
        social.hostility = 0.1;
        social.interaction_profile.interaction_frequency = 0.0;

        inconsistent.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work),
        );
        inconsistent.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family),
        );
        inconsistent.add_microsystem(
            MicrosystemId::new("social").unwrap(),
            Microsystem::new_social(social),
        );

        let mut inconsistent_state = IndividualState::new();
        mesosystem_spillover_test(&mut inconsistent_state, &inconsistent);

        assert!(
            inconsistent_state.needs().stress().delta() > consistent_state.needs().stress().delta()
        );
    }

    #[test]
    fn shared_membership_buffers_spillover() {
        use crate::types::EntityId;

        let mut no_overlap = EcologicalContext::default();
        let mut overlap = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.workload_stress = 0.8;
        work.role_clarity = 0.6;
        work.predictability = 0.6;
        work.warmth = 0.6;
        work.hostility = 0.1;
        work.peer_ids = vec![EntityId::new("coworker").unwrap()];
        work.interaction_profile.interaction_frequency = 0.8;

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.role_clarity = 0.6;
        family.predictability = 0.6;
        family.warmth = 0.6;
        family.hostility = 0.1;
        family.family_unit = vec![EntityId::new("relative").unwrap()];
        family.interaction_profile.interaction_frequency = 0.8;

        no_overlap.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work.clone()),
        );
        no_overlap.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family.clone()),
        );

        let shared_id = EntityId::new("shared_member").unwrap();
        let mut overlap_work = work;
        overlap_work.peer_ids = vec![shared_id.clone()];
        let mut overlap_family = family;
        overlap_family.family_unit = vec![shared_id];

        overlap.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(overlap_work),
        );
        overlap.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(overlap_family),
        );

        let mut no_overlap_state = IndividualState::new();
        mesosystem_spillover_test(&mut no_overlap_state, &no_overlap);

        let mut overlap_state = IndividualState::new();
        mesosystem_spillover_test(&mut overlap_state, &overlap);

        assert!(overlap_state.needs().stress().delta() < no_overlap_state.needs().stress().delta());
    }

    #[test]
    fn low_resources_reduce_coping() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().resource_availability = 0.2;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            result
                .person_characteristics()
                .emotional_regulation_assets()
                .delta()
                < 0.0
        );
    }

    #[test]
    fn low_institutional_support_increases_reactance() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().institutional_support = 0.2;
        context.exosystem_mut().resource_availability = 0.6;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.disposition().reactance().delta() > 0.0);
    }

    #[test]
    fn parent_capacity_affects_child_attachment() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().resource_availability = 0.6;
        context.exosystem_mut().institutional_support = 0.6;
        context.exosystem_mut().parent_work_environment = Some(ParentWorkQuality {
            stress_level: 1.0,
            schedule_flexibility: 0.0,
            income_stability: 0.5,
        });

        let child_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Child,
            test_timestamp(),
        );
        assert!(child_state.social_cognition().loneliness().delta() > 0.0);
        assert!(
            child_state
                .social_cognition()
                .perceived_reciprocal_caring()
                .delta()
                < 0.0
        );

        let adult_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        assert!(adult_state.social_cognition().loneliness().delta().abs() < f32::EPSILON);
        assert!(
            adult_state
                .social_cognition()
                .perceived_reciprocal_caring()
                .delta()
                .abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn parent_capacity_none_skips_child_attachment_effects() {
        let mut state = IndividualState::new();
        let mut context = EcologicalContext::default();
        context.exosystem_mut().health_system_access = 0.5;
        context.exosystem_mut().educational_system_quality = 0.5;
        context.exosystem_mut().community_services_availability = 0.5;
        context.exosystem_mut().resource_availability = 0.5;
        context.exosystem_mut().institutional_support = 0.5;
        context.exosystem_mut().parent_work_environment = None;

        let before_loneliness = state.social_cognition().loneliness().delta();
        let before_prc = state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();

        exosystem_test(&mut state, &context, LifeStage::Child);

        assert!(
            (state.social_cognition().loneliness().delta() - before_loneliness).abs()
                < f32::EPSILON
        );
        assert!(
            (state
                .social_cognition()
                .perceived_reciprocal_caring()
                .delta()
                - before_prc)
                .abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn collectivist_culture_increases_belonging() {
        let mut collectivist = EcologicalContext::default();
        collectivist
            .macrosystem_mut()
            .cultural_orientation
            .individualism_collectivism = -0.6;

        let neutral = EcologicalContext::default();

        let collectivist_state = apply_context_effects_test(
            IndividualState::new(),
            &collectivist,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let neutral_state = apply_context_effects_test(
            IndividualState::new(),
            &neutral,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            collectivist_state.social_cognition().loneliness().delta()
                < neutral_state.social_cognition().loneliness().delta()
        );
    }

    #[test]
    fn high_power_distance_penalizes_low_quality_relationships() {
        let mut high_pd = EcologicalContext::default();
        high_pd.macrosystem_mut().cultural_stress = 0.0;
        high_pd
            .macrosystem_mut()
            .cultural_orientation
            .power_distance = 0.9;

        let mut low_pd = high_pd.clone();
        low_pd.macrosystem_mut().cultural_orientation.power_distance = 0.2;

        let high_state = apply_context_effects_test(
            IndividualState::new(),
            &high_pd,
            0.3,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let low_state = apply_context_effects_test(
            IndividualState::new(),
            &low_pd,
            0.3,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(high_state.needs().stress().delta() > low_state.needs().stress().delta());
    }

    #[test]
    fn rule_of_law_scales_exosystem_deficit() {
        let mut high_rule = EcologicalContext::default();
        high_rule.exosystem_mut().resource_availability = 0.2;
        high_rule.macrosystem_mut().cultural_stress = 0.0;
        high_rule
            .macrosystem_mut()
            .institutional_structure
            .rule_of_law = 1.0;

        let mut low_rule = high_rule.clone();
        low_rule
            .macrosystem_mut()
            .institutional_structure
            .rule_of_law = 0.2;

        let high_state = apply_context_effects_test(
            IndividualState::new(),
            &high_rule,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let low_state = apply_context_effects_test(
            IndividualState::new(),
            &low_rule,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(low_state.needs().stress().delta() > high_state.needs().stress().delta());
    }

    #[test]
    fn uncertainty_avoidance_increases_stress_with_low_predictability() {
        let mut high_ua = EcologicalContext::default();
        high_ua.macrosystem_mut().cultural_stress = 0.0;
        high_ua
            .macrosystem_mut()
            .cultural_orientation
            .uncertainty_avoidance = 0.8;

        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.predictability = 0.2;
        work.interaction_profile.interaction_frequency = 0.0;
        work.interaction_profile.interaction_complexity = 0.0;
        high_ua.add_microsystem(work_id, Microsystem::new_work(work));

        let mut low_ua = high_ua.clone();
        low_ua
            .macrosystem_mut()
            .cultural_orientation
            .uncertainty_avoidance = 0.1;

        let high_state = apply_context_effects_test(
            IndividualState::new(),
            &high_ua,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let low_state = apply_context_effects_test(
            IndividualState::new(),
            &low_ua,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(high_state.needs().stress().delta() > low_state.needs().stress().delta());
    }

    #[test]
    fn economic_crisis_period_raises_baseline_stress() {
        let mut context = EcologicalContext::default();
        context
            .chronosystem_mut()
            .historical_period_mut()
            .resource_scarcity = 0.9;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.4;
        context.macrosystem_mut().cultural_stress = 0.0;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn historical_resource_scarcity_increases_grievance() {
        let mut context = EcologicalContext::default();
        context
            .chronosystem_mut()
            .historical_period_mut()
            .resource_scarcity = 0.8;
        context.macrosystem_mut().cultural_stress = 0.0;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.disposition().grievance().delta() > 0.0);
    }

    #[test]
    fn turning_point_boost_increases_curiosity() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let tp = TurningPoint {
            event_id: EventId::new("tp_001").unwrap(),
            timestamp: test_timestamp() - Duration::days(200),
            domain: TurningPointDomain::Identity,
            magnitude: 1.0,
        };
        context.chronosystem_mut().add_turning_point(tp);

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.person_characteristics().curiosity_tendency().delta() > 0.0);
    }

    #[test]
    fn crisis_cohort_increases_neuroticism() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Crisis;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.6;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Crisis;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let offset = cohort_offset(&context);
        assert!(offset.neuroticism > 0.0);
        assert!(result.needs().stress().delta() > 0.0);
        assert!(offset.attachment_anxiety > 0.0);
    }

    #[test]
    fn cohort_affinity_scales_cultural_stress() {
        let mut matching = EcologicalContext::default();
        matching.macrosystem_mut().cultural_stress = 0.6;
        matching.chronosystem_mut().historical_period_mut().era = BirthEra::Stability;
        matching
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.7;
        matching.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Stability;

        let mut mismatch = matching.clone();
        mismatch.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Crisis;

        let aligned = apply_context_effects_test(
            IndividualState::new(),
            &matching,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let mismatched = apply_context_effects_test(
            IndividualState::new(),
            &mismatch,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(mismatched.needs().stress().delta() < aligned.needs().stress().delta());
    }

    #[test]
    fn longer_segment_moves_slow_dimension_closer_to_target() {
        let mut context = EcologicalContext::default();
        context
            .macrosystem_mut()
            .institutional_structure
            .corruption_level = 0.9;

        let state = IndividualState::new();
        let short = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let long = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(60),
            LifeStage::Adult,
            test_timestamp(),
        );

        let short_drop = short.disposition().trustor_propensity().delta();
        let long_drop = long.disposition().trustor_propensity().delta();
        assert!(short_drop < 0.0);
        assert!(long_drop < short_drop);
    }

    #[test]
    fn proximal_process_gate_blocks_low_frequency_development() {
        let context = gated_family_context(0.2, 0.8);

        let gated = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let open_context = gated_family_context(0.8, 0.8);
        let open = apply_context_effects_test(
            IndividualState::new(),
            &open_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let gated_caring = gated
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();
        let open_caring = open
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();

        assert!(gated_caring.abs() < 0.001);
        assert!(open_caring > gated_caring + 0.0001);
    }

    #[test]
    fn proximal_process_gate_blocks_low_complexity_development() {
        let context = gated_family_context(0.8, 0.1);

        let gated = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let open_context = gated_family_context(0.8, 0.8);
        let open = apply_context_effects_test(
            IndividualState::new(),
            &open_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let gated_caring = gated
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();
        let open_caring = open
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();

        assert!(gated_caring.abs() < 0.001);
        assert!(open_caring > gated_caring + 0.0001);
    }

    #[test]
    fn proximal_process_gate_requires_both_thresholds() {
        let low_frequency = gated_family_context(0.2, 0.8);
        let low_complexity = gated_family_context(0.8, 0.1);
        let open_context = gated_family_context(0.8, 0.8);

        let low_frequency_state = apply_context_effects_test(
            IndividualState::new(),
            &low_frequency,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let low_complexity_state = apply_context_effects_test(
            IndividualState::new(),
            &low_complexity,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let open_state = apply_context_effects_test(
            IndividualState::new(),
            &open_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let low_frequency_delta = low_frequency_state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();
        let low_complexity_delta = low_complexity_state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();
        let open_delta = open_state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();

        assert!(low_frequency_delta.abs() < 0.001);
        assert!(low_complexity_delta.abs() < 0.001);
        assert!(open_delta > 0.0001);
    }

    #[test]
    fn parent_experiences_higher_family_stress_impact() {
        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.8;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Parent;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let parent_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family_extended").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.8;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Extended;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let extended_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(parent_state.needs().stress().delta() > extended_state.needs().stress().delta());
    }

    #[test]
    fn child_absorbs_parental_stress_at_higher_rate() {
        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.8;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Child;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let child_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family_extended").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.8;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Extended;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let extended_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(child_state.needs().stress().delta() > extended_state.needs().stress().delta());
    }

    #[test]
    fn role_multipliers_affect_all_family_dimensions() {
        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.family_satisfaction = 0.9;
        family.warmth = 0.9;
        family.caregiving_burden = 0.8;
        family.hostility = 0.6;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Parent;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let parent_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family_extended").unwrap();
        let mut family = FamilyContext::default();
        family.family_satisfaction = 0.9;
        family.warmth = 0.9;
        family.caregiving_burden = 0.8;
        family.hostility = 0.6;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        family.family_role = FamilyRole::Extended;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let extended_state = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            parent_state.needs().stress().delta().abs()
                > extended_state.needs().stress().delta().abs()
        );
        assert!(
            parent_state.social_cognition().loneliness().delta().abs()
                > extended_state.social_cognition().loneliness().delta().abs()
        );
        assert!(
            parent_state.mood().valence_delta().abs() > extended_state.mood().valence_delta().abs()
        );
    }

    #[test]
    fn negative_duration_returns_unchanged_state() {
        let context = EcologicalContext::default();
        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.5,
            Duration::days(0) - Duration::days(1),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result, state);
    }

    #[test]
    fn microsystem_multiplier_zero_skips_microsystem_effects() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        work.interaction_profile.interaction_frequency = 0.0;
        work.interaction_profile.interaction_complexity = 0.0;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut open_context = EcologicalContext::default();
        open_context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work_open").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        open_context.add_microsystem(work_id, Microsystem::new_work(work));

        let open = apply_context_effects_test(
            state,
            &open_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
        assert!(result.needs().stress().delta() < open.needs().stress().delta());
    }

    #[test]
    fn microsystem_with_no_work_context_no_additional_work_stress() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let social_id = MicrosystemId::new("social").unwrap();
        let mut social = SocialContext::default();
        social.hostility = 0.6;
        social.interaction_profile.interaction_frequency = 0.8;
        social.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(social_id, Microsystem::new_social(social));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let no_work_context = result.clone();

        let mut context_with_work = EcologicalContext::default();
        context_with_work.macrosystem_mut().cultural_stress = 0.0;
        let social_id = MicrosystemId::new("social").unwrap();
        let mut social = SocialContext::default();
        social.hostility = 0.6;
        social.interaction_profile.interaction_frequency = 0.8;
        social.interaction_profile.interaction_complexity = 0.8;
        context_with_work.add_microsystem(social_id, Microsystem::new_social(social));

        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.8;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        context_with_work.add_microsystem(work_id, Microsystem::new_work(work));

        let with_work = apply_context_effects_test(
            IndividualState::new(),
            &context_with_work,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(with_work.needs().stress().delta() > no_work_context.needs().stress().delta());
    }

    #[test]
    fn microsystem_with_no_family_context() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.5;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() >= 0.0);
    }

    #[test]
    fn mesosystem_spillover_zero_skips_direct_spillover() {
        let mut context = EcologicalContext::default();
        let work_id = MicrosystemId::new("work").unwrap();
        let family_id = MicrosystemId::new("family").unwrap();

        let mut work = WorkContext::default();
        work.workload_stress = 0.0;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.0;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let mut state = IndividualState::new();
        mesosystem_spillover_test(&mut state, &context);

        assert!(state.needs().stress().delta() <= 0.01);
    }

    #[test]
    fn role_conflict_zero_skips_effect() {
        let mut context = EcologicalContext::default();
        let work_id = MicrosystemId::new("work").unwrap();
        let family_id = MicrosystemId::new("family").unwrap();

        let mut work = WorkContext::default();
        work.workload_stress = 0.5;
        work.interaction_profile.interaction_frequency = 0.0;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.interaction_profile.interaction_frequency = 0.0;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let mut state = IndividualState::new();
        mesosystem_spillover_test(&mut state, &context);

        let initial_stress = state.needs().stress().delta();
        assert!(initial_stress <= 0.01);
    }

    #[test]
    fn mesosystem_consistency_perfect_skips_effect() {
        let mut consistent = EcologicalContext::default();

        let mut work = WorkContext::default();
        work.role_clarity = 1.0;
        work.predictability = 1.0;
        work.warmth = 1.0;
        work.hostility = 0.0;
        work.interaction_profile.interaction_frequency = 0.0;
        consistent.add_microsystem(
            MicrosystemId::new("work").unwrap(),
            Microsystem::new_work(work),
        );

        let mut family = FamilyContext::default();
        family.role_clarity = 1.0;
        family.predictability = 1.0;
        family.warmth = 1.0;
        family.hostility = 0.0;
        family.interaction_profile.interaction_frequency = 0.0;
        consistent.add_microsystem(
            MicrosystemId::new("family").unwrap(),
            Microsystem::new_family(family),
        );

        let mut state = IndividualState::new();
        mesosystem_spillover_test(&mut state, &consistent);

        assert!(state.needs().stress().delta() <= 0.0);
    }

    #[test]
    fn exosystem_deficit_zero_skips_coping_reduction() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().resource_availability = 0.5;
        context.macrosystem_mut().cultural_stress = 0.0;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(
            result
                .person_characteristics()
                .emotional_regulation_assets()
                .delta(),
            0.0
        );
    }

    #[test]
    fn institutional_support_at_threshold() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().institutional_support = 0.4;
        context.exosystem_mut().resource_availability = 0.6;
        context.macrosystem_mut().cultural_stress = 0.0;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result.disposition().reactance().delta(), 0.0);
    }

    #[test]
    fn adolescent_with_parent_work_stress() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().resource_availability = 0.6;
        context.exosystem_mut().institutional_support = 0.6;
        context.exosystem_mut().parent_work_environment = Some(ParentWorkQuality {
            stress_level: 1.0,
            schedule_flexibility: 0.0,
            income_stability: 0.5,
        });

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adolescent,
            test_timestamp(),
        );

        assert!(result.social_cognition().loneliness().delta() > 0.0);
    }

    #[test]
    fn child_with_high_parent_capacity() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().resource_availability = 0.6;
        context.exosystem_mut().institutional_support = 0.6;
        context.exosystem_mut().parent_work_environment = Some(ParentWorkQuality {
            stress_level: 0.1,
            schedule_flexibility: 0.8,
            income_stability: 0.9,
        });

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Child,
            test_timestamp(),
        );

        assert!(result.social_cognition().loneliness().delta().abs() < f32::EPSILON);
    }

    #[test]
    fn hierarchy_penalty_zero_skips_effect() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .macrosystem_mut()
            .cultural_orientation
            .power_distance = 0.0;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result.needs().stress().delta(), 0.0);
    }

    #[test]
    fn uncertainty_avoidance_no_work_contexts() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .macrosystem_mut()
            .cultural_orientation
            .uncertainty_avoidance = 0.8;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(
            result.needs().stress().delta(),
            state.needs().stress().delta()
        );
    }

    #[test]
    fn plasticity_boost_zero_skips_effect() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(
            result.person_characteristics().curiosity_tendency().delta(),
            state.person_characteristics().curiosity_tendency().delta()
        );
    }

    #[test]
    fn cohort_weight_zero_skips_hexaco_modification() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Unknown;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result.hexaco().neuroticism(), state.hexaco().neuroticism());
        assert_eq!(result.hexaco().openness(), state.hexaco().openness());
    }

    #[test]
    fn birth_era_unknown_skips_cohort_effects() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Unknown;
        // Ensure cohort_weight > 0.0 to enter the match statement
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Stability;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        // Unknown era should not modify HEXACO traits
        assert_eq!(result.hexaco().neuroticism(), state.hexaco().neuroticism());
        assert_eq!(result.hexaco().openness(), state.hexaco().openness());
        assert!(
            (result.attachment().anxiety().delta() - state.attachment().anxiety().delta()).abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn stability_cohort_increases_openness() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Stability;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Stability;

        let state = IndividualState::new();
        let initial_openness = state.hexaco().openness();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let offset = cohort_offset(&context);
        let _ = result;
        assert!(initial_openness + offset.openness > initial_openness);
        assert!(offset.attachment_avoidance < 0.0);
    }

    #[test]
    fn scarcity_cohort_increases_conscientiousness() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Scarcity;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Scarcity;

        let state = IndividualState::new();
        let initial_cons = state.hexaco().conscientiousness();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let _ = result;
        assert!(initial_cons + cohort_offset(&context).conscientiousness > initial_cons);
    }

    #[test]
    fn expansion_cohort_increases_openness_and_extraversion() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Expansion;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Expansion;

        let state = IndividualState::new();
        let initial_openness = state.hexaco().openness();
        let initial_extraversion = state.hexaco().extraversion();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let offset = cohort_offset(&context);
        let _ = result;
        assert!(initial_openness + offset.openness > initial_openness);
        assert!(initial_extraversion + offset.extraversion > initial_extraversion);
    }

    #[test]
    fn cohort_affinity_matching_era() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.6;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Crisis;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Crisis;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn birth_era_crisis_during_unstable_period_increases_stress() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Crisis;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.6;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Crisis;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn birth_era_crisis_during_stable_period_skips_stress_bump() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Crisis;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.9;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Crisis;

        let mut baseline_context = context.clone();
        baseline_context
            .chronosystem_mut()
            .cohort_effects_mut()
            .birth_era = BirthEra::Unknown;
        let baseline = apply_context_effects_test(
            IndividualState::new(),
            &baseline_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            (result.needs().stress().delta() - baseline.needs().stress().delta()).abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn family_support_below_threshold() {
        let mut family = FamilyContext::default();
        family.family_satisfaction = 0.5;
        family.warmth = 0.5;
        let mut target = ContextTarget::default();
        add_family_support_targets(&mut target, Some(&family));
        assert!(target.level(ContextDimension::Stress).abs() < f64::EPSILON);
        assert!(target.level(ContextDimension::Loneliness).abs() < f64::EPSILON);
    }

    #[test]
    fn low_workload_vs_high_workload() {
        let mut low_context = EcologicalContext::default();
        low_context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.5;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        low_context.add_microsystem(work_id, Microsystem::new_work(work));

        let low_result = apply_context_effects_test(
            IndividualState::new(),
            &low_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut high_context = EcologicalContext::default();
        high_context.macrosystem_mut().cultural_stress = 0.0;
        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        work.interaction_profile.interaction_frequency = 0.8;
        work.interaction_profile.interaction_complexity = 0.8;
        high_context.add_microsystem(work_id, Microsystem::new_work(work));

        let high_result = apply_context_effects_test(
            IndividualState::new(),
            &high_context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(high_result.needs().stress().delta() > low_result.needs().stress().delta());
    }

    #[test]
    fn caregiving_below_threshold() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() <= state.needs().stress().delta() + 0.05);
    }

    #[test]
    fn role_conflict_requires_both_workload_and_caregiving_thresholds() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.9;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.3;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        assert!((compute_role_conflict(&context) - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn hostility_below_threshold() {
        let mut family = FamilyContext::default();
        family.caregiving_burden = 0.0;
        family.hostility = 0.4;
        let mut below = ContextTarget::default();
        add_family_load_targets(&mut below, Some(&family));
        family.hostility = 0.8;
        let mut above = ContextTarget::default();
        add_family_load_targets(&mut above, Some(&family));
        assert!(below.level(ContextDimension::Stress).abs() < f64::EPSILON);
        assert!(above.level(ContextDimension::Stress) > 0.0);
    }

    #[test]
    fn warmth_below_threshold() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.warmth = 0.4;
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.mood().valence_delta() <= state.mood().valence_delta() + 0.01);
    }

    #[test]
    fn high_hierarchy_penalty_with_high_relationship_quality() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .macrosystem_mut()
            .cultural_orientation
            .power_distance = 0.7;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.9,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() < 0.01);
    }

    #[test]
    fn avg_predictability_above_uncertainty_avoidance() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .macrosystem_mut()
            .cultural_orientation
            .uncertainty_avoidance = 0.3;

        let work_id = MicrosystemId::new("work").unwrap();
        let mut work = WorkContext::default();
        work.workload_stress = 0.0;
        work.predictability = 0.8;
        work.interaction_profile.interaction_frequency = 0.0;
        work.interaction_profile.interaction_complexity = 0.0;
        context.add_microsystem(work_id, Microsystem::new_work(work));

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(
            result.needs().stress().delta(),
            state.needs().stress().delta()
        );
    }

    #[test]
    fn off_time_stress_effects_applied() {
        let context = EcologicalContext::default();

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_ne!(
            result.needs().stress().delta(),
            state.needs().stress().delta()
        );
    }

    #[test]
    fn stability_at_threshold() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.5;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result.needs().stress().delta(), 0.0);
    }

    #[test]
    fn resource_scarcity_below_threshold() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .chronosystem_mut()
            .historical_period_mut()
            .resource_scarcity = 0.4;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(result.disposition().grievance().delta(), 0.0);
    }

    #[test]
    fn birth_era_matches_current_era_epsilon_check_skips() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Stability;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Stability;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert_eq!(
            result.needs().stress().delta(),
            state.needs().stress().delta()
        );
    }

    #[test]
    fn multiple_work_family_conflicts_clamped_at_one() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;

        let work1_id = MicrosystemId::new("work1").unwrap();
        let mut work1 = WorkContext::default();
        work1.workload_stress = 0.8;
        work1.interaction_profile.interaction_frequency = 0.8;
        work1.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work1_id, Microsystem::new_work(work1));

        let family1_id = MicrosystemId::new("family1").unwrap();
        let mut family1 = FamilyContext::default();
        family1.caregiving_burden = 0.8;
        family1.interaction_profile.interaction_frequency = 0.8;
        family1.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family1_id, Microsystem::new_family(family1));

        let work2_id = MicrosystemId::new("work2").unwrap();
        let mut work2 = WorkContext::default();
        work2.workload_stress = 0.9;
        work2.interaction_profile.interaction_frequency = 0.8;
        work2.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(work2_id, Microsystem::new_work(work2));

        let family2_id = MicrosystemId::new("family2").unwrap();
        let mut family2 = FamilyContext::default();
        family2.caregiving_burden = 0.9;
        family2.interaction_profile.interaction_frequency = 0.8;
        family2.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(family2_id, Microsystem::new_family(family2));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn cohort_affinity_epsilon_check_when_eras_mismatch() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.6;
        context.chronosystem_mut().historical_period_mut().era = BirthEra::Crisis;
        context.chronosystem_mut().cohort_effects_mut().birth_era = BirthEra::Stability;

        let state = IndividualState::new();
        let result = apply_context_effects_test(
            state.clone(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() != state.needs().stress().delta());
    }

    #[test]
    fn zero_duration_returns_unmodified_state() {
        let context = EcologicalContext::default();
        let state = IndividualState::new();
        let state_clone = state.clone();

        let result = apply_context_effects_test(
            state,
            &context,
            0.6,
            Duration::days(0),
            LifeStage::Adult,
            test_timestamp(),
        );

        // With zero duration, time_scale is 0, so state should be returned unchanged
        assert_eq!(
            result.mood().valence().delta(),
            state_clone.mood().valence().delta()
        );
    }

    #[test]
    fn context_with_no_work_or_family_microsystems() {
        let mut context = EcologicalContext::default();
        // Add a microsystem that's neither work nor family (e.g., social context)
        let social_id = MicrosystemId::new("friends").unwrap();
        let social = SocialContext::default();
        context.add_microsystem(social_id, Microsystem::new_social(social));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.6,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        // Should complete without error, even though no work/family microsystems exist
        assert!(result.mood().valence().delta() >= -1.0);
        assert!(result.mood().valence().delta() <= 1.0);
    }

    #[test]
    fn education_support_improves_perceived_competence() {
        let mut context = EcologicalContext::default();
        let edu_id = MicrosystemId::new("edu").unwrap();
        let mut edu = EducationContext::default();
        edu.competence_support = 0.9;
        edu.warmth = 0.7;
        edu.interaction_profile.interaction_frequency = 0.8;
        edu.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(edu_id, Microsystem::new_education(edu));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.social_cognition().perceived_competence().delta() > 0.0);
    }

    #[test]
    fn exosystem_health_access_deficit_increases_stress() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().health_system_access = 0.2;
        context.macrosystem_mut().institutional_structure.rule_of_law = 1.0;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
        assert!(result.mental_health().hopelessness().delta() > 0.0);
    }

    #[test]
    fn exosystem_low_education_quality_reduces_competence() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().educational_system_quality = 0.2;
        context.exosystem_mut().health_system_access = 0.5;
        context.exosystem_mut().community_services_availability = 0.5;
        context.macrosystem_mut().institutional_structure.rule_of_law = 1.0;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.social_cognition().perceived_competence().delta() < 0.0);
    }

    #[test]
    fn exosystem_low_services_increase_loneliness_and_stress() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().community_services_availability = 0.2;
        context.exosystem_mut().health_system_access = 0.5;
        context.exosystem_mut().educational_system_quality = 0.5;
        context.macrosystem_mut().institutional_structure.rule_of_law = 1.0;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.social_cognition().loneliness().delta() > 0.0);
        assert!(result.needs().stress().delta() > 0.0);
    }

    #[test]
    fn target_cache_keys_on_the_year_when_a_non_normative_event_reads_it() {
        let mut context = EcologicalContext::default();
        context
            .chronosystem_mut()
            .add_non_normative_event(NonNormativeEvent::completed("crisis", 2024, 2024, 0.9));
        let state = IndividualState::new();
        let inputs_at = |timestamp| ContextTargetInputs {
            context: &context,
            declared_state: &state,
            relationship_quality: 0.5,
            life_stage: LifeStage::Adult,
            age_years: 30.0,
            timestamp,
        };
        let crisis_year = inputs_at(Timestamp::from_ymd_hms(2024, 3, 1, 0, 0, 0));
        let same_year = inputs_at(Timestamp::from_ymd_hms(2024, 9, 1, 0, 0, 0));
        let years_later = inputs_at(Timestamp::from_ymd_hms(2030, 3, 1, 0, 0, 0));
        assert_eq!(
            StateFreeTargetKey::of(&crisis_year),
            StateFreeTargetKey::of(&same_year)
        );
        assert_ne!(
            StateFreeTargetKey::of(&crisis_year),
            StateFreeTargetKey::of(&years_later)
        );

        let mut cache = ContextTargetCache::default();
        let first = cache.target_for(&crisis_year).target;
        assert_eq!(cache.target_for(&same_year).target, first);
        assert_ne!(cache.target_for(&years_later).target, first);
        assert_eq!(
            cache.target_for(&years_later).target,
            compute_context_target(&years_later).target
        );
    }

    #[test]
    fn era_change_moves_cohort_traits_by_at_most_twenty_percent() {
        let eras = [
            BirthEra::Crisis,
            BirthEra::Stability,
            BirthEra::Scarcity,
            BirthEra::Expansion,
        ];
        for birth_era in eras {
            let offset_in = |current_era| {
                let mut context = EcologicalContext::default();
                let chronosystem = context.chronosystem_mut();
                chronosystem.cohort_effects_mut().birth_era = birth_era;
                chronosystem.historical_period_mut().era = current_era;
                cohort_offset(&context)
            };
            let own_era = offset_in(birth_era);
            let other_era = offset_in(BirthEra::Unknown);
            for ((path, own), (_, other)) in own_era
                .personality_shifts()
                .into_iter()
                .zip(other_era.personality_shifts())
            {
                let change = (own - other).abs();
                assert!(change <= 0.2 * own.abs() + 1e-6, "{birth_era:?} {path:?}");
                assert_eq!(change > 0.0, own != 0.0, "{birth_era:?} {path:?}");
            }
        }
    }

    #[test]
    fn target_key_holds_the_time_when_a_cultural_shift_reads_it() {
        let mut context = EcologicalContext::default();
        let shift_starts = Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0);
        context.chronosystem_mut().add_cultural_shift(
            crate::context::CulturalShift::new(shift_starts)
                .with_target(crate::enums::MacrosystemPath::CulturalStress, 0.9),
        );
        let state = IndividualState::new();
        let key_at = |timestamp| {
            StateFreeTargetKey::of(&ContextTargetInputs {
                context: &context,
                declared_state: &state,
                relationship_quality: 0.5,
                life_stage: LifeStage::Adult,
                age_years: 30.0,
                timestamp,
            })
            .unwrap()
        };
        let a_month_in = Timestamp::from_ymd_hms(2024, 2, 1, 0, 0, 0);
        assert_eq!(key_at(a_month_in).timestamp, Some(a_month_in));
        assert_eq!(key_at(a_month_in).year, None);
    }

    #[test]
    fn non_normative_event_adds_stress() {
        let mut context = EcologicalContext::default();
        let current_year = test_timestamp().year();
        context
            .chronosystem_mut()
            .add_non_normative_event(NonNormativeEvent::new("crisis", current_year, 0.9));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
        assert!(result.mental_health().hopelessness().delta() > 0.0);
    }

    #[test]
    fn non_normative_event_outside_window_has_no_extra_effect() {
        let mut context = EcologicalContext::default();
        let current_year = test_timestamp().year();
        context.chronosystem_mut().add_non_normative_event(
            NonNormativeEvent::completed("past_crisis", current_year - 10, current_year - 5, 0.9),
        );

        let baseline = apply_context_effects_test(
            IndividualState::new(),
            &EcologicalContext::default(),
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            (result.needs().stress().delta() - baseline.needs().stress().delta()).abs()
                < f32::EPSILON
        );
        assert!(
            (result.mental_health().hopelessness().delta()
                - baseline.mental_health().hopelessness().delta())
                .abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn non_normative_event_before_start_has_no_extra_effect() {
        let mut context = EcologicalContext::default();
        let current_year = test_timestamp().year();
        context
            .chronosystem_mut()
            .add_non_normative_event(NonNormativeEvent::new("future_crisis", current_year + 5, 0.9));

        let baseline = apply_context_effects_test(
            IndividualState::new(),
            &EcologicalContext::default(),
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            (result.needs().stress().delta() - baseline.needs().stress().delta()).abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn critical_period_amplifies_chronosystem_stress() {
        let mut base_context = EcologicalContext::default();
        base_context
            .chronosystem_mut()
            .historical_period_mut()
            .stability_level = 0.2;

        let mut amplified_context = base_context.clone();
        amplified_context
            .chronosystem_mut()
            .add_critical_period(CriticalPeriod::new("identity", 35.0, 45.0, 2.0));

        let baseline = apply_context_effects_test(
            IndividualState::new(),
            &base_context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );
        let amplified = apply_context_effects_test(
            IndividualState::new(),
            &amplified_context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(amplified.needs().stress().delta() > baseline.needs().stress().delta());
    }

    #[test]
    fn healthcare_context_affects_stress_and_valence() {
        let mut context = EcologicalContext::default();
        let hc_id = MicrosystemId::new("healthcare").unwrap();
        let mut healthcare = HealthcareContext::default();
        healthcare.access_frequency = 0.2;
        healthcare.responsiveness = 0.8;
        healthcare.warmth = 0.7;
        healthcare.hostility = 0.8;
        healthcare.interaction_profile.interaction_frequency = 0.8;
        healthcare.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(hc_id, Microsystem::new_healthcare(healthcare));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
        assert!(result.mental_health().hopelessness().delta() > 0.0);
        assert!(result.mood().valence().delta() > 0.0);
    }

    #[test]
    fn healthcare_access_above_threshold_skips_hopelessness() {
        let mut context = EcologicalContext::default();
        let hc_id = MicrosystemId::new("healthcare").unwrap();
        let mut healthcare = HealthcareContext::default();
        healthcare.access_frequency = 0.7;
        healthcare.responsiveness = 0.8;
        context.add_microsystem(hc_id, Microsystem::new_healthcare(healthcare));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(
            result.mental_health().hopelessness().delta().abs() < f32::EPSILON
        );
    }

    #[test]
    fn religious_context_affects_purpose_and_self_hate() {
        let mut context = EcologicalContext::default();
        let rel_id = MicrosystemId::new("religious").unwrap();
        let mut religious = ReligiousContext::default();
        religious.ritual_frequency = 0.9;
        religious.warmth = 0.8;
        religious.hostility = 0.8;
        religious.interaction_profile.interaction_frequency = 0.8;
        religious.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(rel_id, Microsystem::new_religious(religious));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().purpose().delta() > 0.0);
        assert!(result.social_cognition().self_hate().delta() > 0.0);
    }

    #[test]
    fn neighborhood_context_affects_safety_and_warmth() {
        let mut context = EcologicalContext::default();
        let nb_id = MicrosystemId::new("neighborhood").unwrap();
        let mut neighborhood = NeighborhoodContext::default();
        neighborhood.safety = 0.2;
        neighborhood.cohesion = 0.8;
        neighborhood.warmth = 0.8;
        neighborhood.hostility = 0.8;
        neighborhood.interaction_profile.interaction_frequency = 0.8;
        neighborhood.interaction_profile.interaction_complexity = 0.8;
        context.add_microsystem(nb_id, Microsystem::new_neighborhood(neighborhood));

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.needs().stress().delta() > 0.0);
        assert!(result.mood().valence().delta() > 0.0);
    }

    #[test]
    fn exosystem_high_quality_supports_competence_and_reduces_loneliness() {
        let mut context = EcologicalContext::default();
        context.exosystem_mut().health_system_access = 0.9;
        context.exosystem_mut().educational_system_quality = 0.9;
        context.exosystem_mut().community_services_availability = 0.9;
        context.exosystem_mut().resource_availability = 0.5;
        context.exosystem_mut().institutional_support = 0.5;
        context.macrosystem_mut().cultural_stress = 0.0;
        context
            .macrosystem_mut()
            .institutional_structure
            .rule_of_law = 1.0;

        let high_quality = apply_context_effects_test(
            IndividualState::new(),
            &context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        let mut low_context = context.clone();
        low_context.exosystem_mut().community_services_availability = 0.3;
        let low_quality = apply_context_effects_test(
            IndividualState::new(),
            &low_context,
            1.0,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(high_quality.needs().stress().delta() < 0.0);
        assert!(high_quality.social_cognition().perceived_competence().delta() > 0.0);
        assert!(
            high_quality.social_cognition().loneliness().delta()
                < low_quality.social_cognition().loneliness().delta()
        );
    }

    #[test]
    fn macrosystem_structural_factors_shift_state() {
        let mut context = EcologicalContext::default();
        context.macrosystem_mut().cultural_stress = 0.0;
        context.macrosystem_mut().collective_trauma = 0.7;
        context.macrosystem_mut().economic_inequality = 0.9;
        context
            .macrosystem_mut()
            .institutional_structure
            .social_mobility = 0.2;
        context
            .macrosystem_mut()
            .institutional_structure
            .corruption_level = 0.9;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.mental_health().hopelessness().delta() > 0.0);
        assert!(result.disposition().grievance().delta() > 0.0);
        assert!(result.disposition().trustor_propensity().delta() < 0.0);
        assert!(result.social_cognition().perceived_competence().delta() < 0.0);
    }

    #[test]
    fn chronosystem_low_institutional_trust_reduces_trustor_propensity() {
        let mut context = EcologicalContext::default();
        context
            .chronosystem_mut()
            .historical_period_mut()
            .institutional_trust = 0.2;

        let result = apply_context_effects_test(
            IndividualState::new(),
            &context,
            0.5,
            Duration::days(30),
            LifeStage::Adult,
            test_timestamp(),
        );

        assert!(result.disposition().trustor_propensity().delta() < 0.0);
    }

    #[test]
    fn apply_context_effects_handles_all_life_stages() {
        let context = EcologicalContext::default();
        let base = IndividualState::new();
        for stage in [LifeStage::YoungAdult, LifeStage::MatureAdult, LifeStage::Elder] {
            let result = apply_context_effects_test(
                base.clone(),
                &context,
                0.5,
                Duration::days(0),
                stage,
                test_timestamp(),
            );
            assert_eq!(result, base);
        }
    }

    #[test]
    fn withdrawal_feedback_reduces_family_and_social_frequency() {
        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family").unwrap();
        let social_id = MicrosystemId::new("social").unwrap();

        let mut family = FamilyContext::default();
        family.interaction_profile.interaction_frequency = 0.8;
        family.interaction_profile.reciprocity_balance = 0.8;
        context.add_microsystem(family_id.clone(), Microsystem::new_family(family));

        let mut social_context = SocialContext::default();
        social_context.interaction_profile.interaction_frequency = 0.7;
        social_context.interaction_profile.reciprocity_balance = 0.7;
        context.add_microsystem(social_id.clone(), Microsystem::new_social(social_context));

        let mut state = IndividualState::new();
        let social = state.social_cognition_mut();
        social.loneliness_mut().set_base(0.9);
        social.perceived_reciprocal_caring_mut().set_base(0.1);
        social.perceived_liability_mut().set_base(0.9);
        social.self_hate_mut().set_base(0.9);

        apply_withdrawal_feedback(&mut context, &state);

        let updated_family = context
            .get_microsystem(&family_id)
            .unwrap()
            .family()
            .unwrap();
        assert!(updated_family.interaction_profile.interaction_frequency < 0.8);
        assert!(updated_family.interaction_profile.reciprocity_balance < 0.8);

        let updated_social = context
            .get_microsystem(&social_id)
            .unwrap()
            .social()
            .unwrap();
        assert!(updated_social.interaction_profile.interaction_frequency < 0.7);
        assert!(updated_social.interaction_profile.reciprocity_balance < 0.7);
    }

    #[test]
    fn microsystem_developmental_effects_skip_when_multiplier_zero() {
        let mut context = EcologicalContext::default();
        let family_id = MicrosystemId::new("family").unwrap();
        let mut family = FamilyContext::default();
        family.interaction_profile.interaction_frequency = 0.9;
        family.interaction_profile.interaction_complexity = 0.9;
        context.add_microsystem(family_id, Microsystem::new_family(family));

        let mut state = IndividualState::new();
        let stress_before = state.needs().stress_effective();

        microsystem_developmental_test(&mut state, &context, 0.0);

        assert!((state.needs().stress_effective() - stress_before).abs() < f32::EPSILON);
    }

    #[test]
    fn microsystem_social_warmth_increases_caring() {
        let mut context = EcologicalContext::default();
        let social_id = MicrosystemId::new("social").unwrap();
        let mut social = SocialContext::default();
        social.warmth = 0.9;
        social.interaction_profile.interaction_frequency = 0.9;
        social.interaction_profile.interaction_complexity = 0.9;
        context.add_microsystem(social_id, Microsystem::new_social(social));

        let mut state = IndividualState::new();
        let caring_before = state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();

        microsystem_developmental_test(&mut state, &context, 1.0);

        let caring_after = state
            .social_cognition()
            .perceived_reciprocal_caring()
            .delta();
        assert!(caring_after > caring_before);
    }

    #[test]
    fn life_stage_macrosystem_multiplier_elder_is_half() {
        assert!((life_stage_macrosystem_multiplier(LifeStage::Elder) - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn life_stage_macrosystem_multiplier_mature_adult_is_half() {
        assert!(
            (life_stage_macrosystem_multiplier(LifeStage::MatureAdult) - 0.5).abs() < f64::EPSILON
        );
    }
}
