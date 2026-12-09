# Phase 3 theory sign-offs — 2026-12-09

All four: APPROVE-WITH-NOTES. Earlier Phase 2: chronosystem + microsystem APPROVE-WITH-NOTES, api-surface-review issues fixed.

## ecology-microsystem (pull-to-target, 12x)
- 12x target is a calibration choice (keeps old 12-month cap). Make it a named, labelled model-choice constant.
- Fast dims reach target within weeks (by design, owner Q3).
- Document: mid-month state changes affect gates only at next segment start.

## emotion-affective-state (priming, PAD)
- Defensible; bounded by 0.2 cap + count divisor.
- Spec note: priming from declared mood means an undeclared low starting mood doesn't prime (owner Q6) — not a bug.
- Event memories capture mood incl. priming: bounded feedback loop; assumed stable.

## trust-antecedents
- Defensible; relationships counted only if formed by event time.
- relationship_quality_with (0.3 + 0.1/rel) is a placeholder with no source — label it.
- Add test: declared trust propensity stays within a small band under context.
- trust_decision_for uses full state propensity: intentional (it's a consumer-facing answer, not an input).

## ecology-macrosystem (cohort)
- Cohort-as-difference-from-anchor sound.
- cohort_effect_weight 1.0/0.8 is a modelling choice, not theory — label it; add test era change shifts traits by at most the 20% difference.
- Subcultures not interpolated — gap, not blocker.
