//! Test: how hard a betrayal lands depends on declared trust, not on the snapshot's leftovers.
//!
//! Scenario: Theo has trusted his older brother Sam for decades. Sam betrays
//! him (sells the family home behind his back). Three clinicians each hold a
//! snapshot of Theo:
//! - Dr. Early took hers 400 days *before* the betrayal.
//! - Dr. Late took his 400 days *after* it, using Theo's state at that time.
//! - Dr. Wary also took hers 400 days after, but her snapshot adds an
//!   unexplained drop in Theo's general willingness to trust (not caused by any
//!   declared event).
//! Expected: The betrayal's own impact (the jump across the betrayal instant)
//! is the same whichever side of the betrayal the snapshot sits on, and the
//! unexplained drop in Dr. Wary's snapshot does not change it: trust
//! propensity before the event is read from the declared life history only.
//! A control betrayal by a stranger lands differently, so trust really matters.

use behaviorsim_rs::entity::{Entity, EntityBuilder};
use behaviorsim_rs::enums::{EventType, RelationshipSchema, Species};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::Disposition;
use behaviorsim_rs::types::{Duration, EntityId, EventId, Timestamp};

fn betrayal_time() -> Timestamp {
    Timestamp::from_ymd_hms(2024, 5, 20, 14, 0, 0)
}

fn theo_with_propensity(propensity_base: f32, undeclared_delta: f32) -> Entity {
    let mut theo = EntityBuilder::new()
        .id("theo")
        .species(Species::Human)
        .age(Duration::years(44))
        .disposition(Disposition::new().with_trustor_propensity_base(propensity_base))
        .build()
        .unwrap();
    theo.individual_state_mut()
        .disposition_mut()
        .trustor_propensity_mut()
        .add_delta(undeclared_delta);
    theo
}

/// Theo, his brother Sam and a stranger; Sam (or the stranger) betrays Theo.
fn theo_simulation(theo: Entity, anchor: Timestamp, betrayer: &str) -> (Simulation, EntityId) {
    let mut sim = Simulation::new(anchor);
    let theo_id = EntityId::new("theo").unwrap();
    for (id, years) in [("sam", 47_u64), ("stranger", 30)] {
        let person = EntityBuilder::new()
            .id(id)
            .species(Species::Human)
            .age(Duration::years(years))
            .build()
            .unwrap();
        sim.add_entity(person, anchor);
    }
    sim.add_entity(theo, anchor);
    let sam_id = EntityId::new("sam").unwrap();
    sim.add_relationship(
        theo_id.clone(),
        sam_id,
        RelationshipSchema::Peer,
        betrayal_time() - Duration::years(30),
    );
    let home_sold = EventBuilder::new(
        EventId::new("home_sold_behind_back").unwrap(),
        EventType::ExperienceBetrayalTrust,
    )
    .source(EntityId::new(betrayer).unwrap())
    .target(theo_id.clone())
    .severity(0.85)
    .build()
    .unwrap();
    sim.add_event(home_sold, betrayal_time());
    (sim, theo_id)
}

/// Raw (unclamped) jump in grievance across the betrayal instant.
fn grievance_jump(sim: &Simulation, theo_id: &EntityId) -> f32 {
    let handle = sim.entity(theo_id).unwrap();
    let grievance_at = |when: Timestamp| {
        handle
            .state_at(when)
            .individual_state()
            .disposition()
            .grievance()
            .effective_raw()
    };
    grievance_at(betrayal_time()) - grievance_at(betrayal_time() - Duration::seconds(1))
}

#[test]
fn pre_anchor_betrayal_trust_factor() {
    // Dr. Early: snapshot 400 days before the betrayal
    let early_anchor = betrayal_time() - Duration::days(400);
    let (early_sim, theo_id) = theo_simulation(theo_with_propensity(0.7, 0.0), early_anchor, "sam");
    let early_jump = grievance_jump(&early_sim, &theo_id);
    assert!(
        early_jump > 0.1,
        "betrayal raises grievance, jump {early_jump}"
    );

    // Dr. Late: snapshot 400 days after, built from Theo's computed state then
    let late_anchor = betrayal_time() + Duration::days(400);
    let theo_then = early_sim.entity(&theo_id).unwrap().state_at(late_anchor);
    let late_base = theo_then
        .individual_state()
        .disposition()
        .trustor_propensity()
        .base();
    let (late_sim, _) = theo_simulation(theo_with_propensity(late_base, 0.0), late_anchor, "sam");
    let late_jump = grievance_jump(&late_sim, &theo_id);
    // Not-yet-reached permanent shifts are removed at developmental strength
    // (the betrayal's own trust factor is what is being computed), so allow 2%.
    assert!(
        (late_jump - early_jump).abs() < 0.02 * early_jump,
        "same betrayal impact either side of the snapshot: early {early_jump}, late {late_jump}"
    );

    // Dr. Wary: same as Dr. Late plus an unexplained drop in trust propensity
    let (wary_sim, _) = theo_simulation(theo_with_propensity(late_base, -0.4), late_anchor, "sam");
    let wary_jump = grievance_jump(&wary_sim, &theo_id);
    assert!(
        (wary_jump - late_jump).abs() < 1e-6,
        "undeclared snapshot residual must not change the betrayal: late {late_jump}, wary {wary_jump}"
    );

    // Control: the same betrayal by a stranger (no relationship) lands differently
    let (stranger_sim, _) =
        theo_simulation(theo_with_propensity(0.7, 0.0), early_anchor, "stranger");
    let stranger_jump = grievance_jump(&stranger_sim, &theo_id);
    assert!(
        (stranger_jump - early_jump).abs() > 1e-3,
        "trust modulates the betrayal: brother {early_jump}, stranger {stranger_jump}"
    );
}
