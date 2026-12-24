//! clear: structured English to Rust.
//!
//!   clear check <file.clear>          find every problem, write nothing
//!   clear emit  <file.clear>          print the generated Rust
//!   clear build <file.clear>          write a Rust crate and compile it to a native binary
//!   clear run   <file.clear>          build, then start the app

mod emit;
mod gen;
mod lang;
mod model;
mod parse;
mod types;

use std::path::{Path, PathBuf};
use std::process::{exit, Command};

const RUNTIME: &str = include_str!("../runtime/runtime.rs");
const CORE: &str = include_str!("../runtime/core.rs");
const CSS: &str = include_str!("../assets/app.css");

struct Compiled {
    model: model::Model,
    rust: String,
}

fn compile(path: &Path) -> Result<Compiled, i32> {
    let src = std::fs::read_to_string(path).map_err(|e| {
        eprintln!("Cannot read {}: {e}", path.display());
        2
    })?;
    let mut diags = Vec::new();
    // Files brought in with `use "other.clear"`. Lines in file number k are numbered from k million,
    // so one number says both which file and which line.
    let mut files: Vec<(PathBuf, String)> = vec![(path.to_path_buf(), src)];
    let nodes = load(0, &mut files, &mut diags);
    let model = model::build(&nodes, &mut diags);
    if !diags.is_empty() {
        diags.sort_by_key(|d| d.line);
        for d in &diags {
            let (file, line) = (d.line / FILE_STEP, d.line % FILE_STEP);
            let (name, text) = &files[file.min(files.len() - 1)];
            eprintln!("{}:{}: {}", name.display(), line, d.msg);
            if let Some(l) = text.lines().nth(line.saturating_sub(1)) {
                eprintln!("    {}", l.trim_end());
            }
        }
        eprintln!("\n{} problem{}. Nothing was built.", diags.len(), if diags.len() == 1 { "" } else { "s" });
        return Err(1);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let rust = gen::rust(&model, &name);
    Ok(Compiled { model, rust })
}

const FILE_STEP: usize = 1_000_000;

fn renumber(nodes: &mut [parse::Node], offset: usize) {
    for n in nodes {
        n.line += offset;
        renumber(&mut n.children, offset);
    }
}

/// Parses file number `index` and, in place of each `use "path"` line, the blocks of the file it names.
/// A used file gives its blocks but not its product: the product is the file being built.
fn load(index: usize, files: &mut Vec<(PathBuf, String)>, diags: &mut Vec<parse::Diag>) -> Vec<parse::Node> {
    let offset = index * FILE_STEP;
    let before = diags.len();
    let mut nodes = parse::parse(&files[index].1.clone(), diags);
    for d in &mut diags[before..] {
        d.line += offset;
    }
    renumber(&mut nodes, offset);
    let mut out = Vec::new();
    for n in nodes {
        let Some(rest) = n.text.strip_prefix("use ") else {
            if !(index > 0 && n.text.starts_with("product ")) {
                out.push(n);
            }
            continue;
        };
        let Some(name) = parse::unquote(rest) else {
            parse::err(diags, n.line, "A use line reads: use \"other.clear\"");
            continue;
        };
        let target = files[index].0.parent().unwrap_or(Path::new(".")).join(&name);
        let same = |p: &Path| p.canonicalize().ok().is_some_and(|c| Some(c) == target.canonicalize().ok());
        if files.iter().any(|(p, _)| same(p)) {
            continue; // already brought in; a file is used once however many files name it
        }
        match std::fs::read_to_string(&target) {
            Ok(text) => {
                files.push((target, text));
                let used = load(files.len() - 1, files, diags);
                out.extend(used);
            }
            Err(e) => parse::err(diags, n.line, format!("Cannot read \"{name}\": {e}")),
        }
    }
    out
}

fn report(m: &model::Model) {
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    println!("{} v{}", m.name, m.version);
    println!("  Compiled to Rust: {}, {}, {}, {}, {}, {}", count(m.functions.len(), "function"), count(m.choices.len(), "choice"), count(m.data.len(), "data block"), count(m.components.len(), "component"), count(m.screens.len(), "screen"), count(m.chats.len(), "chat"));
    println!("  MCP tools: {}", gen::tool_names(m).len());
    if !m.flows.is_empty() {
        println!("  Flows that run functions: {}. Their other lines are left to the agent.", m.flows.iter().map(|f| f.name.clone()).collect::<Vec<_>>().join(", "));
    }
    let handed: Vec<String> = m.prose.iter().filter(|p| matches!(p.keyword.as_str(), "flow" | "rule" | "skill") && !m.flows.iter().any(|f| p.keyword == "flow" && f.name == p.name)).map(|p| format!("{} {}", p.keyword, p.name)).collect();
    if !handed.is_empty() {
        println!("  Handed to the agent as instructions, not compiled: {}", handed.join(", "));
    }
    let skipped: Vec<String> = m.prose.iter().filter(|p| !matches!(p.keyword.as_str(), "flow" | "rule" | "skill")).map(|p| format!("{} {}", p.keyword, p.name)).collect();
    if !skipped.is_empty() {
        println!("  Read but not used yet: {}", skipped.join(", "));
    }
    for r in &m.render {
        if !r.ends_with(": html") {
            println!("  Note: deploy {r} is not built yet. This build draws with html.");
        }
    }
}

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(path, text) {
        eprintln!("Cannot write {}: {e}", path.display());
        exit(2);
    }
}

/// Writes the crate and compiles it. Returns the path of the binary.
fn build(path: &Path, out: Option<PathBuf>, quiet: bool) -> Result<PathBuf, i32> {
    let c = compile(path)?;
    let slug = gen::slug(&c.model.ident);
    let dir = out.unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).join("build").join(&slug));
    write(&dir.join("Cargo.toml"), &gen::cargo_toml(&c.model));
    write(&dir.join("src/main.rs"), &c.rust);
    write(&dir.join("src/runtime.rs"), RUNTIME);
    write(&dir.join("src/core.rs"), CORE);
    write(&dir.join("assets/app.css"), CSS);

    if !quiet {
        report(&c.model);
        println!("  Rust written to {}", dir.join("src/main.rs").display());
        println!("  Compiling...");
    }
    let status = Command::new("cargo").args(["build", "--release", "--quiet"]).current_dir(&dir).status();
    match status {
        Ok(s) if s.success() => {}
        Ok(_) => {
            eprintln!("The generated Rust did not compile. That is a bug in the Clear compiler, not in your file.");
            return Err(3);
        }
        Err(e) => {
            eprintln!("Could not run cargo ({e}). Clear needs a Rust toolchain: https://rustup.rs");
            return Err(3);
        }
    }
    let bin = dir.join("target/release").join(format!("{slug}{}", std::env::consts::EXE_SUFFIX));
    let bin = bin.canonicalize().unwrap_or(bin);

    // Files that let an agent use the app as soon as it is built.
    let mcp = format!("{{\n  \"mcpServers\": {{\n    {:?}: {{\n      \"command\": {:?},\n      \"args\": [\"mcp\"]\n    }}\n  }}\n}}\n", slug, bin.to_string_lossy());
    write(&dir.join(".mcp.json"), &mcp);
    let mut agents = c.model.agents.clone();
    if agents.is_empty() {
        agents.push(model::Agent { name: "Operator".into(), role: String::new(), personality: String::new(), knowledge: String::new(), behaviour: String::new() });
    }
    for a in &agents {
        write(&dir.join(".claude/agents").join(format!("{}.md", gen::slug(&a.name))), &gen::agent_markdown(&c.model, a));
    }
    if !quiet {
        println!("  Binary:  {}", bin.display());
        println!("  Agents:  {}", agents.iter().map(|a| format!(".claude/agents/{}.md", gen::slug(&a.name))).collect::<Vec<_>>().join(", "));
        println!("  MCP:     {} (run the binary with \"mcp\")", dir.join(".mcp.json").display());
    }
    Ok(bin)
}

fn usage() -> ! {
    eprintln!("clear: structured English to Rust\n\n  clear check <file.clear>               find every problem, write nothing\n  clear emit  <file.clear>               print the generated Rust\n  clear build <file.clear> [--out DIR]   write a Rust crate and compile a native binary\n  clear run   <file.clear> [--port N]    build, then start the app\n  clear mcp   <file.clear>               build, then serve the app's tools over MCP (stdio)");
    exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `clear file.clear` and a `#!/usr/bin/env clear` first line both mean run.
    let (cmd, rest) = match args.first() {
        Some(a) if a.ends_with(".clear") => ("run", &args[..]),
        Some(a) => (a.as_str(), &args[1..]),
        None => usage(),
    };
    let rest = &rest[..rest.iter().position(|a| a == "--").unwrap_or(rest.len())];
    let Some(file) = rest.iter().find(|a| !a.starts_with("--") && a.ends_with(".clear")).map(PathBuf::from) else { usage() };
    let flag = |name: &str| rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1)).cloned();

    let code = match cmd {
        "check" => compile(&file).map(|c| {
            report(&c.model);
            println!("  No problems.");
        }),
        "emit" => compile(&file).map(|c| print!("{}", c.rust)),
        "build" => build(&file, flag("--out").map(PathBuf::from), false).map(|_| ()),
        "run" | "mcp" => {
            // A file that is only a program prints its own output, so the build stays quiet.
            let program = compile(&file).map(|c| c.model.screens.is_empty() && c.model.chats.is_empty() && c.model.functions.iter().any(|f| f.name == "main"));
            program.and_then(|program| {
                let bin = build(&file, flag("--out").map(PathBuf::from), cmd == "mcp" || program)?;
                let mut app = Command::new(&bin);
                if cmd == "mcp" {
                    app.arg("mcp");
                } else if program {
                    app.arg("run");
                    // Anything after "--" goes to the program, which reads it with "arguments".
                    if let Some(i) = args.iter().position(|a| a == "--") {
                        app.args(&args[i + 1..]);
                    }
                } else {
                    app.arg("serve");
                    if let Some(p) = flag("--port") {
                        app.args(["--port", &p]);
                    }
                }
                // The app keeps its data next to the .clear file.
                // A program stays where it was started, so the paths it is given mean what the user meant.
                if !program {
                    app.current_dir(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")));
                }
                app.status().map(|s| exit(s.code().unwrap_or(0))).map_err(|e| {
                    eprintln!("Cannot start {}: {e}", bin.display());
                    3
                })
            })
        }
        _ => usage(),
    };
    if let Err(code) = code {
        exit(code);
    }
}
