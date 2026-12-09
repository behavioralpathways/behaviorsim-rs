# Phase 2 and Phase 4 sign-offs — 2026-12-09

## Phase 2 (context timeline API)
- api-surface-review: BLOCKING `ShiftMacrosystem` duplicated `SetValue` -> removed. NOTE: silent no-op on missing microsystem kept and documented (owner Q7: library imposes no rules). NOTE: 8-arg `create_memory_in_layer` acceptable.
- theory-expert-ecology-chronosystem: APPROVE-WITH-NOTES. Timeline is a defensible pure input layer. Notes: no normative/non-normative marker (covered by life events); relationship loss is an event, not a context change.
- theory-expert-ecology-microsystem: APPROVE-WITH-NOTES. Family role reachable only via leave/re-enter -> `ChangeFamilyRole` added.
- Baseline diff empty (output-neutral).

## Phase 4 (event-time personality, result -> entity, species clock, priming)
- api-surface-review: BLOCKING public decay methods -> removed from public API; NOTE tally setter -> pub(crate).
- theory-expert-ecology-individual: APPROVE-WITH-NOTES. Event-time personality fits PPCT. Doc: default tally 0 = "no prior shifts"; 80/lifespan species scale is a model choice.
- theory-expert-its-temporal-dynamics: APPROVE-WITH-NOTES. Quality-flag and year-hold rules use species-scaled half-life (done).
- theory-expert-emotion-affective-state: APPROVE-WITH-NOTES. Betrayal souring rule (its own proposal) and strength-weighted tanh priming sound; asked for long-mixed-life no-pin test (added; passes at 0.179 vs 0.18 bar — thin margin).
- Owner decisions during build: betrayal sours memories; stop averaging priming; memories fade with age; fading affect bias for strong memories.
