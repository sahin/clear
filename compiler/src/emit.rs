//! Checked core-language programs to Rust.
//!
//! Clear has value semantics: a value is never shared between two names, so there are no
//! lifetimes to write and no data races to have. The generated Rust gets there by copying a
//! value when it is read. Tasks share nothing except channels.

use crate::lang::*;
use crate::model::{self, Model};
use crate::types::Symbols;
use std::fmt::Write;

fn pascal(s: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in s.chars() {
        if c == '_' {
            upper = true;
        } else {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        }
    }
    out
}

fn q(s: &str) -> String {
    format!("{s:?}")
}

/// Names from the program get a prefix, so they can never clash with a Rust keyword or with the runtime.
fn var(name: &str) -> String {
    format!("v_{name}")
}

fn func(name: &str) -> String {
    format!("f_{name}")
}

pub fn rust_type(t: &Ty) -> String {
    match t {
        Ty::Str => "String".into(),
        Ty::Int => "i64".into(),
        Ty::Float => "f64".into(),
        Ty::Bool => "bool".into(),
        Ty::Any => "Value".into(),
        Ty::Nothing | Ty::Unknown => "()".into(),
        Ty::List(t) => format!("Vec<{}>", rust_type(t)),
        Ty::Map(k, v) => format!("std::collections::BTreeMap<{}, {}>", rust_type(k), rust_type(v)),
        Ty::Maybe(t) => format!("Option<{}>", rust_type(t)),
        Ty::Channel(t) => format!("core::Channel<{}>", rust_type(t)),
        Ty::Task(t, fails) => format!("core::Task<{}>", result_type(t, *fails)),
        Ty::Record(n) | Ty::Choice(n) => n.clone(),
    }
}

fn result_type(t: &Ty, fails: bool) -> String {
    if fails { format!("Result<{}, String>", rust_type(t)) } else { rust_type(t) }
}

struct Emitter<'a> {
    sym: &'a Symbols<'a>,
    model: &'a Model,
    /// Whether the function being written returns a Result.
    fails: bool,
    out: String,
    /// Inside a stored loop: how many ordinary loops are open within it. None outside one.
    stored_depth: Option<usize>,
}

impl<'a> Emitter<'a> {
    fn enum_field(&self, record: &str, field: &str) -> Option<Vec<String>> {
        match &self.model.data(record)?.field(field)?.ty {
            model::Ty::Enum(o) => Some(o.clone()),
            _ => None,
        }
    }

    fn field_ident(&self, name: &str) -> String {
        crate::gen::field_ident(name)
    }

    /// `e` for reading in place. A variable, or a field of one, is looked at where it is instead of being
    /// copied first, which is what keeps reading one item of a long list from copying the whole list.
    fn view(&self, e: &Expr) -> String {
        match &e.kind {
            Kind::Name(n, None) if !self.sym.functions.contains_key(n) && !self.sym.variants.contains_key(n) && self.model.data(n).is_none() => var(n),
            Kind::Field(inner, field) => match &inner.ty {
                Ty::Record(r) if self.enum_field(r, field).is_none() => format!("{}.{}", self.view(inner), self.field_ident(field)),
                _ => self.expr(e),
            },
            _ => self.expr(e),
        }
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            Kind::Int(n) if e.ty == Ty::Float => format!("{n}_f64"),
            Kind::Int(n) => format!("{n}_i64"),
            Kind::Float(n) => format!("{n:?}_f64"),
            Kind::Bool(b) => b.to_string(),
            Kind::Nothing => "None".to_string(),
            Kind::Str(pieces) => match pieces.as_slice() {
                [Piece::Text(t)] => format!("String::from({})", q(t)),
                _ => {
                    let mut template = String::new();
                    let mut args = Vec::new();
                    for p in pieces {
                        match p {
                            Piece::Text(t) => template.push_str(&t.replace('{', "{{").replace('}', "}}")),
                            Piece::Hole(h) => {
                                template.push_str("{}");
                                args.push(format!("core::show(&{})", self.view(h)));
                            }
                        }
                    }
                    format!("format!({}, {})", q(&template), args.join(", "))
                }
            },
            Kind::List(items) => format!("vec![{}]", items.iter().map(|i| self.expr(i)).collect::<Vec<_>>().join(", ")),
            Kind::Map(pairs) => format!("std::collections::BTreeMap::from([{}])", pairs.iter().map(|(k, v)| format!("({}, {})", self.expr(k), self.expr(v))).collect::<Vec<_>>().join(", ")),
            Kind::EmptyList(t) => format!("Vec::<{}>::new()", rust_type(t)),
            Kind::EmptyMap(k, v) => format!("std::collections::BTreeMap::<{}, {}>::new()", rust_type(k), rust_type(v)),
            Kind::NewChannel(t) => format!("core::Channel::<{}>::new()", rust_type(t)),
            Kind::Name(name, args) => self.name(name, args.as_deref().unwrap_or(&[])),
            Kind::Field(inner, field) => match &inner.ty {
                Ty::Record(r) if self.enum_field(r, field).is_some() => format!("{}.{}.as_str().to_string()", self.place(inner), self.field_ident(field)),
                Ty::Record(_) => format!("{}.{}.clone()", self.place(inner), self.field_ident(field)),
                _ => format!("core::any_field(&{}, {})", self.view(inner), q(field)),
            },
            Kind::Binary(op, l, r) => {
                let (a, b) = (self.view(l), self.view(r));
                match op.as_str() {
                    "+" if l.ty == Ty::Str => format!("format!(\"{{}}{{}}\", {a}, {b})"),
                    "/" if l.ty == Ty::Int => format!("core::divide({a}, {b})"),
                    "mod" if l.ty == Ty::Int => format!("core::remainder({a}, {b})"),
                    "mod" => format!("({a} % {b})"),
                    "is" => format!("({a} == {b})"),
                    "is not" => format!("({a} != {b})"),
                    "and" => format!("({a} && {b})"),
                    "or" => format!("({a} || {b})"),
                    "contains" => match &l.ty {
                        Ty::Str => format!("{a}.contains({b}.as_str())"),
                        Ty::Map(..) => format!("{a}.contains_key(&{b})"),
                        _ => format!("{a}.contains(&{b})"),
                    },
                    "+" | "-" | "*" if l.ty == Ty::Int => {
                        let method = match op.as_str() {
                            "+" => "checked_add",
                            "-" => "checked_sub",
                            _ => "checked_mul",
                        };
                        format!("{a}.{method}({b}).unwrap_or_else(|| core::stop(\"A whole number became too large.\"))")
                    }
                    other => format!("({a} {other} {b})"),
                }
            }
            Kind::Not(inner) => format!("(!{})", self.expr(inner)),
            Kind::Negate(inner) => format!("(-{})", self.expr(inner)),
            Kind::At(inner, index) => match &inner.ty {
                Ty::List(_) => format!("core::at(&{}, {})", self.view(inner), self.view(index)),
                Ty::Map(..) => format!("{}.get(&{}).cloned()", self.view(inner), self.view(index)),
                _ if index.ty == Ty::Str => format!("core::any_field(&{}, {}.as_str())", self.view(inner), self.view(index)),
                _ => format!("core::any_index(&{}, {})", self.view(inner), self.view(index)),
            },
            Kind::As(inner, target) => {
                let v = self.view(inner);
                match (&inner.ty, target) {
                    (Ty::Str, Ty::Any) => format!("core::text_as_any(&{v})"),
                    (_, Ty::Any) => format!("core::ToAny::to_any(&{v})"),
                    (Ty::Int, Ty::Float) => format!("({v} as f64)"),
                    (Ty::Float, Ty::Int) => format!("({v} as i64)"),
                    (Ty::Str, Ty::Int) => format!("{v}.trim().parse::<i64>().ok()"),
                    (Ty::Str, Ty::Float) => format!("{v}.trim().parse::<f64>().ok()"),
                    (Ty::Str, Ty::Bool) => format!("{v}.trim().parse::<bool>().ok()"),
                    (Ty::Str, Ty::Str) => format!("Some({v}.clone())"),
                    (Ty::Any, Ty::Str) => format!("core::any_as_string(&{v})"),
                    (Ty::Any, Ty::Int) => format!("core::any_as_integer(&{v})"),
                    (Ty::Any, Ty::Float) => format!("core::any_as_float(&{v})"),
                    (Ty::Any, Ty::Bool) => format!("core::any_as_boolean(&{v})"),
                    _ => self.expr(inner),
                }
            }
            Kind::LengthOf(inner) => format!("core::Len::length(&{})", self.view(inner)),
            Kind::TextOf(inner) => format!("core::show(&{})", self.view(inner)),
            Kind::KeysOf(inner) => format!("{}.keys().cloned().collect::<Vec<_>>()", self.view(inner)),
            Kind::Try(inner) => format!("{}?", self.expr(inner)),
            Kind::Otherwise(l, r) => {
                let fallible = match &l.kind {
                    Kind::Name(n, _) => self.sym.functions.get(n).is_some_and(|f| f.can_fail),
                    Kind::Wait(t) => matches!(t.ty, Ty::Task(_, true)),
                    _ => false,
                };
                if fallible {
                    format!("match {} {{ Ok(value) => value, Err(_) => {} }}", self.expr(l), self.expr(r))
                } else {
                    format!("match {} {{ Some(value) => value, None => {} }}", self.expr(l), self.expr(r))
                }
            }
            Kind::Start(call) => {
                // Arguments are worked out now, in this task, and handed over. Nothing is shared.
                let Kind::Name(name, args) = &call.kind else { return "()".to_string() };
                let sig = &self.sym.functions[name];
                let mut setup = String::new();
                let mut passed = Vec::new();
                for (i, (pname, _)) in sig.params.iter().enumerate() {
                    let value = args.as_deref().unwrap_or(&[]).iter().find(|(l, _)| l == pname).map(|(_, v)| self.expr(v)).unwrap_or_default();
                    let _ = write!(setup, "let a{i} = {value}; ");
                    passed.push(format!("a{i}"));
                }
                format!("{{ {setup}core::Task::start(move || {}({})) }}", func(name), passed.join(", "))
            }
            Kind::Wait(task) => format!("{}.wait()", self.expr(task)),
            Kind::Receive(ch) => format!("{}.receive()", self.expr(ch)),
            Kind::All(data) => format!("store.{}.clone()", crate::gen::snake(data)),
        }
    }

    /// A variable or a field of one, written so that it can be read in place or assigned to.
    fn place(&self, e: &Expr) -> String {
        match &e.kind {
            Kind::Name(n, None) if !self.sym.functions.contains_key(n) && !self.sym.variants.contains_key(n) => var(n),
            Kind::Field(inner, field) if matches!(inner.ty, Ty::Record(_)) => format!("{}.{}", self.place(inner), self.field_ident(field)),
            _ => self.expr(e),
        }
    }

    fn name(&self, name: &str, args: &[(String, Expr)]) -> String {
        let find = |label: &str| args.iter().find(|(l, _)| l == label).map(|(_, v)| v);
        if let Some(sig) = self.sym.functions.get(name) {
            // A local variable with a function's name is refused by the checker, so this is a call.
            let mut passed: Vec<String> = sig.params.iter().map(|(p, _)| find(p).map(|v| self.expr(v)).unwrap_or_default()).collect();
            if sig.builtin {
                return format!("core::b_{name}({})", passed.join(", "));
            }
            if sig.uses_store {
                passed.insert(0, "store".to_string());
            }
            return format!("{}({})", func(name), passed.join(", "));
        }
        if let Some(choice) = self.sym.variants.get(name) {
            let fields = &self.sym.choices[choice].iter().find(|(v, _)| v == name).unwrap().1;
            if fields.is_empty() {
                return format!("{choice}::{}", pascal(name));
            }
            let set: Vec<String> = fields.iter().map(|(f, _)| format!("{}: {}", var(f), find(f).map(|v| self.expr(v)).unwrap_or_default())).collect();
            return format!("{choice}::{} {{ {} }}", pascal(name), set.join(", "));
        }
        if let Some(d) = self.model.data(name) {
            {
                let set: Vec<String> = d
                    .fields
                    .iter()
                    .map(|f| {
                        let value = match (find(&f.name), &f.ty) {
                            (Some(v), model::Ty::Enum(_)) => match &v.kind {
                                Kind::Str(p) => match p.as_slice() {
                                    [Piece::Text(t)] => format!("{}::{}", crate::gen::enum_name(name, &f.name), crate::gen::pascal(t)),
                                    _ => crate::gen::default_expr(name, f),
                                },
                                _ => crate::gen::default_expr(name, f),
                            },
                            (Some(v), _) => self.expr(v),
                            (None, _) => crate::gen::default_expr(name, f),
                        };
                        format!("{}: {value}", self.field_ident(&f.name))
                    })
                    .collect();
                return format!("{name} {{ {} }}", set.join(", "));
            }
        }
        format!("{}.clone()", var(name))
    }

    fn line(&mut self, pad: usize, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "    ".repeat(pad));
    }

    /// The body of an ordinary loop. Inside it, "stop" and "skip" mean that loop.
    fn inner_loop(&mut self, stmts: &[Stmt], pad: usize) {
        if let Some(d) = self.stored_depth.as_mut() {
            *d += 1;
        }
        self.block(stmts, pad);
        if let Some(d) = self.stored_depth.as_mut() {
            *d -= 1;
        }
    }

    fn block(&mut self, stmts: &[Stmt], pad: usize) {
        for s in stmts {
            self.stmt(s, pad);
        }
    }

    fn stmt(&mut self, s: &Stmt, pad: usize) {
        match &s.kind {
            StmtKind::Let { name, declared, value, .. } => {
                let ty = declared.as_ref().map(rust_type).unwrap_or_else(|| "_".into());
                self.line(pad, &format!("let mut {}: {ty} = {};", var(name), self.expr(value)));
            }
            StmtKind::Change { target, value } if matches!(target.kind, Kind::At(..)) => {
                let Kind::At(holder, index) = &target.kind else { return };
                if matches!(holder.ty, Ty::Map(..)) {
                    self.line(pad, &format!("{}.insert({}, {});", self.place(holder), self.expr(index), self.expr(value)));
                } else {
                    self.line(pad, &format!("core::set_at(&mut {}, {}, {});", self.place(holder), self.expr(index), self.expr(value)));
                }
            }
            StmtKind::Change { target, value } => {
                let rhs = match (&target.kind, &value.kind) {
                    // An enum field is assigned one of its options.
                    (Kind::Field(inner, field), Kind::Str(p)) => match (&inner.ty, p.as_slice()) {
                        (Ty::Record(r), [Piece::Text(t)]) if self.enum_field(r, field).is_some() => format!("{}::{}", crate::gen::enum_name(r, field), crate::gen::pascal(t)),
                        _ => self.expr(value),
                    },
                    _ => self.expr(value),
                };
                self.line(pad, &format!("{} = {rhs};", self.place(target)));
            }
            StmtKind::Add { value, list } => self.line(pad, &format!("{}.push({});", self.place(list), self.expr(value))),
            StmtKind::Say(value) => self.line(pad, &format!("println!(\"{{}}\", core::show(&{}));", self.view(value))),
            StmtKind::If { arms, otherwise } => {
                for (i, (cond, body)) in arms.iter().enumerate() {
                    self.line(pad, &format!("{}if {} {{", if i == 0 { "" } else { "} else " }, self.expr(cond)));
                    self.block(body, pad + 1);
                }
                if let Some(body) = otherwise {
                    self.line(pad, "} else {");
                    self.block(body, pad + 1);
                }
                self.line(pad, "}");
            }
            StmtKind::While(cond, body) => {
                self.line(pad, &format!("while {} {{", self.expr(cond)));
                self.inner_loop(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForIn { name, items, body } => {
                self.line(pad, &format!("for {} in {} {{", var(name), self.expr(items)));
                self.inner_loop(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForRange { name, from, to, body } => {
                self.line(pad, &format!("for {} in {}..={} {{", var(name), self.expr(from), self.expr(to)));
                self.inner_loop(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForReceived { name, channel, body } => {
                self.line(pad, &format!("while let Some({}) = {}.receive() {{", var(name), self.expr(channel)));
                self.inner_loop(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::Match { subject, arms, otherwise } => {
                self.line(pad, &format!("match {} {{", self.expr(subject)));
                for (variant, body, _) in arms {
                    let pattern = match &subject.ty {
                        Ty::Maybe(_) if variant == "value" => format!("Some({})", var("value")),
                        Ty::Maybe(_) => "None".to_string(),
                        Ty::Choice(c) => {
                            let fields = self.sym.choices[c].iter().find(|(v, _)| v == variant).map(|(_, f)| f.clone()).unwrap_or_default();
                            if fields.is_empty() { format!("{c}::{}", pascal(variant)) } else { format!("{c}::{} {{ {} }}", pascal(variant), fields.iter().map(|(f, _)| var(f)).collect::<Vec<_>>().join(", ")) }
                        }
                        _ => "_".to_string(),
                    };
                    self.line(pad + 1, &format!("{pattern} => {{"));
                    self.block(body, pad + 2);
                    self.line(pad + 1, "}");
                }
                if let Some(body) = otherwise {
                    self.line(pad + 1, "_ => {");
                    self.block(body, pad + 2);
                    self.line(pad + 1, "}");
                }
                self.line(pad, "}");
            }
            StmtKind::Give(value) => {
                let v = value.as_ref().map(|v| self.expr(v)).unwrap_or_else(|| "()".into());
                self.line(pad, &if self.fails { format!("return Ok({v});") } else { format!("return {v};") });
            }
            // Directly inside a stored loop, leaving the round must still write the row back.
            StmtKind::Stop if self.stored_depth == Some(0) => {
                self.line(pad, "stopped = true;");
                self.line(pad, "break 'row;");
            }
            StmtKind::Skip if self.stored_depth == Some(0) => self.line(pad, "break 'row;"),
            StmtKind::Stop => self.line(pad, "break;"),
            StmtKind::Skip => self.line(pad, "continue;"),
            StmtKind::Forget(_) => self.line(pad, "forget = true;"),
            StmtKind::ForStored { name, data, body } => {
                // The loop works on a copy and writes it back only when it finishes, so a failure
                // part-way through leaves the stored rows exactly as they were.
                let table = crate::gen::snake(data);
                self.line(pad, "{");
                self.line(pad + 1, &format!("let mut rows = store.{table}.clone();"));
                self.line(pad + 1, "let mut at = 0usize;");
                self.line(pad + 1, "let mut stopped = false;");
                self.line(pad + 1, "while at < rows.len() && !stopped {");
                self.line(pad + 2, &format!("let mut {} = rows[at].clone();", var(name)));
                self.line(pad + 2, "let mut forget = false;");
                self.line(pad + 2, "'row: {");
                let outer = self.stored_depth.replace(0);
                self.block(body, pad + 3);
                self.stored_depth = outer;
                self.line(pad + 2, "}");
                self.line(pad + 2, "if forget {");
                self.line(pad + 3, "rows.remove(at);");
                self.line(pad + 2, "} else {");
                self.line(pad + 3, &format!("rows[at] = {data}::from_json(&{}.to_json())?;", var(name)));
                self.line(pad + 3, "at += 1;");
                self.line(pad + 2, "}");
                self.line(pad + 1, "}");
                self.line(pad + 1, &format!("store.{table} = rows;"));
                self.line(pad, "}");
            }
            StmtKind::Fail(value) => self.line(pad, &format!("return Err({});", self.expr(value))),
            StmtKind::Send { value, channel } => self.line(pad, &format!("{}.send({});", self.expr(channel), self.expr(value))),
            StmtKind::Close(channel) => self.line(pad, &format!("{}.close();", self.expr(channel))),
            // A record is checked against its data block on the way in, exactly as a row from outside is.
            StmtKind::Keep(value) => {
                if let Ty::Record(r) = &value.ty {
                    self.line(pad, &format!("store.{}.push({r}::from_json(&{}.to_json())?);", crate::gen::snake(r), self.expr(value)));
                }
            }
            StmtKind::ReplaceAll { data, value } => {
                self.line(pad, "{");
                self.line(pad + 1, &format!("let rows = {};", self.expr(value)));
                self.line(pad + 1, "for row in &rows {");
                self.line(pad + 2, &format!("{data}::from_json(&row.to_json())?;"));
                self.line(pad + 1, "}");
                self.line(pad + 1, &format!("store.{} = rows;", crate::gen::snake(data)));
                self.line(pad, "}");
            }
            StmtKind::Attempt { body, handler } => {
                // The attempt is a small function of its own: a failure inside it ends it, and only it.
                self.line(pad, "match (|| -> Result<(), String> {");
                let outer = std::mem::replace(&mut self.fails, true);
                let outer_stored = self.stored_depth.take();
                self.block(body, pad + 1);
                self.fails = outer;
                self.stored_depth = outer_stored;
                self.line(pad + 1, "Ok(())");
                self.line(pad, "})() {");
                self.line(pad + 1, "Ok(()) => {}");
                self.line(pad + 1, &format!("Err({}) => {{", var("problem")));
                self.block(handler, pad + 2);
                self.line(pad + 1, "}");
                self.line(pad, "}");
            }
            StmtKind::Expr(e) => self.line(pad, &format!("let _ = {};", self.expr(e))),
        }
    }
}

pub fn rust(model: &Model, sym: &Symbols, functions: &[Function], choices: &[Choice]) -> String {
    let mut o = String::new();
    for c in choices {
        let _ = writeln!(o, "#[derive(Clone, Debug, PartialEq)]\npub enum {} {{", c.name);
        for (v, fields) in &c.variants {
            if fields.is_empty() {
                let _ = writeln!(o, "    {},", pascal(v));
            } else {
                let _ = writeln!(o, "    {} {{ {} }},", pascal(v), fields.iter().map(|(f, t)| format!("{}: {}", var(f), rust_type(t))).collect::<Vec<_>>().join(", "));
            }
        }
        let _ = writeln!(o, "}}\n\nimpl core::Show for {} {{\n    fn show(&self) -> String {{\n        match self {{", c.name);
        for (v, fields) in &c.variants {
            if fields.is_empty() {
                let _ = writeln!(o, "            {}::{} => String::from({}),", c.name, pascal(v), q(v));
            } else {
                let names: Vec<String> = fields.iter().map(|(f, _)| var(f)).collect();
                let template = format!("{v} with {}", fields.iter().map(|(f, _)| format!("{f} {{}}")).collect::<Vec<_>>().join(", "));
                let _ = writeln!(o, "            {}::{} {{ {} }} => format!({}, {}),", c.name, pascal(v), names.join(", "), q(&template), names.iter().map(|n| format!("core::show({n})")).collect::<Vec<_>>().join(", "));
            }
        }
        let _ = writeln!(o, "        }}\n    }}\n}}\n");
    }
    // Data blocks can be said and can become "anything".
    for d in &model.data {
        let _ = writeln!(o, "impl core::Show for {0} {{\n    fn show(&self) -> String {{\n        self.to_json().to_string()\n    }}\n}}\n\nimpl core::ToAny for {0} {{\n    fn to_any(&self) -> Value {{\n        self.to_json()\n    }}\n}}\n", d.name);
    }
    for f in functions {
        let mut params: Vec<String> = f.params.iter().map(|(n, t)| format!("mut {}: {}", var(n), rust_type(t))).collect();
        if f.uses_store {
            params.insert(0, "store: &mut Store".to_string());
        }
        let _ = writeln!(o, "pub fn {}({}) -> {} {{", func(&f.name), params.join(", "), result_type(&f.gives, f.can_fail));
        let mut e = Emitter { sym, model, fails: f.can_fail, out: String::new(), stored_depth: None };
        e.block(&f.body, 1);
        o.push_str(&e.out);
        // The checker has shown that a function which gives a value always reaches "give".
        match (&f.gives, f.can_fail) {
            (Ty::Nothing, true) => o.push_str("    Ok(())\n"),
            (Ty::Nothing, false) => {}
            _ => o.push_str("    unreachable!(\"every path gives a value\")\n"),
        }
        o.push_str("}\n\n");
    }
    // The entry point the runtime calls for "run".
    let _ = writeln!(o, "pub const HAS_MAIN: bool = {};\n", functions.iter().any(|f| f.name == "main"));
    o.push_str("pub fn clear_main() -> Option<i32> {\n");
    match functions.iter().find(|f| f.name == "main") {
        Some(f) => {
            // A main that touches stored data opens it first and saves what it changed.
            if f.uses_store {
                o.push_str("    let mut app = runtime::App::open();\n");
            }
            let call = if f.uses_store { "f_main(&mut app.store)" } else { "f_main()" };
            let save = if f.changes_store { "app.save();\n            " } else { "" };
            if f.can_fail {
                let _ = writeln!(o, "    match {call} {{\n        Ok(()) => {{\n            {save}Some(0)\n        }}\n        Err(problem) => {{\n            eprintln!(\"Failed: {{problem}}\");\n            Some(1)\n        }}\n    }}");
            } else {
                let _ = writeln!(o, "    {call};\n    {}Some(0)", save.trim_end().to_string() + if save.is_empty() { "" } else { "\n    " });
            }
        }
        None => o.push_str("    None\n"),
    }
    o.push_str("}\n\n");
    o
}

/// One checked expression as Rust, for use outside a function body. `store` must be in scope there.
pub fn expression(model: &Model, sym: &Symbols, e: &Expr) -> String {
    Emitter { sym, model, fails: false, out: String::new(), stored_depth: None }.expr(e)
}
