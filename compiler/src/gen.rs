//! The checked model to Rust source, plus the agent and MCP files that go with the app.

use crate::model::*;
use std::fmt::Write;

pub fn snake(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() && i > 0 && !out.ends_with('_') {
            out.push('_');
        }
        if c.is_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

pub fn slug(s: &str) -> String {
    snake(s).replace('_', "-")
}

pub fn pascal(s: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        } else {
            upper = true;
        }
    }
    if out.chars().next().map_or(true, |c| c.is_ascii_digit()) {
        out.insert(0, 'V');
    }
    out
}

pub fn field_ident(name: &str) -> String {
    const RESERVED: &[&str] = &["type", "ref", "match", "move", "use", "fn", "mod", "loop", "where", "in", "as", "box", "dyn", "impl", "enum", "struct", "trait", "true", "false", "const", "static", "pub", "let", "mut", "if", "else", "for", "while", "return", "break", "continue", "async", "await", "unsafe", "extern", "yield", "final", "override", "macro", "try", "abstract", "become", "do", "priv", "typeof", "unsized", "virtual"];
    let s = snake(name);
    if RESERVED.contains(&s.as_str()) { format!("r#{s}") } else { s }
}

fn q(s: &str) -> String {
    format!("{s:?}")
}

fn f64_lit(n: f64) -> String {
    format!("{n:?}_f64")
}

pub fn enum_name(data: &str, field: &str) -> String {
    format!("{data}{}", pascal(field))
}

fn str_slice(items: &[String]) -> String {
    format!("&[{}]", items.iter().map(|s| q(s)).collect::<Vec<_>>().join(", "))
}

/// A literal as a Rust expression of the field's type.
fn lit_expr(data: &str, f: &Field, v: &Lit) -> String {
    match (&f.ty, v) {
        (Ty::Str, Lit::Str(s)) => format!("String::from({})", q(s)),
        (Ty::Int, Lit::Num(n)) => format!("{}_i64", *n as i64),
        (Ty::Float, Lit::Num(n)) => f64_lit(*n),
        (Ty::Bool, Lit::Bool(b)) => b.to_string(),
        (Ty::Enum(_), Lit::Str(s)) => format!("{}::{}", enum_name(data, &f.name), pascal(s)),
        _ => "Default::default()".to_string(),
    }
}

pub fn default_expr(data: &str, f: &Field) -> String {
    match (&f.default, &f.ty) {
        (Some(v), _) => lit_expr(data, f, v),
        (None, Ty::Str) => "String::new()".to_string(),
        (None, Ty::Int) => "0_i64".to_string(),
        (None, Ty::Float) => "0.0_f64".to_string(),
        (None, Ty::Bool) => "false".to_string(),
        (None, Ty::Enum(o)) => format!("{}::{}", enum_name(data, &f.name), pascal(o.first().map(String::as_str).unwrap_or("Unset"))),
    }
}

/// A condition on a row `r`, compiled to a typed comparison.
fn cond_expr(data: &Data, c: &Cond) -> String {
    let Some(f) = data.field(&c.field) else { return "true".to_string() };
    let lhs = format!("r.{}", field_ident(&f.name));
    let op = match c.op.as_str() {
        "is" => "==",
        "is not" => "!=",
        o => o,
    };
    match (&f.ty, &c.value) {
        (Ty::Str, Lit::Str(s)) if c.op == "contains" => format!("{lhs}.to_lowercase().contains({})", q(&s.to_lowercase())),
        (Ty::Str, Lit::Str(s)) => format!("{lhs} {op} {}", q(s)),
        (Ty::Int | Ty::Float, Lit::Num(n)) => format!("({lhs} as f64) {op} {}", f64_lit(*n)),
        (Ty::Bool, Lit::Bool(b)) => format!("{lhs} {op} {b}"),
        (Ty::Enum(_), Lit::Str(s)) => format!("{lhs} {op} {}::{}", enum_name(&data.name, &f.name), pascal(s)),
        _ => "true".to_string(),
    }
}

fn gen_data(d: &Data, o: &mut String) {
    for f in &d.fields {
        if let Ty::Enum(options) = &f.ty {
            let en = enum_name(&d.name, &f.name);
            let variants: Vec<String> = options.iter().map(|x| pascal(x)).collect();
            let _ = writeln!(o, "#[derive(Clone, Copy, Debug, PartialEq)]\npub enum {en} {{ {} }}\n", variants.join(", "));
            let _ = writeln!(o, "impl {en} {{\n    pub const ALL: &'static [&'static str] = {};", str_slice(options));
            let _ = writeln!(o, "    pub fn as_str(&self) -> &'static str {{\n        match self {{");
            for (opt, v) in options.iter().zip(&variants) {
                let _ = writeln!(o, "            {en}::{v} => {},", q(opt));
            }
            let _ = writeln!(o, "        }}\n    }}\n    pub fn parse(s: &str) -> Result<Self, String> {{\n        match s {{");
            for (opt, v) in options.iter().zip(&variants) {
                let _ = writeln!(o, "            {} => Ok({en}::{v}),", q(opt));
            }
            let _ = writeln!(o, "            other => Err(format!(\"{} must be one of {}; got \\\"{{other}}\\\"\")),\n        }}\n    }}\n}}\n", f.name, options.join(", "));
        }
    }
    let _ = writeln!(o, "#[derive(Clone, Debug, PartialEq)]\npub struct {} {{", d.name);
    for f in &d.fields {
        let ty = match &f.ty {
            Ty::Str => "String".to_string(),
            Ty::Int => "i64".to_string(),
            Ty::Float => "f64".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Enum(_) => enum_name(&d.name, &f.name),
        };
        let _ = writeln!(o, "    pub {}: {ty},", field_ident(&f.name));
    }
    let names: Vec<String> = d.fields.iter().map(|f| f.name.clone()).collect();
    let _ = writeln!(o, "}}\n\nimpl {} {{\n    pub const FIELDS: &'static [&'static str] = {};\n", d.name, str_slice(&names));

    // from_json enforces the data block: required, type, range, options.
    let _ = writeln!(o, "    pub fn from_json(v: &Value) -> Result<Self, String> {{\n        Ok({} {{", d.name);
    for f in &d.fields {
        let key = q(&f.name);
        let missing = if f.required && f.default.is_none() {
            format!("return Err(String::from(\"{} is required\"))", f.name)
        } else {
            default_expr(&d.name, f)
        };
        let read = match &f.ty {
            Ty::Str => format!("x.as_str().map(String::from).ok_or_else(|| String::from(\"{} must be text\"))?", f.name),
            Ty::Int => format!("x.as_i64().ok_or_else(|| String::from(\"{} must be a whole number\"))?", f.name),
            Ty::Float => format!("x.as_f64().ok_or_else(|| String::from(\"{} must be a number\"))?", f.name),
            Ty::Bool => format!("x.as_bool().ok_or_else(|| String::from(\"{} must be true or false\"))?", f.name),
            Ty::Enum(_) => format!("{}::parse(x.as_str().ok_or_else(|| String::from(\"{} must be text\"))?)?", enum_name(&d.name, &f.name), f.name),
        };
        let mut checks = String::new();
        if let Some(min) = f.min {
            let _ = write!(checks, " if (value as f64) < {} {{ return Err(String::from(\"{} must be at least {min}\")); }}", f64_lit(min), f.name);
        }
        if let Some(max) = f.max {
            let _ = write!(checks, " if (value as f64) > {} {{ return Err(String::from(\"{} must be at most {max}\")); }}", f64_lit(max), f.name);
        }
        if f.required && f.ty == Ty::Str {
            let _ = write!(checks, " if value.is_empty() {{ return Err(String::from(\"{} is required\")); }}", f.name);
        }
        let _ = writeln!(o, "            {}: match &v[{key}] {{ Value::Null => {missing}, x => {{ let value = {read};{checks} value }} }},", field_ident(&f.name));
    }
    let _ = writeln!(o, "        }})\n    }}\n\n    pub fn to_json(&self) -> Value {{\n        json!({{");
    for f in &d.fields {
        let id = field_ident(&f.name);
        let v = if matches!(f.ty, Ty::Enum(_)) { format!("self.{id}.as_str()") } else { format!("self.{id}") };
        let _ = writeln!(o, "            {}: {v},", q(&f.name));
    }
    let _ = writeln!(o, "        }})\n    }}\n}}\n\nimpl Row for {} {{\n    fn get(&self, field: &str) -> Cell {{\n        match field {{", d.name);
    for f in &d.fields {
        let id = field_ident(&f.name);
        let cell = match &f.ty {
            Ty::Str => format!("Cell::S(self.{id}.clone())"),
            Ty::Int | Ty::Float => format!("Cell::N(self.{id} as f64)"),
            Ty::Bool => format!("Cell::B(self.{id})"),
            Ty::Enum(_) => format!("Cell::S(self.{id}.as_str().to_string())"),
        };
        let _ = writeln!(o, "            {} => {cell},", q(&f.name));
    }
    let _ = writeln!(o, "            _ => Cell::None,\n        }}\n    }}\n}}\n");
}

fn gen_store(m: &Model, o: &mut String) {
    let _ = writeln!(o, "#[derive(Clone, Debug, Default, PartialEq)]\npub struct Store {{");
    for d in &m.data {
        let _ = writeln!(o, "    pub {}: Vec<{}>,", snake(&d.name), d.name);
    }
    let _ = writeln!(o, "}}\n\nimpl Store {{\n    /// The rows written in the .clear file. Used until the app has saved data of its own.\n    pub fn seed() -> Store {{\n        Store {{");
    for d in &m.data {
        let _ = writeln!(o, "            {}: vec![", snake(&d.name));
        for (_, values) in &d.rows {
            let fields: Vec<String> = d
                .fields
                .iter()
                .map(|f| {
                    let v = values.iter().find(|(k, _)| *k == f.name).map(|(_, v)| lit_expr(&d.name, f, v)).unwrap_or_else(|| default_expr(&d.name, f));
                    format!("{}: {v}", field_ident(&f.name))
                })
                .collect();
            let _ = writeln!(o, "                {} {{ {} }},", d.name, fields.join(", "));
        }
        let _ = writeln!(o, "            ],");
    }
    let _ = writeln!(o, "        }}\n    }}\n\n    pub fn to_json(&self) -> Value {{\n        json!({{");
    for d in &m.data {
        let _ = writeln!(o, "            {}: self.{}.iter().map(|r| r.to_json()).collect::<Vec<_>>(),", q(&d.name), snake(&d.name));
    }
    let _ = writeln!(o, "        }})\n    }}\n\n    pub fn from_json(v: &Value) -> Result<Store, String> {{\n        Ok(Store {{");
    for d in &m.data {
        let _ = writeln!(o, "            {}: match v[{}].as_array() {{ Some(a) => a.iter().map({}::from_json).collect::<Result<Vec<_>, _>>()?, None => Vec::new() }},", snake(&d.name), q(&d.name), d.name);
    }
    let _ = writeln!(o, "        }})\n    }}\n}}\n");

    // One list tool and one add tool per data block.
    let _ = writeln!(o, "pub fn data_tools() -> Vec<ToolDef> {{\n    let mut tools = Vec::new();");
    for d in &m.data {
        let (mut props, mut required) = (String::new(), Vec::new());
        for f in &d.fields {
            let schema = match &f.ty {
                Ty::Str => "{ \"type\": \"string\" }".to_string(),
                Ty::Int => "{ \"type\": \"integer\" }".to_string(),
                Ty::Float => "{ \"type\": \"number\" }".to_string(),
                Ty::Bool => "{ \"type\": \"boolean\" }".to_string(),
                Ty::Enum(_) => format!("{{ \"type\": \"string\", \"enum\": {}::ALL }}", enum_name(&d.name, &f.name)),
            };
            let _ = write!(props, "{}: {schema}, ", q(&f.name));
            if f.required && f.default.is_none() {
                required.push(f.name.clone());
            }
        }
        let s = snake(&d.name);
        let _ = writeln!(o, "    tools.push(ToolDef {{\n        name: String::from(\"list_{s}\"),\n        description: String::from(\"Lists {} rows. Any field may be given to keep only rows with that value.\"),\n        schema: json!({{ \"type\": \"object\", \"properties\": {{ {props}\"limit\": {{ \"type\": \"integer\" }} }} }}),\n        call: Box::new(|app, args| Ok(runtime::list_rows(&app.store.{s}, {}::FIELDS, args))),\n    }});", d.name, d.name);
        let _ = writeln!(o, "    tools.push(ToolDef {{\n        name: String::from(\"add_{s}\"),\n        description: String::from(\"Adds one {} row. The row is checked against the data block and refused if it does not fit.\"),\n        schema: json!({{ \"type\": \"object\", \"properties\": {{ {props} }}, \"required\": {} }}),\n        call: Box::new(|app, args| {{\n            let row = {}::from_json(args)?;\n            app.store.{s}.push(row);\n            app.save();\n            Ok(json!({{ \"added\": true, \"total\": app.store.{s}.len() }}))\n        }}),\n    }});", d.name, str_slice(&required).trim_start_matches('&'), d.name);
    }
    // A function whose inputs are plain values is a tool too.
    for f in m.functions.iter().filter(|f| tool_function(f)) {
        let (mut props, mut reads) = (String::new(), Vec::new());
        for (p, t) in &f.params {
            let (schema, read) = match t {
                crate::lang::Ty::Int => ("integer", format!("args[{0}].as_i64().ok_or_else(|| String::from(\"{p} must be a whole number\"))?", q(p))),
                crate::lang::Ty::Float => ("number", format!("args[{0}].as_f64().ok_or_else(|| String::from(\"{p} must be a number\"))?", q(p))),
                crate::lang::Ty::Bool => ("boolean", format!("args[{0}].as_bool().ok_or_else(|| String::from(\"{p} must be true or false\"))?", q(p))),
                _ => ("string", format!("args[{0}].as_str().map(String::from).ok_or_else(|| String::from(\"{p} must be text\"))?", q(p))),
            };
            let _ = write!(props, "{}: {{ \"type\": \"{schema}\" }}, ", q(p));
            reads.push(read);
        }
        let required: Vec<String> = f.params.iter().map(|(p, _)| p.clone()).collect();
        if f.uses_store {
            reads.insert(0, "&mut app.store".to_string());
        }
        let call = format!("f_{}({})", f.name, reads.join(", "));
        let call = if f.can_fail { format!("{call}?") } else { call };
        let save = if f.changes_store { "\n            app.save();" } else { "" };
        let about = if f.changes_store { " It changes stored data, so ask the user before calling it." } else { "" };
        let _ = writeln!(o, "    tools.push(ToolDef {{\n        name: String::from(\"run_{0}\"),\n        description: String::from(\"Runs the function {0} from the .clear file and gives its result.{about}\"),\n        schema: json!({{ \"type\": \"object\", \"properties\": {{ {props} }}, \"required\": {1} }}),\n        call: Box::new(|app, args| {{\n            let result = {call};{save}\n            Ok(core::ToAny::to_any(&result))\n        }}),\n    }});", f.name, str_slice(&required).trim_start_matches('&'));
    }
    let _ = writeln!(o, "    tools\n}}\n");
}

fn input_cond(comp: &Component, c: &Cond) -> String {
    let Some(i) = comp.inputs.iter().find(|i| i.name == c.field) else { return "false".to_string() };
    let op = match c.op.as_str() {
        "is" => "==",
        "is not" => "!=",
        o => o,
    };
    let rhs = match &c.value {
        Lit::Num(n) => f64_lit(*n),
        Lit::Str(s) => q(s),
        Lit::Bool(b) => b.to_string(),
    };
    let id = field_ident(&i.name);
    if i.optional { format!("{id}.map_or(false, |v| v {op} {rhs})") } else { format!("{id} {op} {rhs}") }
}

/// Emits code that leaves the element's class string in a local named `c`.
fn class_code(comp: &Component, base: &str, styles: &[Style], pad: &str, o: &mut String) {
    let fixed: Vec<&str> = std::iter::once(base).chain(styles.iter().filter(|s| s.when.is_none()).map(|s| s.classes.as_str())).filter(|s| !s.is_empty()).collect();
    let conditional: Vec<&Style> = styles.iter().filter(|s| s.when.is_some()).collect();
    let _ = writeln!(o, "{pad}let {}c = String::from({});", if conditional.is_empty() { "" } else { "mut " }, q(&fixed.join(" ")));
    for s in conditional {
        let _ = writeln!(o, "{pad}if {} {{ c.push_str({}); }}", input_cond(comp, s.when.as_ref().unwrap()), q(&format!(" {}", s.classes)));
    }
}

fn gen_elem(comp: &Component, e: &Elem, pad: &str, o: &mut String) {
    let (tag, base) = match e.kind.as_str() {
        "heading" => ("h3", ""),
        "badge" => ("span", "inline-block self-start rounded-full px-2 py-0.5 text-xs font-medium"),
        "button" => ("button", "px-3 py-1.5 cursor-pointer"),
        "row" => ("div", "flex flex-row items-center"),
        "stack" => ("div", "flex flex-col"),
        _ => ("div", ""),
    };
    let _ = writeln!(o, "{pad}{{");
    let inner = format!("{pad}    ");
    // An optional input that was not given draws nothing.
    let mut close = String::new();
    let content = match &e.bind {
        Bind::None => None,
        Bind::Literal(text) => Some(format!("runtime::esc({})", q(text))),
        Bind::Input(name) => {
            let i = comp.inputs.iter().find(|i| i.name == *name).unwrap();
            let id = field_ident(name);
            let var = if i.optional {
                let _ = writeln!(o, "{inner}if let Some(shown) = {id} {{");
                close = format!("{inner}}}\n");
                "shown".to_string()
            } else {
                id
            };
            Some(if i.numeric { format!("runtime::esc(&runtime::fmt_num({var}, {}))", q(&e.format)) } else { format!("runtime::esc({var})") })
        }
    };
    class_code(comp, base, &e.styles, &inner, o);
    let _ = writeln!(o, "{inner}h.push_str(&format!(\"<{tag} class=\\\"{{}}\\\">\", c));");
    if let Some(c) = content {
        let _ = writeln!(o, "{inner}h.push_str(&{c});");
    }
    for child in &e.children {
        gen_elem(comp, child, &inner, o);
    }
    let _ = writeln!(o, "{inner}h.push_str(\"</{tag}>\");");
    o.push_str(&close);
    let _ = writeln!(o, "{pad}}}");
}

fn gen_component(c: &Component, o: &mut String) {
    let params: Vec<String> = c
        .inputs
        .iter()
        .map(|i| {
            let ty = match (i.numeric, i.optional) {
                (true, true) => "Option<f64>",
                (true, false) => "f64",
                (false, true) => "Option<&str>",
                (false, false) => "&str",
            };
            format!("{}: {ty}", field_ident(&i.name))
        })
        .collect();
    let _ = writeln!(o, "pub fn render_{}({}) -> String {{\n    let mut h = String::new();", snake(&c.name), params.join(", "));
    class_code(c, "", &c.looks, "    ", o);
    let _ = writeln!(o, "    h.push_str(&format!(\"<div class=\\\"{{}}\\\">\", c));");
    for e in &c.contains {
        gen_elem(c, e, "    ", o);
    }
    let _ = writeln!(o, "    h.push_str(\"</div>\");\n    h\n}}\n");
}

/// One function per show line. `filters` names the screen's filter table, or is empty inside a chat.
fn gen_show(m: &Model, s: &Show, fn_name: &str, filters: &str, o: &mut String) {
    let _ = writeln!(o, "fn {fn_name}(store: &Store, f: &Filters) -> View {{\n    let _ = (store, f);");
    let data = match &s.expr {
        Expr::Literal(_) | Expr::Call(_) => None,
        Expr::Count(d) | Expr::Rows(d) | Expr::Agg { data: d, .. } => m.data(d),
    };
    if let Some(d) = data {
        let _ = write!(o, "    let mut rows: Vec<&{}> = store.{}.iter()", d.name, snake(&d.name));
        if !filters.is_empty() {
            let _ = write!(o, "\n        .filter(|r| runtime::passes(*r, f, {filters}))");
        }
        for c in &s.conds {
            let _ = write!(o, "\n        .filter(|r| {})", cond_expr(d, c));
        }
        let _ = writeln!(o, "\n        .collect();\n    let _ = &mut rows;");
    }
    let span = s.span;
    match (&s.view, &s.expr) {
        (ViewKind::Table, _) => {
            if let Some((field, desc)) = &s.sort {
                let (a, b) = if *desc { ("b", "a") } else { ("a", "b") };
                let _ = writeln!(o, "    rows.sort_by(|a, b| runtime::cmp_cells(&{a}.get({}), &{b}.get({})));", q(field), q(field));
            }
            let _ = writeln!(o, "    let total = rows.len();");
            if let Some(n) = s.limit {
                let _ = writeln!(o, "    rows.truncate({n});");
            }
            let cells: Vec<String> = s.columns.iter().map(|c| format!("r.get({})", q(c))).collect();
            let _ = writeln!(o, "    View::Table {{ span: {span}, columns: {}, rows: rows.iter().map(|r| vec![{}]).collect(), total }}", str_slice(&s.columns), cells.join(", "));
        }
        (ViewKind::Bars, Expr::Agg { kind, field, by: Some(by), .. }) => {
            let title = match s.props.get("title") {
                Some(Lit::Str(t)) => t.clone(),
                _ => String::new(),
            };
            let _ = writeln!(o, "    let items: Vec<(String, f64)> = runtime::group_by(&rows, {}).into_iter()\n        .map(|(key, group)| (key, runtime::agg({}, group.iter().map(|r| r.{} as f64).collect())))\n        .collect();", q(by), q(kind), field_ident(field));
            let _ = writeln!(o, "    View::Bars {{ span: {span}, title: {}, format: {}, items }}", q(&title), q(&s.format));
        }
        (ViewKind::Component(name), expr) => {
            let comp = m.component(name).unwrap();
            let numeric = match expr {
                Expr::Count(_) => {
                    let _ = writeln!(o, "    let value = rows.len() as f64;");
                    true
                }
                Expr::Agg { kind, field, .. } => {
                    let _ = writeln!(o, "    let value = runtime::agg({}, rows.iter().map(|r| r.{} as f64).collect());", q(kind), field_ident(field));
                    true
                }
                Expr::Call(call) => {
                    // The function works on a copy of the stored data, so showing can never change it.
                    let sym = crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new());
                    let _ = writeln!(o, "    let mut scratch = store.clone();\n    let store = &mut scratch;");
                    let code = crate::emit::expression(m, &sym, call);
                    if call.ty == crate::lang::Ty::Str {
                        let _ = writeln!(o, "    let owned = {code};\n    let value = owned.as_str();");
                        false
                    } else {
                        let _ = writeln!(o, "    let value = ({code}) as f64;");
                        true
                    }
                }
                Expr::Literal(text) => {
                    let _ = writeln!(o, "    let value = {};", q(text));
                    false
                }
                Expr::Rows(_) => false,
            };
            let mut data = vec![format!("\"component\": {}", q(name)), "\"value\": value".to_string()];
            let args: Vec<String> = comp
                .inputs
                .iter()
                .map(|i| {
                    let wrap = |x: String| if i.optional { format!("Some({x})") } else { x };
                    if i.name == "value" {
                        return wrap(match (numeric, i.numeric) {
                            (true, true) => "value".to_string(),
                            (true, false) => format!("&runtime::fmt_num(value, {})", q(&s.format)),
                            (false, false) => "value".to_string(),
                            (false, true) => "value.parse::<f64>().unwrap_or(0.0)".to_string(),
                        });
                    }
                    match s.props.get(&i.name) {
                        Some(Lit::Str(t)) => {
                            data.push(format!("{}: {}", q(&i.name), q(t)));
                            wrap(q(t))
                        }
                        Some(Lit::Num(n)) => {
                            data.push(format!("{}: {}", q(&i.name), f64_lit(*n)));
                            wrap(f64_lit(*n))
                        }
                        _ => "None".to_string(),
                    }
                })
                .collect();
            let _ = writeln!(o, "    View::Html {{ span: {span}, html: render_{}({}), data: json!({{ {} }}) }}", snake(name), args.join(", "), data.join(", "));
        }
        _ => {
            let _ = writeln!(o, "    View::Html {{ span: {span}, html: String::new(), data: Value::Null }}");
        }
    }
    let _ = writeln!(o, "}}\n");
}

fn gen_screens(m: &Model, o: &mut String) {
    let mut defs = String::new();
    for s in &m.screens {
        let id = snake(&s.name);
        let table = format!("FILTERS_{}", id.to_uppercase());
        let _ = writeln!(o, "static {table}: &[FilterDef] = &[");
        for f in &s.filters {
            let _ = writeln!(o, "    FilterDef {{ name: {}, text: {}, matches: {}, options: {}, default: {} }},", q(&f.name), f.text, str_slice(&f.matches), str_slice(&f.options), q(&f.default));
        }
        let _ = writeln!(o, "];\n");
        let mut calls = Vec::new();
        for (i, sh) in s.shows.iter().enumerate() {
            let name = format!("screen_{id}_show_{i}");
            gen_show(m, sh, &name, &table, o);
            calls.push(format!("{name}(store, f)"));
        }
        let _ = writeln!(o, "fn screen_{id}(store: &Store, f: &Filters) -> Vec<View> {{\n    vec![{}]\n}}\n", calls.join(", "));
        let _ = writeln!(defs, "    ScreenDef {{ name: {}, title: {}, columns: {}, filters: {table}, render: screen_{id} }},", q(&s.name), q(&s.title), s.columns);
    }
    let _ = writeln!(o, "pub static SCREENS: &[ScreenDef] = &[\n{defs}];\n");
}

fn gen_intent(m: &Model, i: &Intent, id: &str, o: &mut String) -> String {
    let mut body = String::new();
    let (mut explain, mut confirm, mut changes) = (String::new(), None, false);
    let mut asks: Vec<String> = Vec::new();
    for (n, step) in i.steps.iter().enumerate() {
        match step {
            Step::Ask { name, ty, prompt } => {
                let (kind, read, rust) = match ty {
                    crate::lang::Ty::Int => ("integer", "answer_integer", "i64"),
                    crate::lang::Ty::Float => ("float", "answer_float", "f64"),
                    crate::lang::Ty::Bool => ("boolean", "answer_boolean", "bool"),
                    _ => ("string", "answer_string", "String"),
                };
                asks.push(format!("runtime::AskDef {{ name: {0}, kind: {1}, prompt: {2} }}", q(name), q(kind), q(prompt)));
                // Until the user has answered, the intent stops here and nothing below runs.
                let _ = writeln!(body, "    let v_{name}: {rust} = match runtime::{read}(answers, {0}) {{\n        Some(v) => v,\n        None => {{\n            out.push(StepOut::Ask {{ name: {0}, kind: {1}, prompt: {2} }});\n            return out;\n        }}\n    }};", q(name), q(kind), q(prompt));
            }
            Step::Explain(t, filled) => {
                if explain.is_empty() {
                    explain = t.clone();
                }
                let text = match filled {
                    Some(e) => crate::emit::expression(m, &crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new()), e),
                    None => format!("String::from({})", q(t)),
                };
                let _ = writeln!(body, "    out.push(StepOut::Explain({text}));");
            }
            Step::Confirm(t, filled) => {
                confirm = Some(t.clone());
                let text = match filled {
                    Some(e) => crate::emit::expression(m, &crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new()), e),
                    None => format!("String::from({})", q(t)),
                };
                // Nothing below this line runs until the user has said yes.
                let _ = writeln!(body, "    if !confirmed {{\n        out.push(StepOut::Confirm({text}));\n        return out;\n    }}");
            }
            Step::DoSet { data, field, value, cond } => {
                changes = true;
                let d = m.data(data).unwrap();
                let f = d.field(field).unwrap();
                let _ = writeln!(body, "    let mut changed = 0;\n    for r in store.{}.iter_mut().filter(|r| {}) {{\n        r.{} = {};\n        changed += 1;\n    }}", snake(data), cond_expr(d, cond), field_ident(field), lit_expr(data, f, value));
                let _ = writeln!(body, "    out.push(StepOut::Did(format!(\"set {field} to {} on {{changed}} {data} row(s)\")));", value.show().replace('"', ""));
            }
            Step::DoCall(call) => {
                let sym = crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new());
                let called = crate::types::called(m, call);
                changes |= called.iter().any(|f| f.changes_store);
                let name = match &call.kind {
                    crate::lang::Kind::Name(n, _) => n.clone(),
                    _ => "the function".to_string(),
                };
                let code = crate::emit::expression(m, &sym, call);
                let report = if call.ty == crate::lang::Ty::Nothing { format!("out.push(StepOut::Did(String::from({})));", q(&format!("ran {name}"))) } else { format!("out.push(StepOut::Did(format!(\"{name} gave {{}}\", core::show(&result))));") };
                if called.first().is_some_and(|f| f.can_fail) {
                    let _ = writeln!(body, "    match {code} {{\n        Ok(result) => {{\n            let _ = &result;\n            {report}\n        }}\n        Err(problem) => {{\n            out.push(StepOut::Failed(problem));\n            return out;\n        }}\n    }}");
                } else {
                    let _ = writeln!(body, "    {{\n        let result = {code};\n        let _ = &result;\n        {report}\n    }}");
                }
            }
            Step::DoOther(t) => {
                let _ = writeln!(body, "    out.push(StepOut::Agent(String::from({})));", q(t));
            }
            Step::Show(s) => {
                let name = format!("{id}_show_{n}");
                gen_show(m, s, &name, "", o);
                let _ = writeln!(body, "    out.push(StepOut::Show({name}(store, &Filters::new())));");
            }
            Step::Generate(limits) => {
                let _ = writeln!(body, "    out.push(StepOut::Generate({}));", str_slice(limits));
            }
            Step::Undo(t) => {
                let _ = writeln!(body, "    out.push(StepOut::Undo(String::from({})));", q(t));
            }
        }
    }
    let _ = writeln!(o, "fn {id}(store: &mut Store, confirmed: bool, answers: &Value) -> Vec<StepOut> {{\n    let _ = (&store, confirmed, answers);\n    let mut out = Vec::new();\n{body}    out\n}}\n");
    format!(
        "IntentDef {{ id: {}, title: {}, examples: {}, explain: {}, confirm: {}, asks: &[{}], changes: {changes}, run: {id} }}",
        q(id),
        q(&i.title),
        str_slice(&i.examples),
        q(&explain),
        confirm.map_or("None".to_string(), |c| format!("Some({})", q(&c))),
        asks.join(", ")
    )
}

fn gen_chats(m: &Model, o: &mut String) {
    let mut defs = String::new();
    for c in &m.chats {
        let base = format!("chat_{}", snake(&c.name));
        let intents: Vec<String> = c.intents.iter().enumerate().map(|(n, i)| gen_intent(m, i, &format!("{base}_intent_{n}"), o)).collect();
        let otherwise = c.otherwise.as_ref().map(|i| gen_intent(m, i, &format!("{base}_otherwise"), o));
        let _ = writeln!(defs, "    ChatDef {{\n        name: {},\n        greeting: {},\n        intents: &[\n            {},\n        ],\n        otherwise: {},\n    }},", q(&c.name), q(&c.greeting), intents.join(",\n            "), otherwise.map_or("None".to_string(), |x| format!("Some({x})")));
    }
    let _ = writeln!(o, "pub static CHATS: &[ChatDef] = &[\n{defs}];\n");
}

fn gen_flows(m: &Model, o: &mut String) {
    let sym = crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new());
    let mut defs = String::new();
    for f in &m.flows {
        let id = format!("flow_{}", snake(&f.name));
        let mut body = String::new();
        let mut changes = false;
        for (text, call) in &f.lines {
            match call {
                None => {
                    let _ = writeln!(body, "    out.push(StepOut::Agent(String::from({})));", q(text));
                }
                Some(e) => {
                    let called = crate::types::called(m, e);
                    changes |= called.iter().any(|c| c.changes_store);
                    let code = crate::emit::expression(m, &sym, e);
                    let report = if e.ty == crate::lang::Ty::Nothing { format!("out.push(StepOut::Did(String::from({})));", q(text)) } else { format!("out.push(StepOut::Did(format!(\"{{}}: {{}}\", {}, core::show(&result))));", q(text)) };
                    if called.first().is_some_and(|c| c.can_fail) {
                        // A failed step ends the flow; later steps do not run.
                        let _ = writeln!(body, "    match {code} {{\n        Ok(result) => {{\n            let _ = &result;\n            {report}\n        }}\n        Err(problem) => {{\n            out.push(StepOut::Failed(format!(\"{{}}: {{problem}}\", {})));\n            return out;\n        }}\n    }}", q(text));
                    } else {
                        let _ = writeln!(body, "    {{\n        let result = {code};\n        let _ = &result;\n        {report}\n    }}");
                    }
                }
            }
        }
        let _ = writeln!(o, "fn {id}(store: &mut Store) -> Vec<StepOut> {{\n    let _ = &store;\n    let mut out = Vec::new();\n{body}    out\n}}\n");
        let _ = writeln!(defs, "    runtime::FlowDef {{ name: {}, trigger: {}, changes: {changes}, run: {id} }},", q(&f.name), q(&f.trigger));
    }
    let _ = writeln!(o, "pub static FLOWS: &[runtime::FlowDef] = &[\n{defs}];\n");
}

pub fn rust(m: &Model, source_name: &str) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "// Generated by the Clear compiler from {source_name}. Do not edit: change the .clear file and build again.\n#![allow(warnings)]\n\nmod core;\nmod runtime;\n\nuse runtime::{{Cell, ChatDef, FilterDef, Filters, IntentDef, Product, Row, ScreenDef, StepOut, ToolDef, View}};\nuse serde_json::{{json, Value}};\n");
    let _ = writeln!(o, "pub static PRODUCT: Product = Product {{ slug: {}, name: {}, version: {}, description: {} }};\n", q(&slug(&m.ident)), q(&m.name), q(&m.version), q(&m.description));
    for d in &m.data {
        gen_data(d, &mut o);
    }
    gen_store(m, &mut o);
    for c in &m.components {
        gen_component(c, &mut o);
    }
    gen_screens(m, &mut o);
    gen_chats(m, &mut o);
    gen_flows(m, &mut o);
    let sym = crate::types::symbols(m, &m.functions, &m.choices, &mut Vec::new());
    o.push_str(&crate::emit::rust(m, &sym, &m.functions, &m.choices));
    o.push_str("fn main() {\n    runtime::main();\n}\n");
    o
}

pub fn cargo_toml(m: &Model) -> String {
    format!(
        "# Generated by the Clear compiler.\n[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nserde_json = \"1\"\n\n[profile.release]\nopt-level = 3\nlto = \"thin\"\nstrip = true\n\n[workspace]\n",
        slug(&m.ident)
    )
}

/// A function can be an MCP tool when it takes plain values and gives something that can be shown.
fn tool_function(f: &crate::lang::Function) -> bool {
    use crate::lang::Ty;
    fn shown(t: &Ty) -> bool {
        match t {
            Ty::Str | Ty::Int | Ty::Float | Ty::Bool | Ty::Any | Ty::Record(_) => true,
            Ty::List(t) | Ty::Maybe(t) => shown(t),
            Ty::Map(_, v) => shown(v),
            _ => false,
        }
    }
    f.name != "main" && f.params.iter().all(|(_, t)| matches!(t, Ty::Str | Ty::Int | Ty::Float | Ty::Bool)) && (shown(&f.gives) || f.gives == Ty::Nothing)
}

/// Names of every MCP tool the app exposes, in the same order the runtime builds them.
pub fn tool_names(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    for d in &m.data {
        out.push(format!("list_{}", snake(&d.name)));
        out.push(format!("add_{}", snake(&d.name)));
    }
    for f in m.functions.iter().filter(|f| tool_function(f)) {
        out.push(format!("run_{}", f.name));
    }
    for s in &m.screens {
        out.push(format!("view_{}", snake(&s.name)));
    }
    for c in &m.chats {
        for i in &c.intents {
            out.push(format!("{}_{}", snake(&c.name), snake(&i.title)));
        }
    }
    for f in &m.flows {
        out.push(format!("flow_{}", snake(&f.name)));
    }
    out.push("undo_last_change".to_string());
    out
}

/// A Claude Code subagent definition. English the compiler did not turn into Rust becomes the agent's instructions.
pub fn agent_markdown(m: &Model, a: &Agent) -> String {
    let server = slug(&m.ident);
    let tools: Vec<String> = tool_names(m).iter().map(|t| format!("mcp__{server}__{t}")).collect();
    let mut o = String::new();
    let role = if a.role.is_empty() { format!("Operates {}", m.name) } else { a.role.clone() };
    let _ = writeln!(o, "---\nname: {}\ndescription: {role}. Works on {} through its compiled tools.\ntools: {}\n---\n", slug(&a.name), m.name, tools.join(", "));
    let _ = writeln!(o, "You are {}, the {} for {}.\n", a.name, role, m.name);
    if !m.description.is_empty() {
        let _ = writeln!(o, "{}\n", m.description);
    }
    if !a.personality.is_empty() {
        let _ = writeln!(o, "How you speak: {}\n", a.personality);
    }
    if !a.knowledge.is_empty() {
        let _ = writeln!(o, "What you draw on: {}\n", a.knowledge);
    }
    let _ = writeln!(o, "## How to act\n\n- Use the `{server}` tools to read and change data. They are compiled from the product's .clear file and enforce its data rules.\n- Before any change, tell the user what you will do. Tools that change data explain and ask on the first call; call them again with `confirm` true only after the user says yes.\n- If no tool fits, say so. Do not invent data.\n");
    if !a.behaviour.is_empty() {
        let _ = writeln!(o, "## Your behaviour, as written in the .clear file\n\n```clear\n{}```\n", a.behaviour);
    }
    for (kw, title) in [("flow", "Procedures to follow"), ("rule", "Rules you must respect"), ("skill", "Skills you have")] {
        let blocks: Vec<&Prose> = m.prose.iter().filter(|p| p.keyword == kw).collect();
        if blocks.is_empty() {
            continue;
        }
        let _ = writeln!(o, "## {title}\n\nThese are not compiled. Carry them out yourself, using the tools.\n");
        for p in blocks {
            let _ = writeln!(o, "### {}\n\n```clear\n{}```\n", p.name, p.text);
        }
    }
    o
}
