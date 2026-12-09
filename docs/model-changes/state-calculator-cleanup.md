# State Calculator Cleanup

**Status: completed — shipped in 0.8.0 (2026-12-09)**
**Mode: DELIBERATE (ralplan consensus)** — changes core model outputs; expect test cascades.
**Revision:** 7 (owner decisions folded in from `.omc/plans/owner-decisions.md`)
**Date:** 2026-12-09
**Companion plan:** `.omc/plans/event-provenance-audit.md`

Owner decisions are cited inline as **[Qn]** (numbering from `owner-decisions.md`).

---

## 1. Context (each row re-verified by reading code)

Owner: the crate is a pure state calculator. `sim.entity(id).state_at(t)` computes state from
declared inputs. **A snapshot (anchor) is a truth statement at its own time [Q7, Q11, Q19].**
The library does not impose usage rules on callers [Q7].

| # | Finding | Evidence (read) |
|---|---------|-----------------|
| F1 | Context effects applied once after all events, scaled by total \|t − anchor\|, capped at 12 months; same sign on backward queries. | `src/simulation/state_query.rs:271-289`; `src/context/effects.rs:121-128` |
| F2 | Context and relationship quality come only from the anchor snapshot; no dated-change API; `EventPayload::ContextTransition` is never read. | `state_query.rs:610-622`; `src/enums/event_payload.rs:122-127` |
| F3 | Backward has its own half-life list (4 mismatches, 11+ dims missing — table below). It reads `delta()` = acute + chronic (`state_value.rs:181-183`) and writes with `set_delta`, which zeroes chronic (`:287-290`; called at `state_evolution.rs:176`). Silent no-op when exponent > 700; clamp ±100. | `src/processor/state_evolution.rs:60-177` |
| F3b | Forward decay in f32 underflows (`state_value.rs:322-324`); ~149 half-lives (~37 days for 6h dims) → 0. | `state_value.rs:307-330` |
| F3c | `StateValue` bounds clamp only the effective value (`state_value.rs:227-230`); `add_delta` unbounded (`:273-275`). | read |
| F3d | `StateValue::new` defaults `delta = 0`, `chronic_delta = 0` (`state_value.rs:64-73`). | read |
| F3e | Event window: forward `(anchor, target]`, backward `(target, anchor]` (`state_query.rs:358-364`). | read |
| F4 | Multi-year answers may be driven mostly by base shifts + lumps. **Not measured** — Phase 0. | inference |
| F5 | `Species::time_scale()` = 80 / lifespan (`src/enums/species.rs`, fn at ~`:127-135`), used only in `src/processor/developmental.rs:73`. `EntityModelConfig::time_scale` (`src/state/entity_model_config.rs:23`) is a second, constant field read only in tests. Decay ignores both (`individual_state.rs:268-278`). | read / grep |
| F6 | 56 event files, 156 unique URLs → companion plan. | counts |
| F7 | "Tests define the model" protects constants written by the same process. | `CLAUDE.md` |
| F8 | Branch coverage off. Stable rustc 1.92.0 active. Installed floating `nightly` reports `rustc 1.94.0-nightly (24139cf84 2025-12-20)` with `llvm-tools`; `nightly-2025-01-10` also installed. No toolchain named `nightly-2025-12-20`/`-21` installed. | `rustup toolchain list` |
| F9 | `spec/` has only `models/`, `subsystems/`; `api.md` at root; CLAUDE.md names missing files. | `ls` |
| F10 | `Event` IDs from `Uuid::new_v4` (`src/event/event.rs:12-15`), `MemoryEntry` IDs likewise (`src/memory/memory_entry.rs:14`, set in `::new` at `:72-74`). `EventBuilder::new` has 230 call sites in `src` + `tests` (38 test files); `MemoryEntry::new` has 117. `memories_at` returns only anchor memories (`state_query.rs:600-606`). | grep / read |
| F11 | Events interpreted with anchor personality (`state_query.rs:135-139`); base shifts applied after (`:303-305`). | read |
| F12 | Trust propensity read pre-event forward (`state_query.rs:183`), post-event backward (`:238`). | read |
| F13 | Memory consolidation lump over total duration, same sign backward (`state_query.rs:296-301`; `src/memory/consolidation.rs:230-259`); priming reads live mood (`consolidation.rs:95-100`). | read |
| F14 | Base-shift records built against `birth_date` else 1970 (`state_query.rs:963-965`), evaluated against fixed 1970 (`:1056-1062`). | read |
| F15 | Base-shift saturation counters restart at 0 per query (`state_query.rs:968-969`); backward drops formative events (`:959-961`). Saturation `1/(1 + existing/0.50)` (`formative.rs:40`, `:279-281`). HEXACO setters clamp (`hexaco.rs:207`). | read |
| F16 | `RegressionQuality::Exact` unless AC > 0 (`state_query.rs:377-390`). | read |
| F17 | Non-deterministic iteration: `EcologicalContext.microsystems: HashMap` (`src/context/mod.rs:82`) summed in `effects.rs:141`, `:173`; `mesosystem.rs` `&HashMap` params at `:251, :450, :501, :568, :604, :640`, `RefCell<HashMap>` caches `:395-398`, `HashMap<String, usize>` `:646`; HashMaps also in `context/{chronosystem,macrosystem}.rs`, `state/{mood,state_interpreter,person_characteristics}.rs`. `ComputedState` is `Debug`-only, `interpretations: HashMap<String,String>`, `alerts: OnceCell<Vec<Alert>>` (`state_query.rs:670-685`, `:732-733`); `self_efficacy_by_domain: HashMap<String,f32>` (`person_characteristics.rs:74`). | read / grep |
| F18 | Context reads state and time: shaping + withdrawal (`effects.rs:57-59`); proximal gate (`:66-79`); withdrawal threshold (`:164-169`); macro interpolation (`:100-102`); critical periods (`:826`); calendar year (`:860`); cohort (`:875`, writes `:918-929`); `BirthEra::from_label` string lookup (`:877`); turning point (`:897`). `apply_context_effects` ~80 lines (`:40-119`). | read |
| F19 | `apply_developmental_effects` reads turning-point boost from the anchor context (`developmental.rs:88-91`). | read |
| F20 | Feedback-loop flag: field + `is_feedback_loop_affected` / `mark_feedback_loop_affected` in `state_value.rs:197-214`; no caller outside that file. Related: `ReversibilityError::feedback_loop` / `is_feedback_loop_effect` in `src/enums/reversibility.rs:71, :89`. | grep |

### F3 detail — regression list vs forward consts

| Dimension | Forward | Regression | Status |
|-----------|---------|------------|--------|
| valence, arousal | 6h (`mood.rs:48,51`) | 6h | match |
| dominance | 12h (`mood.rs:54`) | 6h | **mismatch** |
| loneliness / PRC / liability / self-hate | 1d/2d/3d/3d (`social_cognition.rs:39-48`) | same | match |
| perceived competence | 7d (`social_cognition.rs:51`) | — | **missing** |
| stress / fatigue / purpose | 12h/8h/3d (`needs.rs:36-42`) | same | match |
| depression | 1w (`mental_health.rs:117`) | 2w | **mismatch** |
| self-worth, hopelessness | 3d (`mental_health.rs:120,123`) | — | **missing** |
| interpersonal hopelessness | 2w (`mental_health.rs:126`) | 2w | match |
| empathy | `months(1)` (`disposition.rs:62`) | `weeks(4)` | **mismatch** |
| aggression | `months(1)` (`disposition.rs:65`) | `weeks(1)` | **mismatch** |
| grievance | 1w (`disposition.rs:68`) | 1w | match |
| impulse control, reactance, trust propensity | 1mo/1w/1y (`disposition.rs:59,71,76`) | — | **missing** |
| attachment | 1y (`attachment_style.rs:23`) | — | **missing** |
| person characteristics (5) | `person_characteristics.rs:113-125` | social capital only | **missing 4** |
| recent moral violation flag | decays (`individual_state.rs:271`) | — | **missing** |
| every `chronic_delta` | 4× (`state_value.rs:13`) | folded into acute, then zeroed | **wrong** |

### Inventory: every anchor-snapshot or total-gap use

| Use | Where | Phase |
|-----|-------|-------|
| Context effects lump | `state_query.rs:271-289` | 3 |
| Memory consolidation lump | `state_query.rs:296-301` | 3 |
| PAD bounds from anchor context | `state_query.rs:93`, `:307-320` | 3 |
| Relationship quality from anchor slots | `state_query.rs:610-622` | 3 |
| `build_trust_context(entity, …)` | `state_query.rs:482` | 3 |
| Developmental turning-point boost from anchor context | `developmental.rs:88-91` | 3 |
| Event interpretation with anchor personality | `state_query.rs:135-139` | 4 |
| Base-shift tally restarts at 0 | `state_query.rs:968-969` | 4 |
| Base-shift time-origin mismatch | `state_query.rs:963-965` vs `:1056-1062` | 1 |
| Interpreter baseline = anchor state | `state_query.rs:322-323` | 4 |
| Event window asymmetry at anchor | `state_query.rs:358-364` | 1 |

---

## 2. RALPLAN-DR Summary

### Principles
1. **A snapshot is truth at its own time.** Everything else is computed from declared inputs around it.
2. **One source of truth per constant.** Half-lives live on the `StateValue`; time scale lives on `Species`.
3. **Inputs are declared; no usage rules imposed.** Missing inputs mean "no effect" plus an honest flag, never an error.
4. **Deterministic outputs.** Same inputs → byte-identical serialised outputs.
5. **Honest, meaningful quality flags.** Per dimension; overall flag counts dims with half-life ≥ 1 day [Q9].

### Decision Drivers
1. Within one simulation: no hidden cursor, determinism, consistent forward/backward math.
2. Blast radius on the test suite under CLAUDE.md governance.
3. Numerically safe over decades.

### Decision 1 — how deltas evolve (superposition on calendar time)

Per dimension and bucket (acute, chronic):

```
delta(t) = residual_term(t) + events_term(t) + context_term(t) + priming_term(t)
effective(t) = clamp(base(t) + delta(t))
```

- `events_term(t)` = Σ declared events with t_e ≤ t of `magnitude_e × 0.5^((t − t_e)/h_eff)` (chronic: 4×). An event at τ is included in `state_at(τ)` (one rule both ways; fixes F3e). `h_eff` = half-life / species time scale once Phase 4b lands [Q1].
- `context_term(t)`, `priming_term(t)`: start at 0 at **S** (Decision 4), evolve segment by segment (Decision 2).
- `residual = anchor.delta − events_term(anchor) − context_term(anchor) − priming_term(anchor)`.
- `residual_term(t)`: forward `residual × 0.5^((t − anchor)/h_eff)` in f64.
- Backward residual rule [Q8]: exact reversal for span s ≤ 3h; beyond, **fade out** `residual × 8 × 0.5^((s − 3h)/h)`. Same N = 3 for every dimension. **No "held" branch** (feedback-loop flag removed [Q21]).
- All terms summed in f64; only the final effective value is clamped (`state_value.rs:227-230`).
- Declared events at or before the anchor are already reflected in the anchor values (that is what the residual formula says). One rule, no alternate mode [Q11].
- **Acquired Capability** is subtractive before a declared trauma event: queries before it show the pre-trauma level [Q10].

**Per-dimension quality.** `ComputedState.regression_quality_by_dimension: BTreeMap<StatePath, RegressionQuality>`. A dimension is `Approximate` when (a) backward span > 3 of its half-lives and |residual| > 1e-3, (b) the query is before the anchor at a time with no declared context and the dimension is context- or priming-touched (Decision 4), or (c) it is a HEXACO trait and a declared formative event was undone (Decision 5). Overall `regression_quality()` aggregates only dims with half-life ≥ 1 day [Q9].

**Re-anchoring — what is and is not claimed.** A new snapshot is a new truth statement [Q19]. Exact cross-anchor equality is **dropped** for context, formative and memory dims, because:
- the context and priming terms restart at each anchor's S (Decision 4), so built-up context moves into the new residual, which the declared-state rule (Decision 3) does not see — targets that read state then differ;
- HEXACO is clamped on each change [Q20], so trait history is path-dependent;
- the shift tally is caller-supplied, default 0 [Q22], so saturation differs unless the caller passes it;
- converted snapshots carry memories as anchor memories (Phase 4), not as event-derived ones.
Kept, because they still hold: (1) **events-only forward anchor-independence** at crate level (`events_term` + `residual_term`: `r′ = r·d1`, exact to 1e-6); (2) **no hidden cursor** within one sim; (3) **determinism**; (4) forward/backward consistency within one sim within 3 half-lives.

**Rejected:** E2 exact algebraic inverse (f32 underflow, unbounded growth); E3 implied earlier anchor.

### Decision 2 — context and priming over time (monthly segment grid) [Q2, Q3, Q4, Q5, Q13]

- **Grid:** cuts at every UTC calendar-month start [Q13], plus S, the anchor (context source switches there), events, declared context changes, year boundaries, life-stage edges, critical-period and turning-point edges. **Query time is never a cut.**
- **Per segment:** target T from `context_at(segment_start)`, calendar time, and the **declared state** at segment start (Decision 3). Context **pulls toward a target level** [Q2] at **each dimension's own half-life** [Q3]. Context state-feedback (shaping, withdrawal, gate) **kept**, evaluated at segment start [Q5]. Cohort effects: one-shot offset from birth era, outside the loop.
- **Priming:** same pattern; target from memories formed ≤ segment start and **declared mood** at segment start [Q6].
- **Threshold gates** (`effects.rs:66-79`, `:164-169`): accepted as-is; every flip listed in the segment trace [Q4]. No crossing cuts, no smoothing.
- **Error budget:** per segment |error| ≤ |dT/dt| × 31 days; measured against a 1-day reference grid, excluding segments with a gate flip in either run.

**Rejected:** Option B fixed daily steps (same kind of step error, ~30× cost); Option C lump with saturating scale (no dated changes).

### Decision 3 — state used as input [Q12]

Trust propensity, developmental factors, context targets and priming targets read the **declared state** `base(t) + events_term + context_term + priming_term` (no residual), just before the event / at segment start, same rule both sides of the anchor (T1′). T2 fixed-point solve rejected.

### Decision 4 — context timeline [Q7, Q15]

- The anchor's context is true **from the anchor onward**. Declared `ContextChange`s (absolute values) after the anchor overlay it.
- **Before the anchor**, context has **no effect** unless the caller declared earlier context changes. Pre-anchor declared changes overlay a **neutral** context (no microsystems, default exo/macro); the anchor snapshot replaces that view at the anchor.
- **S** = the earliest declared context change before the anchor, else the anchor. Context and priming terms are 0 at S and before it.
- For t < anchor where no declared context applies (t < S), context- and priming-touched dims are `Approximate`.
- No `valid_from`, no `ContextStartUndefined`, no `birth_date` fallback. Nothing is required of the caller.
- `EventPayload::ContextTransition` is **removed** [Q15]. One way to change context: `add_context_change`.

### Decision 5 — personality (HEXACO) [Q14, Q20, Q22]

- HEXACO is **clamped on each change**, as today [Q20]. No unclamped storage.
- Forward: start from the anchor traits; apply declared formative shifts after the anchor in time order, each through saturation/caps, clamped.
- Saturation reads an **optional caller-supplied shift tally on the anchor entity, default 0** [Q22], then accumulates shifts applied in this query. Never derived by subtraction.
- Backward: undo declared formative shifts in (t, anchor] in reverse order, computed with the anchor tally, clamped each step; the trait is flagged `Approximate` (clamping and saturation make undo inexact).
- Events are interpreted with HEXACO as of event time (fixes F11).
- Interpreter baseline = **base at t** (the person's own baseline then) [Q14].

### Decision 6 — IDs [Q16]

- `Event` IDs are **caller-supplied** (`EventId`). `Uuid::new_v4` removed.
- Memory IDs for event-derived memories are derived deterministically from the event ID (`mem_<event_id>`; collision rule: one memory per event, so unique).
- Caller-created memories (`MemoryEntry::new`) take a caller-supplied `MemoryId`.
- Drop the `v4` feature of `uuid` in `Cargo.toml` (drop the dependency if nothing else uses it).

### Decision 7 — new starting snapshot from a result [Q19]

- `state_at(T)` returns a `ComputedState` that can be converted into a new starting `Entity` (`ComputedState::into_starting_entity(self) -> Entity`), then passed to the existing `add_entity(entity, T)`. One way in.
- `ComputedState` therefore carries: entity id, species, `birth_date`, individual state at T (base, acute and chronic deltas), `context_at(T)`, memories at T (anchor memories + event-derived ≤ T), the shift tally at T (a visible `Entity` field [Q22]; caller may reset it).
- No other hidden bookkeeping is carried. Relationships are simulation-level; the caller re-adds them.
- `anchor_snapshot_at` / `AnchorSnapshot` are **not** built.
- Contract (`api.md`): when starting a new sim from a converted entity, do not re-declare events at or before T — their effects and memories are already in the snapshot.

---

## 3. Work Objectives

- Within one simulation: no hidden cursor, deterministic, consistent forward/backward math.
- Dated context changes; snapshot is truth at its time.
- One decay code path with species time scale.
- Serialisable, byte-identical outputs with caller-supplied IDs.
- Truthful tooling and docs.

## 4. Guardrails

**Must have**
- 100% line / function / region / **branch** coverage after every phase, on the pinned nightly [Q17]. No exceptions.
- Typed enums for all new paths/kinds; `BirthEra::from_label` string lookup removed.
- Functions ≤ 20 lines, cyclomatic ≤ 5.
- Theory-expert sign-off before any output-changing phase merges.
- One test per file for simulation/longitudinal tests.
- No cargo feature flags for model paths. Each phase on its own git branch; merges after sign-off + 100% coverage; rollback = revert the merge commit.
- Run `make test` every 1–3 functions (CLAUDE.md).

**Must NOT have**
- Assertion edits without a breakage-ledger row (§6). Mechanical API-signature updates (e.g. adding event IDs) are not assertion edits and need no ledger row.
- Event magnitude changes.
- Errors or required fields that impose usage rules on callers [Q7].
- Duplicate public ways to change context or create entities.

---

## 5. Phased Work Items

Each item lists the exact checks an implementation loop runs. A phase is done only when every box is ticked.

### Phase 0 — Toolchain, coverage, baseline, audit (no model change)

**Work**
- Install a dated nightly matching the floating one: `rustup toolchain install nightly-2025-12-21 --component llvm-tools-preview`; confirm `rustc +nightly-2025-12-21 --version` prints `24139cf84`. (The -12-21 name is a guess; if the hash differs, use the dated name that prints it, or a newer dated nightly, and record it.)
- `Makefile` `tests:` → `cargo +<pinned> llvm-cov nextest --branch --run-ignored all`. `make test` stays on stable.
- Add tests until branch coverage is 100%.
- `examples/baseline_snapshot.rs` dumps `state_at` at every longitudinal assertion point to `target/baseline/*.json`.
- Driver audit for all 33 files in `tests/longitudinal/` → `.omc/research/longitudinal-driver-audit.md`.
- `benches/state_at_long_span.rs`: 40 years, 100 events, query at end.

**Acceptance**
- [ ] `rustc +<pinned> --version` output pasted into a Makefile comment.
- [ ] `make tests` exits 0; `coverage.txt` TOTAL row shows 100.00% for regions, functions, lines, **branches**, with non-zero branch counts.
- [ ] `cargo run --example baseline_snapshot` writes one JSON per longitudinal file (33 files).
- [ ] Audit file has one row per longitudinal assertion with a driver label.
- [ ] Bench time recorded in the audit file.

**Sign-off:** `qa`.

### Phase 1 — Determinism, IDs, superposition, single-source decay, removals

**Work**
1. Determinism [F17]: microsystems → `BTreeMap`; `mesosystem.rs` signatures and caches → `BTreeMap` (or lookup-only `HashMap`, commented); `HashMap<String, usize>` at `:646` → typed key; classify every `HashMap` in `src/context`, `src/state`, `src/simulation`. `ComputedState: Serialize`; `interpretations` → `BTreeMap<InterpretationKey, String>`; `emotion_membership()` → `BTreeMap<Emotion, f64>`; `self_efficacy_by_domain` → `BTreeMap<EfficacyDomain, f32>`; alerts serialised by calling `alerts()`.
2. IDs [Q16]: `EventBuilder` requires an `EventId`; event-derived memory ID = `mem_<event_id>`; `MemoryEntry::new` takes a `MemoryId`. Update all 230 `EventBuilder::new` and 117 `MemoryEntry::new` call sites mechanically.
3. Remove feedback-loop flag [Q21]: field and both methods in `state_value.rs:197-214`, `ReversibilityError::feedback_loop` and `is_feedback_loop_effect` in `reversibility.rs` if nothing else uses them.
4. Single-source decay: delete `state_evolution.rs:60-177`.
5. Superposition with `events_term` + `residual_term` (context/priming still old lumps in this phase). Acute/chronic separate. Event at τ included in `state_at(τ)`. Residual rule exact ≤ 3h, fade beyond. Per-dimension quality map; overall flag from dims with h ≥ 1 day. AC subtractive.
6. Declared-state input rule (T1′) for trust propensity and developmental factor.
7. F14: one time origin for base-shift records and evaluation.

**Files:** `src/context/{mod.rs,mesosystem.rs,chronosystem.rs,macrosystem.rs,effects.rs}`, `src/state/{state_value.rs,mood.rs,state_interpreter.rs,person_characteristics.rs}`, `src/enums/reversibility.rs`, `src/simulation/state_query.rs`, `src/processor/state_evolution.rs`, `src/event/{event.rs,event_builder.rs}`, `src/memory/memory_entry.rs`, new `src/enums/{interpretation_key.rs,efficacy_domain.rs}`, `Cargo.toml`, all test files constructing events/memories.

**Acceptance**
- [ ] `grep -rn "new_v4\|Uuid" src` → no matches.
- [ ] `grep -rn "feedback_loop" src` → no matches.
- [ ] `grep -rn "HashMap" src/context src/state src/simulation` → every non-test hit has a `// lookup-only` comment.
- [ ] `grep -nE "Duration::(hours|days|weeks|months)" src/processor/state_evolution.rs` → no half-life literals.
- [ ] Unit: each `StateValue` dimension, forward Δ then backward Δ for Δ = 0.5h, 1h, 2h, 3h of its half-life → start value within 1e-5.
- [ ] Unit: at s = 3h ± 1 ms values agree within 1e-4; value at 3h = 8·residual (1e-5); at 4h = 4·residual and the dim is `Approximate` if h ≥ 1 day.
- [ ] Unit: chronic part halves at 4h; acute at h; neither touches the other.
- [ ] Unit: 6h dim, 60-day span both directions → finite, no NaN.
- [ ] Unit (crate-internal): events-only forward anchor-independence — re-anchor at t1 with `state_at(t1)` deltas, same events → `events_term + residual_term` at t2 > t1 within 1e-6.
- [ ] Unit: AC before a declared trauma event equals pre-trauma level.
- [ ] Unit: base-shift with `birth_date` = 1990 vs unset, same timestamps → same shift.
- [ ] Simulation: `time/event_exactly_at_anchor_is_in_anchor_state.rs`, `time/earlier_query_does_not_change_later_answer.rs`, `relationships/betrayal_day_before_anchor_is_reflected_in_anchor.rs` (before the betrayal, betrayal-raised dims have delta < 0), `relationships/pre_anchor_betrayal_trust_factor.rs`.
- [ ] Invariant: two independent builds → byte-equal `serde_json` of `ComputedState` and `memories_at`.
- [ ] Changed backward simulation results each have a ledger row.
- [ ] `make test` green; `make tests` 100% all four metrics.

**Sign-off:** `theory-expert-its-temporal-dynamics`, `theory-expert-its-proximal-causes` (AC), `theory-expert-emotion-core-dimensions`, `theory-expert-trust-moderating-factors`, `theory-expert-trust-trust`, `api-surface-review` (ID API), `qa`.

### Phase 2 — Context timeline API (output-neutral)

**Work**
- Align names with `spec/subsystems/ecological-context-system.md`, `spec/models/context_state_model.md`.
- `ContextChange` enum (absolute values via `ContextPath`; enter/leave microsystem; relationship started/ended; macrosystem shift). `sim.add_context_change(entity_id, change, timestamp)` + builder method.
- `context_at(t)`: t ≥ anchor → anchor snapshot overlaid with changes in (anchor, t]; t < anchor → neutral context overlaid with changes ≤ t; none → neutral.
- Remove `EventPayload::ContextTransition` [Q15] and its 2 references.
- `context_at` is not yet consumed by effects (Phase 3), so outputs are unchanged.

**Files:** `src/simulation/{simulation.rs,simulation_builder.rs,state_query.rs}`, `src/context/mod.rs`, new `src/context/context_change.rs`, `src/enums/event_payload.rs`, `api.md`.

**Acceptance**
- [ ] `grep -rn "ContextTransition" src tests` → no matches.
- [ ] Unit `context_at`: no changes → snapshot for t ≥ anchor, neutral for t < anchor; change after anchor visible only at ≥ its time; latest change on same path wins; pre-anchor change visible only between its time and the anchor; at the anchor the snapshot applies.
- [ ] Unit: S = earliest pre-anchor change else anchor; moving the query time never moves S.
- [ ] No API returns an error for missing context information.
- [ ] Baseline diff (Phase 0 harness) empty.
- [ ] `api-surface-review` reports no duplicate way to change context.
- [ ] `make test`, `make tests` 100%.

**Sign-off:** `software-architect`, `api-surface-review`, `theory-expert-ecology-microsystem`, `theory-expert-ecology-chronosystem`.

### Phase 3 — Monthly segment grid: context, priming, PAD bounds, relationships, developmental

**Work**
- Split `apply_context_effects` (`effects.rs:40-119`) into ≤ 20-line functions; `compute_context_target(declared_state, context, age, timestamp) -> ContextTarget`; delete `duration_scale` (`:121-128`).
- New `src/context/segment_grid.rs` (cuts per Decision 2).
- `context_term`, `priming_term` from S; residual formula includes them.
- Cohort offset once, outside the loop; typed era on `HistoricalPeriod` replaces `BirthEra::from_label` (`effects.rs:877`).
- Consolidation per segment (`consolidation.rs:230-259`); remove the call at `state_query.rs:296-301`; priming reads declared mood.
- PAD bounds from `context_at(t)` (`state_query.rs:93`, `:307-320`).
- Relationship quality and `build_trust_context` from relationships active at the time.
- Developmental turning-point boost from `context_at(event time)` (`developmental.rs:88-91`).
- Crate-internal `segment_trace(...) -> Vec<SegmentTrace>` (bounds, targets, gate flips).

**Files:** `src/context/{effects.rs,segment_grid.rs,microsystem.rs,mesosystem.rs,exosystem.rs,macrosystem.rs,chronosystem.rs}`, `src/memory/consolidation.rs`, `src/processor/developmental.rs`, `src/simulation/state_query.rs`.

**Acceptance**
- [ ] `grep -n "duration_scale\|from_label" src/context/effects.rs` → no matches.
- [ ] No function in `effects.rs` over 20 lines (clippy `too_many_lines` threshold 20, or manual count recorded).
- [ ] Unit: cut set contains every month start in range, S, anchor, events, context changes, edge types; query time never appears.
- [ ] Unit: `compute_context_target` and priming target read declared state (residual change does not change target).
- [ ] Simulation: `time/long_context_saturates_after_seven_half_lives.rs` — per dim, spans ≥ 7 of its half-lives agree within 1% of target (1-year dims ⇒ ≥ 7 years).
- [ ] Simulation: `ecology/job_loss_on_declared_date_raises_stress_after_not_before.rs`.
- [ ] Simulation: `ecology/pre_anchor_context_only_when_declared.rs` — no pre-anchor changes ⇒ context-touched dims `Approximate` and no context push before anchor; with a declared change at anchor − 1 year to a calm job ⇒ state at anchor − 6 months moves toward calm and is not `Approximate` for those dims.
- [ ] Simulation: `time/earlier_query_does_not_change_later_answer.rs` still passes (no hidden cursor).
- [ ] Unit (crate-internal): events-only forward anchor-independence still within 1e-6.
- [ ] Grid error vs 1-day reference ≤ 1e-3 on all 33 longitudinal scenarios, excluding listed gate-flip segments.
- [ ] Bench: ≤ 2× Phase 0 time (sizing ≈ 480 month cuts + 100 events + ~20 edges ≈ 600 segments × ~35 dims).
- [ ] Precision: 600-segment constant-context chain vs closed form, drift < 1e-5.
- [ ] Every changed longitudinal assertion has a ledger row; `make longitudinal-tests` green.
- [ ] `make test`, `make tests` 100%.

**Sign-off:** all six ecology experts, `theory-expert-its-contributing-factors`, `theory-expert-emotion-affective-state`, `theory-expert-trust-antecedents`, `theory-expert-trust-moderating-factors`, `qa`.

### Phase 4a — Personality at event time, shift tally, interpreter baseline, result → entity

**Work**
- Decision 5: event-time HEXACO; clamp on each change; optional `Entity` shift tally (default 0) feeding saturation; backward undo with `Approximate`.
- Interpreter baseline = base at t [Q14] (`state_query.rs:322-323`).
- Every declared event ≤ t produces its memory regardless of anchor side.
- Decision 7: extend `ComputedState`; add `ComputedState::into_starting_entity`.
- `api.md` contracts: converted entity already contains effects and memories of events ≤ T; caller-supplied anchor memories should not duplicate declared events.

**Files:** `src/simulation/state_query.rs`, `src/state/formative.rs`, `src/entity/{entity.rs,entity_builder.rs}`, `api.md`, `spec/models/entity.md`.

**Acceptance**
- [ ] Simulation: `entity/later_event_uses_personality_after_formative_shift.rs`.
- [ ] Unit: trait at 0.95 + upward shift ⇒ 1.0 (clamped on change); later downward shift starts from 1.0.
- [ ] Unit: default tally 0 and tally 0.5 give different saturation for the same event; no NaN for any tally ≥ 0.
- [ ] Unit: backward over a formative event ⇒ that trait `Approximate`, value finite.
- [ ] Unit: interpretation baseline uses base at t (a later formative shift changes baseline for queries after it only).
- [ ] Simulation: `memory/declared_event_before_anchor_creates_memory.rs`.
- [ ] Simulation: `entity/result_becomes_new_starting_entity.rs` — `state_at(T).into_starting_entity()` → `add_entity(_, T)` in a new sim → `state_at(T)` equals original at T within 1e-6 on all numeric fields; memory count equal.
- [ ] Determinism invariant extended to event-derived memory IDs (`mem_<event_id>`).
- [ ] `api-surface-review`: one way to create an entity from a result; `memories_at` either kept with a clear distinct purpose or removed.
- [ ] Ledger rows for changed assertions; `make test`, `make tests` 100%.

**Sign-off:** `theory-expert-ecology-individual`, `theory-expert-emotion-affective-state`, `api-surface-review`, `qa`.

### Phase 4b — Species time scale in decay [Q1]

**Work**
- All `StateValue` decay uses `elapsed × species.time_scale()` (80 / lifespan). Applied in forward decay, residual, events_term, context/priming relaxation — one helper.
- Delete `EntityModelConfig::time_scale` field and getter (`entity_model_config.rs:23`, constant 1.0, test-only) — one source of truth.
- Check memory salience decay's time-scale input (`memory_entry.rs:541` test name mentions it) uses the same source.

**Note:** this **changes every non-human output**. Human outputs must not change (time scale 1.0).

**Files:** `src/state/{state_value.rs,individual_state.rs,entity_model_config.rs}`, `src/simulation/state_query.rs`, `src/enums/species.rs`, `src/memory/memory_entry.rs`.

**Acceptance**
- [ ] `grep -rn "time_scale" src/state/entity_model_config.rs` → no matches.
- [ ] Unit: dog (lifespan from `Species`) delta halves at `h / time_scale`; human at `h`.
- [ ] Baseline diff: zero change for every human-only scenario; every animal change has a ledger row.
- [ ] `make test`, `make tests` 100%.

**Sign-off:** `theory-expert-its-temporal-dynamics`, `theory-expert-ecology-individual`, `qa`.

### Phase 5 — removed [Q19]

Full anchor-independence via snapshot is out of scope. A new snapshot is a new truth statement (§2 Decision 1). The kept invariants are tested in Phases 1, 3 and 4a.

### Phase 6 — Docs and governance

**Work**
- CLAUDE.md: fix spec paths (`api.md` at root; write or remove `spec/system.md`, `spec/theory.md`); branch coverage + pinned nightly; "snapshot is truth at its time" rule; species time scale now in decay.
- Governance (F7): an assertion protecting a constant cites provenance ≥ RelativeMagnitude (companion plan) or is labelled `// model-choice:`.
- `spec/subsystems/{ecological-context-system,state-system,memory-system}.md`; `api.md` (context changes, pre-anchor context rule, per-dim quality, caller IDs, result → entity, contracts).

**Acceptance**
- [ ] Every path named in CLAUDE.md exists (`ls` each).
- [ ] `api.md` documents every public item added or removed in Phases 1–4b.
- [ ] `make tests` 100%.

**Sign-off:** owner.

---

## 6. Longitudinal Breakage Strategy

1. Diff against Phase 0 baseline: old, new, driver label.
2. One bucket per failure in `.omc/research/breakage-ledger.md`: **B1** bug-exposed, **B2** theory-confirmed, **B3** philosophy (don't change; escalate), **B4** regression (fix code).
3. No assertion number changes without a ledger row naming bucket, expert, reason.
4. Batch by subsystem.
5. Stop rule: > 50% B3 → halt the phase, return to owner.
6. "Passes for the wrong reason" tests get a mid-life checkpoint or side-effect control.

---

## 7. Expanded Test Plan

**Unit:** superposition (event at τ included; h; 4h chronic; no NaN at 10,000 half-lives); residual rule (exact ≤ 3h, fade, ±1 ms continuity); per-dim quality and ≥ 1-day aggregation; species scaling; segment grid cuts; declared-state targets; `context_at` both sides of anchor; S rule; HEXACO clamp-on-change, tally, backward undo flag; F14 origin; ID derivation; alerts serialisation.

**Integration:** context change at t; relationship ended at t; developmental boost from context at event time; segment-wise priming.

**Simulation (one per file):** all files named in Phase 1, 3, 4a acceptance.

**Longitudinal:** all 33 re-run under §6; new `factory_closure_town_decline_and_retraining.rs` (~20 years, dated job loss, move, new job, divorce, re-partnering; side-effect controls on ITS signals).

**Invariants:** determinism (byte-equal JSON incl. memory IDs); no hidden cursor; cut set independent of query time; events-only forward anchor-independence (crate-internal); monotone saturation. Text: labels only, not wording [Q18].

**Observability / perf / precision:** `segment_trace` with gate flips [Q4]; bench ≤ 2× baseline; f64 accumulators; 600-segment drift < 1e-5.

---

## 8. Pre-mortem

**S1 — Context cascade too large or experts dispute targets.** Sign: Phase 3 stalls; B3 > 50%. Mitigation: target logic in one function; per-subsystem batches; fallback to the old lump only with written owner approval to drop dated changes.

**S2 — Callers surprised by "snapshot is truth" semantics.** Sign: odd pre-event values when events before the anchor are declared but the anchor isn't adjusted; context missing before the anchor. Mitigation: `api.md` rules, dedicated simulation tests, per-dim `Approximate` flags.

**S3 — Mechanical ID migration hides real changes.** Sign: 230 + 117 call-site edits mixed with assertion edits in one diff. Mitigation: ID migration lands as its own commit with no assertion changes; ledger required for any number change; `qa` blocks unclassified edits.

**Added risk — precision over long chains.** f64 accumulators; drift test.

---

## 9. Task Flow

```
Phase 0 (pinned nightly, 100% branches, baseline, audit, bench)
  └─> Phase 1 (determinism, caller IDs, remove feedback flag, superposition, residual rule, T1′, F14)
        └─> Phase 2 (context timeline API, remove ContextTransition; output-neutral)
              └─> Phase 3 (monthly segments: context, priming, PAD, relationships, developmental)
                    └─> Phase 4a (HEXACO at event time, tally, baseline at t, result → entity)
                          └─> Phase 4b (species time scale in decay; animal outputs change)
                                └─> Phase 6 (docs, governance)
Phase 5 removed [Q19]. Companion: event-provenance-audit.md in parallel from Phase 0.
```

## 10. Success Criteria

- `make tests`: 100% line/function/region/branch on the pinned nightly.
- Within-sim invariants pass: determinism, no hidden cursor, cut set independent of query, forward/backward round-trip ≤ 3 half-lives (1e-5), residual edge continuity, saturation (≥ 7 half-lives).
- Events-only forward anchor-independence (crate-internal) within 1e-6.
- Inventory table fully closed; no half-life literals outside `src/state/*`; no `Uuid`, `feedback_loop`, `ContextTransition`, `duration_scale`, `from_label` in `src`.
- Every longitudinal change has a ledger row.
- Bench ≤ 2× baseline.
- Every CLAUDE.md path exists.

---

## 11. ADR

**Decision.**
(1) Deltas are a sum on calendar time: per-event decay terms, context and priming terms starting at S, and one anchor residual; backward residual exact to 3 half-lives then fades; quality per dimension.
(2) Context and priming use a monthly UTC segment grid; target frozen at segment start; pull toward target at each dimension's own half-life; state feedback kept; gate flips listed.
(3) Inputs to events and targets read declared state (no residual).
(4) The anchor's context holds from the anchor onward; before it, only declared changes count, otherwise no effect and an `Approximate` flag. No caller requirements.
(5) HEXACO clamped on each change; optional caller tally feeds saturation; backward undo flagged.
(6) Caller-supplied event IDs; memory IDs derived from them.
(7) A `state_at` result converts into a new starting entity; no snapshot export API.
(8) Species time scale drives all decay.

**Drivers.** Snapshot-as-truth semantics; within-sim consistency; dated context; numeric safety; bounded blast radius.

**Alternatives.** Exact algebraic inverse (underflow, blow-up). Implied earlier anchor. Daily steps (cost). Lump with saturating scale (no dated changes). Fixed-point trust solve (T2). Unclamped HEXACO + derived ledger (dropped [Q20, Q22]). `AnchorSnapshot` export (dropped [Q19]). Required `valid_from` (dropped [Q7]).

**Why chosen.** Matches the owner's rule that a snapshot is truth at its own time, keeps one math path, keeps the library free of caller rules, and keeps every remaining guarantee testable.

**Consequences.**
- Re-anchoring a life at a later point is a new truth statement; context, personality and memory dims may differ from the original run. Only events-only forward equality is guaranteed.
- Context has no effect before the anchor unless declared.
- Grid choice (monthly) is part of the model.
- Public API changes: caller-supplied event and memory IDs (≈ 350 call sites), `add_context_change`, per-dim quality, `ComputedState::into_starting_entity`, `ComputedState` serialisable, `ContextTransition` removed, feedback flag removed.
- Animal outputs change (species time scale).
- Nightly toolchain pinned for `make tests`.

**Follow-ups.** Calibration plan for `DirectionOnly` magnitudes (after companion plan); review fixed 4× chronic multiplier under the provenance rule.

---

## 12. Review record

- Five Architect + Critic rounds (ralplan consensus, DELIBERATE mode). Architect final: **SOUND**. Critic final: **ITERATE** on the undeclared-ledger item, resolved in revision 6 and not re-reviewed.
- Revision 7: owner answered all 22 open questions (`.omc/plans/owner-decisions.md`). The ledger item is superseded by Q22 (optional caller tally, default 0). The re-anchoring proof was narrowed per Q7/Q19. Revision 7 has **not** been re-reviewed by Architect or Critic.
- Status: **approved — owner decisions 2026-12-09**.
