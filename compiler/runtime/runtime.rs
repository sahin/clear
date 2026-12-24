// Clear runtime. This file is copied unchanged into every app the compiler generates.
// It serves the app's screens and chats over HTTP and its tools over MCP (stdio).
// Everything specific to one product lives in the generated main.rs.

use crate::{core, Store, CHATS, FLOWS, PRODUCT, SCREENS};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub type Filters = BTreeMap<String, String>;

// ---------- Values ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    S(String),
    N(f64),
    B(bool),
    None,
}

impl Cell {
    pub fn text(&self) -> String {
        match self {
            Cell::S(s) => s.clone(),
            Cell::N(n) => fmt_num(*n, ""),
            Cell::B(b) => b.to_string(),
            Cell::None => String::new(),
        }
    }
    pub fn json(&self) -> Value {
        match self {
            Cell::S(s) => json!(s),
            Cell::N(n) if n.fract() == 0.0 && n.abs() < 9e15 => json!(*n as i64),
            Cell::N(n) => json!(n),
            Cell::B(b) => json!(b),
            Cell::None => Value::Null,
        }
    }
}

pub trait Row {
    fn get(&self, field: &str) -> Cell;
}

pub fn cmp_cells(a: &Cell, b: &Cell) -> Ordering {
    match (a, b) {
        (Cell::N(x), Cell::N(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        _ => a.text().cmp(&b.text()),
    }
}

pub fn fmt_num(v: f64, format: &str) -> String {
    fn thousands(n: i64) -> String {
        let digits = n.abs().to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        if n < 0 { format!("-{out}") } else { out }
    }
    match format {
        "currency" => format!("${}", thousands(v.round() as i64)),
        "percent" => format!("{}{:.1}%", if v >= 0.0 { "+" } else { "" }, v * 100.0),
        _ if v.fract() == 0.0 => thousands(v as i64),
        _ => format!("{v:.1}"),
    }
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

pub fn agg(kind: &str, vals: Vec<f64>) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    match kind {
        "sum" => vals.iter().sum(),
        "average" => vals.iter().sum::<f64>() / vals.len() as f64,
        "min" => vals.iter().cloned().fold(f64::INFINITY, f64::min),
        _ => vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    }
}

/// Rows grouped by one field, in first-seen order.
pub fn group_by<'a, R: Row>(rows: &[&'a R], by: &str) -> Vec<(String, Vec<&'a R>)> {
    let mut out: Vec<(String, Vec<&'a R>)> = Vec::new();
    for r in rows {
        let key = r.get(by).text();
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(*r),
            None => out.push((key, vec![*r])),
        }
    }
    out
}

// ---------- Filters ----------

pub struct FilterDef {
    pub name: &'static str,
    pub text: bool,
    pub matches: &'static [&'static str],
    pub options: &'static [&'static str],
    pub default: &'static str,
}

/// Applies the screen's filter controls. A control is skipped for data that has no such field.
pub fn passes<R: Row>(r: &R, f: &Filters, defs: &[FilterDef]) -> bool {
    defs.iter().all(|d| {
        let v = f.get(d.name).map(String::as_str).unwrap_or(d.default);
        if v.is_empty() {
            return true;
        }
        if d.text {
            let needle = v.to_lowercase();
            d.matches.iter().any(|m| r.get(m).text().to_lowercase().contains(&needle))
        } else {
            match r.get(d.name) {
                Cell::None => true,
                c => c.text() == v,
            }
        }
    })
}

// ---------- Views ----------

pub enum View {
    Html { span: u8, html: String, data: Value },
    Bars { span: u8, title: &'static str, format: &'static str, items: Vec<(String, f64)> },
    Table { span: u8, columns: &'static [&'static str], rows: Vec<Vec<Cell>>, total: usize },
}

const FRAME: &str = "bg-white border border-gray-200 rounded-lg";

fn span_class(span: u8) -> &'static str {
    match span {
        2 => "sm:col-span-2",
        3 => "sm:col-span-3",
        4 => "sm:col-span-4",
        _ => "col-span-1",
    }
}

impl View {
    pub fn html(&self) -> String {
        match self {
            View::Html { span, html, .. } => format!("<div class=\"{} grid\">{html}</div>", span_class(*span)),
            View::Bars { span, title, format, items } => {
                let top = items.iter().map(|(_, v)| *v).fold(1.0, f64::max);
                let mut h = format!("<div class=\"{FRAME} {} p-6\">", span_class(*span));
                if !title.is_empty() {
                    h += &format!("<div class=\"text-sm font-medium text-gray-500 mb-4\">{}</div>", esc(title));
                }
                h += "<div class=\"flex flex-col gap-3\">";
                for (k, v) in items {
                    h += &format!(
                        "<div class=\"flex items-center gap-3 text-sm\"><div class=\"w-24 shrink-0 text-gray-700\">{}</div><div class=\"flex-1 h-5 rounded bg-gray-100\"><div class=\"h-5 rounded bg-blue-600\" style=\"width:{:.1}%\"></div></div><div class=\"w-20 shrink-0 text-right tabular-nums\">{}</div></div>",
                        esc(k), v / top * 100.0, esc(&fmt_num(*v, format))
                    );
                }
                if items.is_empty() {
                    h += "<div class=\"text-sm text-gray-500\">No rows match.</div>";
                }
                h + "</div></div>"
            }
            View::Table { span, columns, rows, total } => {
                let mut h = format!("<div class=\"{FRAME} {} overflow-x-auto\"><table class=\"w-full text-sm\"><thead><tr>", span_class(*span));
                for c in columns.iter() {
                    h += &format!("<th class=\"px-4 py-2.5 text-left text-xs font-medium uppercase tracking-wide text-gray-500 border-b border-gray-200\">{}</th>", esc(c));
                }
                h += "</tr></thead><tbody>";
                for r in rows {
                    h += "<tr class=\"border-b border-gray-100 last:border-0\">";
                    for c in r {
                        h += &format!("<td class=\"px-4 py-2.5 tabular-nums\">{}</td>", esc(&c.text()));
                    }
                    h += "</tr>";
                }
                if rows.is_empty() {
                    h += &format!("<tr><td class=\"px-4 py-6 text-gray-500\" colspan=\"{}\">No rows match.</td></tr>", columns.len());
                }
                h + &format!("</tbody></table><div class=\"px-4 py-2 text-xs text-gray-500 border-t border-gray-100\">{} of {total} rows</div></div>", rows.len())
            }
        }
    }

    pub fn json(&self) -> Value {
        match self {
            View::Html { data, .. } => data.clone(),
            View::Bars { title, items, .. } => json!({ "chart": title, "bars": items.iter().map(|(k, v)| json!({ "key": k, "value": v })).collect::<Vec<_>>() }),
            View::Table { columns, rows, total, .. } => json!({
                "total": total,
                "rows": rows.iter().map(|r| columns.iter().zip(r).map(|(c, v)| (c.to_string(), v.json())).collect::<serde_json::Map<_, _>>()).collect::<Vec<_>>(),
            }),
        }
    }
}

// ---------- Definitions the generated code fills in ----------

pub struct Product {
    pub slug: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub description: &'static str,
}

pub struct ScreenDef {
    pub name: &'static str,
    pub title: &'static str,
    pub columns: u8,
    pub filters: &'static [FilterDef],
    pub render: fn(&Store, &Filters) -> Vec<View>,
}

pub enum StepOut {
    Explain(String),
    Confirm(String),
    Did(String),
    Show(View),
    Undo(String),
    Generate(&'static [&'static str]),
    Agent(String),
    /// A function called by the chat failed. The intent stops here.
    Failed(String),
    /// The intent needs this value from the user before it can go on.
    Ask { name: &'static str, kind: &'static str, prompt: &'static str },
}

pub struct IntentDef {
    pub id: &'static str,
    pub title: &'static str,
    pub examples: &'static [&'static str],
    pub explain: &'static str,
    pub confirm: Option<&'static str>,
    /// What the intent needs from the user before it can run.
    pub asks: &'static [AskDef],
    pub changes: bool,
    pub run: fn(&mut Store, bool, &Value) -> Vec<StepOut>,
}

pub struct AskDef {
    pub name: &'static str,
    pub kind: &'static str,
    pub prompt: &'static str,
}

// An answer may arrive as a real value (from an agent) or as typed text (from the web page).

pub fn answer_string(answers: &Value, name: &str) -> Option<String> {
    answers[name].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn answer_integer(answers: &Value, name: &str) -> Option<i64> {
    answers[name].as_i64().or_else(|| answers[name].as_str()?.trim().parse().ok())
}

pub fn answer_float(answers: &Value, name: &str) -> Option<f64> {
    answers[name].as_f64().or_else(|| answers[name].as_str()?.trim().parse().ok())
}

pub fn answer_boolean(answers: &Value, name: &str) -> Option<bool> {
    answers[name].as_bool().or_else(|| match answers[name].as_str()?.trim().to_lowercase().as_str() {
        "yes" | "true" | "y" => Some(true),
        "no" | "false" | "n" => Some(false),
        _ => None,
    })
}

pub struct ChatDef {
    pub name: &'static str,
    pub greeting: &'static str,
    pub intents: &'static [IntentDef],
    pub otherwise: Option<IntentDef>,
}

/// A flow whose `run` lines are compiled. Lines the compiler could not turn into Rust are reported
/// back as steps for an agent to carry out.
pub struct FlowDef {
    pub name: &'static str,
    pub trigger: &'static str,
    pub changes: bool,
    pub run: fn(&mut Store) -> Vec<StepOut>,
}

pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub schema: Value,
    pub call: Box<dyn Fn(&mut App, &Value) -> Result<Value, String>>,
}

// ---------- App state ----------

pub struct App {
    pub store: Store,
    pub undo: Option<Store>,
    pub path: PathBuf,
}

impl App {
    pub fn open() -> App {
        let path = std::env::var("CLEAR_DATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(format!("{}.data.json", PRODUCT.slug)));
        let store = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| Store::from_json(&v).ok())
            .unwrap_or_else(Store::seed);
        App { store, undo: None, path }
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.store.to_json()) {
            let _ = std::fs::write(&self.path, text);
        }
    }

    /// Runs one chat intent. Data only changes when `confirmed` is true or the intent needs no confirmation.
    pub fn run_intent(&mut self, intent: &IntentDef, confirmed: bool, answers: &Value) -> Vec<StepOut> {
        // Undo and saving follow what actually changed, not what the intent might have done.
        let before = intent.changes.then(|| self.store.clone());
        let steps = (intent.run)(&mut self.store, confirmed, answers);
        if let Some(b) = before {
            if b != self.store {
                self.undo = Some(b);
                self.save();
            }
        }
        steps
    }

    pub fn run_flow(&mut self, flow: &FlowDef) -> Vec<StepOut> {
        let before = flow.changes.then(|| self.store.clone());
        let steps = (flow.run)(&mut self.store);
        if let Some(b) = before {
            if b != self.store {
                self.undo = Some(b);
                self.save();
            }
        }
        steps
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.take() {
            Some(s) => {
                self.store = s;
                self.save();
                true
            }
            None => false,
        }
    }
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Picks the intent whose examples share the most words with the message.
/// This is word overlap, not understanding. An agent using the MCP tools chooses by meaning.
pub fn match_intent<'a>(chat: &'a ChatDef, message: &str) -> Option<&'a IntentDef> {
    let said = words(message);
    let mut best: Option<(&IntentDef, f64)> = None;
    for intent in chat.intents {
        for phrase in intent.examples.iter().chain(std::iter::once(&intent.title)) {
            let w = words(phrase);
            let hits = w.iter().filter(|x| said.contains(x)).count() as f64;
            let score = hits / (w.len().max(said.len()).max(1) as f64);
            if best.map_or(true, |(_, s)| score > s) {
                best = Some((intent, score));
            }
        }
    }
    match best {
        Some((i, s)) if s >= 0.5 => Some(i),
        _ => chat.otherwise.as_ref(),
    }
}

fn steps_json(steps: &[StepOut], html: bool) -> Value {
    Value::Array(
        steps
            .iter()
            .map(|s| match s {
                StepOut::Explain(t) => json!({ "step": "explain", "text": t }),
                StepOut::Confirm(t) => json!({ "step": "confirm", "text": t, "note": "Nothing has changed. Call again with confirm set to true to proceed." }),
                StepOut::Did(t) => json!({ "step": "do", "text": t }),
                StepOut::Show(v) if html => json!({ "step": "show", "html": v.html() }),
                StepOut::Show(v) => json!({ "step": "show", "result": v.json() }),
                StepOut::Undo(t) => json!({ "step": "undo", "text": format!("This can be undone for {t}.") }),
                StepOut::Generate(allowed) => json!({ "step": "generate view", "text": "Compose a view for the user from the data tools, within these limits.", "limits": allowed }),
                StepOut::Failed(t) => json!({ "step": "failed", "text": t }),
                StepOut::Ask { name, kind, prompt } => json!({ "step": "ask", "name": name, "kind": kind, "text": prompt, "note": "Nothing has changed. Call again with this value." }),
                StepOut::Agent(t) => json!({ "step": "agent", "text": format!("Not compiled. The agent carries out: {t}") }),
            })
            .collect(),
    )
}

// ---------- Tools (shared by MCP) ----------

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

pub fn all_tools() -> Vec<ToolDef> {
    let mut tools = crate::data_tools();
    for screen in SCREENS {
        let mut props = serde_json::Map::new();
        for f in screen.filters {
            let mut p = json!({ "type": "string", "description": if f.text { format!("Text to search for in {}", f.matches.join(", ")) } else { format!("Only rows where {} is this value", f.name) } });
            if !f.options.is_empty() {
                p["enum"] = json!(f.options);
            }
            props.insert(f.name.to_string(), p);
        }
        tools.push(ToolDef {
            name: format!("view_{}", slug(screen.name)),
            description: format!("The \"{}\" screen: its numbers, charts and tables, with optional filters.", screen.title),
            schema: json!({ "type": "object", "properties": props }),
            call: Box::new(move |app, args| {
                let mut f = Filters::new();
                if let Some(obj) = args.as_object() {
                    for (k, v) in obj {
                        if let Some(s) = v.as_str() {
                            f.insert(k.clone(), s.to_string());
                        }
                    }
                }
                Ok(Value::Array((screen.render)(&app.store, &f).iter().map(View::json).collect()))
            }),
        });
    }
    for chat in CHATS {
        for intent in chat.intents {
            let mut desc = format!("{}: {}.", chat.name, intent.title);
            if !intent.explain.is_empty() {
                desc += &format!(" What it does: {}", intent.explain);
            }
            let mut props = serde_json::Map::new();
            for ask in intent.asks {
                let kind = match ask.kind {
                    "float" => "number",
                    other => other,
                };
                props.insert(ask.name.to_string(), json!({ "type": kind, "description": ask.prompt }));
            }
            if intent.confirm.is_some() {
                desc += " Changes data. The first call explains and asks; ask the user, then call again with confirm true.";
                props.insert("confirm".to_string(), json!({ "type": "boolean", "description": "True only after the user has said yes." }));
            }
            let required: Vec<&str> = intent.asks.iter().map(|a| a.name).collect();
            let schema = json!({ "type": "object", "properties": props, "required": required });
            tools.push(ToolDef {
                name: format!("{}_{}", slug(chat.name), slug(intent.title)),
                description: desc,
                schema,
                call: Box::new(move |app, args| Ok(steps_json(&app.run_intent(intent, args["confirm"].as_bool().unwrap_or(false), args), false))),
            });
        }
    }
    for flow in FLOWS {
        let mut description = format!("Runs the flow {}.", flow.name);
        if !flow.trigger.is_empty() {
            description += &format!(" It is meant to run on: {}. Nothing runs it on that trigger yet, so call it when it is due.", flow.trigger);
        }
        if flow.changes {
            description += " It changes stored data, so ask the user before calling it.";
        }
        description += " Steps marked \"agent\" in the result were not compiled: carry those out yourself.";
        tools.push(ToolDef {
            name: format!("flow_{}", slug(flow.name)),
            description,
            schema: json!({ "type": "object", "properties": {} }),
            call: Box::new(move |app, _| Ok(steps_json(&app.run_flow(flow), false))),
        });
    }
    tools.push(ToolDef {
        name: "undo_last_change".into(),
        description: "Reverses the most recent change made through a chat tool.".into(),
        schema: json!({ "type": "object", "properties": {} }),
        call: Box::new(|app, _| Ok(json!({ "undone": app.undo() }))),
    });
    tools
}

/// Generic listing for a data block: equality filters on any field, and a limit.
pub fn list_rows<R: Row>(rows: &[R], fields: &[&str], args: &Value) -> Value {
    let limit = args["limit"].as_u64().unwrap_or(50) as usize;
    let matching: Vec<&R> = rows
        .iter()
        .filter(|r| {
            fields.iter().all(|f| match &args[*f] {
                Value::Null => true,
                Value::String(s) => r.get(f).text() == *s,
                v => r.get(f).json() == *v,
            })
        })
        .collect();
    json!({
        "total": matching.len(),
        "rows": matching.iter().take(limit).map(|r| fields.iter().map(|f| (f.to_string(), r.get(f).json())).collect::<serde_json::Map<_, _>>()).collect::<Vec<_>>(),
    })
}

// ---------- MCP over stdio ----------

pub fn mcp() {
    let mut app = App::open();
    let tools = all_tools();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let id = msg.get("id").cloned();
        let method = msg["method"].as_str().unwrap_or("");
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": PRODUCT.slug, "title": PRODUCT.name, "version": PRODUCT.version },
                "instructions": PRODUCT.description,
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.schema })).collect::<Vec<_>>() })),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                match tools.iter().find(|t| t.name == name) {
                    None => Err((-32602, format!("Unknown tool: {name}"))),
                    Some(t) => {
                        let outcome = (t.call)(&mut app, &msg["params"]["arguments"]);
                        let (text, is_error) = match outcome {
                            Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                            Err(e) => (e, true),
                        };
                        Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
                    }
                }
            }
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        // Notifications carry no id and get no reply.
        let Some(id) = id else { continue };
        let reply = match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        };
        let _ = writeln!(out, "{reply}");
        let _ = out.flush();
    }
}

// ---------- HTTP ----------

const CSS: &str = include_str!("../assets/app.css");

fn unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(b) => {
                    out.push(b);
                    i += 2;
                }
                None => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query(q: &str) -> Filters {
    q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (unescape(k), unescape(v))).collect()
}

fn page(active: &str, body: &str) -> String {
    let mut nav = String::new();
    for s in SCREENS {
        let on = active == s.name;
        nav += &format!("<a href=\"/screen/{0}\" class=\"rounded-lg px-3 py-1.5 text-sm {1}\">{2}</a>", s.name, if on { "bg-white border border-gray-200 text-blue-600 font-medium" } else { "text-gray-600" }, esc(s.title));
    }
    for c in CHATS {
        let on = active == c.name;
        nav += &format!("<a href=\"/chat/{0}\" class=\"rounded-lg px-3 py-1.5 text-sm {1}\">{0} chat</a>", c.name, if on { "bg-white border border-gray-200 text-blue-600 font-medium" } else { "text-gray-600" });
    }
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{0}</title><style>{CSS}</style></head>\
        <body class=\"bg-gray-50 font-sans text-gray-900 antialiased\"><header class=\"border-b border-gray-200 bg-white\"><div class=\"mx-auto flex max-w-5xl flex-wrap items-center gap-3 px-5 py-3\">\
        <span class=\"font-semibold\">{0}</span><span class=\"font-mono text-xs text-gray-500\">v{1}</span><nav class=\"ml-auto flex flex-wrap gap-1 rounded-xl bg-gray-100 p-1\">{nav}</nav></div></header>\
        <main class=\"mx-auto max-w-5xl px-5 py-8\">{body}</main>\
        <footer class=\"mx-auto max-w-5xl px-5 py-6 text-xs text-gray-500\">Compiled from a .clear file. Run this binary with <code class=\"font-mono\">mcp</code> to use it as an MCP server.</footer></body></html>",
        esc(PRODUCT.name), esc(PRODUCT.version)
    )
}

fn screen_page(screen: &ScreenDef, store: &Store, f: &Filters) -> String {
    let mut body = format!("<h1 class=\"text-2xl font-semibold mb-4\">{}</h1>", esc(screen.title));
    if !screen.filters.is_empty() {
        body += "<form method=\"get\" class=\"flex flex-wrap gap-2 mb-4\">";
        for d in screen.filters {
            let v = f.get(d.name).map(String::as_str).unwrap_or(d.default);
            if d.text {
                body += &format!("<input type=\"search\" name=\"{0}\" value=\"{1}\" placeholder=\"Search {2}\" aria-label=\"{0}\" class=\"h-9 rounded-lg border border-gray-300 bg-white px-3 text-sm\">", d.name, esc(v), esc(&d.matches.join(", ")));
            } else {
                body += &format!("<select name=\"{0}\" aria-label=\"{0}\" onchange=\"this.form.submit()\" class=\"h-9 rounded-lg border border-gray-300 bg-white px-2 text-sm\"><option value=\"\">All {0}</option>", d.name);
                for o in d.options {
                    body += &format!("<option{}>{}</option>", if *o == v { " selected" } else { "" }, esc(o));
                }
                body += "</select>";
            }
        }
        body += "<button class=\"h-9 rounded-lg bg-gray-900 px-4 text-sm font-medium text-white\">Apply</button></form>";
    }
    let grid = match screen.columns {
        2 => "grid-cols-1 sm:grid-cols-2",
        3 => "grid-cols-1 sm:grid-cols-3",
        4 => "grid-cols-1 sm:grid-cols-4",
        _ => "grid-cols-1",
    };
    body += &format!("<div class=\"grid {grid} gap-4\">");
    for v in (screen.render)(store, f) {
        body += &v.html();
    }
    page(screen.name, &(body + "</div>"))
}

const CHAT_JS: &str = r#"
const log = document.getElementById('log'), form = document.getElementById('f');
const esc = (s) => { const d = document.createElement('div'); d.textContent = s; return d.innerHTML; };
function say(kind, html, tag) {
  const b = document.createElement('div');
  b.className = kind === 'user' ? 'self-end max-w-[85%] rounded-2xl rounded-br-sm bg-gray-900 px-3.5 py-2 text-sm text-white'
    : kind === 'note' ? 'self-center text-xs text-gray-500'
    : 'self-start max-w-full rounded-2xl rounded-bl-sm border border-gray-200 bg-white px-3.5 py-2 text-sm';
  b.innerHTML = (tag ? '<div class="mb-1 text-[11px] font-medium uppercase tracking-wide text-blue-600">' + tag + '</div>' : '') + html;
  log.append(b); log.scrollTop = log.scrollHeight; return b;
}
async function post(url, body) { return (await fetch(url, { method: 'POST', body: JSON.stringify(body) })).json(); }
async function send(message, intent, confirmed, answers) {
  answers = answers || {};
  if (!intent) say('user', esc(message));
  const r = await post(location.pathname + '/say', { message, intent, confirmed, answers });
  if (!r.intent) return say('bot', 'I cannot help with that. Try one of the suggestions.');
  for (const s of r.steps) {
    if (s.step === 'explain') { if (!confirmed) say('bot', esc(s.text), 'explain'); }
    else if (s.step === 'ask') {
      const b = say('bot', esc(s.text) + '<form class="mt-2 flex gap-2"><input name="a" autocomplete="off" aria-label="' + esc(s.name) + '" class="h-8 min-w-0 flex-1 rounded-lg border border-gray-300 bg-white px-2 text-sm"><button class="rounded-lg bg-blue-600 px-3 py-1 text-xs font-medium text-white cursor-pointer">OK</button></form>', 'ask');
      const f = b.querySelector('form');
      f.a.focus();
      f.onsubmit = (e) => {
        e.preventDefault();
        const v = f.a.value.trim();
        if (!v) return;
        f.a.disabled = true; f.querySelector('button').disabled = true;
        say('user', esc(v));
        send(message, r.intent, false, Object.assign({}, answers, { [s.name]: v }));
      };
    }
    else if (s.step === 'confirm') {
      const b = say('bot', esc(s.text) + '<div class="mt-2 flex gap-2"><button class="rounded-lg bg-blue-600 px-3 py-1 text-xs font-medium text-white cursor-pointer">Yes</button><button class="rounded-lg border border-gray-300 px-3 py-1 text-xs font-medium cursor-pointer">No</button></div>', 'confirm');
      const [yes, no] = b.querySelectorAll('button');
      const done = () => { yes.disabled = no.disabled = true; };
      yes.onclick = () => { done(); say('user', 'Yes'); send(message, r.intent, true, answers); };
      no.onclick = () => { done(); say('user', 'No'); say('note', 'Nothing was changed.'); };
    }
    else if (s.step === 'do') say('note', 'do · ' + esc(s.text));
    else if (s.step === 'show') say('bot', '<div class="grid grid-cols-1 gap-3 min-w-0">' + s.html + '</div>', 'show');
    else if (s.step === 'undo') {
      const b = say('bot', esc(s.text) + ' <button class="ml-1 underline text-blue-600 cursor-pointer">Undo</button>');
      b.querySelector('button').onclick = async (e) => { e.target.disabled = true; const u = await post('/undo', {}); say('note', u.undone ? 'Undone. The data is as it was.' : 'There was nothing to undo.'); };
    }
    else say('bot', esc(s.text) + (s.limits ? '<div class="mt-2 rounded-lg bg-gray-50 p-2 font-mono text-xs text-gray-600">' + s.limits.map(esc).join('<br>') + '</div>' : ''), s.step);
  }
}
document.querySelectorAll('[data-chip]').forEach((c) => c.onclick = () => send(c.textContent));
form.onsubmit = (e) => { e.preventDefault(); const q = form.q.value.trim(); if (q) { form.q.value = ''; send(q); } };
"#;

fn chat_page(chat: &ChatDef) -> String {
    let mut chips = String::new();
    for e in chat.intents.iter().flat_map(|i| i.examples.iter()) {
        chips += &format!("<button type=\"button\" data-chip class=\"rounded-full border border-gray-300 bg-white px-3 py-1 text-xs cursor-pointer\">{}</button>", esc(e));
    }
    let body = format!(
        "<h1 class=\"text-2xl font-semibold mb-4\">{0}</h1><div class=\"rounded-xl border border-gray-200 bg-gray-50\">\
        <div id=\"log\" class=\"flex flex-col gap-3 p-4 max-h-[30rem] overflow-y-auto\" aria-live=\"polite\"><div class=\"self-start rounded-2xl rounded-bl-sm border border-gray-200 bg-white px-3.5 py-2 text-sm\">{1}</div></div>\
        <div class=\"border-t border-gray-200 p-3\"><div class=\"flex flex-wrap gap-2 mb-2\">{chips}</div>\
        <form id=\"f\" class=\"flex gap-2\"><input name=\"q\" autocomplete=\"off\" placeholder=\"Say what you want\" aria-label=\"Message\" class=\"h-9 flex-1 min-w-0 rounded-lg border border-gray-300 bg-white px-3 text-sm\">\
        <button class=\"h-9 rounded-lg bg-gray-900 px-4 text-sm font-medium text-white cursor-pointer\">Send</button></form></div></div><script>{CHAT_JS}</script>",
        esc(chat.name), esc(chat.greeting)
    );
    page(chat.name, &body)
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

fn handle(mut stream: TcpStream, app: &Mutex<App>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; length.min(1 << 20)];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let seg: Vec<&str> = path.trim_matches('/').split('/').collect();
    let mut app = app.lock().unwrap_or_else(|e| e.into_inner());

    match (method, seg.as_slice()) {
        ("GET", [""]) => {
            let to = SCREENS.first().map(|s| format!("/screen/{}", s.name)).or_else(|| CHATS.first().map(|c| format!("/chat/{}", c.name)));
            match to {
                Some(to) => {
                    let _ = write!(stream, "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
                None => respond(&mut stream, "200 OK", "text/html", &page("", "<p class=\"text-gray-600\">This product has no screen or chat. Run it with <code class=\"font-mono\">mcp</code> to use its tools.</p>")),
            }
        }
        ("GET", ["screen", name]) => match SCREENS.iter().find(|s| s.name == *name) {
            Some(s) => respond(&mut stream, "200 OK", "text/html", &screen_page(s, &app.store, &query(q))),
            None => respond(&mut stream, "404 Not Found", "text/plain", "No such screen"),
        },
        ("GET", ["chat", name]) => match CHATS.iter().find(|c| c.name == *name) {
            Some(c) => respond(&mut stream, "200 OK", "text/html", &chat_page(c)),
            None => respond(&mut stream, "404 Not Found", "text/plain", "No such chat"),
        },
        ("POST", ["chat", name, "say"]) => {
            let msg: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let reply = CHATS.iter().find(|c| c.name == *name).and_then(|chat| {
                let intent = match msg["intent"].as_str() {
                    Some(id) => chat.intents.iter().chain(chat.otherwise.iter()).find(|i| i.id == id),
                    None => match_intent(chat, msg["message"].as_str().unwrap_or("")),
                }?;
                let steps = app.run_intent(intent, msg["confirmed"].as_bool().unwrap_or(false), &msg["answers"]);
                Some(json!({ "intent": intent.id, "steps": steps_json(&steps, true) }))
            });
            respond(&mut stream, "200 OK", "application/json", &reply.unwrap_or(json!({ "intent": null })).to_string());
        }
        ("POST", ["undo"]) => {
            let undone = app.undo();
            respond(&mut stream, "200 OK", "application/json", &json!({ "undone": undone }).to_string());
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", "Not found"),
    }
}

pub fn serve(port: u16) {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Cannot listen on port {port}: {e}");
            std::process::exit(1);
        }
    };
    println!("{} is running at http://127.0.0.1:{port}", PRODUCT.name);
    let app = Arc::new(Mutex::new(App::open()));
    for stream in listener.incoming().flatten() {
        let app = Arc::clone(&app);
        std::thread::spawn(move || handle(stream, &app));
    }
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => mcp(),
        Some("flow") => {
            let wanted = args.get(1).map(String::as_str).unwrap_or("");
            let Some(flow) = FLOWS.iter().find(|f| f.name == wanted) else {
                eprintln!("No flow named \"{wanted}\". Flows that can run: {}", FLOWS.iter().map(|f| f.name).collect::<Vec<_>>().join(", "));
                std::process::exit(2);
            };
            let mut app = App::open();
            let mut failed = false;
            for step in app.run_flow(flow) {
                match step {
                    StepOut::Did(t) => println!("done    {t}"),
                    StepOut::Agent(t) => println!("agent   {t}"),
                    StepOut::Failed(t) => {
                        println!("failed  {t}");
                        failed = true;
                    }
                    _ => {}
                }
            }
            std::process::exit(i32::from(failed));
        }
        Some("run") => match crate::clear_main() {
            Some(code) => std::process::exit(code),
            None => {
                eprintln!("This product has no \"function main\" to run.");
                std::process::exit(2);
            }
        },
        // A file that is only a program runs its main function.
        None if SCREENS.is_empty() && CHATS.is_empty() && crate::HAS_MAIN => std::process::exit(crate::clear_main().unwrap_or(0)),
        Some("serve") | None => {
            let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).and_then(|p| p.parse().ok()).unwrap_or(4100);
            serve(port)
        }
        Some(other) => {
            eprintln!("Unknown command \"{other}\". Use: run, serve [--port N], mcp or flow <Name>");
            std::process::exit(2);
        }
    }
}
