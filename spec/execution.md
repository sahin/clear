# Execution Model

> **Status:** Partly built. The compiler in `compiler/` handles core programs (through Blood) and `data`, `component`, dashboard `screen`, and `chat` (through Rust). The rest of this chapter is the design.

## The compiler

`clear` is written in Rust. A program compiles to Blood, then LLVM IR, then assembly and native code, or to WebAssembly with `--target wasm`. A product with screens, chats, or components compiles to Rust. `--emit asm` writes the assembly for either path.

```sh
clear check file.clear     # find every problem, write nothing
clear emit  file.clear     # print the generated Blood or Rust
clear emit  file.clear --emit asm   # write assembly
clear build file.clear     # compile a native binary
clear build file.clear --emit asm   # also write the assembly
clear build file.clear --target wasm   # compile a program to WebAssembly
clear run   file.clear     # build, then start the program or app
clear run   file.clear --target wasm   # build a program to WebAssembly and run it
clear mcp   file.clear     # build, then serve the app's tools over MCP (stdio)
```

A file that begins with `#!/usr/bin/env clear` and is executable runs itself.

### What a build produces

A program writes a Blood package (`package.blood` and `main.blood`) and a native binary, or a `.wasm` module when the target is WebAssembly. With `--emit asm`, Blood also writes LLVM IR under `ir/`, one assembly file per IR shard under `asm/`, and one combined `.s` file. Running that module needs wasmtime. On WebAssembly there is one thread, so started tasks wait in a queue and run when `wait for` or a channel receive needs them. A product app writes:

| Output | What it is |
|--------|------------|
| `src/main.rs` | Rust generated from the file: structs, enums, validation, one function per `show`, one per chat intent |
| `src/runtime.rs` | The fixed runtime: HTTP server, MCP server, drawing |
| The binary | `serve` (default) opens the web interface; `mcp` speaks MCP over stdio |
| `.mcp.json` | Points an MCP client at the binary |
| `.claude/agents/<name>.md` | One agent definition per `agent` block, with the app's tools |

### Two tiers

**Compiled tier.** Statements the compiler understands exactly become Blood for a program, or Rust for a product app. They are checked before any code is written: a field that does not exist, an enum option that is misspelt, a value of the wrong type, or a chat that breaks the explain-then-act contract stops the build.

| Clear | Generated code |
|-------|----------------|
| `function`, `choice`, and everything in [core.md](core.md) | Blood functions, enums, failure, `Option`, and tasks for a program; Rust for a product app |
| `data Customer` with `field status` / `type enum` | `struct Customer`, `enum CustomerStatus` |
| `required`, `min`, `max`, `options` | Checks in `Customer::from_json`, applied to every row that enters |
| `row name "Acme", seats 12` | A typed literal in `Store::seed()` |
| `filter to status is not "churned"` | `.filter(\|r\| r.status != CustomerStatus::Churned)` |
| `show sum of Customer.mrr by plan as bar chart` | A function returning a `View` |
| `component StatCard` | `fn render_stat_card(label: &str, value: &str) -> String` |
| `confirm "Pause Globex?"` | `if !confirmed { ...; return out; }` before any change |

**Agent tier.** English the compiler cannot yet turn into running code is not guessed at. The steps of a `flow`, the lines of a `rule`, and the method of a `skill` are listed in the build output and written into the agent definitions as instructions. The agent carries them out using the compiled tools, which still enforce the data rules.

### MCP tools

Every compiled app is an MCP server. Its tools come from the file:

| From | Tool | Notes |
|------|------|-------|
| each `data` block | `list_<data>`, `add_<data>` | `add` refuses rows that do not fit the block |
| each dashboard `screen` | `view_<screen>` | Takes the screen's filters as arguments |
| each chat intent | `<chat>_<intent>` | Its description is the intent's `explain` text |
| always | `undo_last_change` | Reverses the last change made through a chat tool |

An intent with `confirm` takes a `confirm` argument. Called without it, the tool returns the explanation and the question and changes nothing. The explain-then-act contract holds whether a person or an agent is driving.

### Not built yet

`api`, `event`, `config`, `example` as tests, screens other than dashboards, `ask` and `{placeholders}` in chats, `generate view` with a model, the `metal` and `webgpu` backends, and `budget` checks. The compiler reports which blocks of a file it did not use.

## Overview

Clear files are **declarative specifications** that a runtime interprets and executes. The runtime is responsible for choosing *how* to implement the described behavior.

## Execution Targets

A single `.clear` file can be compiled or interpreted into multiple targets:

| Target | Output |
|--------|--------|
| Agent | Autonomous AI agent with defined behavior |
| API | REST or GraphQL endpoint |
| MCP | Model Context Protocol server |
| Web | Browser-based application |
| Mobile | Native mobile application |
| Desktop | Desktop application |

The `deploy` block determines which target is built.

## Evaluation Order

1. **Parse** — Read the `.clear` file and build an AST
2. **Validate** — Check all references resolve, types match, rules are satisfiable
3. **Plan** — Determine execution strategy for the target platform
4. **Generate** — Produce runnable artifacts (code, config, infrastructure)
5. **Deploy** — Place artifacts in the target environment

## Runtime Behavior

### Flows

Flows execute steps sequentially unless explicitly marked as parallel:

```clear
flow ProcessOrder
    step validate       // runs first
    step charge         // runs after validate succeeds
    step fulfill        // runs after charge succeeds
    step notify         // runs after fulfill succeeds
```

### Agents

Agents run continuously, responding to events:

```clear
agent Monitor
    on metric.threshold_exceeded
        analyze recent data
        determine severity
        if critical
            page on-call engineer
        else
            log warning
```

### Rules

Rules are evaluated at the point of reference. When a flow says `apply rule X`, the rule is checked immediately and the flow halts on failure.

## Error Handling

Errors propagate up the flow. Each step can define retry behavior:

```clear
flow SendEmail
    step deliver
        send email to recipient
        retry 3 times with exponential backoff
        on failure
            log error
            queue for manual review
```
