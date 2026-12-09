//! The segment grid that context and memory priming are evaluated on.
//!
//! Context and priming targets are frozen at each segment start and relaxed
//! toward over the segment. The cuts come only from declared inputs and the
//! calendar, never from the time being asked about:
//!
//! - the context start S (where the walk begins) and the anchor,
//! - every UTC calendar-month start (year boundaries are month starts),
//! - every other declared time passed in (events, context changes,
//!   relationship formations, turning points),
//! - whole-age birthdays where the life stage or the set of active critical
//!   periods changes (age is counted in whole years, so these are the only
//!   times either can change).

use crate::context::CriticalPeriod;
use crate::enums::{LifeStage, Species};
use crate::types::{Duration, Timestamp};

/// How fine the calendar part of the grid is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridResolution {
    /// The model grid: one cut per UTC calendar month.
    Monthly,
    /// Reference grid for measuring the monthly grid's error: one cut per UTC day.
    Daily,
}

/// Inputs to one grid.
pub(crate) struct SegmentGridInputs<'a> {
    /// The context start S. Always a cut; no cut is earlier.
    pub(crate) start: Timestamp,
    /// The last time the walk reaches. Not a cut unless something else puts one there.
    pub(crate) end: Timestamp,
    /// Declared times (anchor, events, context changes, relationships, turning points).
    pub(crate) declared_times: &'a [Timestamp],
    pub(crate) birth_date: Option<Timestamp>,
    pub(crate) species: &'a Species,
    pub(crate) critical_periods: &'a [CriticalPeriod],
    pub(crate) resolution: GridResolution,
}

/// Sorted, distinct cut times in `[start, end]`, starting with `start`.
#[must_use]
pub(crate) fn segment_cuts(inputs: &SegmentGridInputs<'_>) -> Vec<Timestamp> {
    let mut cuts = vec![inputs.start];
    cuts.extend(calendar_cuts(inputs.start, inputs.end, inputs.resolution));
    cuts.extend(inputs.declared_times.iter().copied());
    cuts.extend(age_edge_cuts(inputs));
    cuts.retain(|cut| *cut >= inputs.start && *cut <= inputs.end);
    cuts.sort_unstable();
    cuts.dedup();
    cuts
}

/// Calendar period starts (month or day) in `[start, end]`.
fn calendar_cuts(start: Timestamp, end: Timestamp, resolution: GridResolution) -> Vec<Timestamp> {
    let (period_start_of, next_period_start) = calendar_period_functions(resolution);
    let mut cut = period_start_of(start);
    if cut < start {
        cut = next_period_start(cut);
    }
    let mut cuts = Vec::new();
    while cut <= end {
        cuts.push(cut);
        cut = next_period_start(cut);
    }
    cuts
}

/// Maps a time to a calendar period boundary.
type PeriodBoundary = fn(Timestamp) -> Timestamp;

/// (start of the period containing a time, start of the next period).
fn calendar_period_functions(resolution: GridResolution) -> (PeriodBoundary, PeriodBoundary) {
    match resolution {
        GridResolution::Monthly => (month_start_of, next_month_start),
        GridResolution::Daily => (day_start_of, next_day_start),
    }
}

fn month_start_of(time: Timestamp) -> Timestamp {
    Timestamp::from_ymd_hms(time.year(), time.month(), 1, 0, 0, 0)
}

fn day_start_of(time: Timestamp) -> Timestamp {
    Timestamp::from_ymd_hms(time.year(), time.month(), time.day(), 0, 0, 0)
}

pub(crate) fn next_month_start(month_start: Timestamp) -> Timestamp {
    if month_start.month() == 12 {
        Timestamp::from_ymd_hms(month_start.year() + 1, 1, 1, 0, 0, 0)
    } else {
        Timestamp::from_ymd_hms(month_start.year(), month_start.month() + 1, 1, 0, 0, 0)
    }
}

fn next_day_start(day_start: Timestamp) -> Timestamp {
    day_start + Duration::days(1)
}

/// Birthdays (whole 365-day years after birth) where the life stage or the
/// set of active critical periods changes. None without a birth date.
fn age_edge_cuts(inputs: &SegmentGridInputs<'_>) -> Vec<Timestamp> {
    let Some(birth_date) = inputs.birth_date else {
        return Vec::new();
    };
    let last_age = (inputs.end - birth_date).as_years();
    (1..=last_age)
        .filter(|age| age_is_an_edge(inputs, *age))
        .map(|age| birth_date + Duration::years(age))
        .collect()
}

fn age_is_an_edge(inputs: &SegmentGridInputs<'_>, age_years: u64) -> bool {
    let before = age_years as f64 - 1.0;
    let at = age_years as f64;
    let stage_changes = LifeStage::from_age_years_for_species(inputs.species, before)
        != LifeStage::from_age_years_for_species(inputs.species, at);
    stage_changes
        || inputs
            .critical_periods
            .iter()
            .any(|period| period.is_active(before) != period.is_active(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: u32, day: u32) -> Timestamp {
        Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
    }

    fn grid(start: Timestamp, end: Timestamp, declared: &[Timestamp]) -> Vec<Timestamp> {
        segment_cuts(&SegmentGridInputs {
            start,
            end,
            declared_times: declared,
            birth_date: None,
            species: &Species::Human,
            critical_periods: &[],
            resolution: GridResolution::Monthly,
        })
    }

    #[test]
    fn monthly_grid_starts_at_s_then_cuts_at_every_month_start() {
        let cuts = grid(at(2020, 1, 15), at(2020, 4, 10), &[]);
        assert_eq!(
            cuts,
            vec![
                at(2020, 1, 15),
                at(2020, 2, 1),
                at(2020, 3, 1),
                at(2020, 4, 1)
            ]
        );
    }

    #[test]
    fn start_on_a_month_start_is_not_duplicated() {
        let cuts = grid(at(2020, 3, 1), at(2020, 4, 1), &[]);
        assert_eq!(cuts, vec![at(2020, 3, 1), at(2020, 4, 1)]);
    }

    #[test]
    fn december_wraps_into_january_of_the_next_year() {
        let cuts = grid(at(2020, 11, 20), at(2021, 1, 5), &[]);
        assert_eq!(
            cuts,
            vec![at(2020, 11, 20), at(2020, 12, 1), at(2021, 1, 1)]
        );
    }

    #[test]
    fn declared_times_inside_the_range_are_cuts_and_outside_are_dropped() {
        let anchor = at(2020, 2, 10);
        let event = Timestamp::from_ymd_hms(2020, 2, 20, 13, 30, 0);
        let too_late = at(2021, 1, 1);
        let too_early = at(2019, 1, 1);
        let cuts = grid(
            at(2020, 1, 15),
            at(2020, 3, 5),
            &[too_late, event, anchor, too_early],
        );
        assert_eq!(
            cuts,
            vec![
                at(2020, 1, 15),
                at(2020, 2, 1),
                anchor,
                event,
                at(2020, 3, 1)
            ]
        );
    }

    #[test]
    fn declared_time_on_a_month_start_is_one_cut() {
        let cuts = grid(at(2020, 1, 15), at(2020, 2, 15), &[at(2020, 2, 1)]);
        assert_eq!(cuts, vec![at(2020, 1, 15), at(2020, 2, 1)]);
    }

    #[test]
    fn the_end_is_not_a_cut_unless_something_else_puts_one_there() {
        let end = Timestamp::from_ymd_hms(2020, 2, 17, 9, 0, 0);
        let cuts = grid(at(2020, 1, 15), end, &[]);
        assert!(!cuts.contains(&end));
    }

    #[test]
    fn cuts_before_an_earlier_end_are_a_prefix_of_cuts_before_a_later_end() {
        let declared = [at(2020, 5, 9), at(2021, 7, 3)];
        let short = grid(at(2020, 1, 15), at(2020, 9, 20), &declared);
        let long = grid(at(2020, 1, 15), at(2022, 1, 1), &declared);
        assert_eq!(short, long[..short.len()].to_vec());
    }

    #[test]
    fn daily_grid_cuts_at_every_day_start() {
        let cuts = segment_cuts(&SegmentGridInputs {
            start: Timestamp::from_ymd_hms(2020, 2, 27, 12, 0, 0),
            end: at(2020, 3, 2),
            declared_times: &[],
            birth_date: None,
            species: &Species::Human,
            critical_periods: &[],
            resolution: GridResolution::Daily,
        });
        assert_eq!(
            cuts,
            vec![
                Timestamp::from_ymd_hms(2020, 2, 27, 12, 0, 0),
                at(2020, 2, 28),
                at(2020, 2, 29),
                at(2020, 3, 1),
                at(2020, 3, 2),
            ]
        );
    }

    #[test]
    fn birthdays_are_cuts_only_where_life_stage_or_critical_period_changes() {
        let birth = at(2000, 6, 15);
        let identity_period = CriticalPeriod::new("identity", 15.0, 16.0, 1.5);
        let periods = [identity_period];
        let start = birth + Duration::years(11);
        let end = birth + Duration::years(19);
        let cuts = segment_cuts(&SegmentGridInputs {
            start,
            end,
            declared_times: &[],
            birth_date: Some(birth),
            species: &Species::Human,
            critical_periods: &periods,
            resolution: GridResolution::Monthly,
        });
        let birthday = |age: u64| birth + Duration::years(age);
        for edge in [13, 15, 17, 18] {
            assert!(cuts.contains(&birthday(edge)), "age {edge} should be a cut");
        }
        for not_an_edge in [12, 14, 16, 19] {
            assert!(
                !cuts.contains(&birthday(not_an_edge)),
                "age {not_an_edge} should not be a cut"
            );
        }
    }
}
