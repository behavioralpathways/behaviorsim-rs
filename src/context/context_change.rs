//! Dated changes to a person's surroundings, and the context timeline they build.
//!
//! The anchor's context is true from the anchor onward. Changes declared after
//! the anchor are laid on top of it. Before the anchor, only changes the caller
//! declared earlier apply, laid on top of a neutral context (no microsystems,
//! default exosystem, macrosystem and chronosystem). Nothing is required of the
//! caller: with no declared changes, the answer is the anchor context from the
//! anchor onward and a neutral context before it.

use crate::context::{EcologicalContext, FamilyRole, Microsystem};
use crate::enums::ContextPath;
use crate::types::{MicrosystemId, Timestamp};

/// One dated change to a person's surroundings.
///
/// Every change is an absolute value ("work stress is now 0.8"), not a nudge,
/// so the latest change on the same path wins.
#[derive(Debug, Clone, PartialEq)]
pub enum ContextChange {
    /// One context value becomes this number. A microsystem path that names a
    /// microsystem the person is not in has no effect.
    SetValue {
        /// Which context value changes.
        path: ContextPath,
        /// The new value.
        value: f64,
    },
    /// The person joins a setting (a job, a family, a school). If they are
    /// already in a setting with this ID, it is replaced.
    EnterMicrosystem {
        /// The setting's ID.
        id: MicrosystemId,
        /// The setting as it is when they join.
        microsystem: Microsystem,
    },
    /// The person leaves a setting. Leaving one they are not in has no effect.
    LeaveMicrosystem {
        /// The setting's ID.
        id: MicrosystemId,
    },
    /// The person's role in a family setting changes (for example, they become
    /// a parent). A microsystem the person is not in, or one that is not a
    /// family, has no effect.
    ChangeFamilyRole {
        /// The family setting's ID.
        id: MicrosystemId,
        /// The new role.
        role: FamilyRole,
    },
}

impl ContextChange {
    fn apply_to(&self, context: &mut EcologicalContext) {
        match self {
            ContextChange::SetValue { path, value } => {
                context.set(path, *value);
                context.invalidate_mesosystem_cache();
            }
            ContextChange::EnterMicrosystem { id, microsystem } => {
                context.add_microsystem(id.clone(), microsystem.clone());
            }
            ContextChange::LeaveMicrosystem { id } => {
                context.remove_microsystem(id);
            }
            ContextChange::ChangeFamilyRole { id, role } => {
                let family = context
                    .get_microsystem_mut(id)
                    .and_then(Microsystem::family_mut);
                if let Some(family) = family {
                    family.family_role = *role;
                }
            }
        }
    }
}

/// One person's context over time: the anchor snapshot plus their dated changes.
pub(crate) struct ContextTimeline<'a> {
    anchor_context: &'a EcologicalContext,
    anchor: Timestamp,
    /// Sorted by time; changes at the same time keep the order they were added.
    changes_in_time_order: Vec<(Timestamp, &'a ContextChange)>,
}

impl<'a> ContextTimeline<'a> {
    pub(crate) fn new(
        anchor_context: &'a EcologicalContext,
        anchor: Timestamp,
        mut declared_changes: Vec<(Timestamp, &'a ContextChange)>,
    ) -> Self {
        declared_changes.sort_by_key(|(timestamp, _)| *timestamp);
        ContextTimeline {
            anchor_context,
            anchor,
            changes_in_time_order: declared_changes,
        }
    }

    /// The earliest declared change before the anchor, else the anchor.
    /// Before this time, context has no declared effect.
    pub(crate) fn context_start(&self) -> Timestamp {
        self.changes_in_time_order
            .first()
            .map(|(timestamp, _)| *timestamp)
            .filter(|timestamp| *timestamp < self.anchor)
            .unwrap_or(self.anchor)
    }

    pub(crate) fn context_at(&self, timestamp: Timestamp) -> EcologicalContext {
        let changes_up_to_timestamp = self.count_changes_at_or_before(timestamp);
        if timestamp >= self.anchor {
            let changes_up_to_anchor = self.count_changes_at_or_before(self.anchor);
            let after_anchor =
                &self.changes_in_time_order[changes_up_to_anchor..changes_up_to_timestamp];
            return overlay(self.anchor_context.clone(), after_anchor);
        }
        if timestamp < self.context_start() {
            return EcologicalContext::default();
        }
        let before_timestamp = &self.changes_in_time_order[..changes_up_to_timestamp];
        overlay(EcologicalContext::default(), before_timestamp)
    }

    fn count_changes_at_or_before(&self, timestamp: Timestamp) -> usize {
        self.changes_in_time_order
            .partition_point(|(change_timestamp, _)| *change_timestamp <= timestamp)
    }

    /// Every distinct context of this timeline, built once, so a query can
    /// look the context up at many times without rebuilding it.
    pub(crate) fn versions(&self) -> ContextVersions {
        let context_start = self.context_start();
        let mut starts: Vec<Timestamp> = self
            .changes_in_time_order
            .iter()
            .map(|(timestamp, _)| *timestamp)
            .chain([context_start, self.anchor])
            .collect();
        starts.sort_unstable();
        starts.dedup();
        ContextVersions {
            versions: starts
                .iter()
                .map(|start| (*start, self.context_at(*start)))
                .collect(),
            neutral: EcologicalContext::default(),
        }
    }
}

/// The contexts of one timeline, each with the time it starts to apply.
///
/// `at(t)` equals `ContextTimeline::context_at(t)`: before the context start S
/// it is the neutral context; from S on, the latest version starting at or
/// before `t`.
pub(crate) struct ContextVersions {
    /// In time order; the first starts at S.
    versions: Vec<(Timestamp, EcologicalContext)>,
    neutral: EcologicalContext,
}

impl ContextVersions {
    /// The context start S: before it, context has no declared effect.
    pub(crate) fn context_start(&self) -> Timestamp {
        self.versions[0].0
    }

    pub(crate) fn at(&self, timestamp: Timestamp) -> &EcologicalContext {
        let started = self
            .versions
            .partition_point(|(start, _)| *start <= timestamp);
        match started.checked_sub(1) {
            Some(index) => &self.versions[index].1,
            None => &self.neutral,
        }
    }

    pub(crate) fn start_times(&self) -> impl Iterator<Item = Timestamp> + '_ {
        self.versions.iter().map(|(start, _)| *start)
    }

    /// Every version's context (the neutral one before S is not included).
    pub(crate) fn contexts(&self) -> impl Iterator<Item = &EcologicalContext> {
        self.versions.iter().map(|(_, context)| context)
    }
}

fn overlay(
    mut context: EcologicalContext,
    changes_in_time_order: &[(Timestamp, &ContextChange)],
) -> EcologicalContext {
    for (_, change) in changes_in_time_order {
        change.apply_to(&mut context);
    }
    context
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{FamilyContext, WorkContext};
    use crate::enums::{MacrosystemPath, MicrosystemPath, WorkPath};

    fn day(day_of_month: u32) -> Timestamp {
        Timestamp::from_ymd_hms(2020, 6, day_of_month, 0, 0, 0)
    }

    fn work_id() -> MicrosystemId {
        MicrosystemId::new("work_acme").unwrap()
    }

    fn work_stress_path() -> ContextPath {
        ContextPath::Microsystem(work_id(), MicrosystemPath::Work(WorkPath::WorkloadStress))
    }

    fn cultural_stress_path() -> ContextPath {
        ContextPath::Macrosystem(MacrosystemPath::CulturalStress)
    }

    fn set_cultural_stress(value: f64) -> ContextChange {
        ContextChange::SetValue {
            path: cultural_stress_path(),
            value,
        }
    }

    fn enter_work() -> ContextChange {
        ContextChange::EnterMicrosystem {
            id: work_id(),
            microsystem: Microsystem::new_work(WorkContext::default()),
        }
    }

    #[test]
    fn versions_answer_like_context_at_at_every_time() {
        let anchor_context = anchor_context_with_work();
        let changes = [
            (day(3), set_cultural_stress(0.2)),
            (day(5), enter_work()),
            (day(12), set_cultural_stress(0.9)),
            (day(12), set_cultural_stress(0.7)),
            (day(20), ContextChange::LeaveMicrosystem { id: work_id() }),
        ];
        let declared = changes
            .iter()
            .map(|(time, change)| (*time, change))
            .collect();
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        let versions = timeline.versions();
        assert_eq!(versions.context_start(), day(3));
        let starts: Vec<Timestamp> = versions.start_times().collect();
        assert_eq!(starts, vec![day(3), day(5), day(10), day(12), day(20)]);
        assert_eq!(versions.contexts().count(), starts.len());
        for day_of_month in 1..=30 {
            let time = day(day_of_month);
            assert_eq!(
                versions.at(time),
                &timeline.context_at(time),
                "day {day_of_month}"
            );
        }
    }

    fn anchor_context_with_work() -> EcologicalContext {
        let mut context = EcologicalContext::default();
        context.add_microsystem(work_id(), Microsystem::new_work(WorkContext::default()));
        context.set(&cultural_stress_path(), 0.5);
        context
    }

    fn cultural_stress(context: &EcologicalContext) -> f64 {
        context.get(&cultural_stress_path()).unwrap()
    }

    #[test]
    fn no_changes_gives_snapshot_from_anchor_onward() {
        let anchor_context = anchor_context_with_work();
        let timeline = ContextTimeline::new(&anchor_context, day(10), Vec::new());
        assert_eq!(timeline.context_at(day(10)), anchor_context);
        assert_eq!(timeline.context_at(day(20)), anchor_context);
    }

    #[test]
    fn no_changes_gives_neutral_context_before_anchor() {
        let anchor_context = anchor_context_with_work();
        let timeline = ContextTimeline::new(&anchor_context, day(10), Vec::new());
        assert_eq!(timeline.context_at(day(5)), EcologicalContext::default());
    }

    #[test]
    fn change_after_anchor_is_visible_only_from_its_time() {
        let anchor_context = anchor_context_with_work();
        let change = set_cultural_stress(0.9);
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert!((cultural_stress(&timeline.context_at(day(14))) - 0.5).abs() < 1e-12);
        assert!((cultural_stress(&timeline.context_at(day(15))) - 0.9).abs() < 1e-12);
        assert!((cultural_stress(&timeline.context_at(day(25))) - 0.9).abs() < 1e-12);
    }

    #[test]
    fn latest_change_on_same_path_wins_regardless_of_insertion_order() {
        let anchor_context = anchor_context_with_work();
        let later = set_cultural_stress(0.2);
        let earlier = set_cultural_stress(0.9);
        let declared = vec![(day(20), &later), (day(15), &earlier)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        assert!((cultural_stress(&timeline.context_at(day(17))) - 0.9).abs() < 1e-12);
        assert!((cultural_stress(&timeline.context_at(day(21))) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn same_time_changes_apply_in_insertion_order() {
        let anchor_context = anchor_context_with_work();
        let first = set_cultural_stress(0.9);
        let second = set_cultural_stress(0.3);
        let declared = vec![(day(15), &first), (day(15), &second)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        assert!((cultural_stress(&timeline.context_at(day(15))) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn pre_anchor_change_is_visible_only_between_its_time_and_the_anchor() {
        let anchor_context = anchor_context_with_work();
        let change = enter_work();
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(5), &change)]);
        assert!(timeline.context_at(day(4)).is_empty());
        assert_eq!(timeline.context_at(day(5)).microsystem_count(), 1);
        let just_before_anchor = timeline.context_at(day(9));
        assert!((cultural_stress(&just_before_anchor) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn at_the_anchor_the_snapshot_replaces_pre_anchor_changes() {
        let anchor_context = anchor_context_with_work();
        let before = set_cultural_stress(0.9);
        let at_anchor = set_cultural_stress(0.1);
        let declared = vec![(day(5), &before), (day(10), &at_anchor)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        assert_eq!(timeline.context_at(day(10)), anchor_context);
        assert!((cultural_stress(&timeline.context_at(day(9))) - 0.9).abs() < 1e-12);
    }

    #[test]
    fn context_start_is_earliest_pre_anchor_change() {
        let anchor_context = EcologicalContext::default();
        let change = set_cultural_stress(0.9);
        let declared = vec![(day(7), &change), (day(3), &change), (day(15), &change)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        assert_eq!(timeline.context_start(), day(3));
    }

    #[test]
    fn context_start_is_anchor_without_pre_anchor_changes() {
        let anchor_context = EcologicalContext::default();
        let change = set_cultural_stress(0.9);
        let no_changes = ContextTimeline::new(&anchor_context, day(10), Vec::new());
        assert_eq!(no_changes.context_start(), day(10));
        let only_later = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert_eq!(only_later.context_start(), day(10));
    }

    #[test]
    fn moving_the_query_time_never_moves_context_start() {
        let anchor_context = anchor_context_with_work();
        let change = set_cultural_stress(0.9);
        let declared = vec![(day(5), &change), (day(15), &change)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        for query_day in 1..=28 {
            let _ = timeline.context_at(day(query_day));
            assert_eq!(timeline.context_start(), day(5));
        }
    }

    #[test]
    fn set_value_on_missing_microsystem_has_no_effect() {
        let change = ContextChange::SetValue {
            path: work_stress_path(),
            value: 0.9,
        };
        let anchor_context = EcologicalContext::default();
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert_eq!(timeline.context_at(day(15)).get(&work_stress_path()), None);
    }

    #[test]
    fn set_value_on_present_microsystem_changes_it() {
        let change = ContextChange::SetValue {
            path: work_stress_path(),
            value: 0.9,
        };
        let anchor_context = anchor_context_with_work();
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        let stress = timeline
            .context_at(day(15))
            .get(&work_stress_path())
            .unwrap();
        assert!((stress - 0.9).abs() < 1e-12);
    }

    #[test]
    fn leaving_a_microsystem_removes_it_and_leaving_twice_is_harmless() {
        let leave = ContextChange::LeaveMicrosystem { id: work_id() };
        let anchor_context = anchor_context_with_work();
        let declared = vec![(day(15), &leave), (day(16), &leave)];
        let timeline = ContextTimeline::new(&anchor_context, day(10), declared);
        assert_eq!(timeline.context_at(day(15)).microsystem_count(), 0);
        assert_eq!(timeline.context_at(day(16)).microsystem_count(), 0);
    }

    fn family_id() -> MicrosystemId {
        MicrosystemId::new("family_home").unwrap()
    }

    fn become_parent(id: MicrosystemId) -> ContextChange {
        ContextChange::ChangeFamilyRole {
            id,
            role: FamilyRole::Parent,
        }
    }

    fn family_role(context: &EcologicalContext) -> FamilyRole {
        let family = context.get_microsystem(&family_id()).unwrap().family();
        family.unwrap().family_role
    }

    #[test]
    fn changing_family_role_applies_from_its_time() {
        let mut anchor_context = anchor_context_with_work();
        let family = Microsystem::new_family(FamilyContext::default());
        anchor_context.add_microsystem(family_id(), family);
        let change = become_parent(family_id());
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert_eq!(family_role(&timeline.context_at(day(14))), FamilyRole::None);
        assert_eq!(
            family_role(&timeline.context_at(day(15))),
            FamilyRole::Parent
        );
    }

    #[test]
    fn changing_family_role_on_non_family_microsystem_has_no_effect() {
        let anchor_context = anchor_context_with_work();
        let change = become_parent(work_id());
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert_eq!(timeline.context_at(day(15)), anchor_context);
    }

    #[test]
    fn changing_family_role_on_missing_microsystem_has_no_effect() {
        let anchor_context = anchor_context_with_work();
        let change = become_parent(family_id());
        let timeline = ContextTimeline::new(&anchor_context, day(10), vec![(day(15), &change)]);
        assert_eq!(timeline.context_at(day(15)), anchor_context);
    }
}
