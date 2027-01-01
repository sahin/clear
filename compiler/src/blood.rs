//! Checked core-language programs to Blood.
//!
//! Blood then compiles that Blood to native code. Clear still copies a value when
//! it is read, so two names never share one value. Channels and tasks are handles.

use crate::lang::*;
use crate::model::{self, Model};
use crate::types::Symbols;
use std::cell::RefCell;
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

fn var(name: &str) -> String {
    format!("v_{name}")
}

fn func(name: &str) -> String {
    format!("f_{name}")
}

pub fn blood_type(t: &Ty) -> String {
    match t {
        Ty::Str => "str".into(),
        Ty::Int => "i64".into(),
        Ty::Float => "f64".into(),
        Ty::Bool => "bool".into(),
        Ty::Any => "std.json.Value".into(),
        Ty::Nothing | Ty::Unknown => "()".into(),
        Ty::List(t) => format!("Vec<{}>", blood_type(t)),
        Ty::Map(k, v) => format!("std.BTreeMap<{}, {}>", blood_type(k), blood_type(v)),
        Ty::Maybe(t) => format!("Option<{}>", blood_type(t)),
        Ty::Channel(_) => "Chan".into(),
        Ty::Task(_, _) => "Job".into(),
        Ty::Record(n) | Ty::Choice(n) => n.clone(),
    }
}

fn result_type(t: &Ty, _fails: bool) -> String {
    blood_type(t)
}

fn starts_task(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| stmt_starts(s))
}

fn stmt_starts(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Let { value, .. } | StmtKind::Say(value) | StmtKind::Fail(value) | StmtKind::Expr(value) | StmtKind::Send { value, .. } | StmtKind::Add { value, .. } => expr_starts(value),
        StmtKind::Change { target, value } => expr_starts(target) || expr_starts(value),
        StmtKind::If { arms, otherwise } => arms.iter().any(|(_, b)| starts_task(b)) || otherwise.as_ref().is_some_and(|b| starts_task(b)),
        StmtKind::While(_, body) | StmtKind::ForIn { body, .. } | StmtKind::ForRange { body, .. } | StmtKind::ForReceived { body, .. } => starts_task(body),
        StmtKind::Match { arms, otherwise, .. } => arms.iter().any(|(_, b, _)| starts_task(b)) || otherwise.as_ref().is_some_and(|b| starts_task(b)),
        StmtKind::Give(v) => v.as_ref().is_some_and(expr_starts),
        StmtKind::Attempt { body, handler } => starts_task(body) || starts_task(handler),
        StmtKind::Close(e) => expr_starts(e),
        StmtKind::Stop | StmtKind::Skip => false,
    }
}

fn expr_starts(e: &Expr) -> bool {
    match &e.kind {
        Kind::Start(_) => true,
        Kind::List(xs) => xs.iter().any(expr_starts),
        Kind::Map(ps) => ps.iter().any(|(k, v)| expr_starts(k) || expr_starts(v)),
        Kind::Name(_, args) => args.as_ref().is_some_and(|a| a.iter().any(|(_, v)| expr_starts(v))),
        Kind::Field(a, _) | Kind::Not(a) | Kind::Negate(a) | Kind::As(a, _) | Kind::LengthOf(a) | Kind::TextOf(a) | Kind::KeysOf(a) | Kind::Try(a) | Kind::Wait(a) | Kind::Receive(a) => expr_starts(a),
        Kind::Binary(_, a, b) | Kind::At(a, b) | Kind::Otherwise(a, b) => expr_starts(a) || expr_starts(b),
        _ => false,
    }
}

pub fn start_outside_main(functions: &[Function]) -> Option<String> {
    functions.iter().find(|f| f.name != "main" && starts_task(&f.body)).map(|f| f.name.clone())
}

struct Emitter<'a> {
    sym: &'a Symbols<'a>,
    model: &'a Model,
    fails: bool,
    out: String,
    sites: RefCell<Vec<String>>,
}

impl<'a> Emitter<'a> {
    fn default_value(&self, _data: &str, f: &model::Field) -> String {
        match (&f.default, &f.ty) {
            (Some(model::Lit::Str(s)), model::Ty::Enum(_)) => q(s),
            (Some(model::Lit::Str(s)), _) => q(s),
            (Some(model::Lit::Num(n)), model::Ty::Int) => format!("{}i64", *n as i64),
            (Some(model::Lit::Num(n)), _) => format!("{n:?}f64"),
            (Some(model::Lit::Bool(b)), _) => b.to_string(),
            (None, model::Ty::Str) | (None, model::Ty::Enum(_)) => "\"\"".into(),
            (None, model::Ty::Int) => "0i64".into(),
            (None, model::Ty::Float) => "0.0f64".into(),
            (None, model::Ty::Bool) => "false".into(),
        }
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            Kind::Int(n) if e.ty == Ty::Float => format!("{n}.0f64"),
            Kind::Int(n) => format!("{n}i64"),
            Kind::Float(n) => format!("{n:?}f64"),
            Kind::Bool(b) => b.to_string(),
            Kind::Nothing => ".None".into(),
            Kind::Str(pieces) => self.text(pieces),
            Kind::List(items) => {
                if items.is_empty() {
                    format!("Vec.new<{}>()", blood_type(match &e.ty { Ty::List(t) => t, _ => &Ty::Unknown }))
                } else {
                    format!("[{}].to_vec()", items.iter().map(|i| self.expr(i)).collect::<Vec<_>>().join(", "))
                }
            }
            Kind::Map(pairs) => {
                let (k, v) = match &e.ty {
                    Ty::Map(k, v) => (blood_type(k), blood_type(v)),
                    _ => ("str".into(), "i64".into()),
                };
                let mut s = format!("{{\n    let m: std.BTreeMap<{k}, {v}> = std.BTreeMap.new()\n");
                for (key, val) in pairs {
                    let _ = writeln!(s, "    m.insert({}, {})", self.expr(key), self.expr(val));
                }
                s.push_str("    m\n}");
                s
            }
            Kind::EmptyList(t) => format!("Vec.new<{}>()", blood_type(t)),
            Kind::EmptyMap(k, v) => format!("std.BTreeMap.new<{}, {}>()", blood_type(k), blood_type(v)),
            Kind::NewChannel(t) => format!("chan_new<{}>(clear_later)", blood_type(t)),
            Kind::Name(name, args) => self.name(name, args.as_deref().unwrap_or(&[])),
            Kind::Field(inner, field) => match &inner.ty {
                Ty::Record(_) => format!("{}.{}.clone()", self.place(inner), field),
                _ => format!("any_field({}, {})", self.expr(inner), q(field)),
            },
            Kind::Binary(op, l, r) => {
                let (a, b) = (self.expr(l), self.expr(r));
                match op.as_str() {
                    "+" if l.ty == Ty::Str => format!("join_text({a}, {b})"),
                    "/" if l.ty == Ty::Int => format!("divide({a}, {b})"),
                    "mod" if l.ty == Ty::Int => format!("remainder({a}, {b})"),
                    "mod" => format!("({a} % {b})"),
                    "is" => format!("({a} == {b})"),
                    "is not" => format!("({a} != {b})"),
                    "and" => format!("({a} && {b})"),
                    "or" => format!("({a} || {b})"),
                    "contains" => match &l.ty {
                        Ty::Str => format!("{a}.contains({b})"),
                        Ty::Map(..) => format!("{a}.contains({b})"),
                        _ => format!("list_contains({a}, {b})"),
                    },
                    other => format!("({a} {other} {b})"),
                }
            }
            Kind::Not(inner) => format!("(!{})", self.expr(inner)),
            Kind::Negate(inner) => format!("(-{})", self.expr(inner)),
            Kind::At(inner, index) => match &inner.ty {
                Ty::List(_) => format!("at({}, {})", self.expr(inner), self.expr(index)),
                Ty::Map(..) => format!("{}.get_cloned({})", self.expr(inner), self.expr(index)),
                _ if index.ty == Ty::Str => format!("any_field({}, {})", self.expr(inner), self.expr(index)),
                _ => format!("any_index({}, {})", self.expr(inner), self.expr(index)),
            },
            Kind::As(inner, target) => {
                let v = self.expr(inner);
                match (&inner.ty, target) {
                    (Ty::Str, Ty::Any) => format!("text_as_any({v})"),
                    (Ty::Any, Ty::Any) => v,
                    (_, Ty::Any) => self.to_any(inner),
                    (Ty::Int, Ty::Float) => format!("({v}).to_f64()"),
                    (Ty::Float, Ty::Int) => format!("({v}).to_i64()"),
                    (Ty::Str, Ty::Int) => format!("parse_int({v})"),
                    (Ty::Str, Ty::Float) => format!("parse_float({v})"),
                    (Ty::Str, Ty::Bool) => format!("parse_bool({v})"),
                    (Ty::Str, Ty::Str) => format!(".Some({v})"),
                    (Ty::Any, Ty::Str) => format!("any_as_string({v})"),
                    (Ty::Any, Ty::Int) => format!("any_as_integer({v})"),
                    (Ty::Any, Ty::Float) => format!("any_as_float({v})"),
                    (Ty::Any, Ty::Bool) => format!("any_as_boolean({v})"),
                    _ => v,
                }
            }
            Kind::LengthOf(inner) => match &inner.ty {
                Ty::Str => format!("length_of_text({})", self.expr(inner)),
                Ty::Map(..) => format!("length_of_map({})", self.expr(inner)),
                _ => format!("length_of_list({})", self.expr(inner)),
            },
            Kind::TextOf(inner) => format!("ClearShow.clear_show({})", self.expr(inner)),
            Kind::KeysOf(inner) => format!("{}.keys_cloned()", self.expr(inner)),
            Kind::Try(inner) => format!("{}?", self.expr(inner)),
            Kind::Otherwise(l, r) => {
                let fallible = match &l.kind {
                    Kind::Name(n, _) => self.sym.functions.get(n).is_some_and(|f| f.can_fail),
                    Kind::Wait(t) => matches!(t.ty, Ty::Task(_, true)),
                    Kind::Try(_) => true,
                    _ => false,
                };
                if fallible {
                    format!("(try {{ {}? }} catch {{ Problem {{ .. }} => {} }})", self.expr(l), self.expr(r))
                } else {
                    format!("({} ?? {})", self.expr(l), self.expr(r))
                }
            }
            Kind::Start(call) => self.start(call),
            Kind::Wait(task) => {
                let fails = matches!(task.ty, Ty::Task(_, true));
                let inner = match &task.ty {
                    Ty::Task(t, _) => blood_type(t),
                    _ => "()".into(),
                };
                if fails {
                    format!("job_wait_result<{inner}>({})", self.expr(task))
                } else {
                    format!("job_wait<{inner}>({})", self.expr(task))
                }
            }
            Kind::Receive(ch) => {
                let inner = match &ch.ty {
                    Ty::Channel(t) => blood_type(t),
                    _ => "()".into(),
                };
                format!("chan_recv<{inner}>({})", self.expr(ch))
            }
        }
    }

    fn text(&self, pieces: &[Piece]) -> String {
        match pieces {
            [Piece::Text(t)] => q(t),
            _ => {
                let parts: Vec<String> = pieces
                    .iter()
                    .map(|p| match p {
                        Piece::Text(t) => q(t),
                        Piece::Hole(h) => format!("ClearShow.clear_show({})", self.expr(h)),
                    })
                    .collect();
                format!("join_shown([{}])", parts.join(", "))
            }
        }
    }

    fn to_any(&self, e: &Expr) -> String {
        let v = self.expr(e);
        match &e.ty {
            Ty::Str => format!("to_any_str({v})"),
            Ty::Int => format!("to_any_i64({v})"),
            Ty::Float => format!("to_any_f64({v})"),
            Ty::Bool => format!("to_any_bool({v})"),
            Ty::Any => format!("to_any_any({v})"),
            Ty::Maybe(t) => format!("to_any_opt({v}) {{ x => {} }}", self.to_any_name("x", t)),
            Ty::List(t) => format!("to_any_list({v}) {{ x => {} }}", self.to_any_name("x", t)),
            Ty::Map(_, t) => format!("to_any_map({v}) {{ x => {} }}", self.to_any_name("x", t)),
            Ty::Record(n) => format!("{n}_to_any({v})"),
            Ty::Choice(_) => format!("text_as_any(ClearShow.clear_show({v}))"),
            _ => format!("text_as_any(ClearShow.clear_show({v}))"),
        }
    }

    fn to_any_name(&self, name: &str, t: &Ty) -> String {
        match t {
            Ty::Str => format!("to_any_str({name})"),
            Ty::Int => format!("to_any_i64({name})"),
            Ty::Float => format!("to_any_f64({name})"),
            Ty::Bool => format!("to_any_bool({name})"),
            Ty::Any => format!("to_any_any({name})"),
            Ty::Record(n) => format!("{n}_to_any({name})"),
            _ => format!("text_as_any(ClearShow.clear_show({name}))"),
        }
    }

    fn start(&self, call: &Expr) -> String {
        let Kind::Name(name, args) = &call.kind else { return "job_new<()>(clear_later)".into() };
        let Some(sig) = self.sym.functions.get(name) else { return "job_new<()>(clear_later)".into() };
        let site = self.sites.borrow().len();
        let mut setup = String::new();
        let mut packed = String::from("let packed = Vec.new<u64>()\n    ");
        let mut snapped = String::new();
        let mut passed = Vec::new();
        for (i, (pname, ty)) in sig.params.iter().enumerate() {
            let value = args.as_deref().unwrap_or(&[]).iter().find(|(l, _)| l == pname).map(|(_, v)| self.expr(v)).unwrap_or_default();
            // Every argument is boxed so the same runner can start the job on a thread or from the queue.
            let stored = if matches!(ty, Ty::Int | Ty::Float | Ty::Bool) {
                format!("stash({value})")
            } else {
                format!("stash(move {value})")
            };
            let _ = write!(setup, "let a{i} = {stored}\n    ");
            let _ = write!(packed, "packed.push(a{i})\n    ");
            let _ = write!(snapped, "    let a{i} = snap<{}>(args.get_cloned({i}u64) ?? 0u64)\n", blood_type(ty));
            passed.push(format!("a{i}"));
        }
        let gives = blood_type(&sig.gives);
        let job = format!("job_new<{gives}>(clear_later)");
        let call = format!("{}({})", func(name), passed.join(", "));
        let body = if sig.can_fail {
            format!("match (try {{ {call}? }}) {{\n        .Ok(v) => job_ok(Job {{ id: job, later: 0u64 }}, v)\n        .Err(e) => job_fail<{gives}>(Job {{ id: job, later: 0u64 }}, e.message)\n    }}")
        } else if sig.gives == Ty::Nothing {
            format!("{call}\n        job_ok(Job {{ id: job, later: 0u64 }}, ())")
        } else {
            format!("job_ok(Job {{ id: job, later: 0u64 }}, {call})")
        };
        self.sites.borrow_mut().push(format!("    if site == {site}u64 {{\n{snapped}        {body}\n        return\n    }}\n"));
        format!("{{\n    {setup}{packed}    let started = {job}\n    let started_id = started.id\n    let packed_id = stash(move packed)\n    if std.os.target() is .Wasm {{\n        later_add(clear_later, started_id, {site}u64, snap<Vec<u64>>(packed_id))\n    }} else {{\n        clear_forks.push_linear(fork {{\n            clear_run_one(started_id, {site}u64, snap<Vec<u64>>(packed_id))\n        }})\n    }}\n    started\n}}")
    }

    fn place(&self, e: &Expr) -> String {
        match &e.kind {
            Kind::Name(n, None) if !self.sym.functions.contains_key(n) && !self.sym.variants.contains_key(n) => var(n),
            Kind::Field(inner, field) if matches!(inner.ty, Ty::Record(_)) => format!("{}.{}", self.place(inner), field),
            _ => self.expr(e),
        }
    }

    fn name(&self, name: &str, args: &[(String, Expr)]) -> String {
        let find = |label: &str| args.iter().find(|(l, _)| l == label).map(|(_, v)| v);
        if let Some(sig) = self.sym.functions.get(name) {
            let passed: Vec<String> = sig.params.iter().map(|(p, _)| find(p).map(|v| format!("({}).clone()", self.expr(v))).unwrap_or_default()).collect();
            return format!("{}({})", func(name), passed.join(", "));
        }
        if let Some(choice) = self.sym.variants.get(name) {
            let fields = &self.sym.choices[choice].iter().find(|(v, _)| v == name).unwrap().1;
            if fields.is_empty() {
                return format!("{choice}.{}", pascal(name));
            }
            let set: Vec<String> = fields.iter().map(|(f, _)| format!("{f}: {}", find(f).map(|v| self.expr(v)).unwrap_or_default())).collect();
            return format!("{choice}.{} {{ {} }}", pascal(name), set.join(", "));
        }
        if let Some(d) = self.model.data(name) {
            let set: Vec<String> = d
                .fields
                .iter()
                .map(|f| {
                    let value = match find(&f.name) {
                        Some(v) => self.expr(v),
                        None => self.default_value(name, f),
                    };
                    format!("{}: {value}", f.name)
                })
                .collect();
            return format!("{name} {{ {} }}", set.join(", "));
        }
        format!("{}.clone()", var(name))
    }

    fn line(&mut self, pad: usize, text: &str) {
        let indent = "    ".repeat(pad);
        for (i, part) in text.split('\n').enumerate() {
            if i == 0 {
                let _ = writeln!(self.out, "{indent}{part}");
            } else if part.is_empty() {
                let _ = writeln!(self.out);
            } else {
                let _ = writeln!(self.out, "{indent}{part}");
            }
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
                let ty = declared.as_ref().map(blood_type).unwrap_or_else(|| blood_type(&value.ty));
                if ty == "()" || ty == "unknown" {
                    self.line(pad, &format!("let {} = {}", var(name), self.expr(value)));
                } else {
                    self.line(pad, &format!("let {}: {ty} = {}", var(name), self.expr(value)));
                }
            }
            StmtKind::Change { target, value } if matches!(target.kind, Kind::At(..)) => {
                let Kind::At(holder, index) = &target.kind else { return };
                if matches!(holder.ty, Ty::Map(..)) {
                    self.line(pad, &format!("{}.insert({}, {})", self.place(holder), self.expr(index), self.expr(value)));
                } else {
                    self.line(pad, &format!("set_at(mut {}, {}, {})", self.place(holder), self.expr(index), self.expr(value)));
                }
            }
            StmtKind::Change { target, value } => {
                self.line(pad, &format!("{} = {}", self.place(target), self.expr(value)));
            }
            StmtKind::Add { value, list } => self.line(pad, &format!("{}.push({})", self.place(list), self.expr(value))),
            StmtKind::Say(value) => self.line(pad, &format!("say(ClearShow.clear_show({}))", self.expr(value))),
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
                self.block(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForIn { name, items, body } => {
                self.line(pad, &format!("for {} in {} {{", var(name), self.expr(items)));
                self.block(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForRange { name, from, to, body } => {
                self.line(pad, &format!("for {} in ({})..=({}) {{", var(name), self.expr(from), self.expr(to)));
                self.block(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::ForReceived { name, channel, body } => {
                let inner = match &channel.ty {
                    Ty::Channel(t) => blood_type(t),
                    _ => "()".into(),
                };
                self.line(pad, "while true {");
                self.line(pad + 1, &format!("let got = chan_recv<{inner}>({})", self.expr(channel)));
                self.line(pad + 1, &format!("let .Some({}) = got else {{ break }}", var(name)));
                self.block(body, pad + 1);
                self.line(pad, "}");
            }
            StmtKind::Match { subject, arms, otherwise } => {
                self.line(pad, &format!("match {} {{", self.expr(subject)));
                for (variant, body, _) in arms {
                    let pattern = match &subject.ty {
                        Ty::Maybe(_) if variant == "value" => format!(".Some({})", var("value")),
                        Ty::Maybe(_) => ".None".into(),
                        Ty::Choice(c) => {
                            let fields = self.sym.choices[c].iter().find(|(v, _)| v == variant).map(|(_, f)| f.clone()).unwrap_or_default();
                            if fields.is_empty() {
                                format!(".{}", pascal(variant))
                            } else {
                                format!(".{} {{ {} }}", pascal(variant), fields.iter().map(|(f, _)| format!("{f}")).collect::<Vec<_>>().join(", "))
                            }
                        }
                        _ => "_".into(),
                    };
                    self.line(pad + 1, &format!("{pattern} => {{"));
                    // Bind choice fields to the names Clear uses inside `when`.
                    if let Ty::Choice(c) = &subject.ty {
                        if let Some((_, fields)) = self.sym.choices[c].iter().find(|(v, _)| v == variant) {
                            for (f, t) in fields {
                                self.line(pad + 2, &format!("let {}: {} = {f}.clone()", var(f), blood_type(t)));
                            }
                        }
                    }
                    if variant == "value" {
                        if let Ty::Maybe(t) = &subject.ty {
                            self.line(pad + 2, &format!("let {}: {} = {}.clone()", var("value"), blood_type(t), var("value")));
                        }
                    }
                    self.block(body, pad + 2);
                    self.line(pad + 1, "}");
                }
                if let Some(body) = otherwise {
                    self.line(pad + 1, "_ => {");
                    self.block(body, pad + 2);
                    self.line(pad + 1, "}");
                } else if matches!(subject.ty, Ty::Maybe(_) | Ty::Choice(_)) {
                    // Exhaustive matches need no otherwise.
                } else {
                    self.line(pad + 1, "_ => {}");
                }
                self.line(pad, "}");
            }
            StmtKind::Give(value) => {
                let v = value.as_ref().map(|v| self.expr(v)).unwrap_or_else(|| "()".into());
                self.line(pad, &format!("return {v}"));
            }
            StmtKind::Stop => self.line(pad, "break"),
            StmtKind::Skip => self.line(pad, "continue"),
            StmtKind::Fail(value) => self.line(pad, &format!("fail Problem {{ message: {} }}", self.expr(value))),
            StmtKind::Send { value, channel } => {
                let inner = match &channel.ty {
                    Ty::Channel(t) => blood_type(t),
                    _ => "()".into(),
                };
                self.line(pad, &format!("chan_send<{inner}>({}, {})", self.expr(channel), self.expr(value)));
            }
            StmtKind::Close(channel) => {
                let inner = match &channel.ty {
                    Ty::Channel(t) => blood_type(t),
                    _ => "()".into(),
                };
                self.line(pad, &format!("chan_close<{inner}>({})", self.expr(channel)));
            }
            StmtKind::Attempt { body, handler } => {
                self.line(pad, "match (try {");
                let outer = std::mem::replace(&mut self.fails, true);
                self.block(body, pad + 1);
                self.fails = outer;
                self.line(pad + 1, "()");
                self.line(pad, "}) {");
                self.line(pad + 1, ".Ok(_) => {}");
                self.line(pad + 1, &format!(".Err({}) => {{", var("problem")));
                self.line(pad + 2, &format!("let {} = {}.message.clone()", var("problem"), var("problem")));
                self.block(handler, pad + 2);
                self.line(pad + 1, "}");
                self.line(pad, "}");
            }
            StmtKind::Expr(e) => self.line(pad, &format!("let _ = {}", self.expr(e))),
        }
    }
}

pub fn blood(model: &Model, sym: &Symbols, functions: &[Function], choices: &[Choice], source_name: &str) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "// Generated by the Clear compiler from {source_name}. Do not edit: change the .clear file and build again.\n");
    let _ = writeln!(o, "namespace clear\n");
    o.push_str(include_str!("../runtime/core.blood"));
    o.push('\n');

    for c in choices {
        let _ = writeln!(o, "@derive(Show)\npub enum {} {{", c.name);
        for (v, fields) in &c.variants {
            if fields.is_empty() {
                let _ = writeln!(o, "    {}", pascal(v));
            } else {
                let _ = writeln!(o, "    {} {{ {} }}", pascal(v), fields.iter().map(|(f, t)| format!("{f}: {}", blood_type(t))).collect::<Vec<_>>().join(", "));
            }
        }
        let _ = writeln!(o, "}}\n");
        let _ = writeln!(o, "impl ClearShow for {} {{", c.name);
        let _ = writeln!(o, "    fn clear_show(x: {}) -> str {{", c.name);
        let _ = writeln!(o, "        match x {{");
        for (v, fields) in &c.variants {
            if fields.is_empty() {
                let _ = writeln!(o, "            .{} => {}", pascal(v), q(v));
            } else {
                let mut parts = vec![q(&format!("{v} with "))];
                for (i, (f, _)) in fields.iter().enumerate() {
                    if i > 0 {
                        parts.push(q(", "));
                    }
                    parts.push(q(&format!("{f} ")));
                    parts.push(format!("ClearShow.clear_show(x_f_{f})"));
                }
                let text = format!("join_shown([{}])", parts.join(", "));
                let binds: Vec<String> = fields.iter().map(|(f, _)| format!("{f}")).collect();
                let _ = writeln!(o, "            .{} {{ {} }} => {{", pascal(v), binds.join(", "));
                for f in &binds {
                    let _ = writeln!(o, "                let x_f_{f} = {f}.clone()");
                }
                let _ = writeln!(o, "                {text}");
                let _ = writeln!(o, "            }}");
            }
        }
        let _ = writeln!(o, "        }}\n    }}\n}}\n");
    }

    for d in &model.data {
        let _ = writeln!(o, "@derive(Show)\npub struct {} {{", d.name);
        for f in &d.fields {
            let ty = match f.ty {
                model::Ty::Str | model::Ty::Enum(_) => "str",
                model::Ty::Int => "i64",
                model::Ty::Float => "f64",
                model::Ty::Bool => "bool",
            };
            let _ = writeln!(o, "    {}: {ty}", f.name);
        }
        let _ = writeln!(o, "}}\n");
        let _ = writeln!(o, "impl ClearShow for {} {{", d.name);
        let _ = writeln!(o, "    fn clear_show(x: {}) -> str {{ {}_to_any(x).encode() }}\n}}\n", d.name, d.name);
        let _ = writeln!(o, "pub fn {0}_to_any(x: {0}) -> std.json.Value {{", d.name);
        let _ = writeln!(o, "    let parts: Vec<str> = []");
        for (i, f) in d.fields.iter().enumerate() {
            let val = match f.ty {
                model::Ty::Str | model::Ty::Enum(_) => format!("json_quote(x.{})", f.name),
                model::Ty::Int | model::Ty::Float | model::Ty::Bool => format!("std.text.show(x.{})", f.name),
            };
            let comma = if i == 0 { "" } else { "," };
            let _ = writeln!(o, "    parts.push({})", q(&format!("{comma}\"{}\":", f.name)));
            let _ = writeln!(o, "    parts.push({val})");
        }
        let _ = writeln!(o, "    let text = \"{{\"");
        let _ = writeln!(o, "    for part in parts {{");
        let _ = writeln!(o, "        text.push(part)");
        let _ = writeln!(o, "    }}");
        let _ = writeln!(o, "    text.push(\"}}\")");
        let _ = writeln!(o, "    std.json.Value.parse(text) catch {{ std.json.Bad {{ .. }} => std.json.Value.Null }}");
        let _ = writeln!(o, "}}\n");
    }

    for f in functions {
        let params: Vec<String> = f.params.iter().map(|(n, t)| format!("{}: {}", var(n), blood_type(t))).collect();
        let fails = if f.can_fail { " fails { Problem }" } else { "" };
        let ret = result_type(&f.gives, f.can_fail);
        if f.name == "main" {
            continue;
        }
        let _ = writeln!(o, "pub fn {}({}) -> {ret} needs {{ std.sys.Stdio, std.tasks.Tasks }}{fails} {{", func(&f.name), params.join(", "));
        // Parameters arrive borrowed. Copy them so the body can treat every name as its own value.
        for (n, t) in &f.params {
            if !matches!(t, Ty::Int | Ty::Float | Ty::Bool | Ty::Channel(_) | Ty::Task(_, _)) {
                let _ = writeln!(o, "    let {} = {}.clone()", var(n), var(n));
            }
        }
        let mut e = Emitter { sym, model, fails: f.can_fail, out: String::new(), sites: RefCell::new(Vec::new()) };
        e.block(&f.body, 1);
        o.push_str(&e.out);
        match &f.gives {
            Ty::Nothing => o.push_str("    ()\n"),
            _ => o.push_str("    stop_value()\n"),
        }
        o.push_str("}\n\n");
    }

    o.push_str("fn stop_value<T: std.Clone>() -> T {\n    let empty: Vec<T> = []\n    empty[0].clone()\n}\n\n");

    let main_fn = functions.iter().find(|f| f.name == "main");
    let mut main_emitter = main_fn.map(|f| Emitter { sym, model, fails: f.can_fail, out: String::new(), sites: RefCell::new(Vec::new()) });
    if let (Some(f), Some(e)) = (main_fn, main_emitter.as_mut()) {
        e.block(&f.body, 3 + if f.can_fail { 1 } else { 0 });
    }
    let sites = main_emitter.as_ref().map(|e| e.sites.borrow().clone()).unwrap_or_default();
    let main_body = main_emitter.map(|e| e.out).unwrap_or_default();

    let _ = writeln!(o, "fn clear_run_one(job: u64, site: u64, args: Vec<u64>) needs {{ std.sys.Stdio, std.tasks.Tasks }} {{");
    o.push_str("    let _ = args\n");
    o.push_str("    let _ = job\n");
    o.push_str("    let _ = site\n");
    for site in &sites {
        o.push_str(site);
    }
    o.push_str("}\n\n");
    o.push_str("fn clear_pump(later: u64) -> bool needs { std.sys.Stdio, std.tasks.Tasks } {\n");
    o.push_str("    let ran = false\n");
    o.push_str("    loop {\n");
    o.push_str("        match later_take(later) {\n");
    o.push_str("            .Some(item) => {\n");
    o.push_str("                clear_run_one(item.job, item.site, item.args.clone())\n");
    o.push_str("                ran = true\n");
    o.push_str("            }\n");
    o.push_str("            .None => return ran\n");
    o.push_str("        }\n");
    o.push_str("    }\n");
    o.push_str("    ran\n");
    o.push_str("}\n\n");

    let _ = writeln!(o, "pub fn main() -> u8 needs {{ std.sys.Stdio }} {{");
    o.push_str("    let clear_later = later_boot()\n");
    o.push_str("    provide { std.tasks.PoolTasks } {\n        scope {\n            let clear_forks = Vec.new_linear<std.tasks.Task<(), std.tasks.NoError>>()\n");
    match main_fn {
        Some(f) => {
            if f.can_fail {
                o.push_str("            let outcome = try {\n");
            }
            o.push_str(&main_body);
            if f.can_fail {
                o.push_str("                ()\n");
                o.push_str("            }\n");
                o.push_str("            match outcome {\n");
                o.push_str("                .Ok(_) => {}\n");
                o.push_str("                .Err(problem) => {\n");
                o.push_str("                    say(\"Failed: ${problem.message}\")\n");
                o.push_str("                    return 1u8\n");
                o.push_str("                }\n");
                o.push_str("            }\n");
            }
        }
        None => {}
    }
    o.push_str("            let _ = clear_pump(clear_later)\n");
    o.push_str("            std.Vec.drain_with(move clear_forks) { move t => t.join_ok() }\n        }\n    }\n");
    o.push_str("    0u8\n");
    o.push_str("}\n");
    o
}

pub fn package_blood(name: &str) -> String {
    format!("Package {{\n    name: \"{name}\"\n    version: \"0.1.0\"\n    entry: \"clear.main\"\n}}\n")
}
