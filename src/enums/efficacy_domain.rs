//! Life domains for domain-specific self-efficacy beliefs.

use serde::{Deserialize, Serialize};

/// A life domain in which a person holds a self-efficacy belief.
///
/// Ordered so maps keyed by domain iterate (and serialize) in a fixed order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EfficacyDomain {
    /// Job and career tasks.
    Work,
    /// Forming and keeping close relationships.
    Relationships,
    /// Learning and schoolwork.
    School,
    /// Managing one's own health.
    Health,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_sort_in_declaration_order() {
        let mut domains = vec![
            EfficacyDomain::Health,
            EfficacyDomain::School,
            EfficacyDomain::Relationships,
            EfficacyDomain::Work,
        ];
        domains.sort();
        assert_eq!(
            domains,
            vec![
                EfficacyDomain::Work,
                EfficacyDomain::Relationships,
                EfficacyDomain::School,
                EfficacyDomain::Health,
            ]
        );
    }

    #[test]
    fn domain_serializes_as_variant_name() {
        let json = serde_json::to_string(&EfficacyDomain::Relationships).unwrap();
        assert_eq!(json, "\"Relationships\"");
        let parsed: EfficacyDomain = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, EfficacyDomain::Relationships);
    }
}
