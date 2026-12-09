# Event Provenance Audit

**Status: pending approval**
**Split from:** `.omc/plans/state-calculator-cleanup.md` (old Phase 5). Runs in parallel; changes no model outputs.
**Date:** 2026-12-09

## Context
- 56 event spec files in `src/event/types/` (`ls | wc -l`), 156 unique citation URLs (`grep -rho https?://… | sort -u | wc -l`).
- Comments justify direction of effect, not size (finding from first review; spot-check in Step 1).

## Steps

1. **Link check.** Fetch every URL with the `web-fetch` agent. Status per URL:
   `Ok` / `Broken` (404, gone, wrong page) / `Unreachable` (paywall, bot block, timeout — not counted as broken) / `Mismatch` (page exists but does not say what the comment claims).
   Output: `.omc/research/event-provenance-links.md`.
2. **Evidence strength.** For each magnitude, record what the source supports: `DirectionOnly`, `RelativeMagnitude`, `EffectSize`. Use `/calibrate-events` and `/event-research-update` (`.claude/commands/`).
3. **Typed provenance in code.** New `src/event/provenance.rs`: `Provenance { source: SourceId, supports: EvidenceStrength, note }`. `SourceId` is an enum or const table — no raw URL strings repeated per file. Every magnitude gets one.
4. **Report.** `.omc/research/event-provenance-audit.md`: broken/mismatch list, count by strength, list of `DirectionOnly` magnitudes as calibration candidates.

## Acceptance
- 100% of magnitudes have a `Provenance`.
- Every URL has a status; `Broken` and `Mismatch` each have an action (replace, remove, or mark `model-choice`).
- No magnitude values change (baseline diff from main plan Phase 0 is empty).
- `make test`, `make tests` (100% incl. branches).

## Sign-off
Per-domain theory experts for the dimensions each event touches (affect, trust, ITS, ecology). Owner decides whether a calibration plan follows.

## Must NOT
- Change any magnitude.
- Treat `Unreachable` as `Broken`.
