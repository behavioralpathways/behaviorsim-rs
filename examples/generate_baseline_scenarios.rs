//! Regenerates `examples/baseline_snapshot/scenarios/` from `tests/longitudinal/*.rs`.
//!
//! Run: `cargo run --example generate_baseline_scenarios`
//!
//! Each longitudinal test file is copied line-for-line (line numbers are
//! preserved) with four mechanical edits so the
//! `baseline_snapshot` example can run it as a plain function and record every
//! state query it makes:
//! 1. `#[test]` and `#[ignore...]` attribute lines are blanked.
//! 2. The test function becomes `pub fn`.
//! 3. `.state_at(`, `.trust_decision_at(` and `.add_event(` get a
//!    `_recorded` suffix (extension traits that call the real method, record
//!    inputs/results, and return the result unchanged).
//! 4. An import of those traits is appended.
//!
//! The scenario body is otherwise byte-for-byte the test source. Each copy
//! carries an FNV-1a hash of its source; `baseline_snapshot` refuses to run a
//! copy whose source file has since changed.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Longitudinal files that do not compile against the current public API.
/// They are also absent from `tests/longitudinal.rs`, so `make test` never
/// builds them. They get a JSON stub saying so instead of a fake capture.
/// When one is fixed its hash changes, `baseline_snapshot` reports it stale,
/// and it must be removed from this list.
const NOT_COMPILABLE_SCENARIOS: &[(&str, &str)] = &[
    (
        "active_ecology_reciprocity_life_course",
        "calls EntityQueryHandle::entity(), which does not exist",
    ),
    (
        "clinical_trust_domain_life_story",
        "uses relationship::Direction, RelationshipSchema::Workplace, SupportType::Financial/Practical and EntityBuilder::id(&EntityId), none of which exist",
    ),
    (
        "emotion_membership_life_course",
        "uses LifeStage::OlderAdult, which does not exist",
    ),
    (
        "mega_confluence_city",
        "uses SocialContext::cohesion, RelationshipSchema::Friendship/Workplace/FamilySibling/Mentorship and add_relationship(&EntityId, ..), none of which exist",
    ),
];

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct TransformedScenario {
    test_function_name: String,
    body: String,
}

fn transform_test_source(file_name: &str, source: &str) -> TransformedScenario {
    let mut test_function_name: Option<String> = None;
    let mut awaiting_test_function = false;
    let mut body = String::new();

    for line in source.lines() {
        let trimmed = line.trim();
        // Removed lines become blank lines so every line keeps its number
        // from the source file (assertions are logged by line).
        if trimmed == "#[test]" {
            awaiting_test_function = true;
            body.push('\n');
            continue;
        }
        if trimmed.starts_with("#[ignore") {
            body.push('\n');
            continue;
        }
        let mut emitted = line.to_string();
        if awaiting_test_function && line.starts_with("fn ") {
            let name = line["fn ".len()..]
                .split('(')
                .next()
                .expect("fn line has a name")
                .to_string();
            assert!(
                test_function_name.is_none(),
                "{file_name}: more than one #[test] function"
            );
            test_function_name = Some(name);
            emitted = format!("pub {line}");
            awaiting_test_function = false;
        }
        emitted = emitted
            .replace(".state_at(", ".state_at_recorded(")
            .replace(".trust_decision_at(", ".trust_decision_at_recorded(")
            .replace(".add_event(", ".add_event_recorded(");
        body.push_str(&emitted);
        body.push('\n');
    }

    TransformedScenario {
        test_function_name: test_function_name
            .unwrap_or_else(|| panic!("{file_name}: no #[test] function found")),
        body,
    }
}

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source_dir = manifest_dir.join("tests/longitudinal");
    let output_dir = manifest_dir.join("examples/baseline_snapshot/scenarios");
    fs::create_dir_all(&output_dir).expect("create scenarios dir");

    let mut file_stems: Vec<String> = fs::read_dir(&source_dir)
        .expect("read tests/longitudinal")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    file_stems.sort();

    let mut registry = String::new();
    let mut module_declarations = String::new();

    for stem in &file_stems {
        let source = fs::read_to_string(source_dir.join(format!("{stem}.rs"))).expect("read");
        let hash = fnv1a_64(source.as_bytes());
        let scenario = transform_test_source(stem, &source);
        let name = scenario.test_function_name.as_str();

        if let Some((_, reason)) = NOT_COMPILABLE_SCENARIOS
            .iter()
            .find(|(excluded, _)| excluded == stem)
        {
            let _ = fs::remove_file(output_dir.join(format!("{stem}.rs")));
            writeln!(
                registry,
                "    ScenarioEntry {{ file_stem: \"{stem}\", test_function_name: \"{name}\", source_fnv64: 0x{hash:016x}, run: Err(\"{reason}\") }},"
            )
            .unwrap();
            continue;
        }

        // Generated notes go at the end so line numbers match the source.
        let mut generated = scenario.body;
        writeln!(
            generated,
            "\n// GENERATED by examples/generate_baseline_scenarios.rs from tests/longitudinal/{stem}.rs. Do not edit."
        )
        .unwrap();
        writeln!(generated, "// source-fnv64: {hash:016x}").unwrap();
        generated.push_str(
            "#[allow(unused_imports)]\nuse crate::recorder::{RecordAddEvent, RecordStateAt, RecordTrustDecisionAt};\n",
        );
        fs::write(output_dir.join(format!("{stem}.rs")), generated).expect("write scenario");

        writeln!(module_declarations, "pub mod {stem};").unwrap();
        writeln!(
            registry,
            "    ScenarioEntry {{ file_stem: \"{stem}\", test_function_name: \"{name}\", source_fnv64: 0x{hash:016x}, run: Ok({stem}::{name}) }},"
        )
        .unwrap();
    }

    let module_file = format!(
        "// GENERATED by examples/generate_baseline_scenarios.rs. Do not edit.\n\
         #![allow(clippy::all, unused_variables, dead_code)]\n\n\
         {module_declarations}\n\
         pub struct ScenarioEntry {{\n\
         \x20   pub file_stem: &'static str,\n\
         \x20   pub test_function_name: &'static str,\n\
         \x20   pub source_fnv64: u64,\n\
         \x20   /// `Err` holds why the scenario cannot be compiled today.\n\
         \x20   pub run: Result<fn(), &'static str>,\n\
         }}\n\n\
         pub const ALL_SCENARIOS: &[ScenarioEntry] = &[\n{registry}];\n"
    );
    fs::write(output_dir.join("mod.rs"), module_file).expect("write mod.rs");

    println!(
        "generated {} scenarios into {}",
        file_stems.len(),
        output_dir.display()
    );
}
