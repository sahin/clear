//! Runs the built compiler over the repository's examples and over files with known mistakes.

use std::path::PathBuf;
use std::process::Command;

fn clear(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_clear")).args(args).output().expect("run clear");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn example(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples").join(name).to_string_lossy().into_owned()
}

fn check_source(name: &str, source: &str) -> (bool, String) {
    let path = std::env::temp_dir().join(format!("clear-test-{}-{name}.clear", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let result = clear(&["check", &path.to_string_lossy()]);
    let _ = std::fs::remove_file(&path);
    result
}

#[test]
fn every_example_checks() {
    for entry in std::fs::read_dir(example("")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "clear") {
            let (ok, out) = clear(&["check", &path.to_string_lossy()]);
            assert!(ok, "{} failed:\n{out}", path.display());
        }
    }
}

#[test]
fn emits_typed_rust() {
    let (ok, rust) = clear(&["emit", &example("crm.clear")]);
    assert!(ok);
    assert!(rust.contains("pub enum CustomerPlan { Starter, Team, Enterprise }"));
    assert!(rust.contains("pub struct Customer {"));
    // `filter to status is not "churned"` becomes a typed comparison.
    assert!(rust.contains("r.status != CustomerStatus::Churned"));
    // Nothing after confirm runs until the user says yes.
    assert!(rust.contains("if !confirmed {"));
}

const BASE: &str = "product T\n    name \"T\"\n\ndata Customer\n    field name\n        type string\n    field status\n        type enum\n        options [\"active\", \"paused\"]\n\n";

#[test]
fn a_chat_must_explain_before_it_acts() {
    let (ok, out) = check_source("explain", &format!("{BASE}chat C\n    when user wants to pause\n        confirm \"Pause?\"\n        do set Customer.status \"paused\" where name is \"A\"\n"));
    assert!(!ok);
    assert!(out.contains("needs an explain step before it"), "{out}");
}

#[test]
fn a_change_must_be_confirmed() {
    let (ok, out) = check_source("confirm", &format!("{BASE}chat C\n    when user wants to pause\n        explain \"I will pause A.\"\n        do set Customer.status \"paused\" where name is \"A\"\n"));
    assert!(!ok);
    assert!(out.contains("needs a confirm step before it"), "{out}");
}

#[test]
fn unknown_enum_option_is_caught_with_a_suggestion() {
    let (ok, out) = check_source("enum", &format!("{BASE}screen S\n    layout dashboard 1 columns\n    show Customer as table\n        filter to status is \"pased\"\n"));
    assert!(!ok);
    assert!(out.contains("is not an option of Customer.status") && out.contains("Did you mean \"paused\"?"), "{out}");
}

#[test]
fn unknown_style_phrase_is_caught_with_a_suggestion() {
    let (ok, out) = check_source("style", "product T\n    name \"T\"\n\ncomponent Card\n    looks\n        round corners\n");
    assert!(!ok);
    assert!(out.contains("Did you mean \"rounded corners\"?"), "{out}");
}

#[test]
fn a_bad_row_is_caught() {
    let (ok, out) = check_source("row", &format!("{BASE}data Seat\n    field count\n        type integer\n        min 1\n    row count 0\n"));
    assert!(!ok);
    assert!(out.contains("outside the allowed range"), "{out}");
}
