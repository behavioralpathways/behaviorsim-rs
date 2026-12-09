//! Memory consolidation: mood-congruent priming.
//!
//! The mood a person is in biases which memories they retrieve, and those
//! memories pull mood further:
//!
//! - Negative mood + negative memories -> negative valence priming
//! - Positive mood + positive memories -> positive valence priming
//! - High-salience memory retrieval -> arousal priming
//!
//! `state_at()` evaluates priming on the monthly segment grid: at each segment
//! start it reads the memories formed by then and the declared mood, and the
//! priming term relaxes toward the result at the mood's own half-life.
//! Memory layer mutations are not performed here to keep `state_at()` pure.

use crate::memory::{
    MemoryEntry, MemoryLayer, MemoryLayers, MemoryTag, DEFAULT_SALIENCE_HALF_LIFE_DAYS,
};
use crate::state::{Mood, SpeciesClock};
use crate::types::{CountedTimestamp, EntityId, Timestamp};

/// Priming deltas computed from memory consolidation.
///
/// These values represent the mood changes induced by mood-congruent
/// memory retrieval during state computation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrimingDeltas {
    /// Change in valence from mood-congruent memory retrieval.
    /// Negative mood retrieves more negative memories, amplifying negative valence.
    pub valence_delta: f32,

    /// Change in arousal from high-salience memory activation.
    /// High-salience memories increase arousal when retrieved.
    pub arousal_delta: f32,
}

impl PrimingDeltas {
    /// Creates a new PrimingDeltas with zero values.
    #[must_use]
    pub fn zero() -> Self {
        PrimingDeltas {
            valence_delta: 0.0,
            arousal_delta: 0.0,
        }
    }

    /// Creates a new PrimingDeltas with specified values.
    #[must_use]
    pub fn new(valence_delta: f32, arousal_delta: f32) -> Self {
        PrimingDeltas {
            valence_delta,
            arousal_delta,
        }
    }
}

impl Default for PrimingDeltas {
    fn default() -> Self {
        PrimingDeltas::zero()
    }
}

/// Maximum priming effect that can be applied.
const MAX_PRIMING_EFFECT: f32 = 0.2;

/// Total valence pull of all memories, saturated toward ±[`MAX_PRIMING_EFFECT`]:
/// `cap × tanh(pull / cap)`.
///
/// Model choice. Each memory counts by its own strength (valence × salience ×
/// congruence); the pulls add up instead of being averaged, so one strong
/// memory is not diluted by many unrelated ones. `tanh` scaled to the cap
/// keeps a small pull unchanged (slope 1 at zero, so a single memory primes
/// as before), bounds any number of memories by the cap, and is smooth and
/// odd, so positive and negative pulls saturate the same way and the result
/// has no kink for the segment grid to step over.
fn saturated_valence_pull(total_pull: f32) -> f32 {
    MAX_PRIMING_EFFECT * (total_pull / MAX_PRIMING_EFFECT).tanh()
}

/// Minimum salience threshold for memories to contribute to arousal priming.
const AROUSAL_PRIMING_SALIENCE_THRESHOLD: f32 = 0.5;

/// Arousal boost per high-salience memory (scaled by actual salience).
const AROUSAL_PRIMING_FACTOR: f32 = 0.02;

/// How far past neutral a betrayer's earlier memories can turn (λ): at full
/// strength they end up pulling mood the other way at half their old weight.
///
/// model-choice (judgment, not sourced): owner decision, affect-expert proposal.
const BETRAYAL_OVERSHOOT: f64 = 0.5;

/// Reappraisal half-life (H), in days on the species clock: half of the
/// souring of a betrayer's earlier memories has happened after this long.
///
/// model-choice (judgment, not sourced): about a month, the span in which a
/// person typically makes sense of a discovered betrayal and re-reads the
/// betrayer's past kindness. Shorter would make the souring a step at the
/// betrayal; much longer would leave fond memories lifting mood for a season
/// after it.
pub(crate) const BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS: f64 = 30.0;

/// A declared betrayal (`EventType::ExperienceBetrayalTrust` with a source).
///
/// Theory (secondhand): mood-congruent memory (Bower 1981) makes memories
/// pull mood toward their own tone; betrayal reappraisal (Freyd's betrayal
/// trauma; Mayer, Davis & Schoorman's trust model) re-reads the betrayer's
/// earlier acts once trust is violated. Together: memories that involve the
/// betrayer, formed before the betrayal, lose their tone over the weeks after
/// it and can turn against the betrayer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Betrayal {
    pub(crate) at: Timestamp,
    pub(crate) betrayer: EntityId,
    /// `s` = severity × `confidence_violated` (1.0 when the payload does not
    /// say), within 0..=1.
    pub(crate) strength: f64,
}

/// One betrayal's souring multiplier on a memory's valence contribution is
/// `m(t) = 1 − (1 + λ)·s·(1 − 2^(−d/H))`, `d` days (species clock) after the
/// betrayal: 1 at the betrayal, tending to `1 − (1 + λ)·s`. It is built from
/// the two functions below.
///
/// Share of a memory's warmth one betrayal leaves, `w = 1 − s·(1 − 2^(−d/H))`:
/// 1 at the betrayal, 0 once a full-strength betrayal is fully reappraised.
fn betrayal_remaining_warmth(days_since_betrayal: f64, strength: f64) -> f64 {
    let progress = 1.0 - (-days_since_betrayal / BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS).exp2();
    1.0 - strength * progress
}

/// `m = 1 − (1 + λ)·(1 − w)`: maps remaining warmth `w` in 0..=1 to the
/// souring multiplier, so `m` never goes below `−λ`.
fn souring_multiplier_from_remaining_warmth(remaining_warmth: f64) -> f64 {
    1.0 - (1.0 + BETRAYAL_OVERSHOOT) * (1.0 - remaining_warmth)
}

/// Mood-congruent priming of every memory in `memories` for this mood.
///
/// Memory polarity comes PRIMARILY from tags (`is_negative()` /
/// `is_positive()`), with the emotional snapshot's valence as a secondary factor.
#[must_use]
pub fn compute_priming_deltas(memories: &MemoryLayers, mood: &Mood) -> PrimingDeltas {
    let mut sums = PrimingSums::default();
    for memory in memories.all_memories() {
        sums.add(memory);
    }
    sums.deltas_at(mood.valence_effective())
}

/// Running priming sums over a growing set of memories, so priming can be
/// re-evaluated for a new mood without walking every memory again.
///
/// Memories are grouped by tag polarity: within a group every memory gets the
/// same mood congruence, so the group's summed `memory valence x salience` is
/// weighted once by `compute_mood_congruence`.
#[derive(Debug, Clone, Default)]
pub(crate) struct PrimingSums {
    groups: Vec<PolarityGroup>,
    /// Arousal pull of the memories that never fade.
    arousal: f32,
    /// Memories whose pull fades from formation (kept out of the group sums).
    fading: Vec<FadingMemory>,
    /// Contributions soured by a later betrayal (already counted at full weight).
    soured: Vec<SouredContribution>,
    /// Per-group weights buffer reused by every `deltas_at_time` call.
    scratch_weights: Vec<f32>,
}

/// How a memory's priming pull fades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemoryFade {
    /// Immediate, short-term and long-term memories: salience itself fades
    /// (`DEFAULT_SALIENCE_HALF_LIFE_DAYS`).
    Salience,
    /// Legacy memories: salience stays (for retrieval); only the mood pull
    /// fades, negative faster than positive (fading affect bias).
    LegacyMoodPull,
}

impl MemoryFade {
    /// Legacy memories fade only in mood pull; every other layer fades in salience.
    pub(crate) fn of_layer(layer: MemoryLayer) -> Self {
        if layer == MemoryLayer::Legacy {
            MemoryFade::LegacyMoodPull
        } else {
            MemoryFade::Salience
        }
    }
}

/// When and how one memory's pull fades.
#[derive(Debug, Clone, Copy)]
struct PullFade {
    formed_at: CountedTimestamp,
    fade: MemoryFade,
    pulls_negative: bool,
}

impl PullFade {
    fn new(formed_at: Timestamp, fade: MemoryFade, memory_valence: f32) -> Self {
        PullFade {
            formed_at: CountedTimestamp::new(formed_at),
            fade,
            pulls_negative: memory_valence < 0.0,
        }
    }

    /// Fraction of the memory's valence pull left at `at`.
    fn factor(self, at: CountedTimestamp, clock: SpeciesClock) -> f32 {
        let half_life_days = match (self.fade, self.pulls_negative) {
            (MemoryFade::Salience, _) => f64::from(DEFAULT_SALIENCE_HALF_LIFE_DAYS),
            (MemoryFade::LegacyMoodPull, true) => LEGACY_NEGATIVE_PULL_HALF_LIFE_DAYS,
            (MemoryFade::LegacyMoodPull, false) => LEGACY_POSITIVE_PULL_HALF_LIFE_DAYS,
        };
        fade_factor(self.formed_at, at, clock, half_life_days)
    }

    /// Arousal pull left: faded salience against the threshold, or for Legacy
    /// the full salience's pull scaled by the mood-pull fade.
    fn arousal(self, salience: f32, factor: f32) -> f32 {
        match self.fade {
            MemoryFade::Salience => arousal_pull(salience * factor),
            MemoryFade::LegacyMoodPull => arousal_pull(salience) * factor,
        }
    }
}

/// A memory whose priming pull fades from formation.
#[derive(Debug, Clone, Copy)]
struct FadingMemory {
    group: usize,
    valence: f32,
    salience: f32,
    pull_fade: PullFade,
}

/// One memory's valence contribution and the betrayals that sour it.
#[derive(Debug, Clone)]
struct SouredContribution {
    group: usize,
    contribution: f32,
    /// How the soured memory's pull fades; `None` when it does not.
    pull_fade: Option<PullFade>,
    /// `(when, strength)` of each betrayal souring this memory.
    betrayals: Vec<(CountedTimestamp, f64)>,
}

/// Half-life (species-clock days) of a Legacy memory's **positive** mood pull
/// in priming: 5 years.
///
/// Model choice (judgment). Fading affect bias: the feeling attached to an
/// autobiographical memory weakens over months to years, and unpleasant
/// feeling weakens faster than pleasant (Walker & Skowronski, fading affect
/// bias research; secondhand, not read here). Studies span about 3 months to
/// 4.5 years and find pleasant affect still clearly present at the longest
/// delays, so a multi-year half-life. The memory itself and its salience are
/// unchanged.
const LEGACY_POSITIVE_PULL_HALF_LIFE_DAYS: f64 = 5.0 * 365.0;

/// Half-life (species-clock days) of a Legacy memory's **negative** mood pull
/// in priming: 2 years, 2.5× faster than positive.
///
/// Model choice (judgment), same source as
/// [`LEGACY_POSITIVE_PULL_HALF_LIFE_DAYS`] (Walker & Skowronski; secondhand):
/// unpleasant affect fades meaningfully faster than pleasant.
const LEGACY_NEGATIVE_PULL_HALF_LIFE_DAYS: f64 = 2.0 * 365.0;

/// `0.5^(days / half_life_days)`, days from `formed_at` to `at` on the species clock.
fn fade_factor(
    formed_at: CountedTimestamp,
    at: CountedTimestamp,
    clock: SpeciesClock,
    half_life_days: f64,
) -> f32 {
    let days = species_clock_days(at.signed_seconds_since(formed_at).max(0), clock);
    (-days / half_life_days).exp2() as f32
}

/// Real-time `seconds` as days on the species clock.
fn species_clock_days(seconds: i64, clock: SpeciesClock) -> f64 {
    clock.elapsed(seconds as f64) / 86_400.0
}

fn arousal_pull(salience: f32) -> f32 {
    if salience >= AROUSAL_PRIMING_SALIENCE_THRESHOLD {
        salience * AROUSAL_PRIMING_FACTOR
    } else {
        0.0
    }
}

/// Memories sharing one tag polarity.
#[derive(Debug, Clone, Copy)]
struct PolarityGroup {
    tag_polarity: f32,
    has_polarity_tags: bool,
    weighted_valence: f32,
}

impl PrimingSums {
    /// Adds one memory's contribution.
    pub(crate) fn add(&mut self, memory: &MemoryEntry) {
        let salience = memory.salience();
        let (tag_polarity, has_polarity_tags) = compute_tag_polarity(memory.tags());
        let memory_valence = memory_valence(memory, tag_polarity, has_polarity_tags);
        let group = self.group_index_for(tag_polarity, has_polarity_tags);
        self.groups[group].weighted_valence += memory_valence * salience;
        self.arousal += arousal_pull(salience);
    }

    /// Adds a memory whose pull fades from `formed_at` as `fade` says.
    pub(crate) fn add_fading(
        &mut self,
        memory: &MemoryEntry,
        formed_at: Timestamp,
        fade: MemoryFade,
    ) {
        let (tag_polarity, has_polarity_tags) = compute_tag_polarity(memory.tags());
        let valence = memory_valence(memory, tag_polarity, has_polarity_tags);
        let group = self.group_index_for(tag_polarity, has_polarity_tags);
        self.fading.push(FadingMemory {
            group,
            valence,
            salience: memory.salience(),
            pull_fade: PullFade::new(formed_at, fade, valence),
        });
    }

    fn group_index(&self, tag_polarity: f32, has_polarity_tags: bool) -> usize {
        self.groups
            .iter()
            .position(|group| group.is(tag_polarity, has_polarity_tags))
            .expect("the memory's group was added first")
    }

    /// Index of the memory's group, added empty if it is the first of its polarity.
    fn group_index_for(&mut self, tag_polarity: f32, has_polarity_tags: bool) -> usize {
        let position = self
            .groups
            .iter()
            .position(|group| group.is(tag_polarity, has_polarity_tags));
        position.unwrap_or_else(|| {
            self.groups.push(PolarityGroup {
                tag_polarity,
                has_polarity_tags,
                weighted_valence: 0.0,
            });
            self.groups.len() - 1
        })
    }

    /// Marks an added memory as soured by each of `betrayals` from its time on.
    /// `fades_from` is the memory's formation time and fade when its pull
    /// fades, else `None`.
    ///
    /// Several betrayals of the same memory multiply the warmth each leaves,
    /// `w = Π w_i`, then map to `m = 1 − (1 + λ)·(1 − w)`. model-choice
    /// (judgment, not sourced): one betrayal is unchanged; repeated partial
    /// betrayals still deepen the souring, but no number of betrayals turns a
    /// memory past the full-strength single-betrayal floor `−λ`. Re-reading
    /// someone's past kindness can conclude "none of it was real" only once;
    /// adding the betrayals instead drove `m` toward −3.5 for three.
    pub(crate) fn sour(
        &mut self,
        memory: &MemoryEntry,
        betrayals: &[&Betrayal],
        fades_from: Option<(Timestamp, MemoryFade)>,
    ) {
        let (tag_polarity, has_polarity_tags) = compute_tag_polarity(memory.tags());
        let valence = memory_valence(memory, tag_polarity, has_polarity_tags);
        let pull_fade = fades_from.map(|(formed_at, fade)| PullFade::new(formed_at, fade, valence));
        self.soured.push(SouredContribution {
            group: self.group_index(tag_polarity, has_polarity_tags),
            contribution: valence * memory.salience(),
            pull_fade,
            betrayals: betrayals
                .iter()
                .map(|betrayal| (CountedTimestamp::new(betrayal.at), betrayal.strength))
                .collect(),
        });
    }

    /// Priming for a mood with this valence: summed memory pulls, saturated at the cap.
    pub(crate) fn deltas_at(&self, mood_valence: f32) -> PrimingDeltas {
        let weights = self.groups.iter().map(|group| group.weighted_valence);
        self.deltas_with_weights(mood_valence, weights, self.arousal)
    }

    /// [`deltas_at`](Self::deltas_at) at time `at`: fading memories at their
    /// faded pull and soured memories at their reduced weight (`m(t)`),
    /// both on the species clock.
    pub(crate) fn deltas_at_time(
        &mut self,
        mood_valence: f32,
        at: CountedTimestamp,
        clock: SpeciesClock,
    ) -> PrimingDeltas {
        if self.soured.is_empty() && self.fading.is_empty() {
            return self.deltas_at(mood_valence);
        }
        let mut weights = std::mem::take(&mut self.scratch_weights);
        weights.clear();
        weights.extend(self.groups.iter().map(|group| group.weighted_valence));
        let arousal = self.arousal + self.add_faded_memories(&mut weights, at, clock);
        self.add_souring(&mut weights, at, clock);
        let deltas = self.deltas_with_weights(mood_valence, weights.iter().copied(), arousal);
        self.scratch_weights = weights;
        deltas
    }

    /// Adds each fading memory's valence pull to its group; returns their arousal pull.
    fn add_faded_memories(
        &self,
        weights: &mut [f32],
        at: CountedTimestamp,
        clock: SpeciesClock,
    ) -> f32 {
        let mut arousal = 0.0;
        for memory in &self.fading {
            let factor = memory.pull_fade.factor(at, clock);
            weights[memory.group] += memory.valence * memory.salience * factor;
            arousal += memory.pull_fade.arousal(memory.salience, factor);
        }
        arousal
    }

    fn add_souring(&self, weights: &mut [f32], at: CountedTimestamp, clock: SpeciesClock) {
        for soured in &self.soured {
            let multiplier = soured.multiplier_at(at, clock);
            if multiplier == 1.0 {
                continue;
            }
            let fade = soured
                .pull_fade
                .map_or(1.0, |pull_fade| pull_fade.factor(at, clock));
            weights[soured.group] += soured.contribution * fade * (multiplier - 1.0) as f32;
        }
    }

    fn deltas_with_weights(
        &self,
        mood_valence: f32,
        weights: impl Iterator<Item = f32>,
        arousal: f32,
    ) -> PrimingDeltas {
        let total_pull: f32 = self
            .groups
            .iter()
            .zip(weights)
            .map(|(group, weight)| group.primed_valence(mood_valence, weight))
            .sum();
        PrimingDeltas::new(
            saturated_valence_pull(total_pull),
            arousal.clamp(0.0, MAX_PRIMING_EFFECT),
        )
    }
}

impl SouredContribution {
    /// Combined souring multiplier at `at` from the betrayals before it (see
    /// [`PrimingSums::sour`]); 1 when none has happened yet.
    fn multiplier_at(&self, at: CountedTimestamp, clock: SpeciesClock) -> f64 {
        let remaining_warmth: f64 = self
            .betrayals
            .iter()
            .filter(|(betrayal_at, _)| betrayal_at.timestamp() < at.timestamp())
            .map(|&(betrayal_at, strength)| {
                let days = species_clock_days(at.signed_seconds_since(betrayal_at), clock);
                betrayal_remaining_warmth(days, strength)
            })
            .product();
        souring_multiplier_from_remaining_warmth(remaining_warmth)
    }
}

impl PolarityGroup {
    fn is(&self, tag_polarity: f32, has_polarity_tags: bool) -> bool {
        self.has_polarity_tags == has_polarity_tags
            && self.tag_polarity.to_bits() == tag_polarity.to_bits()
    }

    /// The group's valence pull for this mood from its summed `valence × salience`
    /// (`weighted_valence`), before saturation.
    fn primed_valence(&self, mood_valence: f32, weighted_valence: f32) -> f32 {
        let congruence =
            compute_mood_congruence(mood_valence, self.tag_polarity, self.has_polarity_tags);
        weighted_valence * congruence * 0.1
    }
}

/// A memory's valence: tags first (weight 0.7, snapshot 0.3), the emotional
/// snapshot alone when it has no polarity tags.
fn memory_valence(memory: &MemoryEntry, tag_polarity: f32, has_polarity_tags: bool) -> f32 {
    let snapshot_valence = memory.emotional_snapshot().valence();
    if has_polarity_tags {
        tag_polarity * 0.7 + snapshot_valence * 0.3
    } else {
        snapshot_valence
    }
}

/// Computes the polarity of a memory based on its tags.
///
/// Returns a tuple of (polarity, has_polarity_tags) where:
/// - polarity is in range [-1.0, 1.0]: negative tags contribute -1, positive tags contribute +1
/// - has_polarity_tags is true if any positive or negative tags were found
///
/// Tags are the primary source of memory polarity per spec requirements.
fn compute_tag_polarity(tags: &[MemoryTag]) -> (f32, bool) {
    let mut negative_count = 0;
    let mut positive_count = 0;

    for tag in tags {
        if tag.is_negative() {
            negative_count += 1;
        }
        if tag.is_positive() {
            positive_count += 1;
        }
    }

    let total_polarity_tags = negative_count + positive_count;
    if total_polarity_tags == 0 {
        return (0.0, false);
    }

    // Net polarity: (positive - negative) / total, normalized to [-1, 1]
    let polarity = (positive_count as f32 - negative_count as f32) / total_polarity_tags as f32;

    (polarity, true)
}

/// Computes mood congruence factor based on mood valence and memory tag polarity.
///
/// When tag polarity matches mood sign, retrieval weight is boosted.
/// When they oppose, retrieval weight is reduced.
/// Neutral mood or no polarity tags results in neutral weighting.
fn compute_mood_congruence(mood_valence: f32, tag_polarity: f32, has_polarity_tags: bool) -> f32 {
    if !has_polarity_tags {
        // No polarity tags: use neutral congruence
        return 1.0;
    }

    if mood_valence.abs() < 0.1 {
        // Neutral mood: no bias
        return 1.0;
    }

    // Check if mood and tag polarity have same sign (congruent)
    let mood_negative = mood_valence < 0.0;
    let tag_negative = tag_polarity < 0.0;

    if mood_negative == tag_negative && tag_polarity.abs() > 0.1 {
        // Congruent: mood and memory tags have same polarity
        1.0 + mood_valence.abs() * 0.5 // Boost retrieval weight
    } else if tag_polarity.abs() < 0.1 {
        // Mixed tags (roughly neutral polarity): no strong bias
        1.0
    } else {
        // Incongruent: mood and memory tags have opposite polarity
        1.0 - mood_valence.abs() * 0.3 // Reduce retrieval weight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Species;
    use crate::memory::EmotionalSnapshot;
    use crate::types::{Duration, MemoryId};

    fn create_memory_with_emotion(valence: f32, arousal: f32, salience: f32) -> MemoryEntry {
        MemoryEntry::new(
            MemoryId::new("memory_1").unwrap(),
            Duration::days(1),
            "Test memory",
        )
        .with_emotional_snapshot(EmotionalSnapshot::new(valence, arousal, 0.0))
        .with_salience(salience)
    }

    fn create_negative_memory(salience: f32) -> MemoryEntry {
        create_memory_with_emotion(-0.7, 0.3, salience).add_tag(MemoryTag::Loss)
    }

    fn create_positive_memory(salience: f32) -> MemoryEntry {
        create_memory_with_emotion(0.7, 0.3, salience).add_tag(MemoryTag::Achievement)
    }

    #[test]
    fn negative_mood_increases_negative_memory_priming() {
        let mut memories = MemoryLayers::new();
        memories.add(MemoryLayer::ShortTerm, create_negative_memory(0.7));
        memories.add(MemoryLayer::ShortTerm, create_positive_memory(0.7));

        // Negative mood
        let negative_mood = Mood::new().with_valence_base(-0.5);
        let negative_priming = compute_priming_deltas(&memories, &negative_mood);

        // Neutral mood
        let neutral_mood = Mood::new();
        let neutral_priming = compute_priming_deltas(&memories, &neutral_mood);

        // Negative mood should produce more negative valence delta
        // (negative memories are weighted higher)
        assert!(negative_priming.valence_delta < neutral_priming.valence_delta);
    }

    #[test]
    fn positive_mood_increases_positive_memory_priming() {
        let mut memories = MemoryLayers::new();
        memories.add(MemoryLayer::ShortTerm, create_negative_memory(0.7));
        memories.add(MemoryLayer::ShortTerm, create_positive_memory(0.7));

        // Positive mood
        let positive_mood = Mood::new().with_valence_base(0.5);
        let positive_priming = compute_priming_deltas(&memories, &positive_mood);

        // Neutral mood
        let neutral_mood = Mood::new();
        let neutral_priming = compute_priming_deltas(&memories, &neutral_mood);

        // Positive mood should produce more positive valence delta
        // (positive memories are weighted higher)
        assert!(positive_priming.valence_delta > neutral_priming.valence_delta);
    }

    #[test]
    fn negative_memories_give_negative_valence_priming() {
        let mut memories = MemoryLayers::new();
        for _ in 0..5 {
            memories.add(MemoryLayer::ShortTerm, create_negative_memory(0.8));
        }
        let deltas = compute_priming_deltas(&memories, &Mood::new());
        assert!(deltas.valence_delta < 0.0);
    }

    #[test]
    fn high_salience_memories_give_arousal_priming() {
        let mut memories = MemoryLayers::new();
        for _ in 0..5 {
            memories.add(
                MemoryLayer::ShortTerm,
                create_memory_with_emotion(0.0, 0.0, 0.8),
            );
        }
        let deltas = compute_priming_deltas(&memories, &Mood::new());
        assert!(deltas.arousal_delta > 0.0);
    }

    #[test]
    fn same_inputs_produce_same_output() {
        let mut memories = MemoryLayers::new();
        memories.add(MemoryLayer::ShortTerm, create_negative_memory(0.7));
        memories.add(MemoryLayer::ShortTerm, create_positive_memory(0.6));
        let mood = Mood::new().with_valence_base(-0.4);
        assert_eq!(
            compute_priming_deltas(&memories, &mood),
            compute_priming_deltas(&memories, &mood)
        );
    }

    #[test]
    fn priming_sums_added_one_by_one_match_full_computation() {
        let mut memories = MemoryLayers::new();
        let mut sums = PrimingSums::default();
        let added = [
            create_negative_memory(0.7),
            create_positive_memory(0.6),
            create_memory_with_emotion(-0.2, 0.1, 0.3),
            create_negative_memory(0.9),
        ];
        for memory in added {
            sums.add(&memory);
            memories.add(MemoryLayer::ShortTerm, memory);
        }
        for valence in [-0.6_f32, -0.05, 0.0, 0.3] {
            let mood = Mood::new().with_valence_base(valence);
            let full = compute_priming_deltas(&memories, &mood);
            let incremental = sums.deltas_at(valence);
            assert!((full.valence_delta - incremental.valence_delta).abs() < 1e-7);
            assert!((full.arousal_delta - incremental.arousal_delta).abs() < 1e-7);
        }
    }

    #[test]
    fn priming_sums_with_no_memories_give_zero() {
        assert_eq!(
            PrimingSums::default().deltas_at(-0.5),
            PrimingDeltas::zero()
        );
    }

    #[test]
    fn priming_deltas_zero_creates_zero_values() {
        let deltas = PrimingDeltas::zero();
        assert!(deltas.valence_delta.abs() < f32::EPSILON);
        assert!(deltas.arousal_delta.abs() < f32::EPSILON);
    }

    #[test]
    fn priming_deltas_new_stores_values() {
        let deltas = PrimingDeltas::new(0.3, 0.2);
        assert!((deltas.valence_delta - 0.3).abs() < f32::EPSILON);
        assert!((deltas.arousal_delta - 0.2).abs() < f32::EPSILON);
    }

    #[test]
    fn priming_deltas_default_is_zero() {
        let deltas = PrimingDeltas::default();
        assert!(deltas.valence_delta.abs() < f32::EPSILON);
        assert!(deltas.arousal_delta.abs() < f32::EPSILON);
    }

    #[test]
    fn priming_deltas_clone_and_equality() {
        let deltas1 = PrimingDeltas::new(0.5, 0.3);
        let deltas2 = deltas1;
        assert_eq!(deltas1, deltas2);
    }

    #[test]
    fn priming_deltas_debug_format() {
        let deltas = PrimingDeltas::new(0.1, 0.2);
        let debug = format!("{:?}", deltas);
        assert!(debug.contains("PrimingDeltas"));
    }

    #[test]
    fn compute_priming_deltas_empty_memories_returns_zero() {
        let memories = MemoryLayers::new();
        let mood = Mood::new();

        let deltas = compute_priming_deltas(&memories, &mood);

        assert!(deltas.valence_delta.abs() < f32::EPSILON);
        assert!(deltas.arousal_delta.abs() < f32::EPSILON);
    }

    #[test]
    fn arousal_priming_only_from_high_salience() {
        let mut low_salience_memories = MemoryLayers::new();
        low_salience_memories.add(
            MemoryLayer::ShortTerm,
            create_memory_with_emotion(0.0, 0.0, 0.2), // Low salience
        );

        let mut high_salience_memories = MemoryLayers::new();
        high_salience_memories.add(
            MemoryLayer::ShortTerm,
            create_memory_with_emotion(0.0, 0.0, 0.8), // High salience
        );

        let mood = Mood::new();

        let low_deltas = compute_priming_deltas(&low_salience_memories, &mood);
        let high_deltas = compute_priming_deltas(&high_salience_memories, &mood);

        // Low salience should not contribute to arousal
        assert!(low_deltas.arousal_delta.abs() < f32::EPSILON);

        // High salience should contribute to arousal
        assert!(high_deltas.arousal_delta > 0.0);
    }

    #[test]
    fn priming_is_clamped_to_bounds() {
        let mut memories = MemoryLayers::new();
        // Add many extreme negative memories
        for _ in 0..100 {
            memories.add(
                MemoryLayer::ShortTerm,
                create_memory_with_emotion(-1.0, 0.0, 1.0),
            );
        }

        let negative_mood = Mood::new().with_valence_base(-1.0);
        let deltas = compute_priming_deltas(&memories, &negative_mood);

        // Valence delta should be clamped
        assert!(deltas.valence_delta >= -MAX_PRIMING_EFFECT);
        assert!(deltas.valence_delta <= MAX_PRIMING_EFFECT);
    }

    #[test]
    fn many_memories_saturate_toward_the_cap_without_reaching_it() {
        let mut sums = PrimingSums::default();
        for _ in 0..10 {
            sums.add(&create_memory_with_emotion(-1.0, 0.0, 1.0));
        }
        let valence_delta = sums.deltas_at(0.0).valence_delta;
        assert!(valence_delta > -MAX_PRIMING_EFFECT);
        assert!(valence_delta < -0.99 * MAX_PRIMING_EFFECT);
    }

    #[test]
    fn neutral_memories_do_not_dilute_a_strong_memory() {
        let mut alone = PrimingSums::default();
        alone.add(&create_memory_with_emotion(-0.8, 0.0, 0.9));
        let mut among_neutral = alone.clone();
        for _ in 0..20 {
            among_neutral.add(&create_memory_with_emotion(0.0, 0.0, 0.4));
        }
        assert_eq!(alone.deltas_at(0.0), among_neutral.deltas_at(0.0));
    }

    #[test]
    fn a_single_small_pull_is_almost_unchanged_by_saturation() {
        let mut sums = PrimingSums::default();
        sums.add(&create_memory_with_emotion(-0.5, 0.0, 0.5));
        let unsaturated_pull = -0.5 * 0.5 * 0.1;
        assert!((sums.deltas_at(0.0).valence_delta - unsaturated_pull).abs() < 2e-4);
    }

    // Tests for compute_tag_polarity helper function

    #[test]
    fn compute_tag_polarity_empty_tags_returns_zero_and_false() {
        let tags: Vec<MemoryTag> = vec![];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity.abs() < f32::EPSILON);
        assert!(!has_tags);
    }

    #[test]
    fn compute_tag_polarity_negative_tags_returns_negative() {
        let tags = vec![MemoryTag::Loss, MemoryTag::Violence];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity < 0.0);
        assert!(has_tags);
        // Two negative tags: (-2) / 2 = -1.0
        assert!((polarity - (-1.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_tag_polarity_positive_tags_returns_positive() {
        let tags = vec![MemoryTag::Achievement, MemoryTag::Support];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity > 0.0);
        assert!(has_tags);
        // Two positive tags: 2 / 2 = 1.0
        assert!((polarity - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_tag_polarity_mixed_tags_returns_net() {
        // One negative, one positive should net to 0
        let tags = vec![MemoryTag::Loss, MemoryTag::Achievement];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity.abs() < f32::EPSILON);
        assert!(has_tags);
    }

    #[test]
    fn compute_tag_polarity_neutral_tags_returns_zero_and_false() {
        // Mission and Personal are neutral tags
        let tags = vec![MemoryTag::Mission, MemoryTag::Personal];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity.abs() < f32::EPSILON);
        assert!(!has_tags);
    }

    #[test]
    fn compute_tag_polarity_mixed_with_neutral_ignores_neutral() {
        // Neutral tags should not affect polarity calculation
        let tags = vec![MemoryTag::Mission, MemoryTag::Loss, MemoryTag::Personal];
        let (polarity, has_tags) = compute_tag_polarity(&tags);
        assert!(polarity < 0.0);
        assert!(has_tags);
        // Only Loss is a polarity tag: -1 / 1 = -1.0
        assert!((polarity - (-1.0)).abs() < f32::EPSILON);
    }

    // Tests for compute_mood_congruence helper function

    #[test]
    fn compute_mood_congruence_no_polarity_tags_returns_one() {
        let congruence = compute_mood_congruence(-0.5, 0.0, false);
        assert!((congruence - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_neutral_mood_returns_one() {
        // Mood is near zero (neutral)
        let congruence = compute_mood_congruence(0.05, -0.5, true);
        assert!((congruence - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_congruent_negative_boosts() {
        // Negative mood, negative tag polarity -> boost
        let congruence = compute_mood_congruence(-0.5, -0.5, true);
        assert!(congruence > 1.0);
        // Expected: 1.0 + 0.5 * 0.5 = 1.25
        assert!((congruence - 1.25).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_congruent_positive_boosts() {
        // Positive mood, positive tag polarity -> boost
        let congruence = compute_mood_congruence(0.6, 0.8, true);
        assert!(congruence > 1.0);
        // Expected: 1.0 + 0.6 * 0.5 = 1.3
        assert!((congruence - 1.3).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_incongruent_reduces() {
        // Negative mood, positive tag polarity -> reduce
        let congruence = compute_mood_congruence(-0.5, 0.5, true);
        assert!(congruence < 1.0);
        // Expected: 1.0 - 0.5 * 0.3 = 0.85
        assert!((congruence - 0.85).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_mixed_tags_neutral_polarity() {
        // Tag polarity near zero (mixed tags) -> neutral congruence
        let congruence = compute_mood_congruence(-0.5, 0.05, true);
        assert!((congruence - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_same_sign_but_weak_polarity_negative() {
        // Same sign (both negative) but tag polarity is weak (between 0 and 0.1)
        // Should fall through to neutral because polarity is too weak to matter
        let congruence = compute_mood_congruence(-0.5, -0.08, true);
        assert!((congruence - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_same_sign_but_weak_polarity_positive() {
        // Same sign (both positive) but tag polarity is weak (between 0 and 0.1)
        // Should fall through to neutral because polarity is too weak to matter
        let congruence = compute_mood_congruence(0.5, 0.08, true);
        assert!((congruence - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compute_mood_congruence_opposite_signs() {
        // Positive mood but negative tag polarity (incongruent)
        let congruence = compute_mood_congruence(0.5, -0.5, true);
        assert!(congruence < 1.0);
        // Expected: 1.0 - 0.5 * 0.3 = 0.85
        assert!((congruence - 0.85).abs() < f32::EPSILON);
    }

    // Tests for tag-based priming behavior

    #[test]
    fn tag_polarity_drives_priming_over_snapshot() {
        // Memory with negative tag but positive emotional snapshot
        // Tag polarity should dominate the priming calculation
        let mut memories = MemoryLayers::new();
        memories.add(
            MemoryLayer::ShortTerm,
            MemoryEntry::new(
                MemoryId::new("memory_2").unwrap(),
                Duration::days(1),
                "Negative tagged, positive emotion",
            )
            .with_emotional_snapshot(EmotionalSnapshot::new(0.8, 0.0, 0.0)) // Positive snapshot
            .add_tag(MemoryTag::Loss) // Negative tag
            .with_salience(0.7),
        );

        let negative_mood = Mood::new().with_valence_base(-0.5);
        let priming = compute_priming_deltas(&memories, &negative_mood);

        // Should be negative because tag polarity dominates (0.7 weight for tags)
        // Tag polarity: -1.0, Snapshot: 0.8
        // Combined: -1.0 * 0.7 + 0.8 * 0.3 = -0.7 + 0.24 = -0.46
        // With negative mood congruence boost and salience scaling, should be negative
        assert!(priming.valence_delta < 0.0);
    }

    #[test]
    fn memories_without_tags_use_snapshot_only() {
        // Memory with no polarity tags should fall back to emotional snapshot
        let mut memories = MemoryLayers::new();
        memories.add(
            MemoryLayer::ShortTerm,
            MemoryEntry::new(
                MemoryId::new("memory_3").unwrap(),
                Duration::days(1),
                "No polarity tags",
            )
            .with_emotional_snapshot(EmotionalSnapshot::new(-0.5, 0.0, 0.0))
            .add_tag(MemoryTag::Mission) // Neutral tag, not a polarity tag
            .with_salience(0.7),
        );

        let mood = Mood::new();
        let priming = compute_priming_deltas(&memories, &mood);

        // Should be negative because snapshot is negative and no tags to override
        assert!(priming.valence_delta < 0.0);
    }

    #[test]
    fn positive_tagged_memories_with_positive_mood_amplify() {
        let mut memories = MemoryLayers::new();
        // Add purely positive-tagged memories
        for memory_number in 0..3 {
            memories.add(
                MemoryLayer::ShortTerm,
                MemoryEntry::new(
                    MemoryId::new(format!("memory_4_{memory_number}")).unwrap(),
                    Duration::days(1),
                    "Achievement",
                )
                .with_emotional_snapshot(EmotionalSnapshot::new(0.5, 0.0, 0.0))
                .add_tag(MemoryTag::Achievement)
                .with_salience(0.7),
            );
        }

        let positive_mood = Mood::new().with_valence_base(0.6);
        let neutral_mood = Mood::new();

        let positive_priming = compute_priming_deltas(&memories, &positive_mood);
        let neutral_priming = compute_priming_deltas(&memories, &neutral_mood);

        // Positive mood should amplify positive-tagged memory priming
        assert!(positive_priming.valence_delta > neutral_priming.valence_delta);
    }

    fn betrayal_souring_multiplier(days_since_betrayal: f64, strength: f64) -> f64 {
        souring_multiplier_from_remaining_warmth(betrayal_remaining_warmth(
            days_since_betrayal,
            strength,
        ))
    }

    #[test]
    fn three_full_strength_betrayals_never_sour_past_the_single_betrayal_floor() {
        let clock = SpeciesClock::of(&Species::Human);
        let fond = create_positive_memory(0.8);
        let betrayals = [
            betrayal_by("rachel", when(10), 1.0),
            betrayal_by("rachel", when(40), 1.0),
            betrayal_by("rachel", when(70), 1.0),
        ];
        let mut sums = PrimingSums::default();
        sums.add(&fond);
        sums.sour(&fond, &betrayals.iter().collect::<Vec<_>>(), None);

        let years_later = sums.soured[0].multiplier_at(counted(3650), clock);
        assert!(years_later >= -BETRAYAL_OVERSHOOT, "{years_later}");
        assert!((years_later + BETRAYAL_OVERSHOOT).abs() < 1e-9);
    }

    #[test]
    fn repeated_partial_betrayals_sour_deeper_than_one() {
        let clock = SpeciesClock::of(&Species::Human);
        let fond = create_positive_memory(0.8);
        let first = betrayal_by("rachel", when(10), 0.5);
        let second = betrayal_by("rachel", when(40), 0.5);
        let mut sums = PrimingSums::default();
        sums.add(&fond);
        sums.sour(&fond, &[&first, &second], None);

        let one_only = betrayal_souring_multiplier(3640.0, 0.5);
        let both = sums.soured[0].multiplier_at(counted(3650), clock);
        assert!(both < one_only, "{both} vs {one_only}");
        assert!((both - (1.0 - (1.0 + BETRAYAL_OVERSHOOT) * 0.75)).abs() < 1e-6);
    }

    fn betrayal_by(betrayer: &str, at: Timestamp, strength: f64) -> Betrayal {
        Betrayal {
            at,
            betrayer: EntityId::new(betrayer).unwrap(),
            strength,
        }
    }

    fn when(days: u64) -> Timestamp {
        Timestamp::from_ymd_hms(2024, 1, 1, 0, 0, 0) + Duration::days(days)
    }

    fn counted(days: u64) -> CountedTimestamp {
        CountedTimestamp::new(when(days))
    }

    #[test]
    fn souring_multiplier_is_one_at_the_betrayal() {
        assert!((betrayal_souring_multiplier(0.0, 0.9) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn souring_multiplier_is_halfway_after_one_reappraisal_half_life() {
        let strength = 0.8;
        let halfway = 1.0 - (1.0 + BETRAYAL_OVERSHOOT) * strength * 0.5;
        let at_half_life =
            betrayal_souring_multiplier(BETRAYAL_REAPPRAISAL_HALF_LIFE_DAYS, strength);
        assert!((at_half_life - halfway).abs() < 1e-12);
    }

    #[test]
    fn souring_multiplier_tends_to_one_minus_overshoot_times_strength() {
        let strength = 0.9;
        let limit = 1.0 - (1.0 + BETRAYAL_OVERSHOOT) * strength;
        let years_later = betrayal_souring_multiplier(3650.0, strength);
        assert!((years_later - limit).abs() < 1e-9);
        assert!(
            years_later < 0.0,
            "a strong betrayal turns fond memories against the betrayer"
        );
    }

    #[test]
    fn soured_memory_keeps_full_weight_until_the_betrayal_then_turns() {
        let clock = SpeciesClock::of(&Species::Human);
        let fond = create_positive_memory(0.8);
        let mut sums = PrimingSums::default();
        sums.add(&fond);
        sums.sour(&fond, &[&betrayal_by("rachel", when(10), 1.0)], None);
        let unsoured = sums.deltas_at(0.5).valence_delta;

        assert_eq!(
            sums.deltas_at_time(0.5, counted(10), clock).valence_delta,
            unsoured
        );
        let year_later = sums.deltas_at_time(0.5, counted(375), clock).valence_delta;
        assert!(unsoured > 0.0);
        assert!(
            year_later < 0.0,
            "souring overshoots past neutral: {year_later}"
        );
    }

    #[test]
    fn memory_that_was_not_soured_is_unaffected_by_a_betrayal() {
        let clock = SpeciesClock::of(&Species::Human);
        let mut sums = PrimingSums::default();
        sums.add(&create_positive_memory(0.8));
        let before = sums.deltas_at(0.5);
        assert_eq!(sums.deltas_at_time(0.5, counted(375), clock), before);
    }

    #[test]
    fn salience_fades_by_half_each_half_life_and_faster_for_a_dog() {
        let human = SpeciesClock::of(&Species::Human);
        let dog = SpeciesClock::of(&Species::Dog);
        let fade = PullFade::new(when(0), MemoryFade::Salience, 1.0);
        let at = |timestamp| CountedTimestamp::new(timestamp);
        assert!((fade.factor(at(when(0)), human) - 1.0).abs() < 1e-6);
        assert!((fade.factor(at(when(30)), human) - 0.5).abs() < 1e-6);
        let dog_half_life = dog.real_time_for(Duration::days(30));
        assert!((fade.factor(at(when(0) + dog_half_life), dog) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn legacy_negative_pull_fades_faster_than_positive_and_salience_is_kept() {
        let clock = SpeciesClock::of(&Species::Human);
        let fade =
            |memory_valence| PullFade::new(when(0), MemoryFade::LegacyMoodPull, memory_valence);
        let two_years = CountedTimestamp::new(when(730));
        assert!((fade(-1.0).factor(two_years, clock) - 0.5).abs() < 1e-4);
        assert!(fade(1.0).factor(two_years, clock) > 0.7);
        let five_years = CountedTimestamp::new(when(1825));
        assert!((fade(1.0).factor(five_years, clock) - 0.5).abs() < 1e-4);
        assert!((fade(-1.0).arousal(0.8, 0.5) - 0.8 * AROUSAL_PRIMING_FACTOR * 0.5).abs() < 1e-6);
        assert_eq!(
            MemoryFade::of_layer(MemoryLayer::Legacy),
            MemoryFade::LegacyMoodPull
        );
        assert_eq!(
            MemoryFade::of_layer(MemoryLayer::LongTerm),
            MemoryFade::Salience
        );
    }

    #[test]
    fn a_fading_memory_pulls_half_as_hard_after_one_half_life_and_legacy_does_not_fade() {
        let clock = SpeciesClock::of(&Species::Human);
        let memory = create_memory_with_emotion(-0.4, 0.0, 0.6);
        let mut fading = PrimingSums::default();
        fading.add_fading(&memory, when(0), MemoryFade::Salience);
        let mut legacy = PrimingSums::default();
        legacy.add(&memory);
        let fresh = fading.deltas_at_time(0.0, counted(0), clock).valence_delta;
        let faded = fading.deltas_at_time(0.0, counted(30), clock).valence_delta;
        // Not exactly 0.5: the cap saturation bends the curve a little.
        assert!((faded / fresh - 0.5).abs() < 5e-3);
        assert_eq!(
            legacy.deltas_at_time(0.0, counted(30), clock),
            legacy.deltas_at(0.0)
        );
    }
}
