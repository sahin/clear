//! clear: structured English to native code.
//!
//!   clear check <file.clear>          find every problem, write nothing
//!   clear emit  <file.clear>          print the generated Blood or Rust
//!   clear emit  <file.clear> --emit asm
//!                                     write assembly: Blood for a program, Rust for an app
//!   clear build <file.clear>          compile the file to a native binary
//!   clear build <file.clear> --emit asm
//!                                     also write the assembly
//!   clear build <file.clear> --target wasm
//!                                     compile a program to WebAssembly
//!   clear run   <file.clear>          build, then start the program or app
//!
//! A file that is only a program (functions, choices, data, and a `main`) compiles
//! through Blood, then LLVM IR, then assembly and native code. A product with screens,
//! chats, or components still compiles through Rust, so the web interface and MCP
//! server stay as they are. That Rust can also be emitted as assembly.

mod blood;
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
    blood: Option<String>,
}

fn is_program(m: &model::Model) -> bool {
    m.screens.is_empty() && m.chats.is_empty() && m.components.is_empty() && m.functions.iter().any(|f| f.name == "main")
}

fn compile(path: &Path) -> Result<Compiled, i32> {
    let src = std::fs::read_to_string(path).map_err(|e| {
        eprintln!("Cannot read {}: {e}", path.display());
        2
    })?;
    let mut diags = Vec::new();
    let nodes = parse::parse(&src, &mut diags);
    let model = model::build(&nodes, &mut diags);
    if !diags.is_empty() {
        diags.sort_by_key(|d| d.line);
        let lines: Vec<&str> = src.lines().collect();
        for d in &diags {
            eprintln!("{}:{}: {}", path.display(), d.line, d.msg);
            if let Some(l) = lines.get(d.line.saturating_sub(1)) {
                eprintln!("    {}", l.trim_end());
            }
        }
        eprintln!("\n{} problem{}. Nothing was built.", diags.len(), if diags.len() == 1 { "" } else { "s" });
        return Err(1);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let rust = gen::rust(&model, &name);
    let blood = if is_program(&model) {
        if let Some(fn_name) = blood::start_outside_main(&model.functions) {
            eprintln!("\"start\" currently runs only in \"main\". Move the start of \"{fn_name}\" into \"main\".");
            return Err(1);
        }
        let mut diags = Vec::new();
        let sym = types::symbols(&model, &model.functions, &model.choices, &mut diags);
        Some(blood::blood(&model, &sym, &model.functions, &model.choices, &name))
    } else {
        None
    };
    Ok(Compiled { model, rust, blood })
}

fn report(c: &Compiled) {
    let m = &c.model;
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    println!("{} v{}", m.name, m.version);
    if c.blood.is_some() {
        println!("  Compiled to Blood: {}, {}, {}", count(m.functions.len(), "function"), count(m.choices.len(), "choice"), count(m.data.len(), "data block"));
    } else {
        println!("  Compiled to Rust: {}, {}, {}, {}, {}, {}", count(m.functions.len(), "function"), count(m.choices.len(), "choice"), count(m.data.len(), "data block"), count(m.components.len(), "component"), count(m.screens.len(), "screen"), count(m.chats.len(), "chat"));
        println!("  MCP tools: {}", gen::tool_names(m).len());
    }
    let handed: Vec<String> = m.prose.iter().filter(|p| matches!(p.keyword.as_str(), "flow" | "rule" | "skill")).map(|p| format!("{} {}", p.keyword, p.name)).collect();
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

fn blood_bin() -> PathBuf {
    if let Ok(path) = std::env::var("BLOOD") {
        return PathBuf::from(path);
    }
    if Command::new("blood").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        return PathBuf::from("blood");
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".blood/bin/blood");
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from("blood")
}

fn wasmtime_bin() -> PathBuf {
    if let Ok(path) = std::env::var("WASMTIME") {
        return PathBuf::from(path);
    }
    if Command::new("wasmtime").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        return PathBuf::from("wasmtime");
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".wasmtime/bin/wasmtime");
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from("wasmtime")
}

fn wants_wasm(target: Option<&str>) -> Result<bool, i32> {
    match target {
        None | Some("native") => Ok(false),
        Some("wasm" | "wasm32" | "wasi" | "wasip1" | "wasm32-wasip1") => Ok(true),
        Some(other) => {
            eprintln!("Unknown target \"{other}\". Use \"native\" or \"wasm\".");
            Err(2)
        }
    }
}

fn wants_asm(emit: Option<&str>) -> Result<bool, i32> {
    match emit {
        None => Ok(false),
        Some("asm" | "assembly" | "s") => Ok(true),
        Some(other) => {
            eprintln!("Unknown emit \"{other}\". Use \"asm\".");
            Err(2)
        }
    }
}

fn clang_bin() -> PathBuf {
    if let Ok(path) = std::env::var("CLANG") {
        return PathBuf::from(path);
    }
    for name in ["clang", "clang-18"] {
        if Command::new(name).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return PathBuf::from(name);
        }
    }
    PathBuf::from("clang")
}

fn run_ok(cmd: &mut Command, quiet: bool, fail: &str) -> Result<(), i32> {
    let built = if quiet {
        cmd.output().map(|o| {
            if !o.status.success() {
                eprint!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            }
            o.status
        })
    } else {
        cmd.status()
    };
    match built {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => {
            eprintln!("{fail}");
            Err(3)
        }
        Err(e) => {
            eprintln!("{fail} ({e})");
            Err(3)
        }
    }
}

/// Blood writes LLVM IR. Clang turns each IR shard into assembly.
fn emit_blood_asm(dir: &Path, slug: &str, quiet: bool) -> Result<PathBuf, i32> {
    let ir = dir.join("ir");
    let asm = dir.join("asm");
    let _ = std::fs::remove_dir_all(&ir);
    let _ = std::fs::remove_dir_all(&asm);
    let _ = std::fs::create_dir_all(&asm);
    let blood = blood_bin();
    run_ok(
        Command::new(&blood).args(["build", "--emit", "ir", "-o"]).arg(&ir).current_dir(dir),
        quiet,
        "The generated Blood did not emit LLVM IR. That is a bug in the Clear compiler, not in your file.",
    )?;
    let mut cflags: Vec<String> = vec!["-S".into(), "-Wno-override-module".into()];
    if let Ok(manifest) = std::fs::read_to_string(ir.join("MANIFEST.txt")) {
        if let Some(line) = manifest.lines().find(|l| l.starts_with("cflags: ")) {
            cflags.extend(line["cflags: ".len()..].split_whitespace().map(str::to_string));
        }
    }
    let clang = clang_bin();
    let mut shards: Vec<PathBuf> = std::fs::read_dir(&ir)
        .map_err(|e| {
            eprintln!("Cannot read {}: {e}", ir.display());
            3
        })?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "ll"))
        .collect();
    shards.sort();
    let mut combined = String::new();
    for shard in &shards {
        let name = shard.file_stem().and_then(|s| s.to_str()).unwrap_or("shard");
        let out = asm.join(format!("{name}.s"));
        let mut cmd = Command::new(&clang);
        cmd.args(&cflags).arg(shard).arg("-o").arg(&out);
        run_ok(&mut cmd, true, "Clang could not turn the Blood LLVM IR into assembly. Install clang.")?;
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        combined.push_str(&format!("# {}\n{text}\n", out.file_name().and_then(|s| s.to_str()).unwrap_or("shard.s")));
    }
    let one = dir.join(format!("{slug}.s"));
    write(&one, &combined);
    if !quiet {
        println!("  LLVM IR: {}", ir.display());
        println!("  Assembly: {}", one.display());
        println!("  Shards:   {}", asm.display());
    }
    Ok(one)
}

fn emit_rust_asm(dir: &Path, slug: &str, quiet: bool) -> Result<PathBuf, i32> {
    run_ok(
        Command::new("cargo").args(["rustc", "--release", "--quiet", "--", "--emit", "asm"]).current_dir(dir),
        quiet,
        "The generated Rust did not emit assembly. That is a bug in the Clear compiler, not in your file.",
    )?;
    let deps = dir.join("target/release/deps");
    let crate_name = slug.replace('-', "_");
    let marker = format!(".{crate_name}.");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&deps)
        .map_err(|e| {
            eprintln!("Cannot read {}: {e}", deps.display());
            3
        })?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|e| e == "s")
                && p.file_name().and_then(|s| s.to_str()).is_some_and(|n| n.contains(&marker))
        })
        .collect();
    found.sort();
    if found.is_empty() {
        eprintln!("The Rust build wrote no assembly for {crate_name}.");
        return Err(3);
    }
    let mut combined = String::new();
    for src in &found {
        let text = std::fs::read_to_string(src).unwrap_or_default();
        combined.push_str(&format!("# {}\n{text}\n", src.file_name().and_then(|s| s.to_str()).unwrap_or("crate.s")));
    }
    let dest = dir.join(format!("{slug}.s"));
    write(&dest, &combined);
    if !quiet {
        println!("  Assembly: {}", dest.display());
    }
    Ok(dest)
}

/// Writes a Blood package and compiles it. Returns the path of the binary or the `.wasm` module.
fn build_blood(path: &Path, c: &Compiled, out: Option<PathBuf>, quiet: bool, wasm: bool, asm: bool) -> Result<PathBuf, i32> {
    let slug = gen::slug(&c.model.ident);
    let dir = out.unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).join("build").join(&slug));
    let source = c.blood.as_ref().expect("program");
    write(&dir.join("package.blood"), &blood::package_blood(&slug.replace('-', "_")));
    write(&dir.join("main.blood"), source);

    if !quiet {
        report(c);
        println!("  Blood written to {}", dir.join("main.blood").display());
        println!("  Compiling{}...", if wasm { " to WebAssembly" } else { "" });
    }
    let blood = blood_bin();
    let wasm_out = dir.join(format!("{slug}.wasm"));
    let mut cmd = Command::new(&blood);
    cmd.arg("build").current_dir(&dir);
    if wasm {
        cmd.args(["--target", "wasm32-wasip1", "-o"]).arg(&wasm_out);
    }
    let built = if quiet {
        cmd.output().map(|o| {
            if !o.status.success() {
                eprint!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            }
            o.status
        })
    } else {
        cmd.status()
    };
    match built {
        Ok(s) if s.success() => {}
        Ok(_) => {
            eprintln!("The generated Blood did not compile. That is a bug in the Clear compiler, not in your file.");
            return Err(3);
        }
        Err(e) => {
            eprintln!("Could not run blood ({e}). Clear programs need Blood: https://github.com/anomalyco/blood");
            return Err(3);
        }
    }
    let bin = if wasm {
        wasm_out
    } else {
        let named = dir.join(slug.replace('-', "_"));
        if dir.join("clear").exists() {
            dir.join("clear")
        } else if named.exists() {
            named
        } else {
            dir.join(&slug)
        }
    };
    let bin = bin.canonicalize().unwrap_or(bin);
    if !quiet {
        println!("  {}:  {}", if wasm { "Module" } else { "Binary" }, bin.display());
    }
    if asm {
        if wasm {
            eprintln!("Assembly is written for a native build. Drop --target wasm, or build native with --emit asm.");
            return Err(2);
        }
        emit_blood_asm(&dir, &slug, quiet)?;
    }
    Ok(bin)
}

/// Writes the crate and compiles it. Returns the path of the binary.
fn build_rust(path: &Path, c: &Compiled, out: Option<PathBuf>, quiet: bool, asm: bool) -> Result<PathBuf, i32> {
    let slug = gen::slug(&c.model.ident);
    let dir = out.unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).join("build").join(&slug));
    write(&dir.join("Cargo.toml"), &gen::cargo_toml(&c.model));
    write(&dir.join("src/main.rs"), &c.rust);
    write(&dir.join("src/runtime.rs"), RUNTIME);
    write(&dir.join("src/core.rs"), CORE);
    write(&dir.join("assets/app.css"), CSS);

    if !quiet {
        report(c);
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
    if asm {
        emit_rust_asm(&dir, &slug, quiet)?;
    }
    Ok(bin)
}

fn build(path: &Path, out: Option<PathBuf>, quiet: bool, wasm: bool, asm: bool) -> Result<PathBuf, i32> {
    let c = compile(path)?;
    if wasm && c.blood.is_none() {
        eprintln!("WebAssembly is for a program: functions, choices, data, and main. This file is a product app, so it compiles through Rust.");
        return Err(2);
    }
    if c.blood.is_some() {
        build_blood(path, &c, out, quiet, wasm, asm)
    } else {
        build_rust(path, &c, out, quiet, asm)
    }
}

fn usage() -> ! {
    eprintln!("clear: structured English to native code\n\n  clear check <file.clear>                         find every problem, write nothing\n  clear emit  <file.clear>                         print the generated Blood or Rust\n  clear emit  <file.clear> --emit asm              write assembly through Blood, or through Rust for an app\n  clear build <file.clear> [--out DIR] [--target T] [--emit asm]\n                                                   compile a native binary, WebAssembly, or assembly\n  clear run   <file.clear> [--port N] [--target T]  build, then start the program or app\n  clear mcp   <file.clear>                         build, then serve the app's tools over MCP (stdio)");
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
    let Some(file) = rest.iter().find(|a| !a.starts_with("--") && a.ends_with(".clear")).map(PathBuf::from) else { usage() };
    let flag = |name: &str| rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1)).cloned();
    let wasm = match wants_wasm(flag("--target").as_deref()) {
        Ok(v) => v,
        Err(code) => exit(code),
    };
    let asm = match wants_asm(flag("--emit").as_deref()) {
        Ok(v) => v,
        Err(code) => exit(code),
    };

    let code = match cmd {
        "check" => compile(&file).map(|c| {
            report(&c);
            println!("  No problems.");
        }),
        "emit" => {
            if asm {
                build(&file, flag("--out").map(PathBuf::from), false, wasm, true).map(|_| ())
            } else {
                compile(&file).map(|c| {
                    if let Some(blood) = &c.blood {
                        print!("{blood}");
                    } else {
                        print!("{}", c.rust);
                    }
                })
            }
        }
        "build" => build(&file, flag("--out").map(PathBuf::from), false, wasm, asm).map(|_| ()),
        "run" | "mcp" => {
            // A file that is only a program prints its own output, so the build stays quiet.
            let compiled = compile(&file);
            compiled.and_then(|c| {
                let program = c.blood.is_some();
                if cmd == "mcp" && program {
                    eprintln!("This file is a program, not an app. Run it with \"clear run\".");
                    return Err(2);
                }
                if wasm && !program {
                    eprintln!("WebAssembly is for a program: functions, choices, data, and main. This file is a product app, so it compiles through Rust.");
                    return Err(2);
                }
                if wasm && cmd == "mcp" {
                    eprintln!("WebAssembly runs a program. MCP is for a product app.");
                    return Err(2);
                }
                let bin = if program {
                    build_blood(&file, &c, flag("--out").map(PathBuf::from), cmd == "mcp" || program, wasm, asm)?
                } else {
                    build_rust(&file, &c, flag("--out").map(PathBuf::from), cmd == "mcp" || program, asm)?
                };
                let mut app = if wasm {
                    let mut run = Command::new(wasmtime_bin());
                    run.arg(&bin);
                    run
                } else {
                    Command::new(&bin)
                };
                if cmd == "mcp" {
                    app.arg("mcp");
                } else if program {
                    // Blood binaries start at main. No extra argument.
                } else {
                    app.arg("serve");
                    if let Some(p) = flag("--port") {
                        app.args(["--port", &p]);
                    }
                }
                // The app keeps its data next to the .clear file.
                app.current_dir(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")));
                app.status().map(|s| exit(s.code().unwrap_or(0))).map_err(|e| {
                    if wasm {
                        eprintln!("Cannot start wasmtime ({e}). Install it to run a WebAssembly module: https://wasmtime.dev");
                    } else {
                        eprintln!("Cannot start {}: {e}", bin.display());
                    }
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
