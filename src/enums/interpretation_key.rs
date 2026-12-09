//! Keys for the plain-English interpretation of each reported dimension.

use serde::{Deserialize, Serialize};

/// A psychological dimension that has a plain-English interpretation.
///
/// Declaration order is the order sentences appear in the summary, and
/// maps keyed by this enum iterate (and serialize) in that order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum InterpretationKey {
    /// Pleasure / displeasure (PAD valence).
    Valence,
    /// Activation (PAD arousal).
    Arousal,
    /// Sense of control (PAD dominance).
    Dominance,
    /// Stress level.
    Stress,
    /// Fatigue level.
    Fatigue,
    /// Sense of purpose.
    Purpose,
    /// Loneliness.
    Loneliness,
    /// Feeling cared for by others.
    PerceivedReciprocalCaring,
    /// Depression.
    Depression,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_sort_in_summary_order() {
        let mut keys = vec![
            InterpretationKey::Depression,
            InterpretationKey::Valence,
            InterpretationKey::Loneliness,
        ];
        keys.sort();
        assert_eq!(
            keys,
            vec![
                InterpretationKey::Valence,
                InterpretationKey::Loneliness,
                InterpretationKey::Depression,
            ]
        );
    }

    #[test]
    fn key_serializes_as_variant_name() {
        let json = serde_json::to_string(&InterpretationKey::PerceivedReciprocalCaring).unwrap();
        assert_eq!(json, "\"PerceivedReciprocalCaring\"");
        let parsed: InterpretationKey = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, InterpretationKey::PerceivedReciprocalCaring);
    }
}
