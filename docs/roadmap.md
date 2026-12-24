# Roadmap

## Current: v0.2 — Language Design and First Compiler

The specification is a draft. A first compiler exists in `compiler/`; see [spec/execution.md](../spec/execution.md) for what it covers.

| Milestone | Status |
|-----------|--------|
| Core keywords defined | Done |
| Syntax rules formalized | In progress |
| Type system specified | In progress |
| Real-world examples | Done |
| Website live | Done |

## v0.3 — Core Language

A general-purpose core, compiled to Rust. See [spec/core.md](../spec/core.md).

| Milestone | Status |
|-----------|--------|
| Functions, typed values, type checking | Done |
| `choice` and exhaustive `match` | Done |
| `maybe`, and failure with `try`, `otherwise`, `attempt` | Done |
| Tasks and channels | Done |
| `anything` | Done |
| Functions as MCP tools | Done |
| Functions that read and change stored data | Done |
| Calling functions from `chat` and `screen` | Done |
| Calling functions from `flow` | Done |
| Chats that ask the user for values and pass them to functions | Done |
| Changing and removing single stored rows | Done |
| Running a flow on its trigger | Planned |
| Built-in functions: text, sorting, files, arguments, time | Done |
| Closures, generic functions, interfaces | Planned |
| Programs in several files (`use`) | Done |
| Namespaces; network and date arithmetic in the standard library | Planned |
| Reading values in place instead of copying | Done |
| Removing the remaining unneeded copies; lightweight tasks | Planned |

## Next: v0.2 — Parser & Validator

Build a parser that can read `.clear` files and validate them against the spec.

| Milestone | Status |
|-----------|--------|
| Parser | Done |
| Validation for `data`, `component`, dashboard `screen`, `chat` | Done |
| Validation for the other keywords | Planned |
| Error messages with line and suggestion | Done |
| CLI: `clear check <file>` | Done |
| Interface layer spec: `chat`, `component`, dashboards, generated views | Drafted |
| Explain-then-act validation for `chat` | Done |
| Style vocabulary validation for `component` | Done |

## v0.3 — Code Generation

Generate runnable code from validated `.clear` files.

| Milestone | Status |
|-----------|--------|
| Rust target for `data`, `component`, dashboard `screen`, `chat` | Done |
| Rust target for `flow`, `rule`, `skill`, `api`, `event` | Planned |
| MCP server and agent definitions from any file | Done |
| TypeScript target | Planned |
| Cloudflare Workers target | Planned |
| Docker target | Planned |
| Tailwind CSS output for `component` | Done |
| CLI: `clear build <file>` | Done |

## v0.4 — Runtime

Execute `.clear` files directly without a build step.

| Milestone | Status |
|-----------|--------|
| Interpreter | Planned |
| Hot reload | Planned |
| `chat` | Done |
| `generate view` with a model | Planned |
| Render backend `html` | Done |
| Render backends `webgpu`, `metal` | Planned |
| `budget` checks | Planned |
| CLI: `clear run <file>` | Done (builds, then runs) |
| REPL: `clear playground` | Planned |

## v0.5 — Developer Experience

| Milestone | Status |
|-----------|--------|
| VS Code extension (syntax highlighting) | Planned |
| VS Code extension (autocomplete) | Planned |
| VS Code extension (inline validation) | Planned |
| Formatter: `clear fmt` | Planned |
| Package registry | Planned |

## v1.0 — Production Ready

| Milestone | Status |
|-----------|--------|
| Stable spec (no breaking changes) | Planned |
| Multiple deployment targets | Planned |
| Standard library of skills | Planned |
| Security audit | Planned |
| Performance benchmarks | Planned |

## Principles for the Roadmap

1. **Spec first.** Every feature is specified before it's implemented.
2. **Examples drive design.** If we can't write a clear example, the feature isn't ready.
3. **Ship incrementally.** Each version is usable on its own.
4. **Community input.** Major decisions go through GitHub Discussions.
