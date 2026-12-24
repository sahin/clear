//! Type checking for the core language. Fills in the type of every expression and
//! reports every mistake with its line, so the generated Rust always compiles.

use crate::lang::*;
use crate::model::{self, Model};
use crate::parse::{err, nearest, Diag};
use std::collections::HashMap;

pub struct Sig {
    pub params: Vec<(String, Ty)>,
    pub gives: Ty,
    pub can_fail: bool,
    pub uses_store: bool,
    /// Built into Clear and implemented in the runtime.
    pub builtin: bool,
}

pub struct Symbols<'a> {
    pub model: &'a Model,
    pub functions: HashMap<String, Sig>,
    pub choices: HashMap<String, Vec<(String, Vec<(String, Ty)>)>>,
    /// Variant name to the choice it belongs to.
    pub variants: HashMap<String, String>,
}

impl<'a> Symbols<'a> {
    /// The type of a data block's field, as the core language sees it. Enum fields read as strings.
    pub fn record_field(&self, record: &str, field: &str) -> Option<Ty> {
        let f = self.model.data(record)?.field(field)?;
        Some(match f.ty {
            model::Ty::Str | model::Ty::Enum(_) => Ty::Str,
            model::Ty::Int => Ty::Int,
            model::Ty::Float => Ty::Float,
            model::Ty::Bool => Ty::Bool,
        })
    }
}

struct Checker<'a, 'b> {
    sym: &'b Symbols<'a>,
    diags: &'b mut Vec<Diag>,
    scopes: Vec<HashMap<String, (Ty, bool)>>,
    gives: Ty,
    can_fail: bool,
    in_loop: usize,
    in_attempt: usize,
    /// The row variable of the stored loop we are inside, if any.
    stored: Option<String>,
}

fn is_copy_number(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float)
}

impl<'a, 'b> Checker<'a, 'b> {
    fn err(&mut self, line: usize, msg: impl Into<String>) {
        err(self.diags, line, msg);
    }

    fn lookup(&self, name: &str) -> Option<(Ty, bool)> {
        self.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }

    fn declare(&mut self, name: &str, ty: Ty, changeable: bool, line: usize) {
        if self.sym.functions.contains_key(name) || self.sym.variants.contains_key(name) || self.sym.model.data(name).is_some() {
            self.err(line, format!("\"{name}\" is already the name of a function, a choice option or a data block. Pick another name."));
        }
        self.scopes.last_mut().unwrap().insert(name.to_string(), (ty, changeable));
    }

    /// Resolves a written type: a capitalised name is a data block or a choice.
    fn resolve(&mut self, ty: &Ty, line: usize) -> Ty {
        match ty {
            Ty::Record(n) if self.sym.choices.contains_key(n) => Ty::Choice(n.clone()),
            Ty::Record(n) if self.sym.model.data(n).is_some() => ty.clone(),
            Ty::Record(n) => {
                let mut known: Vec<String> = self.sym.choices.keys().cloned().collect();
                known.extend(self.sym.model.data.iter().map(|d| d.name.clone()));
                known.extend(["string", "integer", "float", "boolean", "anything"].map(String::from));
                self.err(line, format!("\"{n}\" is not a type.{}", nearest(n, &known)));
                Ty::Unknown
            }
            Ty::List(t) => Ty::List(Box::new(self.resolve(t, line))),
            Ty::Maybe(t) => Ty::Maybe(Box::new(self.resolve(t, line))),
            Ty::Channel(t) => Ty::Channel(Box::new(self.resolve(t, line))),
            Ty::Map(k, v) => {
                let k = self.resolve(k, line);
                if !matches!(k, Ty::Str | Ty::Int | Ty::Unknown) {
                    self.err(line, "Map keys must be string or integer.");
                }
                Ty::Map(Box::new(k), Box::new(self.resolve(v, line)))
            }
            other => other.clone(),
        }
    }

    fn fits(&self, got: &Ty, want: &Ty) -> bool {
        got == want || *got == Ty::Unknown || *want == Ty::Unknown
    }

    /// Checks `e` against a wanted type and reports a mismatch once.
    fn want(&mut self, e: &mut Expr, want: &Ty, what: &str) {
        let got = self.expr(e, Some(want), false);
        if !self.fits(&got, want) {
            self.err(e.line, format!("{what} should be {}, but this is {}.", want.name(), got.name()));
        }
    }

    /// `handled` is true when a `try` or an `otherwise` directly wraps this expression.
    fn expr(&mut self, e: &mut Expr, want: Option<&Ty>, handled: bool) -> Ty {
        let line = e.line;
        let ty = match &mut e.kind {
            Kind::Int(_) if want == Some(&Ty::Float) => Ty::Float, // 2 is accepted where a float is wanted
            Kind::Int(_) => Ty::Int,
            Kind::Float(_) => Ty::Float,
            Kind::Bool(_) => Ty::Bool,
            Kind::Str(pieces) => {
                for p in pieces {
                    if let Piece::Hole(h) = p {
                        self.expr(h, None, false);
                    }
                }
                Ty::Str
            }
            Kind::Nothing => match want {
                Some(Ty::Maybe(_)) => want.unwrap().clone(),
                _ => {
                    self.err(line, "\"nothing\" needs a type here. Declare it, for example: let found (maybe integer) be nothing");
                    Ty::Unknown
                }
            },
            Kind::List(items) => {
                let mut inner = match want {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                if items.is_empty() && inner.is_none() {
                    self.err(line, "An empty list needs a type. Write: empty list of integer");
                }
                for item in items.iter_mut() {
                    let got = self.expr(item, inner.as_ref(), false);
                    match &inner {
                        Some(t) if !self.fits(&got, t) => self.err(item.line, format!("This list holds {}, but this item is {}.", t.name(), got.name())),
                        None => inner = Some(got),
                        _ => {}
                    }
                }
                Ty::List(Box::new(inner.unwrap_or(Ty::Unknown)))
            }
            Kind::Map(pairs) => {
                let (mut kt, mut vt) = match want {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                if pairs.is_empty() && kt.is_none() {
                    self.err(line, "An empty map needs a type. Write: empty map of string to integer");
                }
                for (k, v) in pairs.iter_mut() {
                    let gk = self.expr(k, kt.as_ref(), false);
                    let gv = self.expr(v, vt.as_ref(), false);
                    match &kt {
                        Some(t) if !self.fits(&gk, t) => self.err(k.line, format!("This map's keys are {}, but this key is {}.", t.name(), gk.name())),
                        None if !matches!(gk, Ty::Str | Ty::Int | Ty::Unknown) => self.err(k.line, "Map keys must be string or integer."),
                        None => kt = Some(gk),
                        _ => {}
                    }
                    match &vt {
                        Some(t) if !self.fits(&gv, t) => self.err(v.line, format!("This map's values are {}, but this value is {}.", t.name(), gv.name())),
                        None => vt = Some(gv),
                        _ => {}
                    }
                }
                Ty::Map(Box::new(kt.unwrap_or(Ty::Unknown)), Box::new(vt.unwrap_or(Ty::Unknown)))
            }
            Kind::EmptyList(t) => {
                *t = self.resolve(t, line);
                Ty::List(Box::new(t.clone()))
            }
            Kind::EmptyMap(k, v) => {
                let resolved = self.resolve(&Ty::Map(Box::new(k.clone()), Box::new(v.clone())), line);
                if let Ty::Map(rk, rv) = &resolved {
                    *k = (**rk).clone();
                    *v = (**rv).clone();
                }
                resolved
            }
            Kind::NewChannel(t) => {
                *t = self.resolve(t, line);
                Ty::Channel(Box::new(t.clone()))
            }
            Kind::Name(name, args) => {
                let name = name.clone();
                self.name(&name, args, line, handled)
            }
            Kind::Field(inner, field) => {
                let field = field.clone();
                match self.expr(inner, None, false) {
                    Ty::Record(r) => match self.sym.record_field(&r, &field) {
                        Some(t) => t,
                        None => {
                            let names: Vec<String> = self.sym.model.data(&r).map(|d| d.fields.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
                            self.err(line, format!("{r} has no field \"{field}\".{}", nearest(&field, &names)));
                            Ty::Unknown
                        }
                    },
                    Ty::Any => Ty::Any,
                    Ty::Unknown => Ty::Unknown,
                    Ty::Choice(c) => {
                        self.err(line, format!("To read \"{field}\" from a {c}, use match. Which fields exist depends on the option."));
                        Ty::Unknown
                    }
                    Ty::Maybe(_) => {
                        self.err(line, format!("This may be nothing, so \"{field}\" cannot be read directly. Use match, or \"otherwise\"."));
                        Ty::Unknown
                    }
                    other => {
                        self.err(line, format!("A {} has no fields.", other.name()));
                        Ty::Unknown
                    }
                }
            }
            Kind::Binary(op, l, r) => {
                let op = op.clone();
                self.binary(&op, l, r, line)
            }
            Kind::Not(inner) => {
                self.want(inner, &Ty::Bool, "The value after \"not\"");
                Ty::Bool
            }
            Kind::Negate(inner) => {
                let t = self.expr(inner, want, false);
                if !is_copy_number(&t) && t != Ty::Unknown {
                    self.err(line, format!("Only numbers can be negated, and this is {}.", t.name()));
                }
                t
            }
            Kind::At(inner, index) => match self.expr(inner, None, false) {
                Ty::List(t) => {
                    self.want(index, &Ty::Int, "A list position");
                    Ty::Maybe(t)
                }
                Ty::Map(k, v) => {
                    self.want(index, &k, "The key");
                    Ty::Maybe(v)
                }
                Ty::Any => {
                    let it = self.expr(index, None, false);
                    if !matches!(it, Ty::Int | Ty::Str | Ty::Unknown) {
                        self.err(line, "Look inside \"anything\" with an integer position or a string key.");
                    }
                    Ty::Any
                }
                Ty::Unknown => {
                    self.expr(index, None, false);
                    Ty::Unknown
                }
                other => {
                    self.expr(index, None, false);
                    self.err(line, format!("\"at\" works on a list, a map or anything, and this is {}.", other.name()));
                    Ty::Unknown
                }
            },
            Kind::As(inner, target) => {
                *target = self.resolve(target, line);
                let target = target.clone();
                let from = self.expr(inner, None, false);
                match (&from, &target) {
                    (Ty::Unknown, _) | (_, Ty::Unknown) => target,
                    (_, Ty::Any) if matches!(from, Ty::Task(..) | Ty::Channel(_) | Ty::Choice(_) | Ty::Nothing) => {
                        self.err(line, format!("A {} cannot become anything.", from.name()));
                        Ty::Unknown
                    }
                    (_, Ty::Any) => Ty::Any,
                    (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int) | (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) => target,
                    // Text and anything may not hold what was asked for, so the result may be nothing.
                    (Ty::Str | Ty::Any, Ty::Int | Ty::Float | Ty::Bool | Ty::Str) => Ty::Maybe(Box::new(target)),
                    _ => {
                        self.err(line, format!("A {} cannot be read as {}.", from.name(), target.name()));
                        Ty::Unknown
                    }
                }
            }
            Kind::LengthOf(inner) => {
                let t = self.expr(inner, None, false);
                if !matches!(t, Ty::Str | Ty::List(_) | Ty::Map(..) | Ty::Unknown) {
                    self.err(line, format!("\"length of\" works on a string, a list or a map, and this is {}.", t.name()));
                }
                Ty::Int
            }
            Kind::TextOf(inner) => {
                let t = self.expr(inner, None, false);
                if matches!(t, Ty::Task(..) | Ty::Channel(_)) {
                    self.err(line, format!("A {} has no text form.", t.name()));
                }
                Ty::Str
            }
            Kind::KeysOf(inner) => match self.expr(inner, None, false) {
                Ty::Map(k, _) => Ty::List(k),
                Ty::Unknown => Ty::Unknown,
                other => {
                    self.err(line, format!("\"keys of\" works on a map, and this is {}.", other.name()));
                    Ty::Unknown
                }
            },
            Kind::Try(inner) => {
                if !self.can_fail && self.in_attempt == 0 {
                    self.err(line, "\"try\" passes a failure on, so it needs somewhere to pass it. Mark this function \"can fail\", put this in an \"attempt\", or use \"otherwise\".");
                }
                if !self.fallible(inner) {
                    self.err(line, "\"try\" goes before something that can fail. This cannot.");
                }
                self.expr(inner, want, true)
            }
            Kind::Otherwise(l, r) => {
                let fallible = self.fallible(l);
                let lt = self.expr(l, None, true);
                let inner = match (&lt, fallible) {
                    (_, true) => lt.clone(),
                    (Ty::Maybe(t), false) => (**t).clone(),
                    (Ty::Unknown, false) => Ty::Unknown,
                    _ => {
                        self.err(line, format!("\"otherwise\" gives a fallback for something that may be nothing or can fail. This is always {}.", lt.name()));
                        Ty::Unknown
                    }
                };
                self.want(r, &inner, "The fallback after \"otherwise\"");
                inner
            }
            Kind::Start(call) => {
                let ok = matches!(&call.kind, Kind::Name(n, _) if self.sym.functions.contains_key(n));
                if !ok {
                    self.err(line, "\"start\" runs a function in the background. Write: start <function> with ...");
                    self.expr(call, None, true);
                    Ty::Unknown
                } else if matches!(&call.kind, Kind::Name(n, _) if self.sym.functions[n].uses_store) {
                    self.err(line, "A background task cannot use stored data yet. Read the data first and pass it in.");
                    self.expr(call, None, true);
                    Ty::Unknown
                } else {
                    let fails = self.fallible(call);
                    let t = self.expr(call, None, true);
                    Ty::Task(Box::new(t), fails)
                }
            }
            Kind::Wait(task) => match self.expr(task, None, false) {
                Ty::Task(t, fails) => {
                    if fails && !handled {
                        self.err(line, "This task can fail. Write \"try wait for ...\" or give a fallback with \"otherwise\".");
                    }
                    *t
                }
                Ty::Unknown => Ty::Unknown,
                other => {
                    self.err(line, format!("\"wait for\" needs a started task, and this is {}.", other.name()));
                    Ty::Unknown
                }
            },
            Kind::All(data) => {
                if self.sym.model.data(data).is_none() {
                    let names: Vec<String> = self.sym.model.data.iter().map(|d| d.name.clone()).collect();
                    self.err(line, format!("No data block named {data}.{}", nearest(data, &names)));
                    Ty::Unknown
                } else {
                    Ty::List(Box::new(Ty::Record(data.clone())))
                }
            }
            Kind::Receive(ch) => match self.expr(ch, None, false) {
                Ty::Channel(t) => Ty::Maybe(t),
                Ty::Unknown => Ty::Unknown,
                other => {
                    self.err(line, format!("\"receive from\" needs a channel, and this is {}.", other.name()));
                    Ty::Unknown
                }
            },
        };
        e.ty = ty.clone();
        ty
    }

    /// True when evaluating `e` can fail and so must be handled.
    fn fallible(&self, e: &Expr) -> bool {
        match &e.kind {
            Kind::Name(n, _) if self.lookup(n).is_none() => self.sym.functions.get(n).is_some_and(|f| f.can_fail),
            Kind::Wait(inner) => match &inner.kind {
                Kind::Name(n, None) => matches!(self.lookup(n), Some((Ty::Task(_, true), _))),
                _ => false,
            },
            _ => false,
        }
    }

    fn name(&mut self, name: &str, args: &mut Option<Vec<(String, Expr)>>, line: usize, handled: bool) -> Ty {
        if let Some((ty, _)) = self.lookup(name) {
            if args.is_some() {
                self.err(line, format!("\"{name}\" is a value here, so it cannot take \"with\"."));
            }
            return ty;
        }
        let empty = &mut Vec::new();
        let given = args.as_mut().unwrap_or(empty);

        let (what, params, result): (String, Vec<(String, Ty)>, Ty) = if let Some(f) = self.sym.functions.get(name) {
            if f.can_fail && !handled {
                self.err(line, format!("\"{name}\" can fail. Write \"try {name} ...\" to pass the failure on, or give a fallback with \"otherwise\"."));
            }
            (format!("Function {name}"), f.params.clone(), f.gives.clone())
        } else if let Some(choice) = self.sym.variants.get(name) {
            let fields = self.sym.choices[choice].iter().find(|(v, _)| v == name).map(|(_, f)| f.clone()).unwrap_or_default();
            (format!("Option {name}"), fields, Ty::Choice(choice.clone()))
        } else if let Some(d) = self.sym.model.data(name) {
            // A record may leave out fields that are not required or that have a default.
            let fields: Vec<(String, Ty)> = d.fields.iter().map(|f| (f.name.clone(), self.sym.record_field(name, &f.name).unwrap())).collect();
            for f in &d.fields {
                let present = given.iter().find(|(l, _)| *l == f.name);
                if present.is_none() && f.required && f.default.is_none() {
                    self.err(line, format!("{name} needs \"{}\", which is required.", f.name));
                }
                if let (Some((_, value)), model::Ty::Enum(options)) = (present, &f.ty) {
                    match &value.kind {
                        Kind::Str(p) => match p.as_slice() {
                            [Piece::Text(t)] if options.contains(t) => {}
                            [Piece::Text(t)] => self.err(value.line, format!("\"{t}\" is not an option of {name}.{}. Options: {}.{}", f.name, options.join(", "), nearest(t, options))),
                            _ => self.err(value.line, format!("{name}.{} takes one of its options, written out: {}.", f.name, options.join(", "))),
                        },
                        _ => self.err(value.line, format!("{name}.{} takes one of its options, written out in double quotes: {}.", f.name, options.join(", "))),
                    }
                }
            }
            for (label, value) in given.iter_mut() {
                match fields.iter().find(|(n, _)| n == label) {
                    Some((_, t)) => {
                        let t = t.clone();
                        self.want(value, &t, &format!("{name}.{label}"));
                    }
                    None => {
                        let names: Vec<String> = fields.iter().map(|(n, _)| n.clone()).collect();
                        self.err(value.line, format!("{name} has no field \"{label}\".{}", nearest(label, &names)));
                        self.expr(value, None, false);
                    }
                }
            }
            return Ty::Record(name.to_string());
        } else {
            let mut known: Vec<String> = self.scopes.iter().flat_map(|s| s.keys().cloned()).collect();
            known.extend(self.sym.functions.keys().cloned());
            known.extend(self.sym.variants.keys().cloned());
            self.err(line, format!("\"{name}\" is not defined.{}", nearest(name, &known)));
            for (_, value) in given.iter_mut() {
                self.expr(value, None, false);
            }
            return Ty::Unknown;
        };

        // Arguments are named, so they may come in any order, but each exactly once.
        for (pname, pty) in &params {
            match given.iter().filter(|(l, _)| l == pname).count() {
                0 => self.err(line, format!("{what} needs \"{pname}\". Write: {name} with {}", params.iter().map(|(n, _)| format!("{n} ...")).collect::<Vec<_>>().join(", "))),
                1 => {}
                _ => self.err(line, format!("\"{pname}\" is given more than once.")),
            }
            let _ = pty;
        }
        for (label, value) in given.iter_mut() {
            match params.iter().find(|(n, _)| n == label) {
                Some((_, t)) => self.want(value, t, &format!("\"{label}\"")),
                None => {
                    let names: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
                    self.err(value.line, format!("{what} does not take \"{label}\".{}", nearest(label, &names)));
                    self.expr(value, None, false);
                }
            }
        }
        result
    }

    fn binary(&mut self, op: &str, l: &mut Expr, r: &mut Expr, line: usize) -> Ty {
        if matches!(op, "and" | "or") {
            self.want(l, &Ty::Bool, &format!("The value before \"{op}\""));
            self.want(r, &Ty::Bool, &format!("The value after \"{op}\""));
            return Ty::Bool;
        }
        let mut lt = self.expr(l, None, false);
        let mut rt = self.expr(r, Some(&lt), false);
        // A whole-number literal next to a float is read as a float.
        if lt == Ty::Int && rt == Ty::Float && matches!(l.kind, Kind::Int(_)) {
            l.ty = Ty::Float;
            lt = Ty::Float;
        }
        if lt == Ty::Float && rt == Ty::Int && matches!(r.kind, Kind::Int(_)) {
            r.ty = Ty::Float;
            rt = Ty::Float;
        }
        if lt == Ty::Unknown || rt == Ty::Unknown {
            return if matches!(op, "+" | "-" | "*" | "/" | "mod") { Ty::Unknown } else { Ty::Bool };
        }
        let mixed = |c: &mut Self| {
            if is_copy_number(&lt) && is_copy_number(&rt) {
                c.err(line, "This mixes an integer and a float. Convert one side, for example: count as float");
            } else {
                c.err(line, format!("\"{op}\" cannot join {} and {}.", lt.name(), rt.name()));
            }
        };
        match op {
            "+" if lt == Ty::Str && rt == Ty::Str => Ty::Str,
            "+" | "-" | "*" | "/" | "mod" => {
                if lt != rt || !is_copy_number(&lt) {
                    mixed(self);
                    return Ty::Unknown;
                }
                lt
            }
            "is" | "is not" => {
                if lt != rt {
                    mixed(self);
                } else if matches!(lt, Ty::Task(..) | Ty::Channel(_)) {
                    self.err(line, format!("A {} cannot be compared.", lt.name()));
                }
                Ty::Bool
            }
            "contains" => {
                let ok = match &lt {
                    Ty::Str => rt == Ty::Str,
                    Ty::List(t) => **t == rt,
                    Ty::Map(k, _) => **k == rt,
                    _ => false,
                };
                if !ok {
                    self.err(line, format!("A {} cannot contain a {}.", lt.name(), rt.name()));
                }
                Ty::Bool
            }
            _ => {
                if lt != rt || !matches!(lt, Ty::Int | Ty::Float | Ty::Str) {
                    mixed(self);
                }
                Ty::Bool
            }
        }
    }

    /// A place that can be changed: a changeable variable, or a field of one.
    fn place(&mut self, target: &mut Expr, verb: &str) -> Ty {
        let mut root = &*target;
        while let Kind::Field(inner, _) = &root.kind {
            root = inner;
        }
        if let Kind::Name(n, None) = &root.kind {
            if self.lookup(n).is_none() {
                self.err(target.line, format!("\"{verb}\" needs a variable, and \"{n}\" is not one."));
            }
        }
        match &root.kind {
            Kind::Name(n, None) => match self.lookup(n) {
                Some((_, false)) => self.err(target.line, format!("\"{n}\" cannot be changed. Declare it with \"let changeable {n} be ...\".")),
                Some(_) => {}
                None => {}
            },
            _ => self.err(target.line, format!("\"{verb}\" needs a variable, or a field of one.")),
        }
        self.expr(target, None, false)
    }

    fn block(&mut self, stmts: &mut [Stmt]) {
        self.scopes.push(HashMap::new());
        for s in stmts.iter_mut() {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let line = s.line;
        match &mut s.kind {
            StmtKind::Let { name, changeable, declared, value } => {
                let ty = match declared {
                    Some(d) => {
                        *d = self.resolve(d, line);
                        let d = d.clone();
                        self.want(value, &d, &format!("\"{name}\""));
                        d
                    }
                    None => self.expr(value, None, false),
                };
                if ty == Ty::Nothing {
                    self.err(line, "This gives no value, so there is nothing to keep.");
                }
                *declared = Some(ty.clone());
                let (name, changeable) = (name.clone(), *changeable);
                self.declare(&name, ty, changeable, line);
            }
            StmtKind::Change { target, value } if matches!(target.kind, Kind::At(..)) => {
                let Kind::At(holder, index) = &mut target.kind else { return };
                match self.place(holder, "change") {
                    Ty::Map(k, v) => {
                        self.want(index, &k, "The key");
                        self.want(value, &v, "The new value");
                    }
                    Ty::List(t) => {
                        self.want(index, &Ty::Int, "A list position");
                        self.want(value, &t, "The new value");
                    }
                    other => {
                        self.expr(index, None, false);
                        self.expr(value, None, false);
                        if other != Ty::Unknown {
                            self.err(line, format!("\"change ... at ... to\" needs a list or a map, and this is {}.", other.name()));
                        }
                    }
                }
            }
            StmtKind::Change { target, value } => {
                let t = self.place(target, "change");
                self.want(value, &t, "The new value");
                if let Kind::Field(inner, field) = &target.kind {
                    if let Ty::Record(r) = &inner.ty {
                        if let Some(model::Ty::Enum(options)) = self.sym.model.data(r).and_then(|d| d.field(field)).map(|f| f.ty.clone()) {
                            let ok = matches!(&value.kind, Kind::Str(p) if matches!(p.as_slice(), [Piece::Text(t)] if options.contains(t)));
                            if !ok {
                                self.err(line, format!("{r}.{field} takes one of its options, written out in double quotes: {}.", options.join(", ")));
                            }
                        }
                    }
                }
            }
            StmtKind::Add { value, list } => match self.place(list, "add") {
                Ty::List(t) => self.want(value, &t, "The item"),
                Ty::Unknown => drop(self.expr(value, None, false)),
                other => {
                    self.expr(value, None, false);
                    self.err(line, format!("\"add ... to\" needs a list, and this is {}.", other.name()));
                }
            },
            StmtKind::Say(value) => {
                let t = self.expr(value, None, false);
                if matches!(t, Ty::Task(..) | Ty::Channel(_) | Ty::Nothing) {
                    self.err(line, format!("A {} cannot be said.", t.name()));
                }
            }
            StmtKind::If { arms, otherwise } => {
                for (cond, body) in arms.iter_mut() {
                    self.want(cond, &Ty::Bool, "The condition");
                    self.block(body);
                }
                if let Some(body) = otherwise {
                    self.block(body);
                }
            }
            StmtKind::While(cond, body) => {
                self.want(cond, &Ty::Bool, "The condition");
                self.in_loop += 1;
                self.block(body);
                self.in_loop -= 1;
            }
            StmtKind::ForIn { name, items, body } => {
                let item = match self.expr(items, None, false) {
                    Ty::List(t) => *t,
                    Ty::Unknown => Ty::Unknown,
                    other => {
                        self.err(line, format!("\"for each ... in\" needs a list, and this is {}. For a map, use: keys of ...", other.name()));
                        Ty::Unknown
                    }
                };
                let name = name.clone();
                self.loop_body(&name, item, body, line);
            }
            StmtKind::ForRange { name, from, to, body } => {
                self.want(from, &Ty::Int, "The start of the range");
                self.want(to, &Ty::Int, "The end of the range");
                let name = name.clone();
                self.loop_body(&name, Ty::Int, body, line);
            }
            StmtKind::ForReceived { name, channel, body } => {
                let item = match self.expr(channel, None, false) {
                    Ty::Channel(t) => *t,
                    Ty::Unknown => Ty::Unknown,
                    other => {
                        self.err(line, format!("\"received from\" needs a channel, and this is {}.", other.name()));
                        Ty::Unknown
                    }
                };
                let name = name.clone();
                self.loop_body(&name, item, body, line);
            }
            StmtKind::Match { subject, arms, otherwise } => {
                let st = self.expr(subject, None, false);
                // Every option must be handled, or there must be an "otherwise".
                let options: Vec<(String, Vec<(String, Ty)>)> = match &st {
                    Ty::Choice(c) => self.sym.choices[c].clone(),
                    Ty::Maybe(t) => vec![("value".to_string(), vec![("value".to_string(), (**t).clone())]), ("nothing".to_string(), vec![])],
                    Ty::Unknown => Vec::new(),
                    other => {
                        self.err(line, format!("\"match\" works on a choice or on something that may be nothing, and this is {}. Use \"if\".", other.name()));
                        Vec::new()
                    }
                };
                let mut seen: Vec<String> = Vec::new();
                for (variant, body, arm_line) in arms.iter_mut() {
                    let fields = match options.iter().find(|(v, _)| v == variant) {
                        Some((_, f)) => f.clone(),
                        None => {
                            if st != Ty::Unknown && !options.is_empty() {
                                let names: Vec<String> = options.iter().map(|(v, _)| v.clone()).collect();
                                self.err(*arm_line, format!("\"{variant}\" is not an option of {}. Options: {}.{}", st.name(), names.join(", "), nearest(variant, &names)));
                            }
                            Vec::new()
                        }
                    };
                    if seen.contains(variant) {
                        self.err(*arm_line, format!("\"{variant}\" is handled twice."));
                    }
                    seen.push(variant.clone());
                    self.scopes.push(HashMap::new());
                    for (f, t) in fields {
                        self.scopes.last_mut().unwrap().insert(f, (t, false));
                    }
                    self.block(body);
                    self.scopes.pop();
                }
                match otherwise {
                    Some(body) => self.block(body),
                    None => {
                        let missing: Vec<String> = options.iter().map(|(v, _)| v.clone()).filter(|v| !seen.contains(v)).collect();
                        if !missing.is_empty() {
                            self.err(line, format!("This match does not handle: {}. Add \"when\" for each, or \"otherwise\".", missing.join(", ")));
                        }
                    }
                }
            }
            StmtKind::Give(value) => {
                if self.in_attempt > 0 {
                    self.err(line, "\"give\" cannot be used inside \"attempt\". Keep the result in a variable and give it afterwards.");
                }
                let gives = self.gives.clone();
                match (value, &gives) {
                    (None, Ty::Nothing) => {}
                    (None, t) => self.err(line, format!("This function gives {}, so \"give\" needs a value.", t.name())),
                    (Some(v), Ty::Nothing) => {
                        self.expr(v, None, false);
                        self.err(line, "This function gives nothing back. Add a \"gives\" line to it, or remove the value.");
                    }
                    (Some(v), t) => self.want(v, t, "The value given back"),
                }
            }
            StmtKind::ForStored { name, data, body } => {
                if !self.can_fail && self.in_attempt == 0 {
                    self.err(line, "A stored loop checks each changed row against its data block and fails if one does not fit. Mark this function \"can fail\", or put the loop in an \"attempt\".");
                }
                if self.stored.is_some() {
                    self.err(line, "A stored loop cannot be inside another stored loop.");
                }
                if self.sym.model.data(data).is_none() {
                    let names: Vec<String> = self.sym.model.data.iter().map(|d| d.name.clone()).collect();
                    self.err(line, format!("No data block named {data}.{}", nearest(data, &names)));
                }
                let (name, row) = (name.clone(), Ty::Record(data.clone()));
                let outer = self.stored.replace(name.clone());
                self.scopes.push(HashMap::new());
                self.declare(&name, row, true, line);
                self.in_loop += 1;
                self.block(body);
                self.in_loop -= 1;
                self.scopes.pop();
                self.stored = outer;
            }
            StmtKind::Forget(name) => {
                if self.stored.as_deref() != Some(name.as_str()) || self.in_attempt > 0 && self.stored.is_none() {
                    self.err(line, format!("\"forget\" removes the row of a stored loop, and \"{name}\" is not one. Write it inside: for each stored {name} in ..."));
                }
            }
            StmtKind::Stop | StmtKind::Skip => {
                if self.in_loop == 0 {
                    self.err(line, "\"stop\" and \"skip\" belong inside a loop.");
                }
            }
            StmtKind::Fail(value) => {
                if !self.can_fail && self.in_attempt == 0 {
                    self.err(line, "Only a function marked \"can fail\" may fail. Add a \"can fail\" line to it.");
                }
                self.want(value, &Ty::Str, "The reason for failing");
            }
            StmtKind::Send { value, channel } => match self.expr(channel, None, false) {
                Ty::Channel(t) => self.want(value, &t, "The value sent"),
                Ty::Unknown => drop(self.expr(value, None, false)),
                other => {
                    self.expr(value, None, false);
                    self.err(line, format!("\"send ... to\" needs a channel, and this is {}.", other.name()));
                }
            },
            StmtKind::Keep(value) => {
                if !self.can_fail && self.in_attempt == 0 {
                    self.err(line, "\"keep\" checks the record against its data block and fails if it does not fit. Mark this function \"can fail\", or put this in an \"attempt\".");
                }
                let t = self.expr(value, None, false);
                if !matches!(t, Ty::Record(_) | Ty::Unknown) {
                    self.err(line, format!("\"keep\" stores a record of a data block, and this is {}.", t.name()));
                }
            }
            StmtKind::ReplaceAll { data, value } => {
                if !self.can_fail && self.in_attempt == 0 {
                    self.err(line, "\"replace all\" checks every record and fails if one does not fit. Mark this function \"can fail\", or put this in an \"attempt\".");
                }
                if self.sym.model.data(data).is_none() {
                    self.err(line, format!("No data block named {data}."));
                    self.expr(value, None, false);
                } else {
                    let want = Ty::List(Box::new(Ty::Record(data.clone())));
                    self.want(value, &want, "The new rows");
                }
            }
            StmtKind::Close(channel) => {
                let t = self.expr(channel, None, false);
                if !matches!(t, Ty::Channel(_) | Ty::Unknown) {
                    self.err(line, format!("\"close\" needs a channel, and this is {}.", t.name()));
                }
            }
            StmtKind::Attempt { body, handler } => {
                // Inside the attempt, loops outside it cannot be stopped from here.
                let outer_loop = std::mem::replace(&mut self.in_loop, 0);
                let outer_stored = self.stored.take();
                self.in_attempt += 1;
                self.block(body);
                self.in_attempt -= 1;
                self.in_loop = outer_loop;
                self.stored = outer_stored;
                self.scopes.push(HashMap::new());
                self.scopes.last_mut().unwrap().insert("problem".to_string(), (Ty::Str, false));
                self.block(handler);
                self.scopes.pop();
            }
            StmtKind::Expr(e) => {
                let useful = matches!(e.kind, Kind::Name(..) | Kind::Try(_) | Kind::Start(_) | Kind::Wait(_) | Kind::Otherwise(..));
                if !useful {
                    self.err(line, "This line computes a value and does nothing with it. Did you mean \"let\", \"say\" or \"give\"?");
                }
                self.expr(e, None, false);
            }
        }
    }

    fn loop_body(&mut self, name: &str, item: Ty, body: &mut [Stmt], line: usize) {
        self.scopes.push(HashMap::new());
        self.declare(name, item, false, line);
        self.in_loop += 1;
        self.block(body);
        self.in_loop -= 1;
        self.scopes.pop();
    }
}

/// True when every path through the statements ends in "give" or "fail".
fn always_ends(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Give(_) | StmtKind::Fail(_) => true,
        StmtKind::If { arms, otherwise: Some(o) } => arms.iter().all(|(_, b)| always_ends(b)) && always_ends(o),
        StmtKind::Match { arms, otherwise, .. } => arms.iter().all(|(_, b, _)| always_ends(b)) && otherwise.as_ref().map_or(true, |o| always_ends(o)),
        _ => false,
    })
}

pub fn symbols<'a>(model: &'a Model, functions: &[Function], choices: &[Choice], diags: &mut Vec<Diag>) -> Symbols<'a> {
    let mut sym = Symbols { model, functions: HashMap::new(), choices: HashMap::new(), variants: HashMap::new() };
    for (name, params, gives, can_fail) in builtins() {
        let params = params.into_iter().map(|(n, t)| (n.to_string(), t)).collect();
        sym.functions.insert(name.to_string(), Sig { params, gives, can_fail, uses_store: false, builtin: true });
    }
    for c in choices {
        if model.data(&c.name).is_some() || sym.choices.contains_key(&c.name) {
            err(diags, c.line, format!("\"{}\" is defined more than once.", c.name));
        }
        for (v, fields) in &c.variants {
            for (f, _) in fields {
                if functions.iter().any(|x| x.name == *f) || model.data(f).is_some() || choices.iter().any(|x| x.variants.iter().any(|(n, _)| n == f)) {
                    err(diags, c.line, format!("Field \"{f}\" of option \"{v}\" has the name of a function, a choice option or a data block. Pick another name."));
                }
            }
            if matches!(v.as_str(), "value" | "nothing" | "problem") {
                err(diags, c.line, format!("\"{v}\" has a meaning of its own in Clear and cannot be an option name."));
            }
            if let Some(other) = sym.variants.insert(v.clone(), c.name.clone()) {
                err(diags, c.line, format!("Option \"{v}\" is already an option of {other}. Option names must be different across choices."));
            }
        }
        sym.choices.insert(c.name.clone(), c.variants.clone());
    }
    for f in functions {
        if matches!(f.name.as_str(), "value" | "problem") {
            err(diags, f.line, format!("\"{}\" has a meaning of its own in Clear and cannot be a function name.", f.name));
        }
        if sym.variants.contains_key(&f.name) || model.data(&f.name).is_some() {
            err(diags, f.line, format!("\"{}\" is already the name of something else.", f.name));
        }
        if sym.functions.get(&f.name).is_some_and(|s| s.builtin) {
            err(diags, f.line, format!("\"{}\" is built into Clear. Pick another name.", f.name));
            continue;
        }
        let sig = Sig { params: f.params.clone(), gives: f.gives.clone(), can_fail: f.can_fail, uses_store: f.uses_store, builtin: false };
        if sym.functions.insert(f.name.clone(), sig).is_some() {
            err(diags, f.line, format!("Function \"{}\" is defined more than once.", f.name));
        }
    }
    sym
}

/// Resolves the types written in signatures and choices, then checks every function body.
pub fn check(model: &Model, functions: &mut [Function], choices: &mut [Choice], diags: &mut Vec<Diag>) {
    // First pass: resolve written types, so "Shape" is known to be a choice and "Customer" a data block.
    let draft = symbols(model, functions, choices, &mut Vec::new());
    let mut resolver = Checker { sym: &draft, diags, scopes: vec![HashMap::new()], gives: Ty::Nothing, can_fail: false, in_loop: 0, in_attempt: 0, stored: None };
    let mut resolved_choices = choices.to_vec();
    for c in resolved_choices.iter_mut() {
        for (_, fields) in c.variants.iter_mut() {
            for (_, t) in fields.iter_mut() {
                *t = resolver.resolve(t, c.line);
            }
        }
    }
    let mut resolved_functions = functions.to_vec();
    for f in resolved_functions.iter_mut() {
        for (_, t) in f.params.iter_mut() {
            *t = resolver.resolve(t, f.line);
        }
        f.gives = resolver.resolve(&f.gives, f.line);
    }
    choices.clone_from_slice(&resolved_choices);
    functions.clone_from_slice(&resolved_functions);
    crate::lang::effects(functions);

    let sym = symbols(model, functions, choices, diags);
    for f in functions.iter_mut() {
        let mut c = Checker { sym: &sym, diags, scopes: vec![HashMap::new()], gives: f.gives.clone(), can_fail: f.can_fail, in_loop: 0, in_attempt: 0, stored: None };
        for (name, ty) in &f.params {
            c.declare(name, ty.clone(), false, f.line);
        }
        c.block(&mut f.body);
        if f.gives != Ty::Nothing && !always_ends(&f.body) {
            err(diags, f.line, format!("Function \"{}\" gives {}, but some path through it ends without \"give\".", f.name, f.gives.name()));
        }
        if f.name == "main" && (!f.params.is_empty() || f.gives != Ty::Nothing) {
            err(diags, f.line, "Function \"main\" is where a program starts. It takes nothing and gives nothing.");
        }
    }
}

/// The functions every Clear program has. Each is implemented as `b_<name>` in runtime/core.rs.
pub fn builtins() -> Vec<(&'static str, Vec<(&'static str, Ty)>, Ty, bool)> {
    let strings = || Ty::List(Box::new(Ty::Str));
    vec![
        ("uppercase", vec![("text", Ty::Str)], Ty::Str, false),
        ("lowercase", vec![("text", Ty::Str)], Ty::Str, false),
        ("trim", vec![("text", Ty::Str)], Ty::Str, false),
        ("split", vec![("text", Ty::Str), ("by", Ty::Str)], strings(), false),
        ("join", vec![("items", strings()), ("separator", Ty::Str)], Ty::Str, false),
        ("replace_text", vec![("text", Ty::Str), ("find", Ty::Str), ("put", Ty::Str)], Ty::Str, false),
        ("starts_with", vec![("text", Ty::Str), ("prefix", Ty::Str)], Ty::Bool, false),
        ("ends_with", vec![("text", Ty::Str), ("suffix", Ty::Str)], Ty::Bool, false),
        ("sort_strings", vec![("items", strings())], strings(), false),
        ("sort_integers", vec![("items", Ty::List(Box::new(Ty::Int)))], Ty::List(Box::new(Ty::Int)), false),
        ("round", vec![("number", Ty::Float)], Ty::Int, false),
        ("floor", vec![("number", Ty::Float)], Ty::Int, false),
        ("square_root", vec![("number", Ty::Float)], Ty::Float, false),
        ("absolute", vec![("number", Ty::Float)], Ty::Float, false),
        ("read_file", vec![("path", Ty::Str)], Ty::Str, true),
        ("write_file", vec![("path", Ty::Str), ("text", Ty::Str)], Ty::Nothing, true),
        ("arguments", vec![], strings(), false),
        ("ask", vec![("prompt", Ty::Str)], Ty::Maybe(Box::new(Ty::Str)), false),
        ("now", vec![], Ty::Int, false),
        ("date_text", vec![("seconds", Ty::Int)], Ty::Str, false),
        ("to_json", vec![("value", Ty::Any)], Ty::Str, false),
        ("sleep", vec![("seconds", Ty::Float)], Ty::Nothing, false),
    ]
}

/// Checks one expression that stands outside any function: a chat's `do run` or a screen's `show`.
/// A failure of the call is handled by the caller, so it is not reported here.
pub fn check_standalone(model: &Model, e: &mut Expr, locals: &[(String, Ty)], diags: &mut Vec<Diag>) -> Ty {
    let sym = symbols(model, &model.functions, &model.choices, &mut Vec::new());
    let scope: HashMap<String, (Ty, bool)> = locals.iter().map(|(n, t)| (n.clone(), (t.clone(), false))).collect();
    let mut c = Checker { sym: &sym, diags, scopes: vec![scope], gives: Ty::Nothing, can_fail: true, in_loop: 0, in_attempt: 0, stored: None };
    c.expr(e, None, true)
}

/// The user functions an expression calls, directly or inside its arguments.
pub fn called<'a>(model: &'a Model, e: &Expr) -> Vec<&'a Function> {
    let mut out = Vec::new();
    crate::lang::each_expr(e, &mut |x| {
        if let Kind::Name(n, _) = &x.kind {
            out.extend(model.functions.iter().find(|f| f.name == *n));
        }
    });
    out
}
