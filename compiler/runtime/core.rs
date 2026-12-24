// Clear core runtime. Copied unchanged into every app the compiler generates.
// It holds what the core language needs at run time: text forms, tasks, channels, and "anything".

use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

// ---------- Text forms ----------

pub trait Show {
    fn show(&self) -> String;
}

impl Show for String {
    fn show(&self) -> String {
        self.clone()
    }
}
impl Show for i64 {
    fn show(&self) -> String {
        self.to_string()
    }
}
impl Show for f64 {
    fn show(&self) -> String {
        self.to_string()
    }
}
impl Show for bool {
    fn show(&self) -> String {
        self.to_string()
    }
}
impl Show for Value {
    fn show(&self) -> String {
        match self {
            Value::String(s) => s.clone(),
            Value::Null => "nothing".to_string(),
            other => other.to_string(),
        }
    }
}
impl<T: Show> Show for Vec<T> {
    fn show(&self) -> String {
        format!("[{}]", self.iter().map(Show::show).collect::<Vec<_>>().join(", "))
    }
}
impl<K: Show, V: Show> Show for BTreeMap<K, V> {
    fn show(&self) -> String {
        format!("{{{}}}", self.iter().map(|(k, v)| format!("{}: {}", k.show(), v.show())).collect::<Vec<_>>().join(", "))
    }
}
impl<T: Show> Show for Option<T> {
    fn show(&self) -> String {
        match self {
            Some(v) => v.show(),
            None => "nothing".to_string(),
        }
    }
}

pub fn show<T: Show>(v: &T) -> String {
    v.show()
}

// ---------- Lists, maps, text ----------

pub trait Len {
    fn length(&self) -> i64;
}
impl Len for String {
    fn length(&self) -> i64 {
        self.chars().count() as i64
    }
}
impl<T> Len for Vec<T> {
    fn length(&self) -> i64 {
        self.len() as i64
    }
}
impl<K, V> Len for BTreeMap<K, V> {
    fn length(&self) -> i64 {
        self.len() as i64
    }
}

/// A list position that does not exist gives nothing, never a crash.
pub fn at<T: Clone>(list: &[T], index: i64) -> Option<T> {
    usize::try_from(index).ok().and_then(|i| list.get(i)).cloned()
}

/// Replacing a list position that does not exist stops the program with a clear message.
pub fn set_at<T>(list: &mut Vec<T>, index: i64, value: T) {
    match usize::try_from(index).ok().filter(|i| *i < list.len()) {
        Some(i) => list[i] = value,
        None => stop(&format!("Cannot change position {index} of a list that has {} items.", list.len())),
    }
}

/// Whole-number division and remainder fail cleanly on zero.
pub fn divide(a: i64, b: i64) -> i64 {
    if b == 0 {
        stop("Cannot divide by zero.");
    }
    a.wrapping_div(b)
}

pub fn remainder(a: i64, b: i64) -> i64 {
    if b == 0 {
        stop("Cannot take the remainder of dividing by zero.");
    }
    a.wrapping_rem(b)
}

pub fn stop(message: &str) -> ! {
    eprintln!("Stopped: {message}");
    std::process::exit(1)
}

// ---------- Anything ----------

pub trait ToAny {
    fn to_any(&self) -> Value;
}
impl ToAny for String {
    fn to_any(&self) -> Value {
        Value::String(self.clone())
    }
}
impl ToAny for i64 {
    fn to_any(&self) -> Value {
        Value::from(*self)
    }
}
impl ToAny for f64 {
    fn to_any(&self) -> Value {
        Value::from(*self)
    }
}
impl ToAny for bool {
    fn to_any(&self) -> Value {
        Value::Bool(*self)
    }
}
impl ToAny for Value {
    fn to_any(&self) -> Value {
        self.clone()
    }
}
impl<T: ToAny> ToAny for Vec<T> {
    fn to_any(&self) -> Value {
        Value::Array(self.iter().map(ToAny::to_any).collect())
    }
}
impl<K: Show, V: ToAny> ToAny for BTreeMap<K, V> {
    fn to_any(&self) -> Value {
        Value::Object(self.iter().map(|(k, v)| (k.show(), v.to_any())).collect())
    }
}
impl<T: ToAny> ToAny for Option<T> {
    fn to_any(&self) -> Value {
        self.as_ref().map_or(Value::Null, ToAny::to_any)
    }
}

pub fn any_field(v: &Value, field: &str) -> Value {
    v.get(field).cloned().unwrap_or(Value::Null)
}

pub fn any_index(v: &Value, index: i64) -> Value {
    usize::try_from(index).ok().and_then(|i| v.get(i)).cloned().unwrap_or(Value::Null)
}

pub fn any_as_string(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

pub fn any_as_integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
}

pub fn any_as_float(v: &Value) -> Option<f64> {
    v.as_f64()
}

pub fn any_as_boolean(v: &Value) -> Option<bool> {
    v.as_bool()
}

/// Text that holds JSON becomes anything. Text that does not becomes nothing.
pub fn text_as_any(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_string()))
}

// ---------- Tasks ----------

/// A function running in the background. Waiting for it gives what the function gave.
pub struct Task<T>(Arc<Mutex<Option<std::thread::JoinHandle<T>>>>);

impl<T> Clone for Task<T> {
    fn clone(&self) -> Self {
        Task(Arc::clone(&self.0))
    }
}

impl<T: Send + 'static> Task<T> {
    pub fn start(work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
        Task(Arc::new(Mutex::new(Some(std::thread::spawn(work)))))
    }

    pub fn wait(&self) -> T {
        let handle = self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        match handle {
            Some(h) => h.join().unwrap_or_else(|_| stop("A background task stopped unexpectedly.")),
            None => stop("This task was already waited for. A task gives its result once."),
        }
    }
}

// ---------- Channels ----------

struct ChannelState<T> {
    queue: VecDeque<T>,
    closed: bool,
}

/// A queue that tasks use to hand values to each other. Any task may send, any task may receive.
pub struct Channel<T>(Arc<(Mutex<ChannelState<T>>, Condvar)>);

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Channel(Arc::clone(&self.0))
    }
}

impl<T> Channel<T> {
    pub fn new() -> Channel<T> {
        Channel(Arc::new((Mutex::new(ChannelState { queue: VecDeque::new(), closed: false }), Condvar::new())))
    }

    pub fn send(&self, value: T) {
        let (lock, ready) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            drop(state);
            stop("Cannot send to a channel that was closed.");
        }
        state.queue.push_back(value);
        ready.notify_one();
    }

    /// Waits for a value. Gives nothing once the channel is closed and empty.
    pub fn receive(&self) -> Option<T> {
        let (lock, ready) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(v) = state.queue.pop_front() {
                return Some(v);
            }
            if state.closed {
                return None;
            }
            state = ready.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    pub fn close(&self) {
        let (lock, ready) = &*self.0;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        ready.notify_all();
    }
}

impl ToAny for () {
    fn to_any(&self) -> Value {
        Value::Null
    }
}

// ---------- Built-in functions ----------

pub fn b_uppercase(text: String) -> String {
    text.to_uppercase()
}

pub fn b_lowercase(text: String) -> String {
    text.to_lowercase()
}

pub fn b_trim(text: String) -> String {
    text.trim().to_string()
}

/// Splitting by empty text gives the characters.
pub fn b_split(text: String, by: String) -> Vec<String> {
    if by.is_empty() {
        return text.chars().map(String::from).collect();
    }
    text.split(by.as_str()).map(String::from).collect()
}

pub fn b_join(items: Vec<String>, separator: String) -> String {
    items.join(&separator)
}

pub fn b_replace_text(text: String, find: String, put: String) -> String {
    if find.is_empty() {
        return text;
    }
    text.replace(&find, &put)
}

pub fn b_starts_with(text: String, prefix: String) -> bool {
    text.starts_with(&prefix)
}

pub fn b_ends_with(text: String, suffix: String) -> bool {
    text.ends_with(&suffix)
}

pub fn b_sort_strings(mut items: Vec<String>) -> Vec<String> {
    items.sort();
    items
}

pub fn b_sort_integers(mut items: Vec<i64>) -> Vec<i64> {
    items.sort();
    items
}

fn whole(number: f64, what: &str) -> i64 {
    if !number.is_finite() || number.abs() > 9.0e18 {
        stop(&format!("Cannot {what} {number} to a whole number."));
    }
    number as i64
}

pub fn b_round(number: f64) -> i64 {
    whole(number.round(), "round")
}

pub fn b_floor(number: f64) -> i64 {
    whole(number.floor(), "round")
}

pub fn b_square_root(number: f64) -> f64 {
    if number < 0.0 {
        stop("Cannot take the square root of a negative number.");
    }
    number.sqrt()
}

pub fn b_absolute(number: f64) -> f64 {
    number.abs()
}

pub fn b_read_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("Cannot read {path}: {e}"))
}

pub fn b_write_file(path: String, text: String) -> Result<(), String> {
    std::fs::write(&path, text).map_err(|e| format!("Cannot write {path}: {e}"))
}

/// What was typed after the program's name, without the "run" that starts it.
pub fn b_arguments() -> Vec<String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "run") {
        args.remove(0);
    }
    args
}

/// Shows a prompt and reads one line. Gives nothing when there is no more input.
pub fn b_ask(prompt: String) -> Option<String> {
    use std::io::Write;
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(n) if n > 0 => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        _ => None,
    }
}

/// Seconds since the start of 1970.
pub fn b_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn b_sleep(seconds: f64) {
    if seconds > 0.0 && seconds.is_finite() {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    }
}

/// Seconds since the start of 1970 as a date and time in UTC, such as 2026-12-24 18:30:05.
pub fn b_date_text(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Days to a calendar date, by Howard Hinnant's civil-from-days method.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

pub fn b_to_json(value: Value) -> String {
    value.to_string()
}
