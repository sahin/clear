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

const STOCK: &str = "product T\n    name \"T\"\n\ndata Item\n    field name\n        type string\n    field stock\n        type integer\n        min 0\n    row name \"Cable\", stock 2\n\ncomponent Card\n    input value (string)\n    contains\n        text value\n\nfunction count_items\n    gives integer\n    give length of all Item\n\nfunction clear_out\n    can fail\n    replace all Item with empty list of Item\n\n";

fn stock_problem(name: &str, body: &str) -> String {
    let (ok, out) = check_source(name, &format!("{STOCK}{body}"));
    assert!(!ok, "expected a problem, but the file passed:\n{out}");
    out
}

#[test]
fn a_background_task_cannot_use_stored_data() {
    let out = stock_problem("task", "function main\n    let job be start count_items\n");
    assert!(out.contains("A background task cannot use stored data yet"), "{out}");
}

#[test]
fn storing_a_record_can_fail_and_must_say_so() {
    let out = stock_problem("keep", "function add_one\n    keep Item with name \"Dock\", stock 1\n");
    assert!(out.contains("\"keep\" checks the record"), "{out}");
}

#[test]
fn a_chat_must_confirm_before_running_a_function_that_changes_data() {
    let out = stock_problem("chatfn", "chat C\n    when user wants to empty the stock room\n        explain \"I will remove every item.\"\n        do run clear_out\n");
    assert!(out.contains("changes stored data, so the step needs a confirm step"), "{out}");
}

#[test]
fn showing_must_not_change_anything() {
    let out = stock_problem("showfn", "screen S\n    layout dashboard 1 columns\n    show clear_out as Card\n");
    assert!(out.contains("Showing something must not change anything"), "{out}");
}

#[test]
fn a_stored_loop_can_fail_and_must_say_so() {
    let out = stock_problem("stored", "function double_all\n    for each stored item in Item\n        change item.stock to item.stock * 2\n");
    assert!(out.contains("A stored loop checks each changed row"), "{out}");
}

#[test]
fn forget_only_works_on_the_row_of_a_stored_loop() {
    let out = stock_problem("forget", "function f\n    can fail\n    for each item in all Item\n        forget item\n");
    assert!(out.contains("\"forget\" removes the row of a stored loop"), "{out}");
}

#[test]
fn a_chat_asks_before_it_explains() {
    let out = stock_problem("ask", "chat C\n    when user wants to count\n        explain \"I will count.\"\n        ask who (string) \"Who for?\"\n");
    assert!(out.contains("Ask before you explain"), "{out}");
}

#[test]
fn a_placeholder_must_name_something_that_was_asked() {
    let out = stock_problem("hole", "chat C\n    when user wants to count\n        explain \"I will count for {who}.\"\n");
    assert!(out.contains("\"who\" is not defined"), "{out}");
}

#[test]
fn a_used_file_that_is_missing_is_reported() {
    let (ok, out) = check_source("use", "product T\n    name \"T\"\n\nuse \"nowhere.clear\"\n");
    assert!(!ok);
    assert!(out.contains("Cannot read \"nowhere.clear\""), "{out}");
}

#[test]
fn a_built_in_name_cannot_be_reused() {
    let out = stock_problem("builtin", "function trim\n    takes text (string)\n    gives string\n    give text\n");
    assert!(out.contains("\"trim\" is built into Clear"), "{out}");
}

/// Builds two example programs with cargo and compares what they print. Slow, so it is one test.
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
    // A program that reads and changes stored data, with its data file kept out of the repository.
    let data = dir.join("inventory.json");
    let out = dir.join("inventory");
    let built = Command::new(env!("CARGO_BIN_EXE_clear")).args(["build", &example("inventory.clear"), "--out", &out.to_string_lossy()]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(out.join("target/release/inventory")).arg("run").env("CLEAR_DATA", &data).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Stock is worth 3323\nLow: Cable, Dock, Keyboard\ndock now has 6 more in stock\nLow: Cable, Keyboard\nCould not restock. There is no item called Printer.\n");
    assert!(std::fs::read_to_string(&data).unwrap().contains("\"stock\": 6"), "the change was not saved");

    // Two files, a stored loop that removes rows, and a flow that runs functions.
    let shop = dir.join("shop");
    let shop_data = dir.join("shop.json");
    let built = Command::new(env!("CARGO_BIN_EXE_clear")).args(["build", &example("shop.clear"), "--out", &shop.to_string_lossy()]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let bin = shop.join("target/release/shop");
    let ran = Command::new(&bin).arg("run").env("CLEAR_DATA", &shop_data).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Total with tax: 416.4\nDesk is a large sale\nLamp is a small sale\nPen is a small sale\nDay one was 1970-01-01 00:00:00\n");
    let flow = Command::new(&bin).args(["flow", "NightlyClose"]).env("CLEAR_DATA", &shop_data).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&flow.stdout), "done    run total_sales: 416.4\ndone    run archive_small_sales: 1\nagent   email the summary to the owner\n");
    assert!(!std::fs::read_to_string(&shop_data).unwrap().contains("Pen"), "the removed row is still stored");

    // Built-in functions: files, text, sorting, arguments.
    let notes = dir.join("notes.txt");
    std::fs::write(&notes, "The cat sat.\nThe dog sat, the end.\n").unwrap();
    let (ok, out) = clear(&["run", &example("wordcount.clear"), "--out", &dir.join("wordcount").to_string_lossy(), "--", &notes.to_string_lossy()]);
    assert!(ok, "{out}");
    assert!(out.starts_with("cat: 1\ndog: 1\nend: 1\nsat: 2\nthe: 3\n5 different words in "), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
