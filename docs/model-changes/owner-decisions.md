# Owner Decisions — 2026-12-09

Answers to the 22 open questions in `open-questions.md`. These override the plan where they differ.

| # | Question | Decision |
|---|----------|----------|
| 1 | Species time scale | **Keep species, wire it into decay** for every StateValue. |
| 2 | Context: target or rate | **Pull toward a target level.** |
| 3 | Relaxation speed | **Each dimension's own half-life.** |
| 4 | Threshold gates | **Accept; list flips in the trace.** No crossing cuts, no smoothing. |
| 5 | Context state-feedback | **Keep**, evaluated at segment start. |
| 6 | Priming mood | **Declared mood** (excludes residual). |
| 7 | Context start S | **The snapshot is a truth statement at its own time.** No required `valid_from`, no `ContextStartUndefined` error, no birth_date fallback. Snapshot context applies from the anchor onward. Before the anchor, context has no effect unless the caller declares earlier context changes; context-touched dims flagged Approximate there. Library must not impose usage rules on callers. |
| 8 | Backward cutoff N | **3 half-lives for all dims**, then fade to 0. |
| 9 | Overall quality flag | **Only dims with half-life >= 1 day** count. Per-dim flags still available. |
| 10 | Acquired Capability before declared trauma | **Subtractive** (pre-trauma level). |
| 11 | "Anchor is pre-event baseline" mode | **No.** One rule: snapshot is truth at its time. |
| 12 | Trust/developmental input state | **Declared state only (T1')**. |
| 13 | Segment grid | **Monthly.** |
| 14 | Interpreter baseline | **Base at t** (person's own baseline then). |
| 15 | `EventPayload::ContextTransition` | **Remove.** |
| 16 | Event/memory IDs | **Caller-supplied** (memory IDs derived from the caller's event ID). |
| 17 | Pinned nightly for `make tests` | **Yes.** |
| 18 | Text in anchor-independence check | **Labels only.** |
| 19 | `anchor_snapshot_at` export | **Drop it.** Instead, `state_at(T)`'s result can be converted directly into a new starting snapshot (Entity). A new snapshot is a new truth statement — no hidden bookkeeping carried. Phase 5 "full anchor-independence via snapshot" is out of scope. |
| 20 | HEXACO clamping | **Clamp on each change** (today's behaviour). No unclamped storage. |
| 21 | Feedback-loop flag | **Remove** (`mark_feedback_loop_affected` and related). |
| 22 | Personality-shift tally on snapshot | **Optional field, default 0.** |

## Consequences for the plan

- Q7 + Q19: re-anchoring the same life at a later point is a *new truth statement*, so exact cross-anchor equality is no longer a goal for context-driven or formative dims. Keep: no hidden cursor, determinism, path-consistency within one simulation, forward events-only anchor independence.
- Q20 + Q22: drop the unclamped base / undeclared-ledger machinery; keep caller-supplied optional ledger feeding saturation.
- Q21: residual rule no longer has a "held" branch.

## Decisions made during the build (2026-12-09)

| Topic | Decision |
|---|---|
| Betrayal and old memories | Betrayal sours earlier memories of the betrayer (reappraisal fade-in, floor at the single-betrayal limit). |
| Memory priming averaging | Stop averaging; strength-weighted sum saturating at 0.2 (tanh). |
| Memory age | Memories' mood pull fades with age (existing salience fade). |
| Strong memories | Fading affect bias: strong memories' mood pull fades, negative faster than positive. |
| Speed | Accept ~6x Phase 0 per query (~0.7 ms for a 40-year, 100-event life). Plan limit of 2x raised; exact math kept. |
