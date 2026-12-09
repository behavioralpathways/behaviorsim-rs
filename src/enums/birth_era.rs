//! Era categories for cohort effects (the era a person was born in, and the
//! era a historical period belongs to).

/// Era when an entity was born.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BirthEra {
    /// Born during a crisis period.
    Crisis,
    /// Born during a stable period.
    Stability,
    /// Born during a resource scarcity period.
    Scarcity,
    /// Born during a growth/expansion period.
    Expansion,
    /// Unknown or unspecified birth era.
    #[default]
    Unknown,
}
