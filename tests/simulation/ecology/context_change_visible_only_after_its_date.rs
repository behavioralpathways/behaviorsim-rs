//! Test: a declared change to someone's surroundings shows only from its date on.
//!
//! Scenario: Maria is a nurse. Her snapshot is taken on 1 Jan 2024, while she
//! works on a busy hospital ward. We also know she joined the hospital in
//! March 2021, that a staff shortage pushed her workload up in June 2024, and
//! that she left the hospital in March 2025.
//! Expected: each change shows from its own date on, never before. Before the
//! anchor only what we declared is known; at the anchor the snapshot is the
//! truth; nothing errors when context is missing.

use behaviorsim_rs::context::{EcologicalContext, Microsystem, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{ContextPath, MicrosystemPath, Species, WorkPath};
use behaviorsim_rs::simulation::SimulationBuilder;
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::ContextChange;

#[test]
fn context_change_visible_only_after_its_date() {
    // Stage 1: Maria's snapshot on a busy ward
    let snapshot_date = Timestamp::from_ymd_hms(2024, 1, 1, 9, 0, 0);
    let hospital = MicrosystemId::new("st_marys_hospital").unwrap();
    let ward_at_snapshot = WorkContext {
        workload_stress: 0.5,
        ..WorkContext::default()
    };
    let mut surroundings_at_snapshot = EcologicalContext::default();
    surroundings_at_snapshot
        .add_microsystem(hospital.clone(), Microsystem::new_work(ward_at_snapshot));
    let maria = EntityBuilder::new()
        .id("maria")
        .species(Species::Human)
        .age(Duration::years(34))
        .with_context(surroundings_at_snapshot.clone())
        .build()
        .unwrap();
    let maria_id = EntityId::new("maria").unwrap();
    let hospital_workload = ContextPath::Microsystem(
        hospital.clone(),
        MicrosystemPath::Work(WorkPath::WorkloadStress),
    );

    // Stage 2: what we know about her working life, declared with dates
    let joined_hospital = Timestamp::from_ymd_hms(2021, 3, 1, 9, 0, 0);
    let staff_shortage = Timestamp::from_ymd_hms(2024, 6, 1, 9, 0, 0);
    let left_hospital = Timestamp::from_ymd_hms(2025, 3, 1, 9, 0, 0);
    let first_week_on_ward = WorkContext {
        workload_stress: 0.2,
        ..WorkContext::default()
    };
    let sim = SimulationBuilder::new(snapshot_date)
        .add_entity(maria, snapshot_date)
        .add_context_change(
            maria_id.clone(),
            ContextChange::EnterMicrosystem {
                id: hospital.clone(),
                microsystem: Microsystem::new_work(first_week_on_ward),
            },
            joined_hospital,
        )
        .add_context_change(
            maria_id.clone(),
            ContextChange::SetValue {
                path: hospital_workload.clone(),
                value: 0.85,
            },
            staff_shortage,
        )
        .add_context_change(
            maria_id.clone(),
            ContextChange::LeaveMicrosystem {
                id: hospital.clone(),
            },
            left_hospital,
        )
        .build()
        .unwrap();
    let maria = sim.entity(&maria_id).unwrap();
    let workload_at = |when: Timestamp| maria.context_at(when).get(&hospital_workload);

    // Stage 3: before she joined, nothing about her work is known
    let before_she_joined = joined_hospital - Duration::days(1);
    assert_eq!(
        maria.context_at(before_she_joined),
        EcologicalContext::default()
    );
    assert_eq!(workload_at(before_she_joined), None);

    // Stage 4: from the day she joined until the snapshot, the declared start applies
    assert_eq!(workload_at(joined_hospital), Some(0.2));
    assert_eq!(workload_at(snapshot_date - Duration::days(1)), Some(0.2));

    // Stage 5: at the snapshot, the snapshot is the truth
    assert_eq!(maria.context_at(snapshot_date), surroundings_at_snapshot);

    // Stage 6: the staff shortage shows from its date, not a day earlier
    assert_eq!(workload_at(staff_shortage - Duration::days(1)), Some(0.5));
    assert_eq!(workload_at(staff_shortage), Some(0.85));
    assert_eq!(workload_at(left_hospital - Duration::days(1)), Some(0.85));

    // Stage 7: after she leaves, the ward is gone from her life
    assert_eq!(maria.context_at(left_hospital).microsystem_count(), 0);
    assert_eq!(workload_at(left_hospital + Duration::years(2)), None);

    // Stage 8: asking in any order gives the same answers (no hidden cursor)
    assert_eq!(workload_at(staff_shortage), Some(0.85));
    assert_eq!(workload_at(joined_hospital), Some(0.2));
}
