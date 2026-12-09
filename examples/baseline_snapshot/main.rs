//! Phase 0 baseline: dump the full numeric state at every point the
//! longitudinal tests query, one JSON file per scenario.
//!
//! Run: `cargo run --example baseline_snapshot`
//! Output: `target/baseline/<scenario>.json`, one per file in
//! `tests/longitudinal/` (33). Four of those files do not compile against the
//! current API (see `NOT_COMPILABLE_SCENARIOS` in the generator); their JSON
//! says "not captured" with the reason and holds no state.
//!
//! # Approach
//!
//! Test functions cannot be called from an example (`#[test]` items are
//! stripped outside `--test` builds and are private), and `state_at` is an
//! inherent method, so it cannot be intercepted in place. So:
//!
//! - `scenarios/` holds mechanical copies of `tests/longitudinal/*.rs`,
//!   produced by `cargo run --example generate_baseline_scenarios`. The only
//!   edits are: test attributes blanked, test fn made `pub`, and `.state_at(`,
//!   `.trust_decision_at(` and `.add_event(` renamed to recording wrappers
//!   (see `recorder.rs`).
//!   Setup code is the test's own code, so the scenarios are reproduced
//!   exactly, not re-written by hand.
//! - Each copy stores a hash of its source. If a test file has changed since
//!   generation, this example stops and asks for regeneration.
//! - `assert!` / `assert_eq!` / `assert_ne!` are shadowed below with
//!   non-panicking versions that count checks and record failures, so a model
//!   change in later phases still yields a complete dump to diff against.
//! - Every `state_at` call is recorded, which is a superset of "every timestamp
//!   the test asserts on". Each record holds every `StatePath` effective value,
//!   base / delta / chronic delta for each stored dimension, age, life stage,
//!   regression quality and alerts, plus the same values at the entity's
//!   anchor so changes can be split into base shift, acute delta (which also
//!   holds the context and memory-priming lumps) and chronic delta.
//! - Every assertion is logged with its line in the original test file, its
//!   expression, pass/fail, and how many state queries had run by then.

macro_rules! assert {
    ($condition:expr $(,)?) => {
        $crate::recorder::record_assertion($condition, line!(), stringify!($condition), || {
            ::std::string::String::from(stringify!($condition))
        })
    };
    ($condition:expr, $($message:tt)+) => {
        $crate::recorder::record_assertion($condition, line!(), stringify!($condition), || {
            format!("{} -- {}", stringify!($condition), format_args!($($message)+))
        })
    };
}

macro_rules! assert_eq {
    ($left:expr, $right:expr $(,)?) => {
        match (&$left, &$right) {
            (left, right) => $crate::recorder::record_assertion(*left == *right, line!(), concat!(stringify!($left), " == ", stringify!($right)), || {
                format!("{} == {} (left {:?}, right {:?})", stringify!($left), stringify!($right), left, right)
            }),
        }
    };
    ($left:expr, $right:expr, $($message:tt)+) => {
        match (&$left, &$right) {
            (left, right) => $crate::recorder::record_assertion(*left == *right, line!(), concat!(stringify!($left), " == ", stringify!($right)), || {
                format!("{} == {} (left {:?}, right {:?}) -- {}", stringify!($left), stringify!($right), left, right, format_args!($($message)+))
            }),
        }
    };
}

#[allow(unused_macros)] // no current longitudinal test uses it; kept so a new one cannot panic the run
macro_rules! assert_ne {
    ($left:expr, $right:expr $(,)?) => {
        match (&$left, &$right) {
            (left, right) => $crate::recorder::record_assertion(*left != *right, line!(), concat!(stringify!($left), " != ", stringify!($right)), || {
                format!("{} != {} (both {:?})", stringify!($left), stringify!($right), left)
            }),
        }
    };
    ($left:expr, $right:expr, $($message:tt)+) => {
        match (&$left, &$right) {
            (left, right) => $crate::recorder::record_assertion(*left != *right, line!(), concat!(stringify!($left), " != ", stringify!($right)), || {
                format!("{} != {} (both {:?}) -- {}", stringify!($left), stringify!($right), left, format_args!($($message)+))
            }),
        }
    };
}

mod recorder;
mod scenarios;

use serde_json::json;
use std::fs;
use std::panic;
use std::path::Path;

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn panic_payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    "non-string panic payload".to_string()
}

/// Per scenario: the largest monthly-vs-daily grid error over all queries,
/// and over the queries whose walks had no gate flip in either grid.
fn summarize_grid_checks(state_queries: &[serde_json::Value]) -> serde_json::Value {
    let mut max_all = 0.0_f64;
    let mut max_without_flips = 0.0_f64;
    let mut queries_with_flips = 0;
    let mut worst_without_flips = serde_json::Value::Null;
    for query in state_queries {
        let check = &query["grid_check"];
        let error = check["max_error_vs_daily"].as_f64().unwrap_or(0.0);
        max_all = max_all.max(error);
        let has_flips = [&check["gate_flips_monthly"], &check["gate_flips_daily"]]
            .iter()
            .any(|flips| flips.as_array().is_some_and(|list| !list.is_empty()));
        if has_flips {
            queries_with_flips += 1;
        } else if error > max_without_flips {
            max_without_flips = error;
            worst_without_flips = json!({
                "timestamp": query["timestamp"],
                "entity_id": query["entity_id"],
                "path": check["worst_path"],
            });
        }
    }
    json!({
        "max_error_all_queries": max_all,
        "max_error_without_gate_flips": max_without_flips,
        "worst_without_gate_flips": worst_without_flips,
        "queries": state_queries.len(),
        "queries_with_gate_flips": queries_with_flips,
    })
}

fn print_grid_table(rows: &[(&str, serde_json::Value)]) {
    println!();
    println!(
        "{:<60} {:>12} {:>12} {:>8}",
        "grid error vs daily", "all", "no flips", "flipped"
    );
    for (scenario, summary) in rows {
        println!(
            "{:<60} {:>12.3e} {:>12.3e} {:>4}/{:<4}",
            scenario,
            summary["max_error_all_queries"].as_f64().unwrap_or(0.0),
            summary["max_error_without_gate_flips"]
                .as_f64()
                .unwrap_or(0.0),
            summary["queries_with_gate_flips"],
            summary["queries"],
        );
    }
}

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output_dir = manifest_dir.join("target/baseline");
    fs::create_dir_all(&output_dir).expect("create target/baseline");

    let stale: Vec<&str> = scenarios::ALL_SCENARIOS
        .iter()
        .filter(|entry| {
            let source_path =
                manifest_dir.join(format!("tests/longitudinal/{}.rs", entry.file_stem));
            let source = fs::read(source_path).unwrap_or_default();
            fnv1a_64(&source) != entry.source_fnv64
        })
        .map(|entry| entry.file_stem)
        .collect();
    if !stale.is_empty() {
        eprintln!("stale scenario copies (run `cargo run --example generate_baseline_scenarios`): {stale:?}");
        std::process::exit(2);
    }

    panic::set_hook(Box::new(|_| {}));
    let mut scenarios_with_problems = 0;
    let mut grid_table = Vec::new();
    for entry in scenarios::ALL_SCENARIOS {
        recorder::start_recording();
        let completion = match entry.run {
            Err(reason) => format!("not captured: test does not compile ({reason})"),
            Ok(run) => match panic::catch_unwind(run) {
                Ok(()) => "completed".to_string(),
                Err(payload) => format!("panicked: {}", panic_payload_text(payload.as_ref())),
            },
        };
        let recording = recorder::take_recording();
        if completion != "completed" || !recording.assertion_failures.is_empty() {
            scenarios_with_problems += 1;
        }
        let grid_summary = summarize_grid_checks(&recording.state_queries);
        grid_table.push((entry.file_stem, grid_summary.clone()));
        let document = json!({
            "scenario_file": format!("tests/longitudinal/{}.rs", entry.file_stem),
            "test_function": entry.test_function_name,
            "source_fnv64": format!("{:016x}", entry.source_fnv64),
            "completion": completion,
            "assertions_checked": recording.assertions.len(),
            "assertion_failures": recording.assertion_failures,
            "assertions": recording.assertions,
            "state_query_count": recording.state_queries.len(),
            "state_queries": recording.state_queries,
            "trust_decisions": recording.trust_decisions,
            "events": recording.events,
            "grid_summary": grid_summary,
        });
        let output_path = output_dir.join(format!("{}.json", entry.file_stem));
        let text = serde_json::to_string_pretty(&document).expect("serialize");
        fs::write(&output_path, text).expect("write baseline json");
        println!(
            "{:<60} {:>4} queries {:>4} checks {:>3} failed  {}",
            entry.file_stem,
            document["state_query_count"],
            document["assertions_checked"],
            document["assertion_failures"]
                .as_array()
                .map_or(0, Vec::len),
            completion
        );
    }
    let _ = panic::take_hook();
    print_grid_table(&grid_table);
    println!(
        "wrote {} files to {} ({} not completed cleanly)",
        scenarios::ALL_SCENARIOS.len(),
        output_dir.display(),
        scenarios_with_problems
    );
}
