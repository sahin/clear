//! Lines and indentation to a tree. No meaning is assigned here.

#[derive(Clone, Debug)]
pub struct Node {
    pub text: String,
    pub line: usize,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub line: usize,
    pub msg: String,
}

pub fn err(diags: &mut Vec<Diag>, line: usize, msg: impl Into<String>) {
    diags.push(Diag { line, msg: msg.into() });
}

fn strip_comment(line: &str) -> &str {
    let b = line.as_bytes();
    let mut quoted = false;
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b'"' {
            quoted = !quoted;
        }
        if !quoted && b[i] == b'/' && b[i + 1] == b'/' {
            return &line[..i];
        }
    }
    line
}

pub fn parse(src: &str, diags: &mut Vec<Diag>) -> Vec<Node> {
    // (indent, node) rows first, then fold into a tree.
    let mut flat: Vec<(usize, Node)> = Vec::new();
    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        if i == 0 && raw.starts_with("#!") {
            continue; // lets a .clear file be executable: #!/usr/bin/env -S clear run
        }
        let text = strip_comment(raw).trim_end();
        if text.trim().is_empty() {
            continue;
        }
        let lead = text.len() - text.trim_start().len();
        if text[..lead].contains('\t') {
            err(diags, line, "Tabs are not valid. Indent with 4 spaces.");
            continue;
        }
        if lead % 4 != 0 {
            err(diags, line, format!("Indentation is {lead} spaces. Use multiples of 4."));
            continue;
        }
        flat.push((lead / 4, Node { text: text.trim().to_string(), line, children: Vec::new() }));
    }
    fn build(flat: &[(usize, Node)], pos: &mut usize, depth: usize, diags: &mut Vec<Diag>) -> Vec<Node> {
        let mut out = Vec::new();
        while *pos < flat.len() {
            let (indent, node) = &flat[*pos];
            if *indent < depth {
                break;
            }
            if *indent > depth {
                err(diags, node.line, "Indented too far under the line above.");
                *pos += 1;
                continue;
            }
            let mut node = node.clone();
            *pos += 1;
            node.children = build(flat, pos, depth + 1, diags);
            out.push(node);
        }
        out
    }
    build(&flat, &mut 0, 0, diags)
}

/// `"text"` to `text`, or None when the string is not a quoted literal.
pub fn unquote(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() >= 2 && s.starts_with('"') && s.ends_with('"')).then(|| s[1..s.len() - 1].to_string())
}

/// Splits on commas that are outside double quotes.
pub fn split_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            ',' if !quoted => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

pub fn nearest(word: &str, options: &[String]) -> String {
    fn distance(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut cur = vec![i];
            for j in 1..=b.len() {
                cur.push((prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1])));
            }
            prev = cur;
        }
        prev[b.len()]
    }
    options
        .iter()
        .map(|o| (distance(word, o), o))
        .min()
        .filter(|(d, _)| *d <= (word.len() / 2).max(2))
        .map(|(_, o)| format!(" Did you mean \"{o}\"?"))
        .unwrap_or_default()
}
