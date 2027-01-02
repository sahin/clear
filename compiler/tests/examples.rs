//! Runs the built compiler over the repository's examples and over files with known mistakes.

use std::path::PathBuf;
use std::process::Command;

fn clear(args: &[&str]) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_clear"));
    if let Some(home) = std::env::var_os("HOME") {
        let blood = std::path::PathBuf::from(&home).join(".blood/bin");
        if blood.exists() {
            let mut path = std::env::var_os("PATH").unwrap_or_default();
            path.push(":");
            path.push(blood);
            cmd.env("PATH", path);
        }
    }
    let out = cmd.args(args).output().expect("run clear");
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
fn emits_blood_for_a_program() {
    let (ok, blood) = clear(&["emit", &example("shapes.clear")]);
    assert!(ok, "{blood}");
    assert!(blood.contains("namespace clear"));
    assert!(blood.contains("pub enum Shape"));
    assert!(blood.contains("pub fn f_area"));
}

#[test]
fn programs_emit_assembly_through_blood() {
    if Command::new("clang").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        return;
    }
    let dir = std::env::temp_dir().join(format!("clear-asm-{}", std::process::id()));
    let (ok, out) = clear(&["build", &example("shapes.clear"), "--emit", "asm", "--out", &dir.to_string_lossy()]);
    assert!(ok, "{out}");
    let asm = std::fs::read_to_string(dir.join("shapes.s")).expect("shapes.s");
    assert!(asm.contains("f_area"), "assembly should contain the area function");
    assert!(asm.contains("Total area:"), "assembly should contain the program text");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wasm_is_for_programs() {
    let (ok, out) = clear(&["build", &example("crm.clear"), "--target", "wasm"]);
    assert!(!ok, "{out}");
    assert!(out.contains("WebAssembly is for a program"), "{out}");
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

// ---------- The core language ----------

fn core_problem(name: &str, body: &str) -> String {
    let (ok, out) = check_source(name, &format!("product T\n    name \"T\"\n\nchoice Shape\n    circle with radius (float)\n    point\n\nfunction risky\n    gives integer\n    can fail\n    fail with \"no\"\n\n{body}"));
    assert!(!ok, "expected a problem, but the file passed:\n{out}");
    out
}

#[test]
fn a_failure_must_be_handled() {
    let out = core_problem("unhandled", "function main\n    let x be risky\n");
    assert!(out.contains("\"risky\" can fail"), "{out}");
}

#[test]
fn try_needs_somewhere_to_pass_the_failure() {
    let out = core_problem("try", "function main\n    let x be try risky\n");
    assert!(out.contains("needs somewhere to pass it"), "{out}");
}

#[test]
fn a_match_must_handle_every_option() {
    let out = core_problem("match", "function f\n    takes s (Shape)\n    gives float\n    match s\n        when circle\n            give radius\n");
    assert!(out.contains("does not handle: point"), "{out}");
}

#[test]
fn a_value_is_fixed_unless_declared_changeable() {
    let out = core_problem("fixed", "function main\n    let x be 1\n    change x to 2\n");
    assert!(out.contains("cannot be changed") && out.contains("let changeable x"), "{out}");
}

#[test]
fn types_must_agree() {
    let out = core_problem("types", "function main\n    let x be 1 + \"a\"\n");
    assert!(out.contains("cannot join integer and string"), "{out}");
    let out = core_problem("mixed", "function f\n    takes a (integer), b (float)\n    gives float\n    give a * b\n");
    assert!(out.contains("mixes an integer and a float"), "{out}");
}

#[test]
fn something_that_may_be_nothing_cannot_be_used_directly() {
    let out = core_problem("maybe", "function main\n    let xs be [1, 2]\n    let y be (xs at 0) + 1\n");
    assert!(out.contains("cannot join maybe integer and integer"), "{out}");
}

#[test]
fn a_function_that_gives_must_always_give() {
    let out = core_problem("give", "function f\n    takes n (integer)\n    gives integer\n    if n > 0\n        give n\n");
    assert!(out.contains("ends without \"give\""), "{out}");
}

#[test]
fn an_unknown_name_gets_a_suggestion() {
    let out = core_problem("name", "function main\n    let total be 1\n    say totl\n");
    assert!(out.contains("\"totl\" is not defined. Did you mean \"total\"?"), "{out}");
}

#[test]
fn arguments_are_named_and_checked() {
    let out = core_problem("args", "function double\n    takes n (integer)\n    gives integer\n    give n * 2\n\nfunction main\n    say double with m 2\n");
    assert!(out.contains("does not take \"m\"") && out.contains("needs \"n\""), "{out}");
}

/// Builds two example programs through Blood and compares what they print. Slow, so it is one test.
#[test]
fn programs_run_and_print_what_they_should() {
    let dir = std::env::temp_dir().join(format!("clear-run-{}", std::process::id()));
    let run = |file: &str| {
        let out = dir.join(file);
        clear(&["run", &example(file), "--out", &out.to_string_lossy()])
    };
    let (ok, out) = run("shapes.clear");
    assert!(ok, "{out}");
    assert_eq!(out, "a small circle with radius 2\na large rectangle with width 30, height 4\npoint, which has no area\nTotal area: 132.56636\nFrom bad input: point\nCould not build the square. A side cannot be negative: -3\nThere is no shape at position 10\n");
    let (ok, out) = run("workers.clear");
    assert!(ok, "{out}");
    assert!(out.starts_with("Six orders, with tax: 252\nSums: 10 and 60\n{cat: 1, mat: 1}\nIzmir: 18 degrees, country not given\n"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn wasm_ready() -> bool {
    let wasmtime = Command::new("wasmtime").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
        || std::env::var_os("HOME").is_some_and(|home| std::path::PathBuf::from(home).join(".wasmtime/bin/wasmtime").exists());
    let wasm_ld = Command::new("wasm-ld").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    wasmtime && wasm_ld
}

/// Same programs as native, compiled to WebAssembly. Skipped when wasm-ld or wasmtime is missing.
#[test]
fn programs_run_as_webassembly() {
    if !wasm_ready() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("clear-wasm-{}", std::process::id()));
    let run = |file: &str| {
        let out = dir.join(file);
        clear(&["run", &example(file), "--target", "wasm", "--out", &out.to_string_lossy()])
    };
    let (ok, out) = run("shapes.clear");
    assert!(ok, "{out}");
    assert_eq!(out, "a small circle with radius 2\na large rectangle with width 30, height 4\npoint, which has no area\nTotal area: 132.56636\nFrom bad input: point\nCould not build the square. A side cannot be negative: -3\nThere is no shape at position 10\n");
    let (ok, out) = run("workers.clear");
    assert!(ok, "{out}");
    assert!(out.starts_with("Six orders, with tax: 252\nSums: 10 and 60\n{cat: 1, mat: 1}\nIzmir: 18 degrees, country not given\n"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
