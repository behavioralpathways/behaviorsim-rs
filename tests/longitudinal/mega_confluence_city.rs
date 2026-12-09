//! Longitudinal mega scenario test: Confluence City over four decades.
//!
//! Goal: Exercise all subsystems and every EventType via the public API,
//! while validating real-world plausibility at micro and macro levels.
//! - 120 total people across locals, wave1, wave2 cohorts
//! - 14 focal individuals with distinct baselines
//! - Two migration waves with replacement/exit dynamics
//! - Group-weighted vs per-capita voting divergence

use behaviorsim_rs::context::{EcologicalContext, FamilyContext, SocialContext, WorkContext};
use behaviorsim_rs::entity::EntityBuilder;
use behaviorsim_rs::enums::{
    EventPayload, EventType, LifeDomain, LossType, PersonalityProfile, RelationshipSchema, Species,
    SupportType,
};
use behaviorsim_rs::event::EventBuilder;
use behaviorsim_rs::memory::{MemoryTag, RetrievalQuery};
use behaviorsim_rs::simulation::Simulation;
use behaviorsim_rs::state::{Disposition, MentalHealth, Needs, SocialCognition};
use behaviorsim_rs::types::{Duration, EntityId, MicrosystemId, Timestamp};
use behaviorsim_rs::GroupId;
use behaviorsim_rs::types::EventId;

const LOCAL_COUNT: usize = 60;
const WAVE1_COUNT: usize = 30;
const WAVE2_COUNT: usize = 30;

const FOCAL_LOCAL_COUNT: usize = 6;
const FOCAL_WAVE1_COUNT: usize = 4;
const FOCAL_WAVE2_COUNT: usize = 4;

fn base_context(work_stress: f64, family_warmth: f64, social_warmth: f64) -> EcologicalContext {
    let mut context = EcologicalContext::default();

    let work_id = MicrosystemId::new("work_primary").unwrap();
    let mut work = WorkContext::default();
    work.workload_stress = work_stress;
    work.role_satisfaction = 0.6;
    context.add_microsystem(work_id, behaviorsim_rs::context::Microsystem::new_work(work));

    let family_id = MicrosystemId::new("family_primary").unwrap();
    let mut family = FamilyContext::default();
    family.warmth = family_warmth;
    family.stability = 0.7;
    context.add_microsystem(family_id, behaviorsim_rs::context::Microsystem::new_family(family));

    let social_id = MicrosystemId::new("social_primary").unwrap();
    let mut social = SocialContext::default();
    social.warmth = social_warmth;
    social.cohesion = 0.6;
    context.add_microsystem(social_id, behaviorsim_rs::context::Microsystem::new_social(social));

    context.macrosystem_mut().cultural_stress = 0.3;
    context.exosystem_mut().institutional_support = 0.6;
    context
}

fn add_event(
    sim: &mut Simulation,
    event_type: EventType,
    source: Option<&EntityId>,
    target: &EntityId,
    timestamp: Timestamp,
    severity: f64,
    payload: EventPayload,
) {
    let mut builder = EventBuilder::new(EventId::new(format!("{}_{}", event_type.name(), sim.all_events().count() + 1)).unwrap(), event_type)
        .target(target.clone())
        .severity(severity)
        .payload(payload);

    if let Some(source_id) = source {
        builder = builder.source(source_id.clone());
    }

    let event = builder.build().unwrap();
    sim.add_event(event, timestamp);
}

fn average_trustor_propensity(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().disposition().trustor_propensity_effective();
    }
    total / ids.len() as f32
}

fn average_loneliness(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().social_cognition().loneliness_effective();
    }
    total / ids.len() as f32
}

fn average_stress(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().needs().stress_effective();
    }
    total / ids.len() as f32
}

fn average_hopelessness(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().mental_health().hopelessness_effective();
    }
    total / ids.len() as f32
}

fn average_purpose(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().needs().purpose_effective();
    }
    total / ids.len() as f32
}

fn average_depression(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().mental_health().depression_effective();
    }
    total / ids.len() as f32
}

fn average_self_worth(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f32 {
    let mut total = 0.0_f32;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        total += state.individual_state().mental_health().self_worth_effective();
    }
    total / ids.len() as f32
}

fn per_capita_support(sim: &Simulation, ids: &[EntityId], timestamp: Timestamp) -> f64 {
    let mut support = 0_u64;
    for id in ids {
        let state = sim.entity(id).unwrap().state_at(timestamp);
        let trust = state.individual_state().disposition().trustor_propensity_effective();
        let purpose = state.individual_state().needs().purpose_effective();
        if trust > 0.55 && purpose > 0.45 {
            support += 1;
        }
    }
    support as f64 / ids.len() as f64
}

fn group_weighted_support(sim: &Simulation, groups: &[&[EntityId]], timestamp: Timestamp) -> f64 {
    let mut support = 0_u64;
    for group in groups {
        let ratio = per_capita_support(sim, group, timestamp);
        if ratio >= 0.5 {
            support += 1;
        }
    }
    support as f64 / groups.len() as f64
}

#[test]
fn mega_confluence_city() {
    let reference = Timestamp::from_ymd_hms(1998, 1, 1, 0, 0, 0);
    let mut sim = Simulation::new(reference);

    let locals_group = GroupId::new("locals").unwrap();
    let wave1_group = GroupId::new("wave1_chosen").unwrap();
    let wave2_group = GroupId::new("wave2_forced").unwrap();

    let focal_context_local = base_context(0.4, 0.8, 0.7);
    let focal_context_wave1 = base_context(0.5, 0.7, 0.6);
    let focal_context_wave2 = base_context(0.7, 0.4, 0.3);

    // Focal locals with distinct baselines
    let amina_id = EntityId::new("amina").unwrap();
    let amina = EntityBuilder::new()
        .id("amina")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1975, 5, 1, 0, 0, 0))
        .age(Duration::years(23))
        .personality(PersonalityProfile::Agreeable)
        .social_cognition(
            SocialCognition::new()
                .with_loneliness_base(0.15)
                .with_perceived_reciprocal_caring_base(0.8),
        )
        .disposition(Disposition::new().with_trustor_propensity_base(0.7))
        .needs(Needs::new().with_purpose_base(0.7))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(amina, reference);

    let mateo_id = EntityId::new("mateo").unwrap();
    let mateo = EntityBuilder::new()
        .id("mateo")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1974, 2, 10, 0, 0, 0))
        .age(Duration::years(24))
        .personality(PersonalityProfile::Conscientious)
        .needs(Needs::new().with_stress_base(0.3).with_purpose_base(0.6))
        .disposition(Disposition::new().with_trustor_propensity_base(0.6))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(mateo, reference);

    let ruth_id = EntityId::new("ruth").unwrap();
    let ruth = EntityBuilder::new()
        .id("ruth")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1979, 3, 4, 0, 0, 0))
        .age(Duration::years(19))
        .personality(PersonalityProfile::Balanced)
        .social_cognition(SocialCognition::new().with_perceived_liability_base(0.2))
        .mental_health(MentalHealth::new().with_depression_base(0.2))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(ruth, reference);

    let elias_id = EntityId::new("elias").unwrap();
    let elias = EntityBuilder::new()
        .id("elias")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1981, 6, 9, 0, 0, 0))
        .age(Duration::years(16))
        .personality(PersonalityProfile::Rebel)
        .disposition(Disposition::new().with_trustor_propensity_base(0.35))
        .needs(Needs::new().with_stress_base(0.6))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(elias, reference);

    let priya_id = EntityId::new("priya").unwrap();
    let priya = EntityBuilder::new()
        .id("priya")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1972, 10, 7, 0, 0, 0))
        .age(Duration::years(25))
        .personality(PersonalityProfile::Leader)
        .needs(Needs::new().with_purpose_base(0.8))
        .disposition(Disposition::new().with_trustor_propensity_base(0.55))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(priya, reference);

    let joel_id = EntityId::new("joel").unwrap();
    let joel = EntityBuilder::new()
        .id("joel")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1958, 1, 12, 0, 0, 0))
        .age(Duration::years(40))
        .personality(PersonalityProfile::Introverted)
        .social_cognition(SocialCognition::new().with_loneliness_base(0.45))
        .mental_health(MentalHealth::new().with_depression_base(0.3))
        .with_context(focal_context_local.clone())
        .build()
        .unwrap();
    sim.add_entity(joel, reference);

    // Focal wave1 (chosen migration)
    let sofia_id = EntityId::new("sofia").unwrap();
    let sofia = EntityBuilder::new()
        .id("sofia")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1982, 2, 2, 0, 0, 0))
        .age(Duration::years(16))
        .personality(PersonalityProfile::Extraverted)
        .needs(Needs::new().with_purpose_base(0.75))
        .disposition(Disposition::new().with_trustor_propensity_base(0.7))
        .with_context(focal_context_wave1.clone())
        .build()
        .unwrap();
    sim.add_entity(sofia, reference);

    let carlos_id = EntityId::new("carlos").unwrap();
    let carlos = EntityBuilder::new()
        .id("carlos")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1978, 11, 11, 0, 0, 0))
        .age(Duration::years(20))
        .personality(PersonalityProfile::Agreeable)
        .social_cognition(SocialCognition::new().with_perceived_reciprocal_caring_base(0.75))
        .disposition(Disposition::new().with_trustor_propensity_base(0.65))
        .with_context(focal_context_wave1.clone())
        .build()
        .unwrap();
    sim.add_entity(carlos, reference);

    let lila_id = EntityId::new("lila").unwrap();
    let lila = EntityBuilder::new()
        .id("lila")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1984, 7, 21, 0, 0, 0))
        .age(Duration::years(14))
        .personality(PersonalityProfile::Anxious)
        .social_cognition(
            SocialCognition::new()
                .with_loneliness_base(0.5)
                .with_perceived_reciprocal_caring_base(0.3),
        )
        .mental_health(MentalHealth::new().with_hopelessness_base(0.45))
        .with_context(focal_context_wave1.clone())
        .build()
        .unwrap();
    sim.add_entity(lila, reference);

    let chen_id = EntityId::new("chen").unwrap();
    let chen = EntityBuilder::new()
        .id("chen")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1976, 4, 18, 0, 0, 0))
        .age(Duration::years(22))
        .personality(PersonalityProfile::Conscientious)
        .needs(Needs::new().with_purpose_base(0.65))
        .with_context(focal_context_wave1.clone())
        .build()
        .unwrap();
    sim.add_entity(chen, reference);

    // Focal wave2 (forced migration)
    let rana_id = EntityId::new("rana").unwrap();
    let rana = EntityBuilder::new()
        .id("rana")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1986, 9, 1, 0, 0, 0))
        .age(Duration::years(12))
        .personality(PersonalityProfile::Avoidant)
        .social_cognition(
            SocialCognition::new()
                .with_loneliness_base(0.55)
                .with_perceived_liability_base(0.4),
        )
        .needs(Needs::new().with_stress_base(0.7))
        .with_context(focal_context_wave2.clone())
        .build()
        .unwrap();
    sim.add_entity(rana, reference);

    let omar_id = EntityId::new("omar").unwrap();
    let omar = EntityBuilder::new()
        .id("omar")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1980, 8, 3, 0, 0, 0))
        .age(Duration::years(18))
        .personality(PersonalityProfile::Neurotic)
        .mental_health(
            MentalHealth::new()
                .with_hopelessness_base(0.5)
                .with_depression_base(0.4),
        )
        .social_cognition(SocialCognition::new().with_loneliness_base(0.6))
        .with_context(focal_context_wave2.clone())
        .build()
        .unwrap();
    sim.add_entity(omar, reference);

    let zuri_id = EntityId::new("zuri").unwrap();
    let zuri = EntityBuilder::new()
        .id("zuri")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1988, 12, 12, 0, 0, 0))
        .age(Duration::years(9))
        .personality(PersonalityProfile::Extraverted)
        .disposition(Disposition::new().with_trustor_propensity_base(0.45))
        .with_context(focal_context_wave2.clone())
        .build()
        .unwrap();
    sim.add_entity(zuri, reference);

    let daria_id = EntityId::new("daria").unwrap();
    let daria = EntityBuilder::new()
        .id("daria")
        .species(Species::Human)
        .birth_date(Timestamp::from_ymd_hms(1977, 5, 25, 0, 0, 0))
        .age(Duration::years(21))
        .personality(PersonalityProfile::Leader)
        .mental_health(MentalHealth::new().with_hopelessness_base(0.2))
        .disposition(Disposition::new().with_trustor_propensity_base(0.55))
        .with_context(focal_context_wave2.clone())
        .build()
        .unwrap();
    sim.add_entity(daria, reference);

    // Cohort creation to reach 120 total entities
    let mut local_ids = vec![amina_id.clone(), mateo_id.clone(), ruth_id.clone(), elias_id.clone(), priya_id.clone(), joel_id.clone()];
    for index in 0..(LOCAL_COUNT - FOCAL_LOCAL_COUNT) {
        let id = format!("local_{}", index);
        let entity = EntityBuilder::new()
            .id(&id)
            .species(Species::Human)
            .age(Duration::years(25))
            .personality(PersonalityProfile::Balanced)
            .with_context(focal_context_local.clone())
            .build()
            .unwrap();
        let entity_id = EntityId::new(&id).unwrap();
        sim.add_entity(entity, reference);
        local_ids.push(entity_id);
    }

    let mut wave1_ids = vec![sofia_id.clone(), carlos_id.clone(), lila_id.clone(), chen_id.clone()];
    for index in 0..(WAVE1_COUNT - FOCAL_WAVE1_COUNT) {
        let id = format!("wave1_{}", index);
        let entity = EntityBuilder::new()
            .id(&id)
            .species(Species::Human)
            .age(Duration::years(23))
            .personality(PersonalityProfile::Balanced)
            .with_context(focal_context_wave1.clone())
            .build()
            .unwrap();
        let entity_id = EntityId::new(&id).unwrap();
        sim.add_entity(entity, reference);
        wave1_ids.push(entity_id);
    }

    let mut wave2_ids = vec![rana_id.clone(), omar_id.clone(), zuri_id.clone(), daria_id.clone()];
    for index in 0..(WAVE2_COUNT - FOCAL_WAVE2_COUNT) {
        let id = format!("wave2_{}", index);
        let entity = EntityBuilder::new()
            .id(&id)
            .species(Species::Human)
            .age(Duration::years(21))
            .personality(PersonalityProfile::Balanced)
            .with_context(focal_context_wave2.clone())
            .build()
            .unwrap();
        let entity_id = EntityId::new(&id).unwrap();
        sim.add_entity(entity, reference);
        wave2_ids.push(entity_id);
    }

    assert_eq!(sim.entity_count(), LOCAL_COUNT + WAVE1_COUNT + WAVE2_COUNT);

    // Relationships to exercise relationship system and trust dynamics
    sim.add_relationship(&amina_id, &ruth_id, RelationshipSchema::Friendship, reference);
    sim.add_relationship(&mateo_id, &priya_id, RelationshipSchema::Workplace, reference);
    sim.add_relationship(&sofia_id, &carlos_id, RelationshipSchema::Friendship, reference);
    sim.add_relationship(&rana_id, &omar_id, RelationshipSchema::FamilySibling, reference);
    sim.add_relationship(&daria_id, &zuri_id, RelationshipSchema::Mentorship, reference);

    // Timeline events (all EventType variants represented at least once)
    let year_1 = reference + Duration::years(1);
    add_event(
        &mut sim,
        EventType::SufferAbuseChildhood,
        None,
        &elias_id,
        year_1,
        0.8,
        EventPayload::Empty,
    );

    let year_2 = reference + Duration::years(2);
    add_event(
        &mut sim,
        EventType::ExperienceConflictFamily,
        None,
        &ruth_id,
        year_2,
        0.6,
        EventPayload::Conflict {
            verbal: true,
            physical: false,
            resolved: false,
        },
    );

    let year_3 = reference + Duration::years(3);
    add_event(
        &mut sim,
        EventType::ExperienceInclusionPeer,
        Some(&sofia_id),
        &lila_id,
        year_3,
        0.7,
        EventPayload::SocialInclusion {
            group_id: Some(wave1_group.clone()),
        },
    );

    let year_4 = reference + Duration::years(4);
    add_event(
        &mut sim,
        EventType::FailGoalMajor,
        None,
        &lila_id,
        year_4,
        0.8,
        EventPayload::Failure {
            domain: LifeDomain::Academic,
            public: true,
        },
    );

    let year_5 = reference + Duration::years(5);
    for id in &wave1_ids {
        add_event(
            &mut sim,
            EventType::UndergoImmigrationChosen,
            None,
            id,
            year_5,
            0.7,
            EventPayload::Loss {
                loss_type: LossType::Opportunity,
            },
        );
    }

    let year_6 = reference + Duration::years(6);
    add_event(
        &mut sim,
        EventType::EndRelationshipRomantic,
        None,
        &mateo_id,
        year_6,
        0.7,
        EventPayload::Loss {
            loss_type: LossType::Person,
        },
    );
    add_event(
        &mut sim,
        EventType::AchieveGoalMajor,
        None,
        &priya_id,
        year_6,
        0.6,
        EventPayload::Achievement {
            domain: LifeDomain::Work,
            magnitude: 0.8,
        },
    );

    let year_7 = reference + Duration::years(7);
    add_event(
        &mut sim,
        EventType::ExperienceHumiliationPublic,
        Some(&elias_id),
        &elias_id,
        year_7,
        0.7,
        EventPayload::Humiliation {
            public: true,
            perpetrator: Some(elias_id.clone()),
        },
    );

    let year_8 = reference + Duration::years(8);
    add_event(
        &mut sim,
        EventType::ExperienceStrainFinancial,
        None,
        &mateo_id,
        year_8,
        0.7,
        EventPayload::Loss {
            loss_type: LossType::Resource,
        },
    );

    let year_9 = reference + Duration::years(9);
    add_event(
        &mut sim,
        EventType::GainPowerPersonal,
        None,
        &priya_id,
        year_9,
        0.6,
        EventPayload::Empowerment {
            domain: LifeDomain::Work,
        },
    );
    add_event(
        &mut sim,
        EventType::LoseJobLayoff,
        None,
        &mateo_id,
        year_9,
        0.7,
        EventPayload::Loss {
            loss_type: LossType::Opportunity,
        },
    );

    let year_10 = reference + Duration::years(10);
    add_event(
        &mut sim,
        EventType::ReceiveSupportFinancial,
        Some(&amina_id),
        &carlos_id,
        year_10,
        0.6,
        EventPayload::Support {
            support_type: SupportType::Instrumental,
            effectiveness: 0.8,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceBetrayalTrust,
        Some(&elias_id),
        &ruth_id,
        year_10,
        0.8,
        EventPayload::Betrayal {
            confidence_violated: 0.9,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceExclusionGroup,
        None,
        &chen_id,
        year_10,
        0.7,
        EventPayload::SocialExclusion {
            group_id: Some(locals_group.clone()),
            explicit: true,
        },
    );

    let year_11 = reference + Duration::years(11);
    add_event(
        &mut sim,
        EventType::ExperienceRejectionRomantic,
        None,
        &joel_id,
        year_11,
        0.7,
        EventPayload::SocialExclusion {
            group_id: None,
            explicit: true,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceConflictInterpersonal,
        Some(&elias_id),
        &amina_id,
        year_11,
        0.6,
        EventPayload::Conflict {
            verbal: true,
            physical: false,
            resolved: false,
        },
    );

    let year_12 = reference + Duration::years(12);
    add_event(
        &mut sim,
        EventType::LoseResourceSignificant,
        None,
        &chen_id,
        year_12,
        0.7,
        EventPayload::Loss {
            loss_type: LossType::Resource,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportEmotional,
        Some(&ruth_id),
        &amina_id,
        year_12,
        0.6,
        EventPayload::Support {
            support_type: SupportType::Emotional,
            effectiveness: 0.7,
        },
    );

    let year_13 = reference + Duration::years(13);
    add_event(
        &mut sim,
        EventType::ExperienceIsolationChronic,
        None,
        &joel_id,
        year_13,
        0.9,
        EventPayload::Empty,
    );

    let year_14 = reference + Duration::years(14);
    for id in &local_ids[0..10] {
        add_event(
            &mut sim,
            EventType::SurviveDisasterNatural,
            None,
            id,
            year_14,
            0.8,
            EventPayload::Empty,
        );
        add_event(
            &mut sim,
            EventType::UndergoRelocationForced,
            None,
            id,
            year_14 + Duration::days(2),
            0.7,
            EventPayload::Loss {
                loss_type: LossType::Opportunity,
            },
        );
    }

    let year_15 = reference + Duration::years(15);
    for id in &wave2_ids {
        add_event(
            &mut sim,
            EventType::UndergoImmigrationForced,
            None,
            id,
            year_15,
            0.9,
            EventPayload::Loss {
                loss_type: LossType::Resource,
            },
        );
    }
    add_event(
        &mut sim,
        EventType::LoseAccessHealthcare,
        None,
        &rana_id,
        year_15,
        0.8,
        EventPayload::Loss {
            loss_type: LossType::Opportunity,
        },
    );
    add_event(
        &mut sim,
        EventType::UndergoHospitalizationMedical,
        None,
        &omar_id,
        year_15,
        0.7,
        EventPayload::Empty,
    );

    let year_16 = reference + Duration::years(16);
    add_event(
        &mut sim,
        EventType::FaceEvictionHousing,
        None,
        &mateo_id,
        year_16,
        0.8,
        EventPayload::Loss {
            loss_type: LossType::Resource,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceShamingPublic,
        None,
        &zuri_id,
        year_16,
        0.7,
        EventPayload::Humiliation {
            public: true,
            perpetrator: None,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceWarRegional,
        None,
        &omar_id,
        year_16,
        0.8,
        EventPayload::TraumaticExposure {
            trauma_type: behaviorsim_rs::enums::TraumaType::Emotional,
            proximity: 0.9,
        },
    );

    let year_17 = reference + Duration::years(17);
    add_event(
        &mut sim,
        EventType::WitnessTraumaSevere,
        None,
        &omar_id,
        year_17,
        0.9,
        EventPayload::TraumaticExposure {
            trauma_type: behaviorsim_rs::enums::TraumaType::Witnessing,
            proximity: 0.8,
        },
    );
    add_event(
        &mut sim,
        EventType::WitnessViolencePhysical,
        None,
        &zuri_id,
        year_17,
        0.7,
        EventPayload::Violence {
            weapon: None,
            injury_severity: 0.6,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceExclusionPeer,
        None,
        &zuri_id,
        year_17,
        0.7,
        EventPayload::SocialExclusion {
            group_id: Some(wave2_group.clone()),
            explicit: true,
        },
    );

    let year_18 = reference + Duration::years(18);
    add_event(
        &mut sim,
        EventType::ExperienceRejectionFamily,
        None,
        &rana_id,
        year_18,
        0.8,
        EventPayload::SocialExclusion {
            group_id: None,
            explicit: true,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveSupportPractical,
        Some(&daria_id),
        &rana_id,
        year_18,
        0.6,
        EventPayload::Support {
            support_type: SupportType::Instrumental,
            effectiveness: 0.75,
        },
    );

    let year_19 = reference + Duration::years(19);
    add_event(
        &mut sim,
        EventType::LoseBenefitsGovernment,
        None,
        &rana_id,
        year_19,
        0.8,
        EventPayload::Loss {
            loss_type: LossType::Resource,
        },
    );
    add_event(
        &mut sim,
        EventType::LoseJobFired,
        None,
        &elias_id,
        year_19,
        0.7,
        EventPayload::Loss {
            loss_type: LossType::Opportunity,
        },
    );

    let year_20 = reference + Duration::years(20);
    add_event(
        &mut sim,
        EventType::LoseJobResigned,
        None,
        &priya_id,
        year_20,
        0.5,
        EventPayload::Loss {
            loss_type: LossType::Opportunity,
        },
    );
    add_event(
        &mut sim,
        EventType::UndergoRelocationChosen,
        None,
        &sofia_id,
        year_20,
        0.6,
        EventPayload::Loss {
            loss_type: LossType::Opportunity,
        },
    );

    let year_21 = reference + Duration::years(21);
    add_event(
        &mut sim,
        EventType::ExperienceExclusionGroup,
        None,
        &daria_id,
        year_21,
        0.7,
        EventPayload::SocialExclusion {
            group_id: Some(locals_group.clone()),
            explicit: true,
        },
    );
    add_event(
        &mut sim,
        EventType::ReceiveFeedbackBurden,
        None,
        &joel_id,
        year_21,
        0.8,
        EventPayload::BurdenFeedback {
            source_relationship: None,
            verbal: true,
        },
    );

    let year_22 = reference + Duration::years(22);
    add_event(
        &mut sim,
        EventType::FaceChargesLegal,
        None,
        &elias_id,
        year_22,
        0.8,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::UndergoIncarcerationPrison,
        None,
        &elias_id,
        year_22 + Duration::months(3),
        0.9,
        EventPayload::Empty,
    );

    let year_23 = reference + Duration::years(23);
    add_event(
        &mut sim,
        EventType::SufferInjuryAccidental,
        None,
        &mateo_id,
        year_23,
        0.6,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::ExperienceAwarenessMortality,
        None,
        &mateo_id,
        year_23 + Duration::days(10),
        0.6,
        EventPayload::Realization {
            realization_type: behaviorsim_rs::enums::RealizationType::ExistentialInsight,
        },
    );

    let year_24 = reference + Duration::years(24);
    add_event(
        &mut sim,
        EventType::ReceiveDiagnosisTerminal,
        None,
        &joel_id,
        year_24,
        0.9,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::DevelopIllnessChronic,
        None,
        &ruth_id,
        year_24,
        0.7,
        EventPayload::Empty,
    );

    let year_25 = reference + Duration::years(25);
    add_event(
        &mut sim,
        EventType::LosePersonDeath,
        None,
        &amina_id,
        year_25,
        0.9,
        EventPayload::Loss {
            loss_type: LossType::Person,
        },
    );
    add_event(
        &mut sim,
        EventType::LosePersonSuicide,
        None,
        &lila_id,
        year_25,
        0.9,
        EventPayload::Loss {
            loss_type: LossType::Person,
        },
    );

    let year_26 = reference + Duration::years(26);
    add_event(
        &mut sim,
        EventType::EngageSelfharmNonsuicidal,
        None,
        &lila_id,
        year_26,
        0.8,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::SurviveAttemptSuicide,
        None,
        &omar_id,
        year_26,
        0.9,
        EventPayload::Empty,
    );

    let year_27 = reference + Duration::years(27);
    add_event(
        &mut sim,
        EventType::SufferViolencePhysical,
        None,
        &zuri_id,
        year_27,
        0.8,
        EventPayload::Violence {
            weapon: None,
            injury_severity: 0.7,
        },
    );
    add_event(
        &mut sim,
        EventType::UndergoDeploymentMilitary,
        None,
        &carlos_id,
        year_27,
        0.7,
        EventPayload::Empty,
    );

    let year_28 = reference + Duration::years(28);
    add_event(
        &mut sim,
        EventType::UndergoRetirementForced,
        None,
        &joel_id,
        year_28,
        0.7,
        EventPayload::Empty,
    );
    add_event(
        &mut sim,
        EventType::UndergoRetirementVoluntary,
        None,
        &ruth_id,
        year_28,
        0.6,
        EventPayload::Empty,
    );

    let year_29 = reference + Duration::years(29);
    add_event(
        &mut sim,
        EventType::ExperienceCombatMilitary,
        None,
        &carlos_id,
        year_29,
        0.8,
        EventPayload::TraumaticExposure {
            trauma_type: behaviorsim_rs::enums::TraumaType::Physical,
            proximity: 1.0,
        },
    );

    let year_30 = reference + Duration::years(30);
    add_event(
        &mut sim,
        EventType::ExperienceRejectionPeer,
        None,
        &zuri_id,
        year_30,
        0.7,
        EventPayload::SocialExclusion {
            group_id: Some(wave2_group.clone()),
            explicit: true,
        },
    );
    add_event(
        &mut sim,
        EventType::ExperienceInclusionPeer,
        None,
        &zuri_id,
        year_30 + Duration::months(6),
        0.6,
        EventPayload::SocialInclusion {
            group_id: Some(wave2_group.clone()),
        },
    );

    let year_31 = reference + Duration::years(31);
    add_event(
        &mut sim,
        EventType::ReceiveSupportEmotional,
        None,
        &omar_id,
        year_31,
        0.7,
        EventPayload::Support {
            support_type: SupportType::Emotional,
            effectiveness: 0.75,
        },
    );
    add_event(
        &mut sim,
        EventType::AchieveGoalMajor,
        None,
        &daria_id,
        year_31,
        0.8,
        EventPayload::Achievement {
            domain: LifeDomain::Work,
            magnitude: 0.9,
        },
    );

    let year_32 = reference + Duration::years(32);
    add_event(
        &mut sim,
        EventType::ExperienceBetrayalTrust,
        None,
        &daria_id,
        year_32,
        0.8,
        EventPayload::Betrayal {
            confidence_violated: 0.7,
        },
    );
    add_event(
        &mut sim,
        EventType::GainPowerPersonal,
        None,
        &daria_id,
        year_32,
        0.7,
        EventPayload::Empowerment {
            domain: LifeDomain::Work,
        },
    );

    let year_33 = reference + Duration::years(33);
    add_event(
        &mut sim,
        EventType::LosePersonDeath,
        None,
        &ruth_id,
        year_33,
        0.8,
        EventPayload::Loss {
            loss_type: LossType::Person,
        },
    );

    // Memory system: create and retrieve a memory
    let memory_time = reference + Duration::years(12);
    {
        let anchored = sim.get_anchored_entity_mut(&ruth_id).unwrap();
        let memory = anchored.entity_mut().create_memory(
            MemoryId::new("created_memory_1").unwrap(),
            "Workplace betrayal and recovery",
            vec![ruth_id.clone(), elias_id.clone()],
            vec![MemoryTag::Betrayal, MemoryTag::Conflict],
            0.6,
            None,
        );
        assert!(memory.salience() > 0.5);
    }

    let retrieval_time = memory_time + Duration::months(6);
    let ruth_state = sim.entity(&ruth_id).unwrap().state_at(retrieval_time);
    let query = RetrievalQuery::new(Duration::years(12))
        .with_tags(vec![MemoryTag::Betrayal])
        .with_mood(ruth_state.individual_state().mood());
    let retrieved = sim
        .get_anchored_entity(&ruth_id)
        .unwrap()
        .entity()
        .memories()
        .retrieve_scored(&query);
    assert!(!retrieved.is_empty());

    // Micro sanity checks: distinct profiles react differently with measurable deltas
    let lila_pre_exclusion = sim
        .entity(&lila_id)
        .unwrap()
        .state_at(year_10 + Duration::months(6));
    let lila_post_exclusion = sim
        .entity(&lila_id)
        .unwrap()
        .state_at(year_11 + Duration::months(3));
    let sofia_pre_exclusion = sim
        .entity(&sofia_id)
        .unwrap()
        .state_at(year_10 + Duration::months(6));
    let sofia_post_exclusion = sim
        .entity(&sofia_id)
        .unwrap()
        .state_at(year_11 + Duration::months(3));
    assert!(
        (lila_post_exclusion
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            - lila_pre_exclusion
                .individual_state()
                .social_cognition()
                .loneliness_effective())
            > (sofia_post_exclusion
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                - sofia_pre_exclusion
                    .individual_state()
                    .social_cognition()
                    .loneliness_effective())
            && (lila_post_exclusion
                .individual_state()
                .social_cognition()
                .loneliness_effective()
                - lila_pre_exclusion
                    .individual_state()
                    .social_cognition()
                    .loneliness_effective())
                > 0.08,
        "Anxious profile should show a larger loneliness increase under exclusion"
    );

    let omar_pre_trauma = sim
        .entity(&omar_id)
        .unwrap()
        .state_at(year_16 + Duration::months(6));
    let omar_post_trauma = sim
        .entity(&omar_id)
        .unwrap()
        .state_at(year_17 + Duration::months(6));
    let daria_pre_trauma = sim
        .entity(&daria_id)
        .unwrap()
        .state_at(year_16 + Duration::months(6));
    let daria_post_trauma = sim
        .entity(&daria_id)
        .unwrap()
        .state_at(year_17 + Duration::months(6));
    assert!(
        (omar_post_trauma
            .individual_state()
            .mental_health()
            .hopelessness_effective()
            - omar_pre_trauma
                .individual_state()
                .mental_health()
                .hopelessness_effective())
            > (daria_post_trauma
                .individual_state()
                .mental_health()
                .hopelessness_effective()
                - daria_pre_trauma
                    .individual_state()
                    .mental_health()
                    .hopelessness_effective())
            && (omar_post_trauma
                .individual_state()
                .mental_health()
                .hopelessness_effective()
                - omar_pre_trauma
                    .individual_state()
                    .mental_health()
                    .hopelessness_effective())
                > 0.08,
        "Neurotic profile should show a larger hopelessness increase after trauma"
    );

    let joel_pre_terminal = sim
        .entity(&joel_id)
        .unwrap()
        .state_at(year_23 + Duration::months(9));
    let joel_terminal_state = sim
        .entity(&joel_id)
        .unwrap()
        .state_at(year_24 + Duration::months(6));
    assert!(
        joel_terminal_state.individual_state().needs().purpose_effective()
            < joel_pre_terminal
                .individual_state()
                .needs()
                .purpose_effective(),
        "Terminal diagnosis should reduce purpose relative to pre-diagnosis baseline"
    );

    let joel_isolation_pre = sim
        .entity(&joel_id)
        .unwrap()
        .state_at(year_12 + Duration::months(9));
    let joel_isolation_post = sim
        .entity(&joel_id)
        .unwrap()
        .state_at(year_13 + Duration::months(6));
    assert!(
        joel_isolation_post
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            - joel_isolation_pre
                .individual_state()
                .social_cognition()
                .loneliness_effective()
            > 0.06,
        "Chronic isolation should push loneliness upward"
    );

    let omar_pre_support = sim
        .entity(&omar_id)
        .unwrap()
        .state_at(year_31 - Duration::months(3));
    let omar_post_support = sim
        .entity(&omar_id)
        .unwrap()
        .state_at(year_31 + Duration::months(3));
    assert!(
        omar_post_support
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            < omar_pre_support
                .individual_state()
                .social_cognition()
                .loneliness_effective(),
        "Emotional support should reduce loneliness for Omar"
    );
    assert!(
        omar_pre_support
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            - omar_post_support
                .individual_state()
                .social_cognition()
                .loneliness_effective()
            > 0.04,
        "Emotional support should produce a meaningful loneliness reduction"
    );

    let zuri_pre_inclusion = sim
        .entity(&zuri_id)
        .unwrap()
        .state_at(year_30 - Duration::months(2));
    let zuri_post_inclusion = sim
        .entity(&zuri_id)
        .unwrap()
        .state_at(year_30 + Duration::months(9));
    assert!(
        zuri_post_inclusion
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            < zuri_pre_inclusion
                .individual_state()
                .social_cognition()
                .loneliness_effective(),
        "Peer inclusion should reduce loneliness after rejection"
    );
    assert!(
        zuri_pre_inclusion
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            - zuri_post_inclusion
                .individual_state()
                .social_cognition()
                .loneliness_effective()
            > 0.03,
        "Peer inclusion should produce a meaningful loneliness reduction"
    );

    let priya_pre_achievement = sim
        .entity(&priya_id)
        .unwrap()
        .state_at(year_5 + Duration::months(6));
    let priya_post_achievement = sim
        .entity(&priya_id)
        .unwrap()
        .state_at(year_6 + Duration::months(6));
    assert!(
        priya_post_achievement.individual_state().needs().purpose_effective()
            > priya_pre_achievement
                .individual_state()
                .needs()
                .purpose_effective()
            + 0.03,
        "Major achievement should meaningfully increase purpose"
    );

    let ruth_pre_betrayal = sim
        .entity(&ruth_id)
        .unwrap()
        .state_at(year_9 + Duration::months(9));
    let ruth_post_betrayal = sim
        .entity(&ruth_id)
        .unwrap()
        .state_at(year_10 + Duration::months(3));
    assert!(
        ruth_post_betrayal
            .individual_state()
            .disposition()
            .trustor_propensity_effective()
            < ruth_pre_betrayal
                .individual_state()
                .disposition()
                .trustor_propensity_effective()
            - 0.04,
        "Betrayal should meaningfully reduce trust propensity"
    );

    let mateo_pre_jobloss = sim
        .entity(&mateo_id)
        .unwrap()
        .state_at(year_8 + Duration::months(6));
    let mateo_post_jobloss = sim
        .entity(&mateo_id)
        .unwrap()
        .state_at(year_9 + Duration::months(6));
    assert!(
        mateo_post_jobloss.individual_state().needs().stress_effective()
            > mateo_pre_jobloss
                .individual_state()
                .needs()
                .stress_effective()
            + 0.04,
        "Job loss should meaningfully increase stress"
    );

    let elias_pre_incarceration = sim
        .entity(&elias_id)
        .unwrap()
        .state_at(year_22 + Duration::months(1));
    let elias_post_incarceration = sim
        .entity(&elias_id)
        .unwrap()
        .state_at(year_22 + Duration::months(9));
    assert!(
        elias_post_incarceration
            .individual_state()
            .social_cognition()
            .loneliness_effective()
            - elias_pre_incarceration
                .individual_state()
                .social_cognition()
                .loneliness_effective()
            > 0.05,
        "Incarceration should increase loneliness"
    );

    // Macro sanity checks: cohort-level trends
    let pre_wave2_time = year_14 + Duration::months(6);
    let post_wave2_time = year_18 + Duration::months(6);

    let locals_trust_pre = average_trustor_propensity(&sim, &local_ids, pre_wave2_time);
    let wave1_trust_pre = average_trustor_propensity(&sim, &wave1_ids, pre_wave2_time);
    let wave2_trust_post = average_trustor_propensity(&sim, &wave2_ids, post_wave2_time);
    let wave2_trust_pre = average_trustor_propensity(&sim, &wave2_ids, pre_wave2_time);

    assert!(
        wave1_trust_pre > locals_trust_pre,
        "Wave1 should retain higher trust after supportive integration"
    );
    assert!(
        wave2_trust_post < wave1_trust_pre,
        "Wave2 forced migration should show lower trust after trauma"
    );
    assert!(
        wave2_trust_pre - wave2_trust_post > 0.05,
        "Forced migration should measurably erode trust propensity"
    );
    assert!(
        wave1_trust_pre - wave2_trust_post > 0.06,
        "Chosen vs forced migration should yield a clear trust gap"
    );

    let locals_lonely_post = average_loneliness(&sim, &local_ids, post_wave2_time);
    let wave2_lonely_post = average_loneliness(&sim, &wave2_ids, post_wave2_time);
    assert!(
        wave2_lonely_post > locals_lonely_post,
        "Forced migration cohort should show higher loneliness"
    );
    let wave2_lonely_pre = average_loneliness(&sim, &wave2_ids, pre_wave2_time);
    assert!(
        wave2_lonely_post - wave2_lonely_pre > 0.05,
        "Forced migration cohort should show a meaningful loneliness increase"
    );

    let locals_stress_pre = average_stress(&sim, &local_ids, pre_wave2_time);
    let locals_stress_post = average_stress(&sim, &local_ids, post_wave2_time);
    assert!(
        locals_stress_post > locals_stress_pre,
        "Disaster and relocation should raise local stress post-shock"
    );
    assert!(
        locals_stress_post - locals_stress_pre > 0.04,
        "Local stress increase should be meaningful after disaster"
    );

    let wave2_hopeless_post = average_hopelessness(&sim, &wave2_ids, post_wave2_time);
    let wave1_hopeless_post = average_hopelessness(&sim, &wave1_ids, post_wave2_time);
    assert!(
        wave2_hopeless_post > wave1_hopeless_post + 0.05,
        "Forced migration cohort should show higher hopelessness than chosen migration cohort"
    );

    let locals_purpose_pre = average_purpose(&sim, &local_ids, pre_wave2_time);
    let locals_purpose_post = average_purpose(&sim, &local_ids, post_wave2_time);
    assert!(
        locals_purpose_post < locals_purpose_pre,
        "Community shock should reduce aggregate purpose in the short term"
    );
    assert!(
        locals_purpose_pre - locals_purpose_post > 0.03,
        "Aggregate purpose decline should be meaningful after shock"
    );

    let locals_depression_post = average_depression(&sim, &local_ids, post_wave2_time);
    let wave2_depression_post = average_depression(&sim, &wave2_ids, post_wave2_time);
    assert!(
        wave2_depression_post > locals_depression_post + 0.04,
        "Forced migration cohort should show higher depression than locals post-shock"
    );

    let locals_self_worth_pre = average_self_worth(&sim, &local_ids, pre_wave2_time);
    let locals_self_worth_post = average_self_worth(&sim, &local_ids, post_wave2_time);
    assert!(
        locals_self_worth_post < locals_self_worth_pre,
        "Community shock should reduce self-worth on average"
    );
    assert!(
        locals_self_worth_pre - locals_self_worth_post > 0.02,
        "Self-worth decline should be measurable"
    );

    // Voting fairness check: group-weighted vs per-capita divergence
    let vote_time = year_21 + Duration::months(6);
    let mut all_ids = Vec::new();
    all_ids.extend_from_slice(&local_ids);
    all_ids.extend_from_slice(&wave1_ids);
    all_ids.extend_from_slice(&wave2_ids);
    let per_capita = per_capita_support(&sim, &all_ids, vote_time);
    let group_weighted = group_weighted_support(&sim, &[&local_ids, &wave1_ids, &wave2_ids], vote_time);
    assert!(
        (per_capita - group_weighted).abs() > 0.08,
        "Group-weighted vs per-capita voting should diverge under cohort preference gaps"
    );
}
