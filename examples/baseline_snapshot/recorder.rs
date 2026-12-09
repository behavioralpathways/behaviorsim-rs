//! Records every `state_at` / `trust_decision_at` result and every assertion
//! outcome produced while one scenario runs.

use behaviorsim_rs::diagnostics::{self, GridResolution};
use behaviorsim_rs::{
    ActionStakes, ComputedState, DispositionPath, EntityId, EntityQueryHandle, Event, HexacoPath,
    LifeDomain, MentalHealthPath, MoodPath, NeedsPath, PersonCharacteristicsPath, Simulation,
    SocialCognitionPath, StatePath, StateValue, Timestamp, TrustContext, TrustDecision,
};
use serde_json::{json, Map, Value};
use std::cell::RefCell;

#[derive(Default)]
pub struct ScenarioRecording {
    pub state_queries: Vec<Value>,
    pub trust_decisions: Vec<Value>,
    pub events: Vec<Value>,
    pub assertions: Vec<Value>,
    pub assertion_failures: Vec<String>,
}

thread_local! {
    static ACTIVE_RECORDING: RefCell<ScenarioRecording> = RefCell::new(ScenarioRecording::default());
}

pub fn start_recording() {
    ACTIVE_RECORDING.with(|cell| *cell.borrow_mut() = ScenarioRecording::default());
}

pub fn take_recording() -> ScenarioRecording {
    ACTIVE_RECORDING.with(|cell| std::mem::take(&mut *cell.borrow_mut()))
}

/// Called by the overridden `assert!` family. Never panics, so later
/// checkpoints are still captured when the model changes. Each check records
/// its line in the original test file, its expression, and how many state
/// queries had run by then (so it can be matched to the states it reads).
pub fn record_assertion(
    passed: bool,
    generated_line: u32,
    expression: &str,
    describe_failure: impl FnOnce() -> String,
) {
    ACTIVE_RECORDING.with(|cell| {
        let mut recording = cell.borrow_mut();
        // The generator keeps line numbers identical to the test source.
        let source_line = generated_line;
        let state_queries_so_far = recording.state_queries.len();
        recording.assertions.push(json!({
            "source_line": source_line,
            "expression": expression,
            "passed": passed,
            "state_queries_so_far": state_queries_so_far,
        }));
        if !passed {
            recording
                .assertion_failures
                .push(format!("line {source_line}: {}", describe_failure()));
        }
    });
}

fn every_state_path() -> Vec<StatePath> {
    let mut paths = Vec::new();
    paths.extend(HexacoPath::all().map(StatePath::Hexaco));
    paths.extend(MoodPath::all().map(StatePath::Mood));
    paths.extend(NeedsPath::all().map(StatePath::Needs));
    paths.extend(SocialCognitionPath::all().map(StatePath::SocialCognition));
    paths.extend(MentalHealthPath::all().map(StatePath::MentalHealth));
    paths.extend(DispositionPath::all().map(StatePath::Disposition));
    paths.extend(PersonCharacteristicsPath::all().map(StatePath::PersonCharacteristics));
    paths
}

/// `delta()` is acute + chronic. `acute_delta` (= delta - chronic) also holds
/// the context and memory-priming lumps, which `state_at` adds as acute delta.
fn state_value_components(value: &StateValue, anchor_value: &StateValue) -> Value {
    json!({
        "base": value.base(),
        "base_change_since_anchor": value.base() - anchor_value.base(),
        "delta": value.delta(),
        "acute_delta": value.delta() - value.chronic_delta(),
        "chronic_delta": value.chronic_delta(),
        "effective": value.effective(),
        "anchor_effective": anchor_value.effective(),
        "half_life_hours": value.decay_half_life().map(|half_life| half_life.as_hours()),
    })
}

/// Every stored (non-derived) dimension. Labels mirror the `StatePath` debug
/// names so they line up with `effective`.
fn stored_dimensions(state: &ComputedState) -> Vec<(&'static str, &StateValue)> {
    let individual = state.individual_state();
    let mood = individual.mood();
    let needs = individual.needs();
    let social = individual.social_cognition();
    let mental = individual.mental_health();
    let disposition = individual.disposition();
    let person = individual.person_characteristics();
    let attachment = individual.attachment();
    vec![
        ("Mood(Valence)", mood.valence()),
        ("Mood(Arousal)", mood.arousal()),
        ("Mood(Dominance)", mood.dominance()),
        ("Needs(Stress)", needs.stress()),
        ("Needs(Fatigue)", needs.fatigue()),
        ("Needs(Purpose)", needs.purpose()),
        ("SocialCognition(Loneliness)", social.loneliness()),
        (
            "SocialCognition(PerceivedReciprocalCaring)",
            social.perceived_reciprocal_caring(),
        ),
        (
            "SocialCognition(PerceivedLiability)",
            social.perceived_liability(),
        ),
        ("SocialCognition(SelfHate)", social.self_hate()),
        (
            "SocialCognition(PerceivedCompetence)",
            social.perceived_competence(),
        ),
        ("MentalHealth(Depression)", mental.depression()),
        ("MentalHealth(SelfWorth)", mental.self_worth()),
        ("MentalHealth(Hopelessness)", mental.hopelessness()),
        (
            "MentalHealth(InterpersonalHopelessness)",
            mental.interpersonal_hopelessness(),
        ),
        (
            "MentalHealth(AcquiredCapability)",
            mental.acquired_capability(),
        ),
        ("Disposition(ImpulseControl)", disposition.impulse_control()),
        ("Disposition(Empathy)", disposition.empathy()),
        ("Disposition(Aggression)", disposition.aggression()),
        ("Disposition(Grievance)", disposition.grievance()),
        ("Disposition(Reactance)", disposition.reactance()),
        (
            "Disposition(TrustorPropensity)",
            disposition.trustor_propensity(),
        ),
        (
            "PersonCharacteristics(CognitiveAbility)",
            person.cognitive_ability(),
        ),
        (
            "PersonCharacteristics(EmotionalRegulationAssets)",
            person.emotional_regulation_assets(),
        ),
        (
            "PersonCharacteristics(SocialCapital)",
            person.social_capital(),
        ),
        (
            "PersonCharacteristics(MaterialSecurity)",
            person.material_security(),
        ),
        (
            "PersonCharacteristics(ExperienceDiversity)",
            person.experience_diversity(),
        ),
        (
            "PersonCharacteristics(BaselineMotivation)",
            person.baseline_motivation(),
        ),
        (
            "PersonCharacteristics(PersistenceTendency)",
            person.persistence_tendency(),
        ),
        (
            "PersonCharacteristics(CuriosityTendency)",
            person.curiosity_tendency(),
        ),
        ("Attachment(Anxiety)", attachment.anxiety()),
        ("Attachment(Avoidance)", attachment.avoidance()),
    ]
}

fn stored_dimension_components(
    state: &ComputedState,
    anchor: &ComputedState,
) -> Map<String, Value> {
    stored_dimensions(state)
        .into_iter()
        .zip(stored_dimensions(anchor))
        .map(|((label, value), (_, anchor_value))| {
            (
                label.to_string(),
                state_value_components(value, anchor_value),
            )
        })
        .collect()
}

fn snapshot_computed_state(
    entity_id: &EntityId,
    timestamp: Timestamp,
    anchor_timestamp: Timestamp,
    state: &ComputedState,
    anchor: &ComputedState,
) -> Value {
    let effective: Map<String, Value> = every_state_path()
        .into_iter()
        .map(|path| (format!("{path:?}"), json!(state.get_effective(path))))
        .collect();
    let anchor_effective: Map<String, Value> = every_state_path()
        .into_iter()
        .map(|path| (format!("{path:?}"), json!(anchor.get_effective(path))))
        .collect();
    let signed_days_from_anchor = if timestamp >= anchor_timestamp {
        (timestamp - anchor_timestamp).as_days_f64()
    } else {
        -(anchor_timestamp - timestamp).as_days_f64()
    };
    let alerts = state.alerts();
    json!({
        "entity_id": entity_id.to_string(),
        "timestamp": timestamp.to_string(),
        "anchor_timestamp": anchor_timestamp.to_string(),
        "days_from_anchor": signed_days_from_anchor,
        "age_days": state.age_at_timestamp().as_days_f64(),
        "age_years": state.age_at_timestamp().as_years_f64(),
        "life_stage": format!("{:?}", state.life_stage()),
        "regression_quality": format!("{:?}", state.regression_quality()),
        "alert_count": alerts.len(),
        "alerts": alerts.iter().map(|alert| format!("{alert:?}")).collect::<Vec<_>>(),
        "effective": effective,
        "anchor_effective": anchor_effective,
        "stored_components": stored_dimension_components(state, anchor),
    })
}

/// Monthly grid (the model) against the daily reference grid at one query:
/// the largest difference over every `StatePath`, and the threshold-gate
/// flips each grid's walk saw (a flip lands on different cuts in the two
/// grids, so values near one can differ by more than the grid error).
fn grid_check(
    handle: &EntityQueryHandle<'_>,
    timestamp: Timestamp,
    monthly: &ComputedState,
) -> Value {
    let daily = diagnostics::state_at_on_grid(handle, timestamp, GridResolution::Daily);
    let (worst_path, max_error) = every_state_path()
        .into_iter()
        .map(|path| {
            (
                path,
                (monthly.get_effective(path) - daily.get_effective(path)).abs(),
            )
        })
        .fold((None, 0.0_f64), |(worst, max), (path, error)| {
            if error > max {
                (Some(path), error)
            } else {
                (worst, max)
            }
        });
    let flips = |resolution| {
        diagnostics::gate_flips(handle, timestamp, resolution)
            .iter()
            .map(|flip| format!("{} {:?}", flip.at, flip.gate))
            .collect::<Vec<_>>()
    };
    json!({
        "max_error_vs_daily": max_error,
        "worst_path": worst_path.map(|path| format!("{path:?}")),
        "gate_flips_monthly": flips(GridResolution::Monthly),
        "gate_flips_daily": flips(GridResolution::Daily),
    })
}

pub trait RecordStateAt {
    fn state_at_recorded(&self, timestamp: Timestamp) -> ComputedState;
}

impl RecordStateAt for EntityQueryHandle<'_> {
    fn state_at_recorded(&self, timestamp: Timestamp) -> ComputedState {
        let state = self.state_at(timestamp);
        let anchor_timestamp = self
            .anchor_timestamp()
            .expect("handle exists only for anchored entities");
        let anchor = self.state_at(anchor_timestamp);
        let mut snapshot = snapshot_computed_state(
            self.entity_id(),
            timestamp,
            anchor_timestamp,
            &state,
            &anchor,
        );
        snapshot["grid_check"] = grid_check(self, timestamp, &state);
        ACTIVE_RECORDING.with(|cell| {
            let mut recording = cell.borrow_mut();
            snapshot["events_added_so_far"] = json!(recording.events.len());
            recording.state_queries.push(snapshot);
        });
        state
    }
}

pub trait RecordAddEvent {
    fn add_event_recorded(&mut self, event: Event, timestamp: Timestamp);
}

impl RecordAddEvent for Simulation {
    fn add_event_recorded(&mut self, event: Event, timestamp: Timestamp) {
        // Entity ids can repeat across a scenario's separate simulations
        // (e.g. treated vs control); the address tells them apart.
        let simulation_address = std::ptr::from_ref(self) as usize;
        let record = json!({
            "target": event.target().map(ToString::to_string),
            "timestamp": timestamp.to_string(),
            "event_type": format!("{:?}", event.event_type()),
            "severity": event.severity(),
            "has_base_shifts": event.has_base_shifts(),
            "simulation_address": format!("{simulation_address:x}"),
        });
        ACTIVE_RECORDING.with(|cell| cell.borrow_mut().events.push(record));
        self.add_event(event, timestamp);
    }
}

pub trait RecordTrustDecisionAt {
    fn trust_decision_at_recorded(
        &self,
        trustor: &EntityId,
        trustee: &EntityId,
        timestamp: Timestamp,
        context: &TrustContext,
        life_domain: LifeDomain,
        stakes: Option<ActionStakes>,
    ) -> Option<TrustDecision>;
}

impl RecordTrustDecisionAt for Simulation {
    fn trust_decision_at_recorded(
        &self,
        trustor: &EntityId,
        trustee: &EntityId,
        timestamp: Timestamp,
        context: &TrustContext,
        life_domain: LifeDomain,
        stakes: Option<ActionStakes>,
    ) -> Option<TrustDecision> {
        let decision =
            self.trust_decision_at(trustor, trustee, timestamp, context, life_domain, stakes);
        let snapshot = json!({
            "trustor": trustor.to_string(),
            "trustee": trustee.to_string(),
            "timestamp": timestamp.to_string(),
            "life_domain": format!("{life_domain:?}"),
            "stakes": format!("{stakes:?}"),
            "decision": format!("{decision:?}"),
        });
        ACTIVE_RECORDING.with(|cell| cell.borrow_mut().trust_decisions.push(snapshot));
        decision
    }
}
