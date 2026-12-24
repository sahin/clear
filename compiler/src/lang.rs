//! The general-purpose core of Clear: functions, choices, statements and expressions.
//! This file turns lines into a syntax tree. Meaning and types are checked in types.rs.

use crate::parse::{err, Diag, Node};

// ---------- Types ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Str,
    Int,
    Float,
    Bool,
    Any,
    Nothing,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Maybe(Box<Ty>),
    Channel(Box<Ty>),
    /// A started function: what it gives, and whether it can fail.
    Task(Box<Ty>, bool),
    Record(String),
    Choice(String),
    /// Used after an error so that one mistake is reported once.
    Unknown,
}

impl Ty {
    pub fn name(&self) -> String {
        match self {
            Ty::Str => "string".into(),
            Ty::Int => "integer".into(),
            Ty::Float => "float".into(),
            Ty::Bool => "boolean".into(),
            Ty::Any => "anything".into(),
            Ty::Nothing => "nothing".into(),
            Ty::List(t) => format!("list of {}", t.name()),
            Ty::Map(k, v) => format!("map of {} to {}", k.name(), v.name()),
            Ty::Maybe(t) => format!("maybe {}", t.name()),
            Ty::Channel(t) => format!("channel of {}", t.name()),
            Ty::Task(t, _) => format!("task of {}", t.name()),
            Ty::Record(n) | Ty::Choice(n) => n.clone(),
            Ty::Unknown => "unknown".into(),
        }
    }
}

// ---------- Tokens ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Word(String),
    Int(i64),
    Float(f64),
    Str(String),
    Sym(&'static str),
}

const SYMBOLS: &[&str] = &[">=", "<=", "+", "-", "*", "/", "(", ")", "[", "]", "{", "}", ",", ":", ".", ">", "<"];

pub fn lex(text: &str, line: usize, diags: &mut Vec<Diag>) -> Vec<Tok> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    'outer: while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
        } else if c[i] == '"' {
            // Inside text, \" is a double quote, \\ is a backslash and \n starts a new line.
            let mut text = String::new();
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    text.push(if c[i] == 'n' { '\n' } else { c[i] });
                } else {
                    text.push(c[i]);
                }
                i += 1;
            }
            if i == c.len() {
                err(diags, line, "This text has no closing double quote.");
            }
            out.push(Tok::Str(text));
            i += 1;
        } else if c[i].is_ascii_digit() {
            let start = i;
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1;
            }
            // A dot is part of the number only when a digit follows it.
            if i + 1 < c.len() && c[i] == '.' && c[i + 1].is_ascii_digit() {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
                out.push(Tok::Float(c[start..i].iter().collect::<String>().parse().unwrap_or(0.0)));
            } else {
                match c[start..i].iter().collect::<String>().parse() {
                    Ok(n) => out.push(Tok::Int(n)),
                    Err(_) => err(diags, line, "This number is too large for an integer."),
                }
            }
        } else if c[i].is_alphabetic() || c[i] == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Word(c[start..i].iter().collect()));
        } else {
            for s in SYMBOLS {
                if c[i..].iter().take(s.len()).collect::<String>() == *s {
                    out.push(Tok::Sym(s));
                    i += s.len();
                    continue 'outer;
                }
            }
            err(diags, line, format!("\"{}\" is not used in Clear. Comparisons are written \"is\" and \"is not\".", c[i]));
            i += 1;
        }
    }
    out
}

// ---------- Syntax tree ----------

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: Kind,
    /// Filled in by the type checker.
    pub ty: Ty,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Int(i64),
    Float(f64),
    /// Text, split into literal pieces and `{name}` placeholders.
    Str(Vec<Piece>),
    Bool(bool),
    Nothing,
    List(Vec<Expr>),
    Map(Vec<(Expr, Expr)>),
    EmptyList(Ty),
    EmptyMap(Ty, Ty),
    NewChannel(Ty),
    /// A bare name: a variable, a function, a data block or a choice variant. The checker decides which.
    Name(String, Option<Vec<(String, Expr)>>),
    Field(Box<Expr>, String),
    Binary(String, Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Negate(Box<Expr>),
    At(Box<Expr>, Box<Expr>),
    As(Box<Expr>, Ty),
    LengthOf(Box<Expr>),
    TextOf(Box<Expr>),
    KeysOf(Box<Expr>),
    Try(Box<Expr>),
    Otherwise(Box<Expr>, Box<Expr>),
    Start(Box<Expr>),
    Wait(Box<Expr>),
    Receive(Box<Expr>),
    /// Every stored row of a data block.
    All(String),
}

#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Hole(Expr),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let { name: String, changeable: bool, declared: Option<Ty>, value: Expr },
    Change { target: Expr, value: Expr },
    Add { value: Expr, list: Expr },
    Say(Expr),
    If { arms: Vec<(Expr, Vec<Stmt>)>, otherwise: Option<Vec<Stmt>> },
    While(Expr, Vec<Stmt>),
    ForIn { name: String, items: Expr, body: Vec<Stmt> },
    ForRange { name: String, from: Expr, to: Expr, body: Vec<Stmt> },
    ForReceived { name: String, channel: Expr, body: Vec<Stmt> },
    /// Goes through the stored rows of a data block. The row can be changed, or forgotten.
    ForStored { name: String, data: String, body: Vec<Stmt> },
    /// Removes the row a stored loop is on.
    Forget(String),
    Match { subject: Expr, arms: Vec<(String, Vec<Stmt>, usize)>, otherwise: Option<Vec<Stmt>> },
    Give(Option<Expr>),
    Stop,
    Skip,
    Fail(Expr),
    Send { value: Expr, channel: Expr },
    Close(Expr),
    Attempt { body: Vec<Stmt>, handler: Vec<Stmt> },
    /// Adds a record to the product's stored data.
    Keep(Expr),
    /// Replaces every stored row of a data block.
    ReplaceAll { data: String, value: Expr },
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    pub gives: Ty,
    pub can_fail: bool,
    pub body: Vec<Stmt>,
    pub line: usize,
    /// Worked out by `effects`: whether the function, or anything it calls, reads or changes stored data.
    pub uses_store: bool,
    pub changes_store: bool,
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub name: String,
    pub variants: Vec<(String, Vec<(String, Ty)>)>,
    pub line: usize,
}

// ---------- Parser ----------

/// For each function, choice option and data block: the names it takes after "with".
pub type Labels = std::collections::HashMap<String, Vec<String>>;

struct Parser<'a> {
    labels: &'a Labels,
    toks: Vec<Tok>,
    pos: usize,
    line: usize,
    diags: &'a mut Vec<Diag>,
    /// Set after the first error on a line, so one mistake gives one message.
    failed: bool,
}

fn expr(kind: Kind, line: usize) -> Expr {
    Expr { kind, ty: Ty::Unknown, line }
}

impl<'a> Parser<'a> {
    fn new(text: &str, line: usize, labels: &'a Labels, diags: &'a mut Vec<Diag>) -> Parser<'a> {
        let before = diags.len();
        let toks = lex(text, line, diags);
        let failed = diags.len() > before;
        Parser { labels, toks, pos: 0, line, diags, failed }
    }

    fn fail(&mut self, msg: impl Into<String>) {
        if !self.failed {
            err(self.diags, self.line, msg);
            self.failed = true;
        }
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(x)) if x == w)
    }

    fn words(&self, ws: &[&str]) -> bool {
        ws.iter().enumerate().all(|(i, w)| matches!(self.toks.get(self.pos + i), Some(Tok::Word(x)) if x == w))
    }

    fn sym(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(x)) if *x == s)
    }

    fn eat_word(&mut self, w: &str) -> bool {
        let hit = self.word(w);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn eat_words(&mut self, ws: &[&str]) -> bool {
        let hit = self.words(ws);
        if hit {
            self.pos += ws.len();
        }
        hit
    }

    fn eat_sym(&mut self, s: &str) -> bool {
        let hit = self.sym(s);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn expect_word(&mut self, w: &str) {
        if !self.eat_word(w) {
            self.fail(format!("Expected \"{w}\" here."));
        }
    }

    fn expect_sym(&mut self, s: &str) {
        if !self.eat_sym(s) {
            self.fail(format!("Expected \"{s}\" here."));
        }
    }

    fn name(&mut self) -> String {
        match self.peek().cloned() {
            Some(Tok::Word(w)) => {
                self.pos += 1;
                w
            }
            _ => {
                self.fail("Expected a name here.");
                String::new()
            }
        }
    }

    fn done(&mut self) {
        if self.pos < self.toks.len() {
            let rest = match &self.toks[self.pos] {
                Tok::Word(w) => w.clone(),
                Tok::Str(_) => "text".into(),
                Tok::Int(n) => n.to_string(),
                Tok::Float(n) => n.to_string(),
                Tok::Sym(s) => s.to_string(),
            };
            self.fail(format!("Did not expect \"{rest}\" here."));
        }
    }

    fn ty(&mut self) -> Ty {
        if self.eat_words(&["list", "of"]) {
            Ty::List(Box::new(self.ty()))
        } else if self.eat_words(&["map", "of"]) {
            let k = self.ty();
            self.expect_word("to");
            Ty::Map(Box::new(k), Box::new(self.ty()))
        } else if self.eat_word("maybe") {
            Ty::Maybe(Box::new(self.ty()))
        } else if self.eat_words(&["channel", "of"]) {
            Ty::Channel(Box::new(self.ty()))
        } else if self.eat_words(&["task", "of"]) {
            Ty::Task(Box::new(self.ty()), false)
        } else {
            match self.name().as_str() {
                "string" => Ty::Str,
                "integer" => Ty::Int,
                "float" => Ty::Float,
                "boolean" => Ty::Bool,
                "anything" => Ty::Any,
                "nothing" => Ty::Nothing,
                "" => Ty::Unknown,
                // A data block or a choice. The checker tells them apart.
                other => Ty::Record(other.to_string()),
            }
        }
    }

    // Precedence, loosest first: otherwise, or, and, not, comparison, + -, * / mod, unary -, postfix.

    fn expression(&mut self) -> Expr {
        let left = self.or();
        if self.eat_word("otherwise") {
            let right = self.expression();
            return expr(Kind::Otherwise(Box::new(left), Box::new(right)), self.line);
        }
        left
    }

    fn or(&mut self) -> Expr {
        let mut left = self.and();
        while self.eat_word("or") {
            let right = self.and();
            left = expr(Kind::Binary("or".into(), Box::new(left), Box::new(right)), self.line);
        }
        left
    }

    fn and(&mut self) -> Expr {
        let mut left = self.not();
        while self.eat_word("and") {
            let right = self.not();
            left = expr(Kind::Binary("and".into(), Box::new(left), Box::new(right)), self.line);
        }
        left
    }

    fn not(&mut self) -> Expr {
        if self.eat_word("not") {
            let inner = self.not();
            return expr(Kind::Not(Box::new(inner)), self.line);
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Expr {
        let left = self.sum();
        let op = if self.eat_words(&["is", "not"]) {
            "is not"
        } else if self.eat_word("is") {
            "is"
        } else if self.eat_word("contains") {
            "contains"
        } else if self.eat_sym(">=") {
            ">="
        } else if self.eat_sym("<=") {
            "<="
        } else if self.eat_sym(">") {
            ">"
        } else if self.eat_sym("<") {
            "<"
        } else {
            return left;
        };
        let right = self.sum();
        expr(Kind::Binary(op.into(), Box::new(left), Box::new(right)), self.line)
    }

    fn sum(&mut self) -> Expr {
        let mut left = self.product();
        loop {
            let op = if self.eat_sym("+") {
                "+"
            } else if self.eat_sym("-") {
                "-"
            } else {
                return left;
            };
            let right = self.product();
            left = expr(Kind::Binary(op.into(), Box::new(left), Box::new(right)), self.line);
        }
    }

    fn product(&mut self) -> Expr {
        let mut left = self.unary();
        loop {
            let op = if self.eat_sym("*") {
                "*"
            } else if self.eat_sym("/") {
                "/"
            } else if self.eat_word("mod") {
                "mod"
            } else {
                return left;
            };
            let right = self.unary();
            left = expr(Kind::Binary(op.into(), Box::new(left), Box::new(right)), self.line);
        }
    }

    fn unary(&mut self) -> Expr {
        if self.eat_sym("-") {
            let inner = self.unary();
            return expr(Kind::Negate(Box::new(inner)), self.line);
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Expr {
        let mut e = self.primary();
        loop {
            if self.eat_sym(".") {
                let field = self.name();
                e = expr(Kind::Field(Box::new(e), field), self.line);
            } else if self.eat_word("at") {
                let index = self.primary();
                e = expr(Kind::At(Box::new(e), Box::new(index)), self.line);
            } else if self.eat_word("as") {
                let ty = self.ty();
                e = expr(Kind::As(Box::new(e), ty), self.line);
            } else {
                return e;
            }
        }
    }

    fn primary(&mut self) -> Expr {
        let line = self.line;
        let Some(tok) = self.peek().cloned() else {
            self.fail("This line ends where a value was expected.");
            return expr(Kind::Nothing, line);
        };
        self.pos += 1;
        match tok {
            Tok::Int(n) => expr(Kind::Int(n), line),
            Tok::Float(n) => expr(Kind::Float(n), line),
            Tok::Str(s) => expr(Kind::Str(self.pieces(&s)), line),
            Tok::Sym("(") => {
                let inner = self.expression();
                self.expect_sym(")");
                inner
            }
            Tok::Sym("[") => {
                let mut items = Vec::new();
                while !self.sym("]") && self.peek().is_some() && !self.failed {
                    items.push(self.expression());
                    if !self.eat_sym(",") {
                        break;
                    }
                }
                self.expect_sym("]");
                expr(Kind::List(items), line)
            }
            Tok::Sym("{") => {
                let mut pairs = Vec::new();
                while !self.sym("}") && self.peek().is_some() && !self.failed {
                    let key = self.expression();
                    self.expect_sym(":");
                    pairs.push((key, self.expression()));
                    if !self.eat_sym(",") {
                        break;
                    }
                }
                self.expect_sym("}");
                expr(Kind::Map(pairs), line)
            }
            Tok::Sym(s) => {
                self.fail(format!("Did not expect \"{s}\" here."));
                expr(Kind::Nothing, line)
            }
            Tok::Word(w) => match w.as_str() {
                "true" => expr(Kind::Bool(true), line),
                "false" => expr(Kind::Bool(false), line),
                "nothing" => expr(Kind::Nothing, line),
                "length" if self.eat_word("of") => {
                    let inner = self.unary();
                    expr(Kind::LengthOf(Box::new(inner)), line)
                }
                "text" if self.eat_word("of") => {
                    let inner = self.unary();
                    expr(Kind::TextOf(Box::new(inner)), line)
                }
                "keys" if self.eat_word("of") => {
                    let inner = self.unary();
                    expr(Kind::KeysOf(Box::new(inner)), line)
                }
                "empty" if self.eat_words(&["list", "of"]) => expr(Kind::EmptyList(self.ty()), line),
                "empty" if self.eat_words(&["map", "of"]) => {
                    let k = self.ty();
                    self.expect_word("to");
                    expr(Kind::EmptyMap(k, self.ty()), line)
                }
                "channel" if self.eat_word("of") => expr(Kind::NewChannel(self.ty()), line),
                "receive" if self.eat_word("from") => {
                    let inner = self.postfix();
                    expr(Kind::Receive(Box::new(inner)), line)
                }
                "wait" if self.eat_word("for") => {
                    let inner = self.postfix();
                    expr(Kind::Wait(Box::new(inner)), line)
                }
                "try" => {
                    let inner = self.unary();
                    expr(Kind::Try(Box::new(inner)), line)
                }
                "all" if matches!(self.peek(), Some(Tok::Word(n)) if n.chars().next().is_some_and(char::is_uppercase)) => expr(Kind::All(self.name()), line),
                "start" => {
                    let inner = self.postfix();
                    expr(Kind::Start(Box::new(inner)), line)
                }
                _ => {
                    // name            a variable, or a call with nothing to pass
                    // name with a 1, b 2   a call, a record, or a choice variant
                    let mut args = None;
                    if self.eat_word("with") {
                        let mut list: Vec<(String, Expr)> = Vec::new();
                        loop {
                            let label = self.name();
                            if self.failed {
                                break;
                            }
                            list.push((label, self.expression()));
                            // A comma continues this call only when what follows is another of its names.
                            // Otherwise the comma belongs to whatever surrounds the call, such as a list.
                            let next_is_label = match (self.toks.get(self.pos + 1), self.labels.get(&w)) {
                                (Some(Tok::Word(next)), Some(known)) => known.contains(next) && !list.iter().any(|(l, _)| l == next),
                                (Some(Tok::Word(_)), None) => !matches!(self.toks.get(self.pos + 2), Some(Tok::Word(x)) if x == "with"),
                                _ => false,
                            };
                            if !(self.sym(",") && next_is_label) {
                                break;
                            }
                            self.pos += 1;
                        }
                        args = Some(list);
                    }
                    expr(Kind::Name(w, args), line)
                }
            },
        }
    }

    /// "Hello, {user.name}" becomes text, a placeholder, and nothing else.
    fn pieces(&mut self, s: &str) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut rest = s;
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            let inside = &rest[open + 1..open + close];
            let is_path = !inside.is_empty() && inside.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '_') && !p.chars().next().unwrap().is_ascii_digit());
            if !is_path {
                out.push(Piece::Text(rest[..open + close + 1].to_string()));
                rest = &rest[open + close + 1..];
                continue;
            }
            if open > 0 {
                out.push(Piece::Text(rest[..open].to_string()));
            }
            let mut parts = inside.split('.');
            let mut e = expr(Kind::Name(parts.next().unwrap().to_string(), None), self.line);
            for p in parts {
                e = expr(Kind::Field(Box::new(e), p.to_string()), self.line);
            }
            out.push(Piece::Hole(e));
            rest = &rest[open + close + 1..];
        }
        if !rest.is_empty() || out.is_empty() {
            out.push(Piece::Text(rest.to_string()));
        }
        out
    }

    /// `name (type), name (type)`
    fn params(&mut self) -> Vec<(String, Ty)> {
        let mut out = Vec::new();
        loop {
            let name = self.name();
            self.expect_sym("(");
            let ty = self.ty();
            self.expect_sym(")");
            if self.failed {
                break;
            }
            out.push((name, ty));
            if !self.eat_sym(",") {
                break;
            }
        }
        out
    }
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

pub fn block(nodes: &[Node], labels: &Labels, diags: &mut Vec<Diag>) -> Vec<Stmt> {
    let mut out: Vec<Stmt> = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let n = &nodes[i];
        i += 1;
        let line = n.line;
        let childless = |diags: &mut Vec<Diag>| {
            if !n.children.is_empty() {
                err(diags, n.children[0].line, "This line is indented, but the line above it does not start a block.");
            }
        };
        let mut p = Parser::new(&n.text, line, labels, diags);
        let kind = match first_word(&n.text) {
            "let" => {
                p.pos += 1;
                let changeable = p.eat_word("changeable");
                let name = p.name();
                let declared = if p.eat_sym("(") {
                    let t = p.ty();
                    p.expect_sym(")");
                    Some(t)
                } else {
                    None
                };
                p.expect_word("be");
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Let { name, changeable, declared, value }
            }
            "change" => {
                p.pos += 1;
                let target = p.postfix();
                p.expect_word("to");
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Change { target, value }
            }
            "add" => {
                p.pos += 1;
                let value = p.or();
                p.expect_word("to");
                let list = p.postfix();
                p.done();
                childless(diags);
                StmtKind::Add { value, list }
            }
            "say" => {
                p.pos += 1;
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Say(value)
            }
            "if" => {
                p.pos += 1;
                let cond = p.expression();
                p.done();
                let mut arms = vec![(cond, block(&n.children, labels, diags))];
                let mut otherwise = None;
                while i < nodes.len() && first_word(&nodes[i].text) == "else" {
                    let e = &nodes[i];
                    i += 1;
                    let mut q = Parser::new(&e.text, e.line, labels, diags);
                    q.pos += 1;
                    if q.eat_word("if") {
                        let cond = q.expression();
                        q.done();
                        arms.push((cond, block(&e.children, labels, diags)));
                    } else {
                        q.done();
                        otherwise = Some(block(&e.children, labels, diags));
                        break;
                    }
                }
                StmtKind::If { arms, otherwise }
            }
            "else" => {
                err(diags, line, "\"else\" must follow an \"if\" at the same indentation.");
                continue;
            }
            "while" => {
                p.pos += 1;
                let cond = p.expression();
                p.done();
                StmtKind::While(cond, block(&n.children, labels, diags))
            }
            "for" => {
                p.pos += 1;
                p.expect_word("each");
                if p.eat_word("stored") {
                    let name = p.name();
                    p.expect_word("in");
                    let data = p.name();
                    p.done();
                    out.push(Stmt { kind: StmtKind::ForStored { name, data, body: block(&n.children, labels, diags) }, line });
                    continue;
                }
                let name = p.name();
                if p.eat_words(&["received", "from"]) {
                    let channel = p.expression();
                    p.done();
                    StmtKind::ForReceived { name, channel, body: block(&n.children, labels, diags) }
                } else if p.eat_word("from") {
                    let from = p.sum();
                    p.expect_word("to");
                    let to = p.sum();
                    p.done();
                    StmtKind::ForRange { name, from, to, body: block(&n.children, labels, diags) }
                } else {
                    p.expect_word("in");
                    let items = p.expression();
                    p.done();
                    StmtKind::ForIn { name, items, body: block(&n.children, labels, diags) }
                }
            }
            "match" => {
                p.pos += 1;
                let subject = p.expression();
                p.done();
                let mut arms = Vec::new();
                let mut otherwise = None;
                for c in &n.children {
                    let words: Vec<&str> = c.text.split_whitespace().collect();
                    match words.as_slice() {
                        ["when", variant] => arms.push((variant.to_string(), block(&c.children, labels, diags), c.line)),
                        ["otherwise"] => otherwise = Some(block(&c.children, labels, diags)),
                        _ => err(diags, c.line, "Inside match, write \"when <name>\" or \"otherwise\"."),
                    }
                }
                StmtKind::Match { subject, arms, otherwise }
            }
            "give" => {
                p.pos += 1;
                let value = if p.peek().is_some() { Some(p.expression()) } else { None };
                p.done();
                childless(diags);
                StmtKind::Give(value)
            }
            "stop" if n.text == "stop" => StmtKind::Stop,
            "skip" if n.text == "skip" => StmtKind::Skip,
            "fail" => {
                p.pos += 1;
                p.expect_word("with");
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Fail(value)
            }
            "send" => {
                p.pos += 1;
                let value = p.or();
                p.expect_word("to");
                let channel = p.postfix();
                p.done();
                childless(diags);
                StmtKind::Send { value, channel }
            }
            "forget" => {
                p.pos += 1;
                let name = p.name();
                p.done();
                childless(diags);
                StmtKind::Forget(name)
            }
            "keep" => {
                p.pos += 1;
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Keep(value)
            }
            "replace" => {
                p.pos += 1;
                p.expect_word("all");
                let data = p.name();
                p.expect_word("with");
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::ReplaceAll { data, value }
            }
            "close" => {
                p.pos += 1;
                let channel = p.postfix();
                p.done();
                childless(diags);
                StmtKind::Close(channel)
            }
            "attempt" if n.text == "attempt" => {
                let body = block(&n.children, labels, diags);
                let mut handler = Vec::new();
                if i < nodes.len() && nodes[i].text == "on failure" {
                    handler = block(&nodes[i].children, labels, diags);
                    i += 1;
                } else {
                    err(diags, line, "\"attempt\" must be followed by \"on failure\" at the same indentation.");
                }
                StmtKind::Attempt { body, handler }
            }
            "on" if n.text == "on failure" => {
                err(diags, line, "\"on failure\" must follow an \"attempt\" at the same indentation.");
                continue;
            }
            _ => {
                let value = p.expression();
                p.done();
                childless(diags);
                StmtKind::Expr(value)
            }
        };
        out.push(Stmt { kind, line });
    }
    out
}

pub fn function(name: &str, node: &Node, labels: &Labels, diags: &mut Vec<Diag>) -> Function {
    let mut f = Function { name: name.to_string(), params: Vec::new(), gives: Ty::Nothing, can_fail: false, body: Vec::new(), line: node.line, uses_store: false, changes_store: false };
    let mut start = 0;
    for (i, n) in node.children.iter().enumerate() {
        match first_word(&n.text) {
            "takes" => {
                let mut p = Parser::new(&n.text, n.line, labels, diags);
                p.pos += 1;
                f.params = p.params();
                p.done();
            }
            "gives" => {
                let mut p = Parser::new(&n.text, n.line, labels, diags);
                p.pos += 1;
                f.gives = p.ty();
                p.done();
            }
            "can" if n.text == "can fail" => f.can_fail = true,
            _ => break,
        }
        start = i + 1;
    }
    f.body = block(&node.children[start..], labels, diags);
    f
}

/// The names in `a (type), b (type)`, read without a full parse. Used before any body is parsed.
pub fn label_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    for c in text.chars().chain(std::iter::once(',')) {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.extend(current.split_whitespace().next().map(String::from));
                current.clear();
                continue;
            }
            _ => {}
        }
        if depth == 0 || c == '(' {
            current.push(if c == '(' { ' ' } else { c });
        }
    }
    out
}

pub fn choice(name: &str, node: &Node, labels: &Labels, diags: &mut Vec<Diag>) -> Choice {
    let mut c = Choice { name: name.to_string(), variants: Vec::new(), line: node.line };
    for n in &node.children {
        let mut p = Parser::new(&n.text, n.line, labels, diags);
        let variant = p.name();
        let fields = if p.eat_word("with") { p.params() } else { Vec::new() };
        p.done();
        c.variants.push((variant, fields));
    }
    if c.variants.is_empty() {
        err(diags, node.line, format!("Choice {name} needs at least one option."));
    }
    c
}

/// One expression on its own, as used by `do run ...` in a chat and `show ... as` in a screen.
pub fn expression(text: &str, line: usize, labels: &Labels, diags: &mut Vec<Diag>) -> Expr {
    let mut p = Parser::new(text, line, labels, diags);
    let e = p.expression();
    p.done();
    e
}

// ---------- Walking the tree ----------

pub fn each_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.kind {
        Kind::Str(pieces) => {
            for p in pieces {
                if let Piece::Hole(h) = p {
                    each_expr(h, f);
                }
            }
        }
        Kind::List(items) => items.iter().for_each(|i| each_expr(i, f)),
        Kind::Map(pairs) => pairs.iter().for_each(|(k, v)| {
            each_expr(k, f);
            each_expr(v, f);
        }),
        Kind::Name(_, Some(args)) => args.iter().for_each(|(_, v)| each_expr(v, f)),
        Kind::Binary(_, l, r) | Kind::At(l, r) | Kind::Otherwise(l, r) => {
            each_expr(l, f);
            each_expr(r, f);
        }
        Kind::Field(i, _) | Kind::Not(i) | Kind::Negate(i) | Kind::As(i, _) | Kind::LengthOf(i) | Kind::TextOf(i) | Kind::KeysOf(i) | Kind::Try(i) | Kind::Start(i) | Kind::Wait(i) | Kind::Receive(i) => each_expr(i, f),
        Kind::Int(_) | Kind::Float(_) | Kind::Bool(_) | Kind::Nothing | Kind::EmptyList(_) | Kind::EmptyMap(..) | Kind::NewChannel(_) | Kind::Name(_, None) | Kind::All(_) => {}
    }
}

/// Calls `on_stmt` for every statement and `on_expr` for every expression inside `stmts`.
pub fn each(stmts: &[Stmt], on_stmt: &mut dyn FnMut(&Stmt), on_expr: &mut dyn FnMut(&Expr)) {
    for s in stmts {
        on_stmt(s);
        match &s.kind {
            StmtKind::Let { value, .. } | StmtKind::Say(value) | StmtKind::Fail(value) | StmtKind::Close(value) | StmtKind::Keep(value) | StmtKind::Expr(value) | StmtKind::ReplaceAll { value, .. } => each_expr(value, on_expr),
            StmtKind::Change { target: a, value: b } | StmtKind::Add { value: a, list: b } | StmtKind::Send { value: a, channel: b } => {
                each_expr(a, on_expr);
                each_expr(b, on_expr);
            }
            StmtKind::If { arms, otherwise } => {
                for (cond, body) in arms {
                    each_expr(cond, on_expr);
                    each(body, on_stmt, on_expr);
                }
                if let Some(body) = otherwise {
                    each(body, on_stmt, on_expr);
                }
            }
            StmtKind::While(cond, body) | StmtKind::ForIn { items: cond, body, .. } | StmtKind::ForReceived { channel: cond, body, .. } => {
                each_expr(cond, on_expr);
                each(body, on_stmt, on_expr);
            }
            StmtKind::ForRange { from, to, body, .. } => {
                each_expr(from, on_expr);
                each_expr(to, on_expr);
                each(body, on_stmt, on_expr);
            }
            StmtKind::Match { subject, arms, otherwise } => {
                each_expr(subject, on_expr);
                for (_, body, _) in arms {
                    each(body, on_stmt, on_expr);
                }
                if let Some(body) = otherwise {
                    each(body, on_stmt, on_expr);
                }
            }
            StmtKind::Give(value) => {
                if let Some(v) = value {
                    each_expr(v, on_expr);
                }
            }
            StmtKind::Attempt { body, handler } => {
                each(body, on_stmt, on_expr);
                each(handler, on_stmt, on_expr);
            }
            StmtKind::ForStored { body, .. } => each(body, on_stmt, on_expr),
            StmtKind::Stop | StmtKind::Skip | StmtKind::Forget(_) => {}
        }
    }
}

/// Works out which functions read or change stored data, directly or through what they call.
pub fn effects(functions: &mut [Function]) {
    use std::cell::{Cell, RefCell};
    let mut calls: Vec<Vec<String>> = Vec::new();
    for f in functions.iter_mut() {
        let (reads, writes) = (Cell::new(false), Cell::new(false));
        let called = RefCell::new(Vec::new());
        each(
            &f.body,
            &mut |s| {
                if matches!(s.kind, StmtKind::Keep(_) | StmtKind::ReplaceAll { .. } | StmtKind::ForStored { .. }) {
                    writes.set(true);
                }
            },
            &mut |e| match &e.kind {
                Kind::All(_) => reads.set(true),
                Kind::Name(n, _) => called.borrow_mut().push(n.clone()),
                _ => {}
            },
        );
        f.changes_store = writes.get();
        f.uses_store = reads.get() || writes.get();
        calls.push(called.into_inner());
    }
    // Spread through calls until nothing changes.
    loop {
        let mut changed = false;
        for i in 0..functions.len() {
            for name in &calls[i] {
                let Some(callee) = functions.iter().find(|g| g.name == *name) else { continue };
                let (uses, changes) = (callee.uses_store, callee.changes_store);
                if (uses && !functions[i].uses_store) || (changes && !functions[i].changes_store) {
                    functions[i].uses_store |= uses;
                    functions[i].changes_store |= changes;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Text such as "I'll add {amount} to {item}" as an expression, placeholders included.
pub fn text_expr(text: &str, line: usize, labels: &Labels, diags: &mut Vec<Diag>) -> Expr {
    let mut p = Parser::new("", line, labels, diags);
    let pieces = p.pieces(text);
    expr(Kind::Str(pieces), line)
}
