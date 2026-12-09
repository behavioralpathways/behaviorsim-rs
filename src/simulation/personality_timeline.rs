//! Personality (HEXACO) over time: the anchor's traits moved by declared
//! formative shifts (plan decision 5; owner Q20, Q22).
//!
//! - **Forward** (after the anchor): each declared shift applies in time order
//!   through plasticity, stability, saturation and caps, and the trait is
//!   clamped after each one. Saturation reads the anchor entity's shift tally
//!   (empty by default) plus every shift applied after the anchor so far.
//! - **Backward** (before the anchor): shifts of events in (query, anchor] are
//!   undone in reverse time order, each computed with the anchor tally, and the
//!   trait is clamped after each step. Clamping and saturation lose
//!   information, so an undone trait is `Approximate`.

use crate::entity::Entity;
use crate::enums::HexacoPath;
use crate::simulation::segment_walk::entity_age_at;
use crate::simulation::TimestampedEvent;
use crate::state::{
    apply_formative_modifiers, effective_base_at, BaseShiftRecord, Hexaco, PersonalityShiftTally,
};
use crate::types::{Duration, Timestamp};

/// One trait shift left by one declared event.
#[derive(Debug, Clone)]
struct FormativeShift {
    /// Position of the event in the query's sorted event list.
    event_index: usize,
    timestamp: Timestamp,
    record: BaseShiftRecord,
}

/// The anchor's traits and every declared formative shift around the anchor.
#[derive(Debug, Clone)]
pub(crate) struct PersonalityTimeline {
    anchor: Timestamp,
    anchor_traits: Hexaco,
    anchor_tally: PersonalityShiftTally,
    /// Shifts of events after the anchor, in time order.
    after_anchor: Vec<FormativeShift>,
    /// Shifts of events at or before the anchor, in time order.
    at_or_before_anchor: Vec<FormativeShift>,
}

impl PersonalityTimeline {
    /// `events` are the query's declared events, sorted by time.
    pub(crate) fn new(entity: &Entity, anchor: Timestamp, events: &[&TimestampedEvent]) -> Self {
        let mut timeline = PersonalityTimeline::without_shifts(entity, anchor);
        let mut running_tally = timeline.anchor_tally.clone();
        for (index, timestamped_event) in events.iter().enumerate() {
            if timestamped_event.timestamp() > anchor {
                let shifts = formative_shifts_of(index, timestamped_event, entity, &running_tally);
                record_into(&mut running_tally, &shifts);
                timeline.after_anchor.extend(shifts);
            } else {
                let shifts =
                    formative_shifts_of(index, timestamped_event, entity, &timeline.anchor_tally);
                timeline.at_or_before_anchor.extend(shifts);
            }
        }
        timeline
    }

    fn without_shifts(entity: &Entity, anchor: Timestamp) -> Self {
        PersonalityTimeline {
            anchor,
            anchor_traits: entity.individual_state().hexaco().clone(),
            anchor_tally: entity.personality_shift_tally().clone(),
            after_anchor: Vec::new(),
            at_or_before_anchor: Vec::new(),
        }
    }

    /// Traits at `at` (formative shifts only; the cohort offset is applied by the caller).
    pub(crate) fn traits_at(&self, at: Timestamp) -> Hexaco {
        if at >= self.anchor {
            let applied = self
                .after_anchor
                .iter()
                .filter(|shift| shift.timestamp <= at);
            return self.with_shifts_applied(applied, at);
        }
        self.with_shifts_undone(
            self.at_or_before_anchor
                .iter()
                .filter(|shift| shift.timestamp > at),
        )
    }

    /// Traits just before the event at `event_index` (time `event_time`):
    /// the event's own shift and every later one are not in it.
    pub(crate) fn traits_before_event(&self, event_index: usize, event_time: Timestamp) -> Hexaco {
        if event_time > self.anchor {
            let applied = self
                .after_anchor
                .iter()
                .filter(|shift| shift.event_index < event_index);
            return self.with_shifts_applied(applied, event_time);
        }
        let undone = self.at_or_before_anchor.iter();
        self.with_shifts_undone(undone.filter(|shift| shift.event_index >= event_index))
    }

    /// Traits whose declared shifts were undone to reach `at` (sorted, no repeats).
    pub(crate) fn undone_traits(&self, at: Timestamp) -> Vec<HexacoPath> {
        let mut traits: Vec<HexacoPath> = self
            .at_or_before_anchor
            .iter()
            .filter(|shift| shift.timestamp > at)
            .map(|shift| shift.record.trait_path())
            .collect();
        traits.sort_unstable();
        traits.dedup();
        traits
    }

    /// The shift tally at `at`: the anchor tally plus shifts applied after the
    /// anchor up to `at`. Before the anchor it is the anchor tally (never
    /// derived by subtraction).
    pub(crate) fn tally_at(&self, at: Timestamp) -> PersonalityShiftTally {
        let mut tally = self.anchor_tally.clone();
        let applied: Vec<FormativeShift> = self
            .after_anchor
            .iter()
            .filter(|shift| shift.timestamp <= at)
            .cloned()
            .collect();
        record_into(&mut tally, &applied);
        tally
    }

    fn with_shifts_applied<'s>(
        &self,
        shifts: impl Iterator<Item = &'s FormativeShift>,
        at: Timestamp,
    ) -> Hexaco {
        let records: Vec<&BaseShiftRecord> = shifts.map(|shift| &shift.record).collect();
        let at_since_origin = duration_since_base_shift_origin(at);
        let mut traits = self.anchor_traits.clone();
        for trait_path in HexacoPath::all() {
            let trait_records: Vec<BaseShiftRecord> = records
                .iter()
                .filter(|record| record.trait_path() == trait_path)
                .map(|record| (*record).clone())
                .collect();
            let anchor_value = hexaco_trait(&self.anchor_traits, trait_path);
            let value = effective_base_at(anchor_value, &trait_records, at_since_origin);
            set_hexaco_trait(&mut traits, trait_path, value);
        }
        traits
    }

    /// Undoes shifts latest first, each as it stood at the anchor, clamping after each.
    fn with_shifts_undone<'s>(
        &self,
        shifts: impl DoubleEndedIterator<Item = &'s FormativeShift>,
    ) -> Hexaco {
        let anchor_since_origin = duration_since_base_shift_origin(self.anchor);
        let mut traits = self.anchor_traits.clone();
        for shift in shifts.rev() {
            let trait_path = shift.record.trait_path();
            let contribution = shift.record.contribution_at(anchor_since_origin);
            let undone = (hexaco_trait(&traits, trait_path) - contribution).clamp(-1.0, 1.0);
            set_hexaco_trait(&mut traits, trait_path, undone);
        }
        traits
    }
}

/// The shifts one event leaves, each through plasticity, stability, saturation
/// (against `tally`) and caps. Shifts that round to zero are dropped.
fn formative_shifts_of(
    event_index: usize,
    timestamped_event: &TimestampedEvent,
    entity: &Entity,
    tally: &PersonalityShiftTally,
) -> Vec<FormativeShift> {
    let since_origin = duration_since_base_shift_origin(timestamped_event.timestamp());
    applied_shifts(timestamped_event, entity, tally)
        .into_iter()
        .map(|(trait_path, shift)| FormativeShift {
            event_index,
            timestamp: timestamped_event.timestamp(),
            record: BaseShiftRecord::new(since_origin, trait_path, shift),
        })
        .collect()
}

/// Each requested shift of the event after all modifiers; zero-size ones dropped.
fn applied_shifts(
    timestamped_event: &TimestampedEvent,
    entity: &Entity,
    tally: &PersonalityShiftTally,
) -> Vec<(HexacoPath, f32)> {
    let age_years = entity_age_at(entity, timestamped_event.timestamp()).as_years() as u16;
    let species = entity.species();
    timestamped_event
        .event()
        .base_shifts()
        .iter()
        .filter_map(|&(trait_path, raw_amount)| {
            let existing = tally.total_in_direction_of(trait_path, raw_amount);
            let shift =
                apply_formative_modifiers(raw_amount, trait_path, age_years, existing, species);
            (shift.abs() >= f32::EPSILON).then_some((trait_path, shift))
        })
        .collect()
}

fn record_into(tally: &mut PersonalityShiftTally, shifts: &[FormativeShift]) {
    for shift in shifts {
        tally.record_shift(shift.record.trait_path(), shift.record.immediate());
    }
}

/// Time since the one fixed origin (1970-01-01) used both to record base shifts
/// and to evaluate them, so settling is timed the same way with or without a
/// `birth_date`. Times before the origin count as zero.
fn duration_since_base_shift_origin(timestamp: Timestamp) -> Duration {
    timestamp - Timestamp::from_ymd_hms(1970, 1, 1, 0, 0, 0)
}

/// Field selection only (one arm per HEXACO trait).
pub(crate) fn hexaco_trait(hexaco: &Hexaco, trait_path: HexacoPath) -> f32 {
    match trait_path {
        HexacoPath::Openness => hexaco.openness(),
        HexacoPath::Conscientiousness => hexaco.conscientiousness(),
        HexacoPath::Extraversion => hexaco.extraversion(),
        HexacoPath::Agreeableness => hexaco.agreeableness(),
        HexacoPath::Neuroticism => hexaco.neuroticism(),
        HexacoPath::HonestyHumility => hexaco.honesty_humility(),
    }
}

/// Field selection only (one arm per HEXACO trait).
pub(crate) fn set_hexaco_trait(hexaco: &mut Hexaco, trait_path: HexacoPath, value: f32) {
    match trait_path {
        HexacoPath::Openness => hexaco.set_openness(value),
        HexacoPath::Conscientiousness => hexaco.set_conscientiousness(value),
        HexacoPath::Extraversion => hexaco.set_extraversion(value),
        HexacoPath::Agreeableness => hexaco.set_agreeableness(value),
        HexacoPath::Neuroticism => hexaco.set_neuroticism(value),
        HexacoPath::HonestyHumility => hexaco.set_honesty_humility(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::EntityBuilder;
    use crate::enums::{EventType, Species};
    use crate::event::EventBuilder;
    use crate::types::EventId;

    fn at(year: i32, month: u32, day: u32) -> Timestamp {
        Timestamp::from_ymd_hms(year, month, day, 0, 0, 0)
    }

    fn adult_with_openness(openness: f32, tally: PersonalityShiftTally) -> Entity {
        EntityBuilder::new()
            .id("adult")
            .species(Species::Human)
            .age(Duration::years(30))
            .birth_date(at(1994, 1, 1))
            .hexaco(Hexaco::new().with_openness(openness))
            .personality_shift_tally(tally)
            .build()
            .unwrap()
    }

    fn formative(id: &str, trait_path: HexacoPath, raw: f32, when: Timestamp) -> TimestampedEvent {
        let event = EventBuilder::new(EventId::new(id).unwrap(), EventType::AchieveGoalMajor)
            .with_base_shift(trait_path, raw)
            .build()
            .unwrap();
        TimestampedEvent::new(event, when)
    }

    fn timeline(
        entity: &Entity,
        anchor: Timestamp,
        events: &[TimestampedEvent],
    ) -> PersonalityTimeline {
        let sorted: Vec<&TimestampedEvent> = events.iter().collect();
        PersonalityTimeline::new(entity, anchor, &sorted)
    }

    #[test]
    fn upward_shift_from_near_the_limit_clamps_and_later_downward_shift_starts_from_the_limit() {
        let entity = adult_with_openness(0.95, PersonalityShiftTally::new());
        let anchor = at(2024, 1, 1);
        let events = [
            formative("up", HexacoPath::Openness, 0.5, at(2024, 2, 1)),
            formative("down", HexacoPath::Openness, -0.5, at(2024, 3, 1)),
        ];
        let personality = timeline(&entity, anchor, &events);
        let downward = personality.after_anchor[1].record.immediate();
        assert!(downward < 0.0);

        let after_upward = personality.traits_at(at(2024, 2, 15)).openness();
        assert!((after_upward - 1.0).abs() < f32::EPSILON);
        let after_both = personality.traits_at(at(2024, 3, 15)).openness();
        assert!((after_both - (1.0 + downward)).abs() < 1e-6);
    }

    #[test]
    fn caller_tally_lowers_saturation_for_the_same_event() {
        let anchor = at(2024, 1, 1);
        let events = [formative("move", HexacoPath::Openness, 0.5, at(2024, 2, 1))];
        let mut half = PersonalityShiftTally::new();
        half.record_shift(HexacoPath::Openness, 0.5);
        let fresh = timeline(
            &adult_with_openness(0.0, PersonalityShiftTally::new()),
            anchor,
            &events,
        );
        let saturated = timeline(&adult_with_openness(0.0, half), anchor, &events);
        let fresh_shift = fresh.after_anchor[0].record.immediate();
        let saturated_shift = saturated.after_anchor[0].record.immediate();
        assert!(saturated_shift < fresh_shift);
        assert!((saturated_shift - fresh_shift * 0.5).abs() < 1e-6);
    }

    #[test]
    fn no_tally_size_gives_a_non_finite_trait() {
        let anchor = at(2024, 1, 1);
        let events = [formative("move", HexacoPath::Openness, 1.0, at(2024, 2, 1))];
        for existing in [0.0, 0.5, 1.0, 2.0, 1e6, f32::MAX] {
            let mut tally = PersonalityShiftTally::new();
            tally.record_shift(HexacoPath::Openness, existing);
            let personality = timeline(&adult_with_openness(0.2, tally), anchor, &events);
            let openness = personality.traits_at(at(2024, 6, 1)).openness();
            assert!(openness.is_finite(), "tally {existing} gave {openness}");
        }
    }

    #[test]
    fn shifts_after_the_anchor_accumulate_into_the_tally_and_saturate_later_ones() {
        let anchor = at(2024, 1, 1);
        let events = [
            formative("first", HexacoPath::Agreeableness, 0.3, at(2024, 1, 15)),
            formative("second", HexacoPath::Agreeableness, 0.3, at(2024, 2, 15)),
        ];
        let personality = timeline(
            &adult_with_openness(0.0, PersonalityShiftTally::new()),
            anchor,
            &events,
        );
        let first = personality.after_anchor[0].record.immediate();
        let second = personality.after_anchor[1].record.immediate();
        assert!(second < first);

        let tally_between = personality.tally_at(at(2024, 2, 1));
        assert!((tally_between.upward_total(HexacoPath::Agreeableness) - first).abs() < 1e-6);
        let tally_after = personality.tally_at(at(2024, 3, 1));
        let both = first + second;
        assert!((tally_after.upward_total(HexacoPath::Agreeableness) - both).abs() < 1e-6);
    }

    #[test]
    fn tally_before_the_anchor_is_the_anchor_tally() {
        let anchor = at(2024, 6, 1);
        let mut caller_tally = PersonalityShiftTally::new();
        caller_tally.record_shift(HexacoPath::Neuroticism, 0.2);
        let events = [formative(
            "loss",
            HexacoPath::Neuroticism,
            0.5,
            at(2024, 3, 1),
        )];
        let personality = timeline(
            &adult_with_openness(0.0, caller_tally.clone()),
            anchor,
            &events,
        );
        assert_eq!(personality.tally_at(at(2024, 1, 1)), caller_tally);
    }

    #[test]
    fn undoing_a_shift_before_the_anchor_restores_the_trait_and_names_it() {
        let anchor = at(2024, 6, 1);
        let events = [formative(
            "loss",
            HexacoPath::Neuroticism,
            0.5,
            at(2024, 3, 1),
        )];
        let entity = EntityBuilder::new()
            .id("adult")
            .species(Species::Human)
            .age(Duration::years(30))
            .birth_date(at(1994, 1, 1))
            .hexaco(Hexaco::new().with_neuroticism(0.4))
            .build()
            .unwrap();
        let personality = timeline(&entity, anchor, &events);
        let shift = personality.at_or_before_anchor[0].record.immediate();
        assert!(shift > 0.0);

        let before = personality.traits_at(at(2024, 1, 1));
        assert!((before.neuroticism() - (0.4 - shift)).abs() < 1e-6);
        assert!(before.neuroticism().is_finite());
        assert_eq!(
            personality.undone_traits(at(2024, 1, 1)),
            vec![HexacoPath::Neuroticism]
        );
        assert!(personality.undone_traits(at(2024, 4, 1)).is_empty());
        assert!((personality.traits_at(at(2024, 4, 1)).neuroticism() - 0.4).abs() < f32::EPSILON);
    }

    #[test]
    fn undo_clamps_after_each_step() {
        let anchor = at(2024, 6, 1);
        let events = [formative("rise", HexacoPath::Openness, 1.0, at(2024, 3, 1))];
        let personality = timeline(
            &adult_with_openness(-0.95, PersonalityShiftTally::new()),
            anchor,
            &events,
        );
        let before = personality.traits_at(at(2024, 1, 1)).openness();
        assert!((before - (-1.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn traits_before_an_event_leave_out_its_own_and_later_shifts() {
        let anchor = at(2024, 6, 1);
        let events = [
            formative("before_anchor", HexacoPath::Openness, 0.5, at(2024, 3, 1)),
            formative("after_anchor", HexacoPath::Openness, 0.5, at(2024, 9, 1)),
            formative("later", HexacoPath::Openness, 0.5, at(2024, 10, 1)),
        ];
        let personality = timeline(
            &adult_with_openness(0.0, PersonalityShiftTally::new()),
            anchor,
            &events,
        );
        let undone = personality.at_or_before_anchor[0].record.immediate();
        let applied = personality.after_anchor[0].record.immediate();

        let before_first = personality
            .traits_before_event(0, at(2024, 3, 1))
            .openness();
        assert!((before_first - (-undone)).abs() < 1e-6);
        let before_second = personality
            .traits_before_event(1, at(2024, 9, 1))
            .openness();
        assert!(before_second.abs() < f32::EPSILON);
        let before_third = personality
            .traits_before_event(2, at(2024, 10, 1))
            .openness();
        assert!((before_third - applied).abs() < 1e-6);
    }

    #[test]
    fn event_after_the_query_does_not_shift_the_query() {
        let anchor = at(2024, 1, 1);
        let events = [formative(
            "combat",
            HexacoPath::Agreeableness,
            -0.2,
            at(2024, 4, 10),
        )];
        let personality = timeline(
            &adult_with_openness(0.0, PersonalityShiftTally::new()),
            anchor,
            &events,
        );
        assert_eq!(personality.after_anchor.len(), 1);
        assert!(personality.traits_at(at(2024, 2, 1)).agreeableness().abs() < f32::EPSILON);
    }

    #[test]
    fn event_before_birth_is_shifted_at_age_zero() {
        let entity = EntityBuilder::new()
            .id("child")
            .species(Species::Human)
            .age(Duration::years(30))
            .birth_date(at(2010, 1, 1))
            .build()
            .unwrap();
        let events = [formative(
            "early",
            HexacoPath::Neuroticism,
            0.25,
            at(2005, 6, 1),
        )];
        let personality = timeline(&entity, at(2000, 1, 1), &events);
        assert_eq!(personality.after_anchor.len(), 1);
    }

    #[test]
    fn entity_without_birth_date_uses_its_anchor_age() {
        let entity = EntityBuilder::new()
            .id("adult")
            .species(Species::Human)
            .age(Duration::years(35))
            .build()
            .unwrap();
        let events = [formative(
            "strain",
            HexacoPath::Conscientiousness,
            -0.15,
            at(2024, 1, 15),
        )];
        let personality = timeline(&entity, at(2024, 1, 1), &events);
        assert_eq!(personality.after_anchor.len(), 1);
    }

    #[test]
    fn event_before_1970_origin_is_still_shifted() {
        let entity = EntityBuilder::new()
            .id("elder")
            .species(Species::Human)
            .age(Duration::years(30))
            .birth_date(at(1940, 1, 1))
            .build()
            .unwrap();
        let events = [formative(
            "war",
            HexacoPath::Extraversion,
            -0.20,
            at(1960, 6, 1),
        )];
        let personality = timeline(&entity, at(1950, 1, 1), &events);
        assert_eq!(personality.after_anchor.len(), 1);
        assert!(personality.traits_at(at(2000, 1, 1)).extraversion() < 0.0);
    }

    #[test]
    fn shift_that_rounds_to_zero_is_dropped() {
        let events = [formative(
            "tiny",
            HexacoPath::Extraversion,
            1e-8,
            at(2020, 6, 1),
        )];
        let personality = timeline(
            &adult_with_openness(0.0, PersonalityShiftTally::new()),
            at(2020, 1, 1),
            &events,
        );
        assert!(personality.after_anchor.is_empty());
    }

    #[test]
    fn severe_shift_is_still_settling_one_month_after_the_event() {
        let entity = EntityBuilder::new()
            .id("child")
            .species(Species::Human)
            .age(Duration::years(10))
            .birth_date(at(1990, 1, 1))
            .build()
            .unwrap();
        let event_time = at(2000, 1, 2);
        let events = [formative("move", HexacoPath::Openness, 1.0, event_time)];
        let personality = timeline(&entity, at(2000, 1, 1), &events);
        let record = &personality.after_anchor[0].record;
        assert!(record.is_severe());
        let query = event_time + Duration::days(30);
        let contribution = record.contribution_at(duration_since_base_shift_origin(query));
        assert!(contribution < record.immediate());
        assert!(contribution > record.settled());
        assert!((personality.traits_at(query).openness() - contribution).abs() < 1e-6);
    }

    #[test]
    fn every_trait_can_be_read_and_written() {
        let mut traits = Hexaco::new();
        for (index, trait_path) in HexacoPath::all().into_iter().enumerate() {
            let value = index as f32 / 10.0;
            set_hexaco_trait(&mut traits, trait_path, value);
            assert!((hexaco_trait(&traits, trait_path) - value).abs() < f32::EPSILON);
        }
    }
}
