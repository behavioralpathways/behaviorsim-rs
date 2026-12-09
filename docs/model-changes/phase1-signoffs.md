# Phase 1 theory sign-offs — 2026-12-09

All three: APPROVE-WITH-NOTES.

## theory-expert-trust-moderating-factors (Decision 3, T1')
- Propensity is a stable trait; declared-state reading is defensible.
- Ensure declared-state sum can't swing propensity by event-sized amounts (mostly base).
- Same rule before and after anchor.

## theory-expert-its-temporal-dynamics (residual rule, N=3, quality)
- Superposition defensible; no saturation for stacked events — final clamp limits damage.
- 1-year dims (attachment, trust propensity): x8 backward growth unsupported; make them Approximate beyond 3h (already) — implement cap: for h >= 1 year, do not grow beyond x1 (hold) — IMPLEMENTATION CHOICE: cap growth factor at 1 for h >= 365 days, flagged Approximate whenever backward span > 0 and |residual| > 1e-3.
- Each bucket uses its own half-life for the 3-half-life rule (acute h, chronic 4h).
- AC counts toward the overall quality flag.
- Known gaps to record: no circadian TB peak, no TB x PB interaction term.

## theory-expert-its-proximal-causes (AC subtractive)
- Pre-trauma AC level before declared trauma: consistent with Joiner.
- AC residual (undeclared) is never faded/grown backward (no half-life -> factor 1); AC flagged Approximate backward when anchor AC residual > 1e-3.
- Removing declared events floors AC at its base (never below).
- AC floor: expert meant 'never erase undeclared AC'. Implementation (anchor AC base minus declared trauma, floor 0) satisfies this because trauma AC lives in base; floor 0 only bites on inconsistent caller input. Kept.
