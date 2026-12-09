# Changelog

## 0.8.0 — 2026-12-09

State-calculator cleanup. `state_at(t)` now gives the same answer for the same declared inputs, wherever the anchor sits, in both time directions. Full record: [`docs/model-changes/`](docs/model-changes/).

### Model changes (outputs change)

- **Time math.** Each feeling is the anchor's unexplained leftover plus the sum of every declared event's fading effect, worked out on calendar time. Forward and backward queries use one formula and one source of half-lives (the old, mismatched backward list is gone).
- **Going back in time.** The leftover is reversed exactly for up to 3 half-lives, then fades to zero. Year-scale feelings are not grown backward. Acquired capability never drops below its undeclared level.
- **Quality flags.** `regression_quality_by_dimension()` flags each feeling. The overall flag counts only feelings with a half-life of a day or more.
- **Surroundings.** Context now pulls each feeling toward a target level, rechecked at every calendar month start and at declared changes. This replaces the one-time lump capped at 12 months.
- **Snapshot is truth.** The anchor's surroundings apply from the anchor on. Before it, only declared context changes apply.
- **Personality.** Events are read with the personality the person had at that time. Traits clamp on each change. An optional shift tally (default 0) feeds saturation.
- **Memory and mood.** Every declared event makes a memory, on either side of the anchor. Memory pull on mood is a strength-weighted sum capped at 0.2 (no averaging). Memories fade with age. Strong memories' mood pull fades, bad ones faster than good (fading affect bias). Betrayal sours earlier memories of the betrayer.
- **Relationships.** Count only once formed.
- **Species.** The species time scale (80 / lifespan) now applies to every decay, so animals' feelings fade faster than humans'.
- **Interpretation text** compares to the person's own baseline at the query time.

### API changes (breaking)

- `EventBuilder::new(EventId, EventType)` and `EventBuilder::custom(EventId, spec)`: event IDs come from the caller. Event memories get `mem_<event_id>`.
- `MemoryEntry::new(MemoryId, ...)`.
- New: `ContextChange` (`SetValue`, `EnterMicrosystem`, `LeaveMicrosystem`, `ChangeFamilyRole`), `Simulation::add_context_change`, `SimulationBuilder::add_context_change`, `EntityQueryHandle::context_at`.
- New: `ComputedState::into_starting_entity`, `ComputedState::memories`, `ComputedState::regression_quality_by_dimension`; `ComputedState` serializes and clones.
- New: `PersonalityShiftTally`, `EntityBuilder::personality_shift_tally`.
- New typed keys: `EfficacyDomain`, `InterpretationKey` (replace string keys).
- Removed: `EntityQueryHandle::memories_at` (use `state_at(t).memories()`), `EventPayload::ContextTransition`, the feedback-loop flag, `EntityModelConfig::time_scale`, and all public `apply_decay` / `apply_salience_decay` methods (`state_at` is the only decay path).
- Iterated maps are now sorted (`BTreeMap`), so serialized output is byte-identical across runs.

### Tooling

- `make tests` measures branch coverage on the pinned `nightly-2025-12-21`. Coverage is 100% on lines, functions, regions and branches.
- `examples/baseline_snapshot` dumps every longitudinal query for before/after diffs.
- `benches/state_at_long_span`: one query over a 40-year, 100-event life takes about 0.7 ms (about 6× 0.7.0; accepted).

### Known gaps

- Four longitudinal files do not compile and two fail; none are registered, so they never ran (true before this release too).
- The event-magnitude source check (`docs/model-changes/event-provenance-audit.md`) is not done yet.
