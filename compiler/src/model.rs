//! The tree to a checked model. Every error a file can have is found here, before any Rust is written.

use crate::parse::{err, nearest, split_commas, unquote, Diag, Node};
use std::collections::BTreeMap;

pub const KEYWORDS: &[&str] = &[
    "product", "data", "screen", "flow", "rule", "example", "agent", "skill", "api", "event", "config", "deploy", "chat", "component", "function", "choice",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl Lit {
    pub fn parse(s: &str) -> Option<Lit> {
        let s = s.trim();
        if let Some(q) = unquote(s) {
            return Some(Lit::Str(q));
        }
        match s {
            "true" => Some(Lit::Bool(true)),
            "false" => Some(Lit::Bool(false)),
            _ => s.parse::<f64>().ok().map(Lit::Num),
        }
    }
    pub fn show(&self) -> String {
        match self {
            Lit::Str(s) => s.clone(),
            Lit::Num(n) => n.to_string(),
            Lit::Bool(b) => b.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Str,
    Int,
    Float,
    Bool,
    Enum(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    pub required: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<Lit>,
}

#[derive(Clone, Debug)]
pub struct Data {
    pub name: String,
    pub fields: Vec<Field>,
    pub rows: Vec<(usize, Vec<(String, Lit)>)>,
}

impl Data {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

#[derive(Clone, Debug)]
pub struct Cond {
    pub field: String,
    pub op: String,
    pub value: Lit,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub name: String,
    pub numeric: bool,
    pub optional: bool,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub classes: String,
    pub when: Option<Cond>,
}

#[derive(Clone, Debug)]
pub enum Bind {
    None,
    Literal(String),
    Input(String),
}

#[derive(Clone, Debug)]
pub struct Elem {
    pub kind: String,
    pub bind: Bind,
    pub format: String,
    pub styles: Vec<Style>,
    pub children: Vec<Elem>,
}

#[derive(Clone, Debug)]
pub struct Component {
    pub name: String,
    pub inputs: Vec<Input>,
    pub looks: Vec<Style>,
    pub contains: Vec<Elem>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Literal(String),
    /// A call to a function of the core language.
    Call(crate::lang::Expr),
    Count(String),
    Agg { kind: String, data: String, field: String, by: Option<String> },
    Rows(String),
}

#[derive(Clone, Debug)]
pub enum ViewKind {
    Table,
    Bars,
    Component(String),
}

#[derive(Clone, Debug)]
pub struct Show {
    pub expr: Expr,
    pub view: ViewKind,
    pub conds: Vec<Cond>,
    pub span: u8,
    pub columns: Vec<String>,
    pub sort: Option<(String, bool)>,
    pub limit: Option<usize>,
    pub format: String,
    pub props: BTreeMap<String, Lit>,
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub name: String,
    pub text: bool,
    pub options: Vec<String>,
    pub matches: Vec<String>,
    pub default: String,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub title: String,
    pub columns: u8,
    pub filters: Vec<Filter>,
    pub shows: Vec<Show>,
}

#[derive(Clone, Debug)]
pub enum Step {
    /// The text as written, and as an expression when it has {placeholders}.
    Explain(String, Option<crate::lang::Expr>),
    Confirm(String, Option<crate::lang::Expr>),
    /// `ask amount (integer) "How many?"`: a value the user supplies.
    Ask { name: String, ty: crate::lang::Ty, prompt: String },
    DoSet { data: String, field: String, value: Lit, cond: Cond },
    DoOther(String),
    /// `do run <function> with ...`
    DoCall(crate::lang::Expr),
    Show(Show),
    Generate(Vec<String>),
    Undo(String),
}

#[derive(Clone, Debug)]
pub struct Intent {
    pub title: String,
    pub examples: Vec<String>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub name: String,
    pub greeting: String,
    pub agent: Option<String>,
    pub intents: Vec<Intent>,
    pub otherwise: Option<Intent>,
}

#[derive(Clone, Debug)]
pub struct Agent {
    pub name: String,
    pub role: String,
    pub personality: String,
    pub knowledge: String,
    pub behaviour: String,
}

/// A block the compiler does not turn into Rust. Its English is handed to the agent definitions.
/// A flow with at least one `run <function>` line. Those lines are compiled; the others go to the agent.
#[derive(Clone, Debug)]
pub struct Flow {
    pub name: String,
    pub trigger: String,
    /// Each line is a call to run, or English left to the agent.
    pub lines: Vec<(String, Option<crate::lang::Expr>)>,
}

#[derive(Clone, Debug)]
pub struct Prose {
    pub keyword: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub ident: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub data: Vec<Data>,
    pub components: Vec<Component>,
    pub screens: Vec<Screen>,
    pub chats: Vec<Chat>,
    pub agents: Vec<Agent>,
    pub prose: Vec<Prose>,
    pub render: Vec<String>,
    pub flows: Vec<Flow>,
    pub labels: crate::lang::Labels,
    pub functions: Vec<crate::lang::Function>,
    pub choices: Vec<crate::lang::Choice>,
}

impl Model {
    pub fn data(&self, name: &str) -> Option<&Data> {
        self.data.iter().find(|d| d.name == name)
    }
    pub fn component(&self, name: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.name == name)
    }
}

pub struct Vocab {
    pub styles: BTreeMap<String, String>,
    pub variants: BTreeMap<String, String>,
}

impl Vocab {
    pub fn load() -> Vocab {
        let mut v = Vocab { styles: BTreeMap::new(), variants: BTreeMap::new() };
        for line in include_str!("../../spec/style-vocabulary.tsv").lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["style", phrase, classes] => drop(v.styles.insert(phrase.to_string(), classes.to_string())),
                ["variant", phrase, prefix] => drop(v.variants.insert(phrase.to_string(), prefix.to_string())),
                _ => {}
            }
        }
        v
    }
}

fn outline(node: &Node, depth: usize, out: &mut String) {
    out.push_str(&"    ".repeat(depth));
    out.push_str(&node.text);
    out.push('\n');
    for c in &node.children {
        outline(c, depth + 1, out);
    }
}

fn words(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((s, ""))
}

fn quoted_after(text: &str, key: &str) -> Option<String> {
    text.strip_prefix(key).and_then(unquote)
}

/// `status is not "churned"`, `mrr >= 1000`, `name contains "co"`
fn cond(text: &str, line: usize, diags: &mut Vec<Diag>) -> Option<Cond> {
    for op in [" is not ", " is ", " contains ", " >= ", " <= ", " > ", " < "] {
        if let Some((field, value)) = text.split_once(op) {
            let field = field.trim().rsplit('.').next().unwrap_or("").to_string();
            return match Lit::parse(value) {
                Some(value) if !field.is_empty() && !field.contains(' ') => Some(Cond { field, op: op.trim().to_string(), value }),
                Some(_) => {
                    err(diags, line, format!("Cannot read the condition \"{text}\"."));
                    None
                }
                None => {
                    err(diags, line, format!("\"{}\" is not a value. Put text in double quotes.", value.trim()));
                    None
                }
            };
        }
    }
    err(diags, line, format!("Cannot read the condition \"{text}\". Use is, is not, contains, >, >=, <, <=."));
    None
}

/// Checks a condition against a data block: the field exists and the value fits its type.
fn check_cond(c: &Cond, data: &Data, line: usize, diags: &mut Vec<Diag>) {
    let Some(f) = data.field(&c.field) else {
        let names: Vec<String> = data.fields.iter().map(|f| f.name.clone()).collect();
        return err(diags, line, format!("{} has no field \"{}\".{}", data.name, c.field, nearest(&c.field, &names)));
    };
    let ok = match (&f.ty, &c.value) {
        (Ty::Str, Lit::Str(_)) => matches!(c.op.as_str(), "is" | "is not" | "contains"),
        (Ty::Int | Ty::Float, Lit::Num(_)) => c.op != "contains",
        (Ty::Bool, Lit::Bool(_)) => matches!(c.op.as_str(), "is" | "is not"),
        (Ty::Enum(options), Lit::Str(s)) => {
            if !options.contains(s) {
                return err(diags, line, format!("\"{s}\" is not an option of {}.{}. Options: {}.{}", data.name, f.name, options.join(", "), nearest(s, options)));
            }
            matches!(c.op.as_str(), "is" | "is not")
        }
        _ => false,
    };
    if !ok {
        err(diags, line, format!("\"{} {} {}\" does not fit the type of {}.{}.", c.field, c.op, c.value.show(), data.name, f.name));
    }
}

fn data_block(name: &str, node: &Node, diags: &mut Vec<Diag>) -> Data {
    let mut d = Data { name: name.to_string(), fields: Vec::new(), rows: Vec::new() };
    for n in &node.children {
        let (head, rest) = words(&n.text);
        if head == "field" {
            let mut f = Field { name: rest.to_string(), ty: Ty::Str, required: false, min: None, max: None, default: None };
            let mut options = Vec::new();
            let mut is_enum = false;
            for p in &n.children {
                let (k, v) = words(&p.text);
                match k {
                    "type" => match v {
                        "integer" => f.ty = Ty::Int,
                        "float" => f.ty = Ty::Float,
                        "boolean" => f.ty = Ty::Bool,
                        "enum" => is_enum = true,
                        _ => f.ty = Ty::Str, // string, email, url, uuid, timestamp, reference, list: kept as text
                    },
                    "options" => options = split_commas(v.trim_start_matches('[').trim_end_matches(']')).iter().filter_map(|o| unquote(o)).collect(),
                    "required" => f.required = v == "true",
                    "min" => f.min = v.parse().ok(),
                    "max" => f.max = v.parse().ok(),
                    "default" => f.default = Lit::parse(v),
                    _ => {} // primary, unique, format: accepted, not enforced yet
                }
            }
            if is_enum {
                if options.is_empty() {
                    err(diags, n.line, format!("Field \"{}\" is an enum and needs options.", f.name));
                }
                f.ty = Ty::Enum(options);
            }
            d.fields.push(f);
        } else if head == "row" {
            let mut values = Vec::new();
            for part in split_commas(rest) {
                let (k, v) = words(&part);
                match Lit::parse(v) {
                    Some(l) => values.push((k.to_string(), l)),
                    None => err(diags, n.line, format!("Cannot read \"{part}\" in a row. Write: row name \"Acme\", seats 12")),
                }
            }
            d.rows.push((n.line, values));
        } else {
            err(diags, n.line, format!("\"{head}\" does not belong in a data block. Use field or row."));
        }
    }
    // Rows are checked against the fields.
    for (line, values) in &d.rows {
        for (k, v) in values {
            match d.field(k) {
                None => err(diags, *line, format!("{} has no field \"{k}\".", d.name)),
                Some(f) => check_value(f, v, &d.name, *line, diags),
            }
        }
        for f in &d.fields {
            if f.required && f.default.is_none() && !values.iter().any(|(k, _)| *k == f.name) {
                err(diags, *line, format!("This row needs \"{}\", which is required.", f.name));
            }
        }
    }
    d
}

pub fn check_value(f: &Field, v: &Lit, data: &str, line: usize, diags: &mut Vec<Diag>) {
    let ok = match (&f.ty, v) {
        (Ty::Str, Lit::Str(_)) | (Ty::Float, Lit::Num(_)) | (Ty::Bool, Lit::Bool(_)) => true,
        (Ty::Int, Lit::Num(n)) => n.fract() == 0.0,
        (Ty::Enum(o), Lit::Str(s)) => {
            if !o.contains(s) {
                return err(diags, line, format!("\"{s}\" is not an option of {data}.{}. Options: {}.{}", f.name, o.join(", "), nearest(s, o)));
            }
            true
        }
        _ => false,
    };
    if !ok {
        return err(diags, line, format!("{} is the wrong kind of value for {data}.{}.", v.show(), f.name));
    }
    if let Lit::Num(n) = v {
        if f.min.is_some_and(|m| *n < m) || f.max.is_some_and(|m| *n > m) {
            err(diags, line, format!("{n} is outside the allowed range of {data}.{}.", f.name));
        }
    }
}

fn style_line(node: &Node, prefix: &str, vocab: &Vocab, diags: &mut Vec<Diag>) -> Vec<Style> {
    let mut out = Vec::new();
    for phrase in split_commas(&node.text) {
        let (phrase, when) = match phrase.split_once(" when ") {
            Some((p, c)) => (p.trim().to_string(), cond(c, node.line, diags)),
            None => (phrase, None),
        };
        if phrase.starts_with("classes ") {
            err(diags, node.line, "\"classes\" needs a Tailwind build, which a compiled app does not have. Use vocabulary phrases.");
            continue;
        }
        match vocab.styles.get(&phrase) {
            Some(classes) => out.push(Style { classes: classes.split(' ').map(|c| format!("{prefix}{c}")).collect::<Vec<_>>().join(" "), when }),
            None => {
                let known: Vec<String> = vocab.styles.keys().cloned().collect();
                err(diags, node.line, format!("\"{phrase}\" is not in the style vocabulary.{}", nearest(&phrase, &known)));
            }
        }
    }
    out
}

const ELEMENTS: &[&str] = &["text", "heading", "badge", "button", "row", "stack"];

fn element(node: &Node, comp: &Component, vocab: &Vocab, diags: &mut Vec<Diag>) -> Option<Elem> {
    let (kind, rest) = words(&node.text);
    let mut e = Elem { kind: kind.to_string(), bind: Bind::None, format: String::new(), styles: Vec::new(), children: Vec::new() };
    if !matches!(kind, "row" | "stack") {
        e.bind = match unquote(rest) {
            Some(text) => Bind::Literal(text),
            None if comp.inputs.iter().any(|i| i.name == rest) => Bind::Input(rest.to_string()),
            None => {
                let names: Vec<String> = comp.inputs.iter().map(|i| i.name.clone()).collect();
                err(diags, node.line, format!("\"{rest}\" is not an input of {}.{}", comp.name, nearest(rest, &names)));
                return None;
            }
        };
    }
    for c in &node.children {
        let (head, tail) = words(&c.text);
        if head == "format" {
            e.format = tail.to_string();
        } else if ELEMENTS.contains(&head) {
            e.children.extend(element(c, comp, vocab, diags));
        } else {
            e.styles.extend(style_line(c, "", vocab, diags));
        }
    }
    for s in &e.styles {
        if let Some(c) = &s.when {
            if !comp.inputs.iter().any(|i| i.name == c.field) {
                err(diags, node.line, format!("The condition uses \"{}\", which is not an input of {}.", c.field, comp.name));
            }
        }
    }
    Some(e)
}

fn component_block(name: &str, node: &Node, vocab: &Vocab, diags: &mut Vec<Diag>) -> Component {
    let mut c = Component { name: name.to_string(), inputs: Vec::new(), looks: Vec::new(), contains: Vec::new() };
    for n in &node.children {
        if let Some(rest) = n.text.strip_prefix("input ") {
            let (iname, ty) = rest.split_once('(').map(|(a, b)| (a.trim(), b.trim_end_matches(')'))).unwrap_or((rest, "string"));
            c.inputs.push(Input { name: iname.to_string(), numeric: ty.contains("float") || ty.contains("integer"), optional: ty.contains("optional") });
        }
    }
    for n in &node.children {
        if n.text.starts_with("input ") {
        } else if n.text == "looks" {
            for l in &n.children {
                c.looks.extend(style_line(l, "", vocab, diags));
            }
        } else if n.text == "contains" {
            for e in &n.children {
                let parsed = element(e, &c, vocab, diags);
                c.contains.extend(parsed);
            }
        } else if let Some(prefix) = vocab.variants.get(&n.text) {
            for l in &n.children {
                c.looks.extend(style_line(l, prefix, vocab, diags));
            }
        } else {
            err(diags, n.line, format!("\"{}\" does not belong in a component. Use input, looks, contains, or a condition such as \"on phone\".", words(&n.text).0));
        }
    }
    c
}

fn show(node: &Node, m: &Model, locals: &[(String, crate::lang::Ty)], diags: &mut Vec<Diag>) -> Option<Show> {
    let body = node.text.strip_prefix("show ")?;
    let Some((expr_text, view_text)) = body.rsplit_once(" as ") else {
        err(diags, node.line, "A show line reads: show <what> as <view>.");
        return None;
    };
    let mut s = Show {
        expr: Expr::Literal(String::new()),
        view: ViewKind::Table,
        conds: Vec::new(),
        span: 1,
        columns: Vec::new(),
        sort: None,
        limit: None,
        format: String::new(),
        props: BTreeMap::new(),
    };
    let t: Vec<&str> = expr_text.split_whitespace().collect();
    s.expr = match (unquote(expr_text), t.as_slice()) {
        (Some(text), _) => Expr::Literal(text),
        (_, [name, ..]) if m.functions.iter().any(|f| f.name == *name) => {
            let mut call = crate::lang::expression(expr_text, node.line, &m.labels, diags);
            crate::types::check_standalone(m, &mut call, locals, diags);
            for f in crate::types::called(m, &call) {
                if f.can_fail {
                    err(diags, node.line, format!("\"{}\" can fail, so it cannot be shown directly. Show a function that cannot fail.", f.name));
                }
                if f.changes_store {
                    err(diags, node.line, format!("\"{}\" changes stored data. Showing something must not change anything.", f.name));
                }
            }
            if !matches!(call.ty, crate::lang::Ty::Str | crate::lang::Ty::Int | crate::lang::Ty::Float | crate::lang::Ty::Unknown) {
                err(diags, node.line, format!("A function shown here must give a string, an integer or a float. This gives {}.", call.ty.name()));
            }
            Expr::Call(call)
        }
        (_, ["count", "of", d]) => Expr::Count(d.to_string()),
        (_, [kind @ ("sum" | "average" | "min" | "max"), "of", path]) | (_, [kind @ ("sum" | "average" | "min" | "max"), "of", path, "by", _]) => {
            let Some((d, f)) = path.split_once('.') else {
                err(diags, node.line, format!("\"{path}\" should name a field, for example Customer.mrr."));
                return None;
            };
            Expr::Agg { kind: kind.to_string(), data: d.to_string(), field: f.to_string(), by: t.get(4).map(|b| b.to_string()) }
        }
        (_, [d]) => Expr::Rows(d.to_string()),
        _ => {
            err(diags, node.line, format!("Cannot read \"{expr_text}\". Try \"count of Customer\" or \"sum of Customer.mrr by plan\"."));
            return None;
        }
    };
    s.view = match view_text.trim() {
        "table" => ViewKind::Table,
        "bar chart" => ViewKind::Bars,
        "line chart" => {
            err(diags, node.line, "Line charts are not compiled yet. Use bar chart.");
            return None;
        }
        name => ViewKind::Component(name.to_string()),
    };
    for c in &node.children {
        let (k, v) = words(&c.text);
        if let Some(rest) = c.text.strip_prefix("filter to ") {
            s.conds.extend(cond(rest, c.line, diags));
        } else if k == "span" {
            s.span = v.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(1);
        } else if k == "columns" {
            s.columns = split_commas(v);
        } else if let Some(rest) = c.text.strip_prefix("sort by ") {
            let (f, dir) = words(rest);
            s.sort = Some((f.to_string(), dir == "descending"));
        } else if k == "limit" {
            s.limit = v.parse().ok();
        } else if k == "format" {
            s.format = v.to_string();
        } else if let Some(l) = Lit::parse(v) {
            s.props.insert(k.to_string(), l);
        } else {
            err(diags, c.line, format!("Cannot read \"{}\" under show.", c.text));
        }
    }

    // Everything the show refers to must exist and fit.
    let data_name = match &s.expr {
        Expr::Literal(_) | Expr::Call(_) => None,
        Expr::Count(d) | Expr::Rows(d) | Expr::Agg { data: d, .. } => Some(d.clone()),
    };
    if let Some(dn) = &data_name {
        let Some(data) = m.data(dn) else {
            let names: Vec<String> = m.data.iter().map(|d| d.name.clone()).collect();
            err(diags, node.line, format!("No data block named {dn}.{}", nearest(dn, &names)));
            return None;
        };
        let names: Vec<String> = data.fields.iter().map(|f| f.name.clone()).collect();
        let need = |f: &str, what: &str, diags: &mut Vec<Diag>| {
            if data.field(f).is_none() {
                err(diags, node.line, format!("{what}: {dn} has no field \"{f}\".{}", nearest(f, &names)));
            }
        };
        if let Expr::Agg { field, by, kind, .. } = &s.expr {
            match data.field(field) {
                Some(f) if matches!(f.ty, Ty::Int | Ty::Float) => {}
                Some(_) => err(diags, node.line, format!("Cannot take the {kind} of {dn}.{field}: it is not a number.")),
                None => need(field, kind, diags),
            }
            if let Some(b) = by {
                need(b, "by", diags);
            }
        }
        for c in &s.columns {
            need(c, "columns", diags);
        }
        if let Some((f, _)) = &s.sort {
            need(f, "sort by", diags);
        }
        for c in &s.conds {
            check_cond(c, data, node.line, diags);
        }
        if s.columns.is_empty() {
            s.columns = names;
        }
    } else if !s.conds.is_empty() {
        err(diags, node.line, "\"filter to\" needs data to filter.");
    }
    let grouped = matches!(&s.expr, Expr::Agg { by: Some(_), .. });
    match &s.view {
        ViewKind::Table if !matches!(s.expr, Expr::Rows(_)) => err(diags, node.line, "A table shows a data block, for example: show Customer as table."),
        ViewKind::Bars if !grouped => err(diags, node.line, "A bar chart needs \"by\", for example: show sum of Customer.mrr by plan as bar chart."),
        ViewKind::Component(name) => match m.component(name) {
            None => {
                let mut names: Vec<String> = m.components.iter().map(|c| c.name.clone()).collect();
                names.extend(["table".to_string(), "bar chart".to_string()]);
                err(diags, node.line, format!("No component named {name}.{}", nearest(name, &names)));
            }
            Some(_) if grouped || matches!(s.expr, Expr::Rows(_)) => err(diags, node.line, format!("{name} shows one value. Use table or bar chart for many.")),
            Some(comp) => {
                for i in &comp.inputs {
                    if i.name == "value" {
                        continue;
                    }
                    match s.props.get(&i.name) {
                        None if !i.optional => err(diags, node.line, format!("{name} needs \"{}\".", i.name)),
                        Some(Lit::Str(_)) if i.numeric => err(diags, node.line, format!("{name}.{} is a number.", i.name)),
                        Some(Lit::Num(_) | Lit::Bool(_)) if !i.numeric => err(diags, node.line, format!("{name}.{} is text. Put it in double quotes.", i.name)),
                        _ => {}
                    }
                }
                for k in s.props.keys() {
                    if !comp.inputs.iter().any(|i| i.name == *k) {
                        let names: Vec<String> = comp.inputs.iter().map(|i| i.name.clone()).collect();
                        err(diags, node.line, format!("{name} has no input \"{k}\".{}", nearest(k, &names)));
                    }
                }
            }
        },
        _ => {}
    }
    Some(s)
}

fn screen_block(name: &str, node: &Node, m: &Model, diags: &mut Vec<Diag>) -> Screen {
    let mut s = Screen { name: name.to_string(), title: name.to_string(), columns: 1, filters: Vec::new(), shows: Vec::new() };
    for n in &node.children {
        let (head, rest) = words(&n.text);
        if let Some(t) = quoted_after(&n.text, "title ") {
            s.title = t;
        } else if let Some(l) = n.text.strip_prefix("layout dashboard ") {
            s.columns = l.split_whitespace().next().and_then(|c| c.parse().ok()).unwrap_or(1);
        } else if head == "filter" {
            let mut f = Filter { name: rest.to_string(), text: false, options: Vec::new(), matches: Vec::new(), default: String::new() };
            for c in &n.children {
                let (k, v) = words(&c.text);
                if k == "type" && matches!(v, "select" | "text") {
                    f.text = v == "text";
                } else if k == "type" {
                    err(diags, c.line, format!("Only select and text filters are compiled so far, not \"{v}\"."));
                } else if let Some(path) = c.text.strip_prefix("options from ") {
                    let found = path.split_once('.').and_then(|(d, fl)| m.data(d)?.field(fl).cloned());
                    match found.map(|fl| fl.ty) {
                        Some(Ty::Enum(o)) => f.options = o,
                        _ => err(diags, c.line, format!("\"options from {path}\" needs an enum field of a data block.")),
                    }
                } else if k == "options" {
                    f.options = split_commas(v.trim_start_matches('[').trim_end_matches(']')).iter().filter_map(|o| unquote(o)).collect();
                } else if k == "matches" {
                    f.matches = split_commas(v).iter().map(|p| p.rsplit('.').next().unwrap_or("").to_string()).collect();
                } else if k == "default" {
                    f.default = Lit::parse(v).map(|l| l.show()).unwrap_or_default();
                } else {
                    err(diags, c.line, format!("Cannot read \"{}\" under filter.", c.text));
                }
            }
            s.filters.push(f);
        } else if head == "section" {
            for c in &n.children {
                s.shows.extend(show(c, m, &[], diags));
                if !c.text.starts_with("show ") {
                    err(diags, c.line, "A dashboard section contains show lines.");
                }
            }
        } else if head == "show" {
            s.shows.extend(show(n, m, &[], diags));
        } else if head != "refresh" {
            err(diags, n.line, format!("\"{}\" is not compiled in a screen yet. Compiled: title, layout dashboard, filter, section, show.", n.text));
        }
    }
    s
}

fn intent(title: &str, node: &Node, m: &Model, diags: &mut Vec<Diag>) -> Intent {
    let mut i = Intent { title: title.to_string(), examples: Vec::new(), steps: Vec::new() };
    let (mut explained, mut confirmed) = (false, false);
    let mut locals: Vec<(String, crate::lang::Ty)> = Vec::new();
    for n in &node.children {
        let (head, rest) = words(&n.text);
        match head {
            "example" => i.examples.extend(unquote(rest)),
            "explain" | "confirm" => {
                let Some(text) = unquote(rest) else {
                    err(diags, n.line, format!("{head} takes text in double quotes."));
                    continue;
                };
                // {name} in the text is filled in from what the user was asked.
                let filled = text.contains('{').then(|| {
                    let mut e = crate::lang::text_expr(&text, n.line, &m.labels, diags);
                    crate::types::check_standalone(m, &mut e, &locals, diags);
                    e
                });
                if head == "explain" {
                    explained = true;
                    i.steps.push(Step::Explain(text, filled));
                } else {
                    confirmed = true;
                    i.steps.push(Step::Confirm(text, filled));
                }
            }
            "do" => {
                // The explain-then-act contract.
                if !explained {
                    err(diags, n.line, "\"do\" needs an explain step before it. A chat must say what it will do first.");
                }
                if let Some(set) = rest.strip_prefix("set ") {
                    if !confirmed {
                        err(diags, n.line, "This step changes data, so it needs a confirm step before it.");
                    }
                    let parsed = set.split_once(" where ").and_then(|(assign, c)| {
                        let (path, value) = words(assign);
                        let (d, f) = path.split_once('.')?;
                        Some((d.to_string(), f.to_string(), Lit::parse(value)?, cond(c, n.line, diags)?))
                    });
                    match parsed {
                        Some((data, field, value, c)) => match m.data(&data) {
                            Some(d) => {
                                match d.field(&field) {
                                    Some(f) => check_value(f, &value, &data, n.line, diags),
                                    None => err(diags, n.line, format!("{data} has no field \"{field}\".")),
                                }
                                check_cond(&c, d, n.line, diags);
                                i.steps.push(Step::DoSet { data, field, value, cond: c });
                            }
                            None => err(diags, n.line, format!("No data block named {data}.")),
                        },
                        None => err(diags, n.line, "A set step reads: do set Customer.status \"paused\" where name is \"Globex\"."),
                    }
                } else if let Some(call_text) = rest.strip_prefix("run ").filter(|t| m.functions.iter().any(|f| t.split_whitespace().next() == Some(f.name.as_str()))) {
                    let mut call = crate::lang::expression(call_text, n.line, &m.labels, diags);
                    crate::types::check_standalone(m, &mut call, &locals, diags);
                    // The contract reaches into functions: one that changes stored data needs a yes first.
                    if !confirmed && crate::types::called(m, &call).iter().any(|f| f.changes_store) {
                        err(diags, n.line, "This function changes stored data, so the step needs a confirm step before it.");
                    }
                    i.steps.push(Step::DoCall(call));
                } else {
                    i.steps.push(Step::DoOther(rest.to_string()));
                }
            }
            "show" => i.steps.extend(show(n, m, &locals, diags).map(Step::Show)),
            "generate" => {
                if !explained {
                    err(diags, n.line, "\"generate view\" needs an explain step before it.");
                }
                i.steps.push(Step::Generate(n.children.iter().map(|c| c.text.clone()).collect()));
            }
            "undo" => i.steps.push(Step::Undo(rest.trim_start_matches("within ").to_string())),
            "ask" => {
                // ask amount (integer) "How many should I add?"
                let parsed = rest.split_once('(').and_then(|(name, after)| {
                    let (ty, prompt) = after.split_once(')')?;
                    let ty = match ty.trim() {
                        "string" => crate::lang::Ty::Str,
                        "integer" => crate::lang::Ty::Int,
                        "float" => crate::lang::Ty::Float,
                        "boolean" => crate::lang::Ty::Bool,
                        _ => return None,
                    };
                    Some((name.trim().to_string(), ty, unquote(prompt)?))
                });
                match parsed {
                    Some((name, _, _)) if name.is_empty() || name.contains(' ') || locals.iter().any(|(l, _)| *l == name) || m.functions.iter().any(|f| f.name == name) => {
                        err(diags, n.line, format!("\"{name}\" cannot be used as the name here. Use one new word."));
                    }
                    Some((name, ty, prompt)) => {
                        if explained {
                            err(diags, n.line, "Ask before you explain, so the explanation can say exactly what will happen.");
                        }
                        locals.push((name.clone(), ty.clone()));
                        i.steps.push(Step::Ask { name, ty, prompt });
                    }
                    None => err(diags, n.line, "An ask step reads: ask amount (integer) \"How many should I add?\". The type is string, integer, float or boolean."),
                }
            }
            "suggest" => err(diags, n.line, "\"suggest\" is in the spec but not compiled yet."),
            _ => err(diags, n.line, format!("\"{head}\" is not a chat step. Steps: example, explain, confirm, do, show, generate view, undo.")),
        }
    }
    i
}

pub fn build(nodes: &[Node], diags: &mut Vec<Diag>) -> Model {
    let vocab = Vocab::load();
    let mut m = Model::default();
    let known: Vec<String> = KEYWORDS.iter().map(|k| k.to_string()).collect();
    let mut blocks: Vec<(&str, &str, &Node)> = Vec::new();
    for n in nodes {
        let (kw, name) = words(&n.text);
        if KEYWORDS.contains(&kw) {
            blocks.push((kw, name, n));
        } else {
            err(diags, n.line, format!("\"{kw}\" is not a keyword.{}", nearest(kw, &known)));
        }
    }
    match blocks.first() {
        Some(("product", name, node)) => {
            m.ident = name.to_string();
            m.name = name.to_string();
            m.version = "0.1".to_string();
            for c in &node.children {
                if let Some(v) = quoted_after(&c.text, "name ") {
                    m.name = v;
                } else if let Some(v) = quoted_after(&c.text, "version ") {
                    m.version = v;
                } else if let Some(v) = quoted_after(&c.text, "description ") {
                    m.description = v;
                }
            }
        }
        Some((_, _, node)) => err(diags, node.line, "A file must begin with a product block."),
        None => err(diags, 1, "The file is empty. Start with a product block."),
    }
    // Order matters: data and components are declared before the blocks that use them are checked.
    for (kw, name, node) in &blocks {
        if *kw == "data" {
            m.data.push(data_block(name, node, diags));
        } else if *kw == "component" {
            m.components.push(component_block(name, node, &vocab, diags));
        }
    }
    // What each function, choice option and data block takes after "with", gathered before any body is parsed.
    let mut labels = crate::lang::Labels::new();
    for (name, params, _, _) in crate::types::builtins() {
        labels.insert(name.to_string(), params.iter().map(|(p, _)| p.to_string()).collect());
    }
    for d in &m.data {
        labels.insert(d.name.clone(), d.fields.iter().map(|f| f.name.clone()).collect());
    }
    for (kw, name, node) in &blocks {
        if *kw == "function" {
            let takes = node.children.iter().find_map(|n| n.text.strip_prefix("takes ")).unwrap_or("");
            labels.insert(name.to_string(), crate::lang::label_names(takes));
        } else if *kw == "choice" {
            for n in &node.children {
                let (variant, rest) = n.text.split_once(" with ").unwrap_or((n.text.as_str(), ""));
                labels.insert(variant.trim().to_string(), crate::lang::label_names(rest));
            }
        }
    }
    for (kw, name, node) in &blocks {
        if *kw == "function" {
            m.functions.push(crate::lang::function(name, node, &labels, diags));
        } else if *kw == "choice" {
            m.choices.push(crate::lang::choice(name, node, &labels, diags));
        }
    }
    let (mut functions, mut choices) = (std::mem::take(&mut m.functions), std::mem::take(&mut m.choices));
    crate::types::check(&m, &mut functions, &mut choices, diags);
    m.functions = functions;
    m.choices = choices;
    m.labels = labels;
    for (kw, name, node) in &blocks {
        match *kw {
            "screen" if !node.children.iter().any(|n| n.text.starts_with("layout dashboard")) => {
                // Only dashboards are compiled so far. Other screens are kept as prose.
                let mut text = String::new();
                for n in &node.children {
                    outline(n, 0, &mut text);
                }
                m.prose.push(Prose { keyword: "screen".to_string(), name: name.to_string(), text });
            }
            "screen" => {
                let s = screen_block(name, node, &m, diags);
                m.screens.push(s);
            }
            "chat" => {
                let mut c = Chat { name: name.to_string(), greeting: "How can I help?".to_string(), agent: None, intents: Vec::new(), otherwise: None };
                for n in &node.children {
                    if let Some(g) = quoted_after(&n.text, "greeting ") {
                        c.greeting = g;
                    } else if let Some(a) = n.text.strip_prefix("agent ") {
                        c.agent = Some(a.to_string());
                    } else if let Some(t) = n.text.strip_prefix("when user wants to ") {
                        c.intents.push(intent(t, n, &m, diags));
                    } else if n.text == "otherwise" {
                        c.otherwise = Some(intent("anything else", n, &m, diags));
                    } else if !n.text.starts_with("tone ") {
                        err(diags, n.line, format!("Cannot read \"{}\" in a chat. Intents start with \"when user wants to\".", n.text));
                    }
                }
                m.chats.push(c);
            }
            "agent" => {
                let mut a = Agent { name: name.to_string(), role: String::new(), personality: String::new(), knowledge: String::new(), behaviour: String::new() };
                for n in &node.children {
                    if let Some(v) = quoted_after(&n.text, "role ") {
                        a.role = v;
                    } else if let Some(v) = quoted_after(&n.text, "personality ") {
                        a.personality = v;
                    } else if let Some(v) = n.text.strip_prefix("knowledge ") {
                        a.knowledge = v.to_string();
                    } else {
                        outline(n, 0, &mut a.behaviour);
                    }
                }
                m.agents.push(a);
            }
            "deploy" => {
                for n in &node.children {
                    if let Some(r) = n.text.strip_prefix("render ") {
                        m.render.push(format!("{name}: {r}"));
                    }
                }
            }
            "flow" | "rule" | "skill" | "api" | "event" | "config" | "example" => {
                if *kw == "flow" {
                    let mut flow = Flow { name: name.to_string(), trigger: String::new(), lines: Vec::new() };
                    for step in &node.children {
                        if let Some(t) = step.text.strip_prefix("trigger ") {
                            flow.trigger = t.to_string();
                        }
                        for line in &step.children {
                            let call = line.text.strip_prefix("run ").filter(|t| m.functions.iter().any(|f| t.split_whitespace().next() == Some(f.name.as_str()))).map(|t| {
                                let mut e = crate::lang::expression(t, line.line, &m.labels, diags);
                                crate::types::check_standalone(&m, &mut e, &[], diags);
                                e
                            });
                            flow.lines.push((line.text.clone(), call));
                        }
                    }
                    if flow.lines.iter().any(|(_, c)| c.is_some()) {
                        m.flows.push(flow);
                    }
                }
                let mut text = String::new();
                for n in &node.children {
                    outline(n, 0, &mut text);
                }
                m.prose.push(Prose { keyword: kw.to_string(), name: name.to_string(), text });
            }
            _ => {}
        }
    }
    for c in &m.chats {
        if let Some(a) = &c.agent {
            if !m.agents.iter().any(|x| x.name == *a) {
                err(diags, 1, format!("Chat {} names agent {a}, which is not declared.", c.name));
            }
        }
    }
    m
}
