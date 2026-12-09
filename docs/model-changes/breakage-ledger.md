# Breakage ledger

Rules: `.omc/plans/state-calculator-cleanup.md` §6. Buckets: **B1** bug-exposed, **B2** theory-confirmed,
**B3** philosophy (do not change; escalate), **B4** regression (fix code, not test).

## Phase 1 items 4–7 (superposition, single-source decay, T1′, F14) — 2026-12-09

### Changed assertions

| # | file:line (new) | old | new | bucket | reason | expert note relied on |
|---|---|---|---|---|---|---|
| 1 | src/simulation/state_query.rs:2418-2424 (`state_at_backward_with_events`; old :2329) | overall `regression_quality().is_exact()` | overall `is_approximate()`; Valence (6h) `Exact`; TrustorPropensity `Approximate` | B2 | Anchor (zero deltas, 2024-06-01) does not reflect the declared breakup (2024-03-01). Residual = anchor delta − events_term(anchor) is nonzero in year-scale buckets (trustor propensity 1y / chronic 4y), which are held, not grown, backward, so they are flagged. Old rule flagged only AC-raising events. | phase1-signoffs.md, its-temporal-dynamics: "cap growth factor at 1 for h >= 365 days, flagged Approximate whenever backward span > 0 and \|residual\| > 1e-3" |
| 2 | src/simulation/state_query.rs:2724-2728 (`regression_through_trauma_is_approximate`; old :2627) | overall `is_approximate()` *because* AC "not reversible" | AC before trauma = 0.0 (subtracted, floored at lower bound); AC dim `Exact`; overall still `is_approximate()` (year-scale residuals) | B2 | AC is now subtractive before a declared trauma (Q10). The overall flag now comes from the residual rule, not from the trauma. Same overall value, different and stated reason. | phase1-signoffs.md, its-proximal-causes: "Pre-trauma AC level before declared trauma"; "removing declared events floors AC at its base"; its-temporal-dynamics (as row 1) |
| 3 | src/simulation/state_query.rs:2732-2764 (`regression_without_trauma_is_exact`; old :2649-2658) | breakup declared *before* anchor (2024-03-01); overall `is_exact()` | breakup moved *after* anchor (2024-09-01); overall `is_exact()` and every per-dim flag `Exact` | B2 | With the breakup before an anchor that does not reflect it, the year-scale residual is now honestly `Approximate` (row 1 covers that scenario). The test's intent ("nothing irreversible → Exact") is kept with an anchor that has no undeclared residual. | its-temporal-dynamics (as row 1) |

Mechanical (no number change, no row needed): `developmental_effects_event_after_birth_date_uses_birth_age` and
`developmental_effects_event_before_birth_date` now call `get_sorted_events_up_to(anchor.max(query))` instead of the
deleted `get_sorted_events_for_range`; both still assert 1 event. `computed_state_with` test helper gained the new field.
`relationship_formed_after_event_gives_no_trust_modulation` passes the propensity as `&|| 0.5` (lazy reader).

### Removed tests (module deleted, item 4)

`src/processor/state_evolution.rs` was deleted whole: the hard-coded backward half-life list (old :60-177) plus the
sequential apply/reverse helpers, which had no caller left. Its 17 unit tests went with it:
advance_state_applies_decay, advance_state_zero_duration_unchanged, regress_state_reverses_decay,
regress_state_zero_duration_unchanged, apply_interpreted_event_to_state_breakup,
apply_interpreted_event_to_state_combat_increases_ac_base, apply_interpreted_event_to_state_achievement_positive,
apply_interpreted_event_to_state_permanent_fields_all_hit, apply_permanent_deltas_to_state_applies_all_fields,
apply_interpreted_event_to_state_skips_when_no_spec_deltas, reverse_interpreted_event_from_state_skips_when_no_spec_deltas,
reverse_interpreted_event_reverses_acute_deltas, reverse_interpreted_event_does_not_reverse_ac,
reverse_dimension_decay_doubles_after_half_life, reverse_dimension_decay_zero_delta_unchanged,
reverse_dimension_decay_zero_half_life_no_change, apply_chronic_deltas_routes_to_chronic_bucket.
Replacements: superposition round-trip / 3h-4h / chronic-4h / zero-half-life tests (`src/simulation/superposition.rs`),
`every_event_impact_field_maps_to_exactly_one_dimension` (`src/state/state_value_dimension.rs`),
`acquired_capability_before_declared_trauma_equals_pre_trauma_level` (`src/simulation/state_query.rs`).
`reverse_interpreted_event_does_not_reverse_ac` asserted the old rule that Q10 reverses on purpose.

### Counts

| bucket | rows |
|---|---|
| B1 | 0 |
| B2 | 3 |
| B3 | 0 |
| B4 | 0 |

B3 share 0% (stop rule not hit). No longitudinal assertion changed: all 33 baseline scenarios pass the same
assertions before and after (counts below).

### Baseline harness diff (Phase 0 harness, before vs after; effective values of every dimension at every recorded query)

Before = HEAD af588b0; after = this working tree. "fwd" = query after anchor, "bwd" = before anchor.

| scenario | queries | max fwd |Δ| | max bwd |Δ| | max at-anchor |Δ| | assertions passed (before -> after) |
|---|---|---|---|---|---|
| active_ecology_reciprocity_life_course | not captured |  |  |  |  |
| adolescent_exclusion_shaming | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(Aggression) | 0  | 0 | 3/3 -> 3/3 |
| adverse_childhood | 2q (2 fwd,0 bwd) | 2.24e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 5/5 -> 5/5 |
| caregiver_crisis_convergence_recovery | 3q (3 fwd,0 bwd) | 2.38e-07 q0 MentalHealth(SuicidalDesire) | 0  | 0 | 9/13 -> 9/13 |
| chronic_illness | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Needs(Fatigue) | 0  | 0 | 6/6 -> 6/6 |
| chronic_vs_intermittent_isolation | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Needs(Purpose) | 0  | 0 | 2/2 -> 2/2 |
| clinical_trust_domain_life_story | not captured |  |  |  |  |
| contextual_bounds_shape_emotional_expression_over_life | 8q (8 fwd,0 bwd) | 1.79e-07 q6 MentalHealth(ThwartedBelongingness) | 0  | 0 | 11/11 -> 11/11 |
| cult_formation | 75q (60 fwd,0 bwd) | 3.58e-07 q56 MentalHealth(ThwartedBelongingness) | 0  | 0 | 13/13 -> 13/13 |
| cultural_shift_caregiver_trust_life_course | 10q (8 fwd,2 bwd) | 0.00356 q3 SocialCognition(PerceivedReciprocalCaring) | 0.162 q0 Disposition(TrustorPropensity) | 0 | 6/6 -> 6/6 |
| emotion_membership_life_course | not captured |  |  |  |  |
| family_discord_withdrawal_hopelessness_life_course | 6q (6 fwd,0 bwd) | 1.19e-07 q1 SocialCognition(Loneliness) | 0  | 0 | 3/7 -> 3/7 |
| great_depression_cohort | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 5/5 -> 5/5 |
| immigrant_relocation | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 3/3 -> 3/3 |
| intergenerational_trauma | 24q (11 fwd,0 bwd) | 1.79e-07 q20 Disposition(Aggression) | 0  | 0 | 27/27 -> 27/27 |
| legal_charges | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Needs(Stress) | 0  | 0 | 3/3 -> 3/3 |
| life_course_trust_repair | 6q (6 fwd,0 bwd) | 1.49e-07 q2 Disposition(ImpulseControl) | 0  | 0 | 6/6 -> 6/6 |
| lifespan_trajectory | 2q (2 fwd,0 bwd) | 8.94e-08 q0 SocialCognition(PerceivedCompetence) | 0  | 0 | 9/9 -> 9/9 |
| long_term_incarceration | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 5/5 -> 5/5 |
| lord_of_the_flies | 18q (9 fwd,0 bwd) | 5.96e-08 q1 Disposition(Grievance) | 0  | 0 | 12/12 -> 12/12 |
| mega_confluence_city | not captured |  |  |  |  |
| mentorship_achievement | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(Empathy) | 0  | 0 | 4/4 -> 4/4 |
| paramedic_caregiver_convergence_arc | 3q (3 fwd,0 bwd) | 2.98e-07 q2 MentalHealth(Hopelessness) | 0  | 0 | 12/12 -> 12/12 |
| paramedic_caregiver_risk_stratification | 8q (8 fwd,0 bwd) | 2.38e-07 q3 MentalHealth(ThwartedBelongingness) | 0  | 0 | 20/20 -> 20/20 |
| post_war_prosperity | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 7/7 -> 7/7 |
| repeated_financial_strain | 2q (2 fwd,0 bwd) | 8.94e-08 q0 Disposition(ImpulseControl) | 0  | 0 | 3/3 -> 3/3 |
| secure_childhood_buffer | 2q (2 fwd,0 bwd) | 2.98e-08 q0 Mood(Arousal) | 0  | 0 | 1/1 -> 1/1 |
| shooter_pathway | 5q (4 fwd,0 bwd) | 2.98e-07 q4 Mood(Valence) | 0  | 0 | 11/11 -> 11/11 |
| stanford_prison | 16q (9 fwd,0 bwd) | 2.38e-07 q7 MentalHealth(ThwartedBelongingness) | 0  | 0 | 18/18 -> 18/18 |
| trust_amplifies_betrayal | 4q (4 fwd,0 bwd) | 0.0359 q0 MentalHealth(InterpersonalHopelessness) | 0  | 0 | 4/4 -> 4/4 |
| trustor_propensity_modulates_betrayal | 6q (6 fwd,0 bwd) | 1.19e-07 q2 Disposition(Empathy) | 0  | 0 | 2/2 -> 2/2 |
| vietnam_veteran_life_trajectory | 2q (2 fwd,0 bwd) | 5.96e-08 q0 Disposition(Reactance) | 0  | 0 | 6/6 -> 6/6 |
| ww2_combat_exposure | 4q (4 fwd,0 bwd) | 8.94e-08 q2 MentalHealth(ThwartedBelongingness) | 0  | 0 | 8/8 -> 8/8 |

**Max forward |Δ| = 0.0359** (`trust_amplifies_betrayal` q0 interpersonal hopelessness). Every other scenario's
forward |Δ| ≤ 3.6e-07 (float noise from the f64 superposition), except `cultural_shift_caregiver_trust_life_course`
(0.00356). Investigated: both are the only scenarios with sourced events declared *before* the anchor that the anchor
does not reflect (`trust_amplifies_betrayal`: 20 support events 2019 vs anchor 2020-03-06; `cultural_shift`: events
from 1998 vs anchor 2008). Under T1′ the betrayal's trust factor now reads the declared propensity, which includes those
pre-anchor events' trust effects; before, it read the full forward state, where the anchor's zero delta hid them.
Expected consequence of decision 3, not a decay bug (B2, trust-moderating-factors: "same rule before and after anchor").

**Max backward |Δ| = 0.162** (`cultural_shift_caregiver_trust_life_course` q0 trustor propensity) — the only
scenario with backward queries. Causes: permanent parts of declared events are now subtracted before them, chronic
deltas keep their own 4h half-life instead of being folded into acute, and year-scale buckets are held.

### Bench (`cargo bench --bench state_at_long_span`)

Phase 0 ~178 µs. After: ~190-198 µs median (3 runs: 335 [noisy first run], 198, 192 µs). First draft was ~760 µs
(O(n²) full mood projection per memory); fixed by stepping memory moods event to event and reading trust propensity
only for events with a known source relationship.

### Function-size refactor (coordinator follow-up, same day)

No behavior change: all 224 recorded queries in the 33 baseline scenarios have identical effective values,
alerts and ages, and the per-scenario summary table above is unchanged. No assertion numbers changed.
`relationship_formed_after_event_gives_no_trust_modulation` is unchanged in meaning (still passes `&|| 0.5`).


## Phase 3 (monthly segment grid: context, priming, PAD bounds, relationships, developmental) — 2026-12-09

### Changed assertions

| # | file:line | old | new | bucket | reason | driver / decision relied on |
|---|---|---|---|---|---|---|
| 1 | src/simulation/state_query.rs:2351 (`state_at_backward_with_events`) | Valence (6h) per-dim flag `Exact` | Dominance (12h) `Exact`; Valence `Approximate` | B2 | No context change is declared before the anchor, so before it valence (moved by context and priming) has an unknown history and is flagged. Dominance is untouched by context or priming and keeps the old "fast dim is exact" check. | plan Decision 4 / Q7 ("before S, context- and priming-touched dims are Approximate") |
| 2 | src/simulation/state_query.rs:2698 (`regression_without_trauma_is_exact` → `..._except_undeclared_context_dimensions`) | overall `is_exact()`, every per-dim flag `Exact` | every context- or priming-touched dim `Approximate`, overall `Approximate`; every other dim `Exact` | B2 | Same rule as row 1. Intent kept: nothing irreversible is declared, so every dimension context cannot touch is still exact. | Decision 4 / Q7 |
| 3 | tests/simulation/time/event_exactly_at_anchor_is_in_anchor_state.rs:56 (Stage 3) | Stress (12h) flag `Exact` one minute before the anchor | Dominance (12h) `Exact`; Stress `Approximate` | B2 | Stress is context-touched and the minute before the anchor is before S. Dominance keeps the "12h dim reverses exactly over a minute" check. | Decision 4 / Q7 |
| 4 | tests/longitudinal/cultural_shift_caregiver_trust_life_course.rs:85-86, helper :330 (assertion L131 unchanged) | childhood settings only in the anchor snapshot | settings also declared as dated `EnterMicrosystem` changes from age 4 (`declare_childhood_settings`) | B2 (setup, not assertion) | L131 (Amina caring perception > Nadia + 0.02, queried at 16, anchor at 18) failed after Phase 3: context no longer acts before the anchor unless declared. Declaring the childhood settings restores the narrative (engaged vs isolated upbringing) through the API made for it. | audit driver **context lump** (longitudinal-driver-audit.md row L130); Decision 4 |

Mechanical (no number change in meaning):
- `src/context/effects.rs` tests: `apply_context_effects`/`duration_scale` are gone. Tests call `apply_context_effects_test` (target + one relaxation over the old span). Cohort tests check `cohort_offset`. `duration_scales_cumulative_effects` → `longer_segment_moves_slow_dimension_closer_to_target`. `family_support_below_threshold` / `hostility_below_threshold` now check the target function.
- `src/memory/consolidation.rs` tests: `apply_memory_consolidation` is gone; `priming_sums_added_one_by_one_match_full_computation` replaces it.
- `src/processor/developmental.rs` tests pass `entity.context()` (context at event time).
- `src/context/chronosystem.rs` tests: `era_name: String` → `era: BirthEra` (`from_label` deleted).
- `src/simulation/state_query.rs`: tests for deleted `estimate_relationship_quality` and `merge_memory_layers` removed. `build_trust_context` tests call the free function.
- `superposition.rs`: `mood_after_each_event_after_anchor` test removed with the function (moods now come from the walk).

### Counts

| bucket | rows |
|---|---|
| B1 | 0 |
| B2 | 4 |
| B3 | 0 |
| B4 | 0 |

B3 share 0% (stop rule not hit). `make longitudinal-tests`: 20 passed (same as before). Baseline harness: no assertion changed outcome in any scenario (table). The 2 pre-existing failing scenarios are unchanged (caregiver_crisis 9/13, family_discord 3/7; neither is registered).

### Baseline harness diff (Phase 0 before vs Phase 3 after; effective values, every recorded query)

Before = HEAD 54c9aa2 (`baseline_before`); after = this working tree.

| scenario | max fwd |Δ| | max bwd |Δ| | max at-anchor |Δ| | assertions passed (before -> after) |
|---|---|---|---|---|
| active_ecology_reciprocity_life_course | not captured |
| adolescent_exclusion_shaming | 0.00485 q0 Mood(Valence) | 0 | 0 | 3/3 -> 3/3 |
| adverse_childhood | 2.24e-08 q0 Disposition(ImpulseControl) | 0 | 0 | 5/5 -> 5/5 |
| caregiver_crisis_convergence_recovery | 0.0495 q2 Mood(Valence) | 0 | 0 | 9/13 -> 9/13 |
| chronic_illness | 0.00442 q0 Mood(Valence) | 0 | 0 | 6/6 -> 6/6 |
| chronic_vs_intermittent_isolation | 0.00433 q0 Mood(Valence) | 0 | 0 | 2/2 -> 2/2 |
| clinical_trust_domain_life_story | not captured |
| contextual_bounds_shape_emotional_expression_over_life | 0.0305 q6 Mood(Valence) | 0 | 0 | 11/11 -> 11/11 |
| cult_formation | 0.24 q36 SocialCognition(Loneliness) | 0 | 0 | 13/13 -> 13/13 |
| cultural_shift_caregiver_trust_life_course | 0.238 q5 PersonCharacteristics(ExperienceDiversity) | 0.417 q1 Needs(Stress) | 0 | 6/6 -> 6/6 |
| emotion_membership_life_course | not captured |
| family_discord_withdrawal_hopelessness_life_course | 0.105 q0 SocialCognition(Loneliness) | 0 | 0 | 3/7 -> 3/7 |
| great_depression_cohort | 0.00338 q0 Mood(Valence) | 0 | 0 | 5/5 -> 5/5 |
| immigrant_relocation | 0.00124 q0 Mood(Valence) | 0 | 0 | 3/3 -> 3/3 |
| intergenerational_trauma | 0.3 q3 MentalHealth(ThwartedBelongingness) | 0 | 0 | 27/27 -> 27/27 |
| legal_charges | 0.00574 q0 Mood(Valence) | 0 | 0 | 3/3 -> 3/3 |
| life_course_trust_repair | 0.289 q2 SocialCognition(Loneliness) | 0 | 0 | 6/6 -> 6/6 |
| lifespan_trajectory | 0.0135 q0 Mood(Arousal) | 0 | 0 | 9/9 -> 9/9 |
| long_term_incarceration | 0.0048 q0 Mood(Valence) | 0 | 0 | 5/5 -> 5/5 |
| lord_of_the_flies | 5.96e-08 q1 Disposition(Grievance) | 0 | 0 | 12/12 -> 12/12 |
| mega_confluence_city | not captured |
| mentorship_achievement | 0.00335 q0 Mood(Valence) | 0 | 0 | 4/4 -> 4/4 |
| paramedic_caregiver_convergence_arc | 2.98e-07 q2 MentalHealth(Hopelessness) | 0 | 0 | 12/12 -> 12/12 |
| paramedic_caregiver_risk_stratification | 0.0389 q4 Mood(Arousal) | 0 | 0 | 20/20 -> 20/20 |
| post_war_prosperity | 0.00321 q0 Mood(Valence) | 0 | 0 | 7/7 -> 7/7 |
| repeated_financial_strain | 0.00698 q0 Mood(Valence) | 0 | 0 | 3/3 -> 3/3 |
| secure_childhood_buffer | 0.00153 q0 Mood(Valence) | 0 | 0 | 1/1 -> 1/1 |
| shooter_pathway | 0.036 q2 Needs(Stress) | 0 | 0 | 11/11 -> 11/11 |
| stanford_prison | 0.406 q9 SocialCognition(Loneliness) | 0 | 0 | 18/18 -> 18/18 |
| trust_amplifies_betrayal | 0.209 q1 SocialCognition(Loneliness) | 0 | 0 | 4/4 -> 4/4 |
| trustor_propensity_modulates_betrayal | 0.24 q4 SocialCognition(Loneliness) | 0 | 0 | 2/2 -> 2/2 |
| vietnam_veteran_life_trajectory | 0.000876 q1 Mood(Valence) | 0 | 0 | 6/6 -> 6/6 |
| ww2_combat_exposure | 8.94e-08 q2 MentalHealth(ThwartedBelongingness) | 0 | 0 | 8/8 -> 8/8 |

Largest moves come from the context lump turning into relaxed terms (loneliness, TB: stanford_prison 0.406, intergenerational_trauma 0.30, life_course_trust_repair 0.29, cult_formation 0.24, trustor_propensity_modulates_betrayal 0.24) and from no context before the anchor (cultural_shift backward 0.417 stress). Small valence/arousal moves (≤ 0.05) everywhere else come from priming now relaxing per segment from the declared mood.

### Grid error (monthly vs 1-day reference, every recorded query, max |Δ| over all StatePaths)

Harness: `examples/baseline_snapshot` now records `grid_check` per query and prints a table (`behaviorsim_rs::diagnostics::{state_at_on_grid, gate_flips}`).

- 26 of 29 captured scenarios: 0 error at every query (or ≤ 1.9e-5: cult_formation 1.88e-5).
- family_discord_withdrawal_hopelessness_life_course: 2.3e-6 (6/6 queries have withdrawal-gate flips; same flip times on both grids).
- contextual_bounds_shape_emotional_expression_over_life: 0 (8/8 queries have reciprocity/withdrawal/microsystem flips; 65 monthly vs 67 daily flips listed).
- cultural_shift_caregiver_trust_life_course: first 1.0e-2 (miss), now **9.7e-4** after a coordinator follow-up. The error had two causes, neither a gate flip: the turning-point boost (180-day exponential, `chronosystem.rs:633`) on CuriosityTendency / ExperienceDiversity, and the cultural-shift linear ramp (1825 days, `macrosystem.rs`) on Purpose. Fix: declared-input cuts. After each turning point, 122 cuts: first gap 2 days, gap doubles every 180 days, stop at 28 days (~day 689). Along each cultural shift, 93 cuts (every 20 days across the ramp, plus its end). Fewest tried that pass: (TP 2 d, shift 20 d) → 9.7e-4; (2.5, 20) → 1.2e-3; (3, 14) → 1.3e-3; (2, 25) → 1.6e-3. Margin is thin.
- First full run (before the settle cuts below) had 4 non-flip misses up to 2.4e-2, all Mood(Valence), 1-7 days after events: the priming target froze at the post-event mood until the next month start. Fixed with mood settle cuts (deviation, see learnings).

### Bench (`cargo bench --bench state_at_long_span`)

Phase 0 ~178 µs; limit 2× ≈ 360 µs. Final: 291-310 µs median (5 runs, machine load ~5.9; the bench has no turning points or shifts). Without settle cuts ~250 µs. Settle cuts cost ~100 ns per cut; cut by stepping the age clock per gap and one calendar diff per gap (was 4).

### Phase 3 sign-off notes applied (phase3-signoffs.md) — 2026-12-09

- Cultural-shift cut gap 20 → 14 days (132 cuts per shift) for headroom. Grid harness: cultural_shift 8.9e-4 (was 9.7e-4); every other scenario unchanged (max 1.9e-5). No assertion outcome changed.
- Labelled model choices (no behavior change): `CONTEXT_TARGET_MONTHS` (12x, old 12-month cap, no theory source), `relationship_quality_with` (placeholder, no source), `cohort_effect_weight` 1.0/0.8. Its doc had said 0.5; corrected to 0.8.
- New tests: `era_change_moves_cohort_traits_by_at_most_twenty_percent` (effects.rs), `event_weighting_trust_propensity_ignores_strong_distrust_context` (state_query.rs, band 0.05; T1′ makes the expected deviation 0; the same test shows the full-state propensity moves by more than 0.05 under corruption 1.0 + institutional trust 0).
- Doc lines: mid-segment state changes reach the context gates only at the next segment start (`Walk::retarget`); an undeclared low anchor mood does not prime (`Walk::retarget_priming`, owner Q6).
- No ledger rows added (no assertion changed). make test 2165 passed, longitudinal 20 passed, lint clean, coverage 100% x4. Bench 297-321 µs median.


## Phase 4a (HEXACO at event time, shift tally, baseline at t, memories both sides, result → entity) — 2026-12-09

### Changed assertions

| # | file:line | old | new | bucket | reason | decision relied on |
|---|---|---|---|---|---|---|
| 1 | src/simulation/state_query.rs:1746 (`forward_query_ignores_events_before_anchor`) | valence at anchor+3 months equal with/without a breakup declared 5 months before the anchor | loneliness equal (valence not compared) | B2 (plan-mandated; expert sign-off pending) | The breakup now leaves a memory (`mem_<id>`) that primes valence after the anchor (-0.079 vs 0.0). The test's intent (the anchor already holds the breakup's deltas; they are not applied twice) is kept on a dimension priming cannot touch. | Phase 4a work item "every declared event ≤ t produces its memory regardless of anchor side" + decision 2 (priming from memories formed ≤ segment start) |
| 2 | src/simulation/superposition.rs:970 (`exact_quality_by_dimension_lists_every_public_stored_path` → `..._and_trait`) | map size 30 | 36 | mechanical | Quality map now holds the 6 HEXACO traits (decision 5: undone traits are `Approximate`). | decision 5 |

### B3 — not changed, escalated

| file:line | assertion | before → after | cause (measured) |
|---|---|---|---|
| tests/longitudinal/trust_amplifies_betrayal.rs:155 | Sarah's valence 6 months after betrayal < Emma's | pass → **fail** (Sarah -0.0746 vs Emma -0.1995) | Sarah's 20 emotional-support events from Rachel are declared **before** the anchor. They now form memories that prime Sarah's mood positively after the anchor; Emma has none. Experiment: forming the memories but not letting pre-anchor ones prime makes the test pass again (verified, then reverted). Same mechanism already existed for post-anchor events since Phase 3. Question for owner/experts: should fond memories of a person keep priming positive mood after that person betrays you? Options: (a) keep model, change the scenario (give Emma a comparable support history); (b) pre-anchor event memories exist but do not prime; (c) model memory re-valuing after betrayal. |

Mechanical (API, no number change in meaning):
- `EntityQueryHandle::memories_at` removed. Its 4 unit tests now read `state_at(t).memories()` (`memories_empty_for_new_entity`, `memories_filtered_by_age_at_query`, `memories_kept_forward_in_time`, `memories_empty_before_birth`); `memories_at_returns_empty_for_nonexistent_entity` deleted (no handle exists for an unknown entity via the public API). `tests/simulation/invariants/independently_built_simulations_serialize_identically.rs`: memories are now inside the `ComputedState` JSON; added `mem_<event_id>` checks.
- `collect_base_shift_records`, `apply_base_shifts_to_state`, `FormativeShiftTally`, `duration_since_base_shift_origin` moved/replaced by `src/simulation/personality_timeline.rs`. Removed state_query tests (15): collect_base_shifts_{empty_for_backward_query, forward_query_with_events, event_after_query_timestamp_skipped, event_before_birth_date_age_zero, entity_without_birth_date_uses_anchor_age, event_before_1970_reference, tiny_shift_rounds_to_zero, positive_cumulative_tracking, multiple_positive_shifts_diminishing}, apply_base_shifts_{empty_records_returns_unchanged, updates_all_traits, each_hexaco_trait, empty_returns_unchanged, query_before_1970}, severe_base_shift_is_still_settling_one_month_after_event. Same scenarios re-tested in `personality_timeline.rs` tests (event after query, before birth, no birth date, before 1970, tiny shift dropped, diminishing, severe settling, every trait read/write). The "backward query gets no shifts" test is replaced by the undo tests (decision 5 reverses that rule).

### Counts

| bucket | rows |
|---|---|
| B1 | 0 |
| B2 | 1 |
| B3 | 1 (not changed; failing) |
| B4 | 0 |
| mechanical | 1 |

B3 share of output-driven rows: 1 of 2 = 50% (stop rule is > 50%: not hit, but at the line).

### Baseline harness diff (pre-4a HEAD 8ce8481 → after 4a; effective values, every recorded query)

All moves come from pre-anchor declared events now forming memories that prime mood (no longitudinal scenario declares formative events, so event-time HEXACO moves nothing there). Scenarios with 0 pre-anchor events: 0 difference. At-anchor queries: 0 difference everywhere.

| scenario | pre-anchor events | max fwd |Δ| | max bwd |Δ| | assertions (before → after) |
|---|---|---|---|---|
| trust_amplifies_betrayal | 20 | 0.181 Mood(Arousal) | 0 | 4/4 → **3/4** (L155, B3) |
| great_depression_cohort | 10 | 0.152 Mood(Arousal) | 0 | 5/5 → 5/5 |
| long_term_incarceration | 7 | 0.118 Mood(Arousal) | 0 | 5/5 → 5/5 |
| contextual_bounds_shape_emotional_expression_over_life | 10 | 0.0891 Mood(Arousal) | 0 | 11/11 → 11/11 |
| paramedic_caregiver_risk_stratification | 16 | 0.0856 Mood(Arousal) | 0 | 20/20 → 20/20 |
| intergenerational_trauma | 9 | 0.0512 Mood(Arousal) | 0 | 27/27 → 27/27 |
| post_war_prosperity | 3 | 0.0452 Mood(Arousal) | 0 | 7/7 → 7/7 |
| mentorship_achievement | 3 | 0.0436 Mood(Arousal) | 0 | 4/4 → 4/4 |
| cultural_shift_caregiver_trust_life_course | 6 | 0.0423 Mood(Arousal) | 0.0423 Mood(Arousal) | 6/6 → 6/6 |
| shooter_pathway | 12 | 0.0422 Mood(Arousal) | 0 | 11/11 → 11/11 |
| family_discord_withdrawal_hopelessness_life_course | 10 | 0.0411 Mood(Valence) | 0 | 3/7 → 3/7 |
| chronic_vs_intermittent_isolation | 3 | 0.0365 Mood(Arousal) | 0 | 2/2 → 2/2 |
| stanford_prison | 11 | 0.0302 Mood(Arousal) | 0 | 18/18 → 18/18 |
| lifespan_trajectory | 28 | 0.00871 Mood(Arousal) | 0 | 9/9 → 9/9 |
| caregiver_crisis_convergence_recovery | 6 | 0.00332 Mood(Valence) | 0 | 9/13 → 9/13 |
| paramedic_caregiver_convergence_arc | 7 | 0 | 0 | 12/12 → 12/12 |
| all other 13 captured scenarios | 0 | 0 | 0 | unchanged |

### Bench

`cargo bench --bench state_at_long_span`: 308 µs median after 4a (limit 360).

## Phase 4b (species time scale in all decay) — 2026-12-09

- Baseline harness, after 4a → after 4b: **0 queries with any byte difference** in stored components, effective values or alerts across all 29 captured scenarios (all human). No longitudinal scenario uses an animal.
- No existing assertion changed. No test before 4b queried `state_at` for an animal.
- Mechanical: `EntityModelConfig::{time_scale, with_time_scale, set_time_scale}` deleted with their 3 tests (`human_default_has_time_scale_one`, `with_time_scale_works`, `time_scale_has_minimum`); `mutators_work` and `IndividualState` `config_mutable` lost/changed the time-scale lines. `apply_salience_decay(_all)` takes `&Species` (tests pass `Species::Dog`, 80/12 = 6.667, where they passed 6.7; same assertions). `IndividualState::apply_decay` takes `&Species` (tests pass `Species::Human`).
- Animal outputs change by design (decay now 80/lifespan faster); new tests pin it (dog halves at h / time_scale, human at h).
- Bench: 306-307 µs median (3 runs; one noisy 373 µs first run).

## Phase 4a follow-up: betrayal sours memories of the betrayer (owner chose option c) — 2026-12-09

Rule: `ExperienceBetrayalTrust` from source X at t_b multiplies the priming pull of every memory formed before t_b that
has X as a participant by m(t) = 1 − (1+λ)·s·(1 − 2^(−(t−t_b)/H)); λ = `BETRAYAL_OVERSHOOT` = 0.5, H =
`BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS` = 30 (both model-choice, src/memory/consolidation.rs); s = severity ×
`confidence_violated` (1.0 when the payload has none). Elapsed time is on the species clock. Betrayal is a
declared-input cut with fading settle cuts (first gap 2 days, doubling per half-life, to 28 days).

### Changed assertions

None. No assertion in any test file was edited for this rule.

### B3 row update — tests/longitudinal/trust_amplifies_betrayal.rs:155

**Still failing. Not resolved.** Sarah -0.148 vs Emma -0.1995 (was -0.0746 before souring). Souring roughly doubles
Sarah's drop but does not pass Emma. Measured cause: `PrimingSums::deltas_with_weights` divides the weighted pull by
`memory_count`. Sarah has 21 memories (20 support + the betrayal), so the betrayal memory and the soured support
memories are averaged over 21; Emma's single betrayal memory is not diluted. Assertion left as is (B3). Owner/expert
decision needed: count normalization, the size of λ, or the scenario.

### B2 row recheck — `forward_query_ignores_events_before_anchor`

Still needed. The scenario's breakup (`EndRelationshipRomantic`) has no source and is not a betrayal, so souring does
not apply; the pre-anchor memory still primes valence after the anchor.

### Baseline harness (after 4a → after souring)

Only betrayal scenarios moved: trust_amplifies_betrayal 0.0749 (valence), life_course_trust_repair 0.0247,
trustor_propensity_modulates_betrayal 0.0199, cult_formation 0.0106. No assertion outcome changed. Harness: 7 scenarios
not completed cleanly vs 6 at HEAD; the extra one is trust_amplifies_betrayal (the B3 row).

### Grid error (monthly vs 1-day)

Max 8.858e-4 (cultural_shift_caregiver_trust_life_course, unchanged); cult_formation 1.808e-4; trust_amplifies_betrayal
2.573e-5. All ≤ 1e-3.

### Bench

Median 316–318 µs (3 runs) after a fast path (no souring → no weight Vec) and a lazy weight iterator. ≤ 360 µs.

### Coverage

100% lines 34417, functions 3950, regions 56014, branches 962 (nextest --no-fail-fast; 2185/2186 pass, the 1 is B3).

## Priming: summed strength with tanh saturation instead of averaging (owner chose "stop averaging") — 2026-12-09

Rule (src/memory/consolidation.rs `saturated_valence_pull`, model choice): valence priming =
0.2 × tanh(Σ pull / 0.2), where each memory's pull = valence × salience × mood congruence × 0.1 (unchanged). Was
Σ pull / memory count, clamped to ±0.2. Why tanh: slope 1 at zero (one memory primes as before), bounded by the cap
for any number of memories, smooth (no kink for the grid), odd (both signs saturate alike). Arousal priming unchanged
(it was already a capped sum). Betrayal souring unchanged (applies to each memory's pull before the sum).

### Changed assertions

None edited. New unit tests: saturation stays inside the cap, neutral memories do not dilute a strong one, a single
small pull is nearly unchanged.

### Outcome changes

| Test | Before → after | Class |
|---|---|---|
| tests/longitudinal/trust_amplifies_betrayal.rs:155 | fail → **pass** (no edit) | earlier B3 row **resolved** |

No other assertion changed outcome. No B3 list.

### Baseline harness (after souring → after this change; max forward |Δ| per scenario; backward and at-anchor 0 everywhere)

| Scenario | max fwd |Δ| | where | checks |
|---|---|---|---|
| adolescent_exclusion_shaming | 0.0931 | q0 valence | 3/3 → 3/3 |
| adverse_childhood | 0 | | 5/5 → 5/5 |
| caregiver_crisis_convergence_recovery | 0.163 | q2 valence | 9/13 → 9/13 (pre-existing) |
| chronic_illness | 0.116 | q0 valence | 6/6 → 6/6 |
| chronic_vs_intermittent_isolation | 0.102 | q0 valence | 2/2 → 2/2 |
| contextual_bounds_shape_emotional_expression_over_life | 0.163 | q6 valence | 11/11 → 11/11 |
| cult_formation | 0.146 | q54 valence | 13/13 → 13/13 |
| cultural_shift_caregiver_trust_life_course | 0 | | 6/6 → 6/6 |
| family_discord_withdrawal_hopelessness_life_course | 0.182 | q5 valence | 3/7 → 3/7 (pre-existing) |
| great_depression_cohort | 0.136 | q0 valence | 5/5 → 5/5 |
| immigrant_relocation | 0.122 | q0 valence | 3/3 → 3/3 |
| intergenerational_trauma | 0.111 | q11 valence | 27/27 → 27/27 |
| legal_charges | 0.0971 | q0 valence | 3/3 → 3/3 |
| life_course_trust_repair | 0.0585 | q4 valence | 6/6 → 6/6 |
| lifespan_trajectory | 0 | | 9/9 → 9/9 |
| long_term_incarceration | 0.119 | q0 valence | 5/5 → 5/5 |
| lord_of_the_flies | 0 | | 12/12 → 12/12 |
| mentorship_achievement | 0.13 | q0 valence | 4/4 → 4/4 |
| paramedic_caregiver_convergence_arc | 0 | | 12/12 → 12/12 |
| paramedic_caregiver_risk_stratification | 0.175 | q0 valence | 20/20 → 20/20 |
| post_war_prosperity | 0.129 | q0 valence | 7/7 → 7/7 |
| repeated_financial_strain | 0.0865 | q0 valence | 3/3 → 3/3 |
| secure_childhood_buffer | 0.14 | q0 valence | 1/1 → 1/1 |
| shooter_pathway | 0.165 | q2 valence | 11/11 → 11/11 |
| stanford_prison | 0.114 | q8 valence | 18/18 → 18/18 |
| trust_amplifies_betrayal | 0.173 | q0 valence | 3/4 → **4/4** |
| trustor_propensity_modulates_betrayal | 0.128 | q0 valence | 2/2 → 2/2 |
| vietnam_veteran_life_trajectory | 0.138 | q1 valence | 6/6 → 6/6 |
| ww2_combat_exposure | 0 | | 8/8 → 8/8 |

4 scenarios not captured (do not compile; pre-existing). Harness "not completed cleanly": 6 (back to the HEAD count).

### Grid error (monthly vs 1-day)

Max 8.858e-4 (cultural_shift, unchanged); cult_formation 8.807e-4 (was 1.808e-4); trustor_propensity 5.823e-5. ≤ 1e-3.

### Coverage

`make tests`: 2189/2189 pass; 100% lines 34439, functions 3954, regions 56052, branches 960.

### Bench — not confirmed

The machine was under heavy load from other programs (dotnet, Blender; load average 30–106), so absolute numbers are
unusable (360–445 µs). Back-to-back A/B under the same load: clamp 365.7 / 360.2 µs vs tanh 372.0 / 370.8 µs, so tanh
costs about 6–10 µs (~2–3%). Last clean run before this change: 316–318 µs. Re-run on an idle machine to confirm ≤ 360.

## Phase 4 review fixes — 2026-12-09

### 1. Decay methods off the public API (api-surface-review, BLOCKING)

Making `IndividualState::apply_decay`, `MemoryEntry::apply_salience_decay` and `MemoryLayers::apply_salience_decay_all`
`pub(crate)` fails `make lint`: nothing in the crate calls them outside their own tests (`state_at` decays through
superposition), so clippy reports dead code. They were **deleted** instead, with `species_elapsed_duration`. Deviation
from the review's literal ask; same effect on the public API.

| Test | Action | Class |
|---|---|---|
| tests/integration/state/individual_state.rs `individual_state_applies_decay_to_all_components` | removed (only covered the deleted public call path) | mechanical |
| tests/integration/state/individual_state.rs `individual_state_builder_pattern_composes_components` | moved to src/state/individual_state.rs unit tests, same assertions | mechanical |
| tests/integration/types/state_value_decay.rs `state_value_decay_is_species_agnostic` | moved to src/state/state_value.rs unit tests, same assertions | mechanical |
| src/state/individual_state.rs `apply_decay_affects_all_decaying_components`, `apply_decay_does_not_affect_acquired_capability`, `recent_moral_violation_flag_decays_over_a_day`, `apply_decay_runs_on_the_species_clock` | removed with the method | mechanical |
| src/memory/memory_entry.rs `apply_salience_decay_halves_at_half_life`, `_respects_time_scale`, `_clamps_to_zero`, `_zero_duration_no_change` | removed with the method | mechanical |
| src/memory/layers.rs `apply_salience_decay_all_affects_non_legacy_layers`, `_respects_time_scale`, `_on_empty_layers_does_nothing` | removed with the method | mechanical |

api.md rows for `state.apply_decay` and `layers.apply_salience_decay_all` deleted.

### 2. `Entity::set_personality_shift_tally` → `pub(crate)`; api.md "reset" row deleted; docs say reset = build a new entity.

### 3. Species-scaled half-life in the hold and quality rules (temporal expert)

Year-scale hold (≥ 365 days) and overall-quality threshold (≥ 1 day) now compare half-life ÷ species time scale
(`SpeciesClock::real_time_for`). New unit tests: a dog's 1-year-unscaled bucket is not held (backward factor 2 after one
half-life, not 1; exact, not Approximate); a 2-day half-life counts toward overall quality for a human, not a dog.
Harness diff vs before these fixes: 0 on every scenario (humans unchanged). Grid error max 8.858e-4.

### 4. Long mixed life pins priming (affect expert) — reported, not tuned

New test tests/integration/memory/long_mixed_life_does_not_pin_priming.rs **fails**: one good and one bad event a year,
age 25→65, severity 0.7. Priming = -0.2000 at 1995, 2005, 2015 and 2025 (20/40/60/80 memories); with a neutral mood
-0.1957 at 1995, then -0.2000. Measured cause: bad-event memories pull harder than good ones (tags all negative,
salience 0.85–0.96 vs 0.75, and the mood snapshots of later good events are negative too), and memory salience never
fades in `state_at`, so the net pull grows by about 0.04 a year and saturates within about 10 years. The query mood is
-0.792 at every decade. Left failing for the owner/experts. Options: fade salience with age in `state_at`; weight by
recency; a larger saturation scale.

### 5. Doc labels

Default shift tally 0 = "no prior shifts" (api.md, `Entity::personality_shift_tally`, `EntityBuilder::personality_shift_tally`).
80 / lifespan species scale labelled a model choice (api.md, `Species::time_scale`).

### Checks

`make lint` pass. All tests: 2179/2180 (the 1 is item 4). `make longitudinal-tests` 20/20. Coverage 100% lines 34417,
functions 3945, regions 55999, branches 960 (nextest --no-fail-fast; `make tests` aborts on the item-4 failure).

## Memories fade with age in priming (owner chose "memories fade with age") — 2026-12-09

Rule: inside `state_at`, each memory's priming pull (valence and arousal) uses its salience faded from formation to the
segment time: `salience × 0.5^(days / DEFAULT_SALIENCE_HALF_LIFE_DAYS)`, days on the species clock. This is the crate's
existing rule and constant (deleted `MemoryEntry::apply_salience_decay`, `retrieval.rs` constant 30 days), with
Legacy-layer memories (salience ≥ 0.7) never fading, as the deleted `apply_salience_decay_all` did. One change: days are
continuous, not whole days, so the target has no daily steps. Souring multiplies the faded contribution. The target is a
pure function of declared inputs and the segment time (each memory keeps its formation time; no running cursor).
New cuts: after each declared event whose memory fades, first gap 1 day, doubling every 30 days (species clock), to 28
days (`memory_fade_cuts`). With a 2-day first gap trustor_propensity's grid error was 1.19e-3; with cuts after every
event (not only fading ones) the bench doubled.

### Outcome changes

None. No assertion edited. `make longitudinal-tests` 20/20.

### `long_mixed_life_does_not_pin_priming` — still fails (not edited)

Two reasons, both measured:
1. All its memories are Legacy (salience 0.75–0.96), so under the existing rule none fade.
2. The test reads `compute_priming_deltas(state.memories(), mood)`, which has no time and uses stored salience; it does
   not see the walk's faded priming. Even with fading memories it would read the unfaded sum.
The existing rule cannot fix this scenario: high-salience memories (Legacy) never fade. That needs an owner decision
(let Legacy fade slowly, or test the priming `state_at` applies).

### Baseline harness (before review fixes → after fading; max forward |Δ|, scenarios that moved)

| Scenario | max fwd | where | checks |
|---|---|---|---|
| caregiver_crisis_convergence_recovery | 1.49e-6 | q2 valence | 9/13 → 9/13 (pre-existing) |
| chronic_vs_intermittent_isolation | 0.0332 | q1 valence | 2/2 → 2/2 |
| contextual_bounds_shape_emotional_expression_over_life | 1.19e-7 | q6 valence | 11/11 → 11/11 |
| cultural_shift_caregiver_trust_life_course | 0.0398 (bwd 0.0262) | q2 arousal | 6/6 → 6/6 |
| family_discord_withdrawal_hopelessness_life_course | 0.0104 | q1 valence | 3/7 → 3/7 (pre-existing) |
| great_depression_cohort | 0.0051 | q0 arousal | 5/5 → 5/5 |
| immigrant_relocation | 0.0339 | q0 valence | 3/3 → 3/3 |
| life_course_trust_repair | 0.027 | q2 arousal | 6/6 → 6/6 |
| paramedic_caregiver_risk_stratification | 0.0206 | q0 arousal | 20/20 → 20/20 |
| shooter_pathway | 0.0782 | q2 arousal | 11/11 → 11/11 |
| stanford_prison | 0.00755 | q8 valence | 18/18 → 18/18 |
| trustor_propensity_modulates_betrayal | 0.133 | q2 valence | 2/2 → 2/2 |
| vietnam_veteran_life_trajectory | 0.0536 | q1 arousal | 6/6 → 6/6 |

All other scenarios 0.

### Grid error, coverage, bench

Grid max 8.858e-4 (cultural_shift); trustor_propensity below it. Coverage 100% (lines 34524, functions 3961, regions
56211, branches 962; 2181/2182 pass, the 1 is the test above). Bench under heavy outside load (load avg ~55): 447 µs,
about the same as the pre-fading run under similar load; not a clean number.

## Long-mixed-life test rewritten to measure `state_at`'s priming — 2026-12-09

| Test | Change | Class |
|---|---|---|
| tests/integration/memory/long_mixed_life_does_not_pin_priming.rs | deleted; replaced by `simulation::segment_walk::tests::long_mixed_life_does_not_pin_priming` (same scenario, same intent: priming below 0.9 × 0.2 at each decade) | **B1**: the old test read `compute_priming_deltas`, a path `state_at` does not use. The new one reads the walk's priming target (last segment of `segment_trace`) at each decade. |

Result: **still fails, still pinned.** Walk priming target (valence): 1995 -0.19995, 2005 -0.2, 2015 -0.2, 2025 -0.2.
Cause: every memory in the scenario has salience 0.75–0.96, so all are Legacy and never fade. The Legacy rule was not
changed (owner decision).

## Fading affect bias for Legacy memories (owner chose it) — 2026-12-09

Rule: a Legacy memory keeps its salience (retrieval unchanged) but its priming mood pull (valence weight and arousal
pull) is multiplied by `0.5^(days / H)`, days on the species clock from formation; H =
`LEGACY_NEGATIVE_PULL_HALF_LIFE_DAYS` = 730 (2 years) when the memory's valence is negative,
`LEGACY_POSITIVE_PULL_HALF_LIFE_DAYS` = 1825 (5 years) otherwise. Both model choice (judgment); source Walker &
Skowronski fading affect bias research (secondhand). Other layers keep the salience fade (30 days).

Grid change: priming fades and souring are now read at each segment's **end**, not its start. Priming relaxes at the
mood half-life (6 hours), so it tracks its target; reading at the start lagged the slow Legacy drift by a month (grid
error 3.04e-3 shooter_pathway, 2.96e-3 family_discord). Midpoint gave 1.62e-3; end gives 2.09e-4 / 2.44e-4. No new
cuts.

### Outcome changes

None. No assertion edited. `make longitudinal-tests` 20/20.

### `long_mixed_life_does_not_pin_priming` (not edited) — still fails, no longer pinned at the cap

Walk priming target (valence): 1995 -0.148, 2005 -0.186, 2015 -0.184, 2025 -0.190. The test's bar is |v| < 0.18.
(Was -0.19995 / -0.2 / -0.2 / -0.2.) Measured context: the person's declared mood is about -0.79 throughout, so mood
congruence boosts negative memories ×1.4 and cuts positive ones ×0.76, and several "good" memories have no positive tag
and a negative mood snapshot. Constants were not tuned to pass.

### Baseline harness (salience fading → fading affect bias; max forward |Δ|)

| Scenario | max fwd |Δ| | where | checks |
|---|---|---|---|
| adolescent_exclusion_shaming | 0.198 | q0 valence | 3/3 → 3/3 |
| adverse_childhood | 0 | | 5/5 → 5/5 |
| caregiver_crisis_convergence_recovery | 0.214 | q2 valence | 9/13 → 9/13 (pre-existing) |
| chronic_illness | 0.162 | q0 valence | 6/6 → 6/6 |
| chronic_vs_intermittent_isolation | 0.191 | q0 valence | 2/2 → 2/2 |
| contextual_bounds_shape_emotional_expression_over_life | 0.259 | q4 valence | 11/11 → 11/11 |
| cult_formation | 0.0479 | q57 arousal | 13/13 → 13/13 |
| cultural_shift_caregiver_trust_life_course | 0.0268 (bwd 0.00209) | q4 arousal | 6/6 → 6/6 |
| family_discord_withdrawal_hopelessness_life_course | 0.166 | q3 valence | 3/7 → 3/7 (pre-existing) |
| great_depression_cohort | 0.192 | q0 arousal | 5/5 → 5/5 |
| immigrant_relocation | 0.173 | q0 valence | 3/3 → 3/3 |
| intergenerational_trauma | 0.2 | q19 valence | 27/27 → 27/27 |
| legal_charges | 0.193 | q0 valence | 3/3 → 3/3 |
| life_course_trust_repair | 0.173 | q4 arousal | 6/6 → 6/6 |
| lifespan_trajectory | 0.196 | q0 arousal | 9/9 → 9/9 |
| long_term_incarceration | 0.2 | q0 valence | 5/5 → 5/5 |
| lord_of_the_flies | 0 | | 12/12 → 12/12 |
| mentorship_achievement | 0.184 | q0 valence | 4/4 → 4/4 |
| paramedic_caregiver_convergence_arc | 0 | | 12/12 → 12/12 |
| paramedic_caregiver_risk_stratification | 0.162 | q7 arousal | 20/20 → 20/20 |
| post_war_prosperity | 0.188 | q0 valence | 7/7 → 7/7 |
| repeated_financial_strain | 0.2 | q0 valence | 3/3 → 3/3 |
| secure_childhood_buffer | 0.173 | q0 valence | 1/1 → 1/1 |
| shooter_pathway | 0.102 | q2 valence | 11/11 → 11/11 |
| stanford_prison | 0.000849 | q10 arousal | 18/18 → 18/18 |
| trust_amplifies_betrayal | 0.0419 | q3 valence | 4/4 → 4/4 |
| trustor_propensity_modulates_betrayal | 0.0627 | q4 valence | 2/2 → 2/2 |
| vietnam_veteran_life_trajectory | 0.131 | q1 valence | 6/6 → 6/6 |
| ww2_combat_exposure | 0.0709 | q2 arousal | 8/8 → 8/8 |

### Grid error, coverage

Grid max 8.858e-4 (cultural_shift, unchanged). Coverage: lines 34626/34627, regions 56368/56369; the 1 uncovered line
is the end of the failing test (`long_mixed_life_does_not_pin_priming`, unreachable after its assert panics).
Functions and branches 100%. 2182/2183 tests pass.

## Long-mixed-life: why mood sat at -0.79 (diagnosis) and scenario fix — 2026-12-09

Breakdown of valence at each decade, old scenario (temporary diagnostic, removed):

| Decade | base (incl. permanent shifts) | chronic | acute events | context | priming | effective |
|---|---|---|---|---|---|---|
| 1985 (anchor) | 0.000 | 0 | 0 | 0 | 0 | 0.000 |
| 1995 | -0.601 | 0 | -0.0004 | 0 | -0.148 | -0.749 |
| 2005 | -1.000 | 0 | 0 | 0 | -0.186 | -0.792 (clamped) |
| 2015 | -1.345 | 0 | 0 | 0 | -0.184 | -0.792 (clamped) |
| 2025 | -1.552 | 0 | 0 | 0 | -0.190 | -0.792 (clamped) |

Cause: permanent base shifts. The story was not balanced (src/event/types/*.rs):

| Event (old test) | valence | chronic valence | valence permanence |
|---|---|---|---|
| AchieveGoalMajor | +0.65 | no | 0.10 |
| ReceiveSupportEmotional | +0.42 | no | 0.08 |
| ExperienceInclusionPeer | +0.35 | no | 0.06 |
| ReceiveSupportPractical | +0.28 | no | 0.04 |
| LosePersonDeath | -0.85 | yes | 0.25 |
| ExperienceRejectionPeer | -0.38 | no | 0.06 |
| FailGoalMajor | -0.65 | yes | 0.08 |
| ExperienceStrainFinancial | -0.55 | yes | 0.12 |

Permanent valence per 4-year cycle: good +0.131, bad -0.353 (×0.7 severity → net -0.156 a cycle; measured
base drift -1.55 over 10 cycles matches). Case (a): test premise.

| Test | Change | Class |
|---|---|---|
| `segment_walk::tests::long_mixed_life_does_not_pin_priming` | scenario now one ExperienceInclusionPeer (+0.35, non-chronic, permanence 0.06, severity 0.7) each March and one ExperienceRejectionPeer (-0.38, non-chronic, permanence 0.06, severity 0.7 × 0.35/0.38 ≈ 0.645) each September; assertion unchanged | **B1** (test premise: unbalanced events) |

Balanced scenario breakdown: base 0.002 / 0.004 / 0.005 / 0.007; chronic, acute events and context 0; priming
+0.137 / +0.174 / +0.179 / +0.179; effective +0.139 / +0.177 / +0.184 / +0.186 (1995/2005/2015/2025).
Test **passes**, but by a thin margin (0.179 vs bar 0.18). Priming leans positive because negative Legacy pull fades
faster (fading affect bias).

Checks: `make lint` pass; `make test` 2183/2183; `make longitudinal-tests` 20/20; `make tests` 100% on all four
metrics (lines 34627, functions 3970, regions 56371, branches 964). Grid max 8.858e-4.

## Final review fixes — 2026-12-09

### 1. Remaining public decay methods deleted (they ran on real time, not the species clock)

`apply_decay(elapsed)` was public on `StateValue`, `Mood`, `Needs`, `Disposition`, `PersonCharacteristics`,
`MentalHealth`, `SocialCognition`, `AttachmentStyle`, `Relationship`, `SharedDimensions`, `DirectionalDimensions`,
`PerceivedRisk` and `TrustworthinessFactors`. Nothing in the crate called any of them outside their own unit tests
(`state_at` decays through superposition), so `pub(crate)` would fail `make lint` with dead code. All 13 were
**deleted**, as `IndividualState::apply_decay` was. No test in `tests/` called them. `SharedDimensions::apply_decay`
also held the only "history slows decay" rule; it never ran inside `state_at`, so no output changes. api.md listed
none of them; the `src/lib.rs` crate doc no longer names `apply_decay()`.

| Test | Action | Class |
|---|---|---|
| src/state/state_value.rs `chronic_delta_decays_slower_than_acute`, `decay_halves_delta_after_half_life`, `decay_quarter_after_two_half_lives`, `decay_with_zero_elapsed`, `decay_with_zero_half_life`, `no_decay_value_never_decays`, `state_value_decay_is_species_agnostic` | removed with the method | mechanical |
| src/state/mood.rs `valence_delta_decays_toward_zero`, `arousal_delta_decays_toward_zero`, `dominance_delta_decays_toward_zero`, `decay_affects_all_dimensions` | removed with the method | mechanical |
| src/state/needs.rs `fatigue_decays_over_time`, `stress_decays_over_time`, `purpose_decays_over_time` | removed with the method | mechanical |
| src/state/disposition.rs `grievance_decays_weekly`, `trustor_propensity_decays_yearly`, `trustor_propensity_stable_over_months` | removed with the method | mechanical |
| src/state/person_characteristics.rs `decay_affects_all_dimensions` | removed with the method | mechanical |
| src/state/mental_health.rs `decay_does_not_affect_ac` | removed with the method | mechanical |
| src/state/mental_health.rs `acquired_capability_never_decays` | decay call and its comment removed; delta and `!decays()` assertions kept | mechanical |
| src/state/social_cognition.rs `apply_decay_and_reset` → `reset_deltas_clears_all_deltas` | decay call and its one assertion removed; reset assertions kept | mechanical |
| src/state/attachment_style.rs `apply_decay_reduces_deltas` | removed with the method | mechanical |
| src/relationship/relationship.rs `apply_decay` | removed with the method | mechanical |
| src/relationship/shared_dimensions.rs `affinity_decays_over_14_days`, `tension_decays_over_7_days`, `respect_decays_over_21_days`, `intimacy_decays_over_30_days`, `history_never_decays`, `history_scales_decay`, `history_at_one_stops_decay`, `tension_decays_faster_than_affinity` | removed with the method | mechanical |
| src/relationship/directional_dimensions.rs `warmth_decays_over_14_days`, `fear_decays_over_7_days`, `jealousy_decays_over_7_days`, `attachment_decays_over_30_days`, `obligation_decays_over_30_days`, `fear_decays_faster_than_warmth` | removed with the method | mechanical |
| src/relationship/perceived_risk.rs `decay_over_7_days` | removed with the method | mechanical |
| src/relationship/trustworthiness.rs `competence_decays_over_30_days`, `benevolence_decays_over_14_days`, `integrity_decays_over_60_days`, `benevolence_decays_faster_than_competence`, `integrity_decays_slower_than_competence` | removed with the method | mechanical |

### 2. Repeated betrayals of one memory are bounded

Before: each betrayal of the same memory added its own `m_i − 1`, so three full-strength betrayals gave about
`1 − 3·1.5 = −3.5`. Now each betrayal leaves warmth `w_i = 1 − s_i·(1 − 2^(−d_i/H))`; the memory keeps
`w = Π w_i` and `m = 1 − (1 + λ)·(1 − w)`, so `m ≥ −λ = −0.5` (model choice, judgment; doc comment on
`PrimingSums::sour`, src/memory/consolidation.rs). One betrayal gives the same `m` as before.
`segment_walk` now passes all of a memory's betrayals to one `sour` call. `betrayal_souring_multiplier` moved into the
test module (only tests used it).

| Test | Change | Class |
|---|---|---|
| src/memory/consolidation.rs `soured_memory_keeps_full_weight_until_the_betrayal_then_turns` | `sour` takes a slice of betrayals (`&[&betrayal]`); same assertions | mechanical |
| src/memory/consolidation.rs `three_full_strength_betrayals_never_sour_past_the_single_betrayal_floor` | new: multiplier ≥ −λ (and = −λ) ten years on | new |
| src/memory/consolidation.rs `repeated_partial_betrayals_sour_deeper_than_one` | new: two 0.5 betrayals → `1 − 1.5·0.75`, below one 0.5 betrayal | new |

Baseline harness (`cargo run --release --example baseline_snapshot`), HEAD 3f7118d vs this tree: all 33 JSON files
identical apart from `simulation_address`; printed table identical. No baseline scenario sours one memory with more
than one betrayal. Grid max 8.858e-4 (≤ 1e-3).

Checks: `make lint` pass; `make test` 2144/2144; `make longitudinal-tests` 20/20; `make tests` 100% on all four
metrics (regions 55677, functions 3923, lines 34289, branches 964).
