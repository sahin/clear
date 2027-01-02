# Changelog

All notable changes to the Clear language specification will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Programs (`function`, `choice`, `data`, and `main`, with no screens, chats, or components) compile through Blood to native code. `clear emit` prints the generated Blood. Product apps still compile through Rust
- `clear build` and `clear run` accept `--target wasm` for a program. Blood emits a `wasm32-wasip1` module, and `clear run --target wasm` starts it with wasmtime. Tasks on WebAssembly are queued and run when a wait or a receive needs them
- `clear build --emit asm` and `clear emit --emit asm` write assembly. A program goes Clear to Blood to LLVM IR to assembly. A product app goes Clear to Rust to assembly.
- Core language, draft for v0.3 (`spec/core.md`): `function` and `choice` keywords, typed values, `maybe`, failure handling with `try`, `otherwise` and `attempt`, exhaustive `match`, tasks and channels, and the `anything` type. Programs compile through Blood; product apps compile the same core through Rust
- Functions with plain inputs are exposed as MCP tools
- Examples `shapes.clear` and `workers.clear`

- Compiler in `compiler/`, written in Rust: `clear check`, `emit`, `build`, `run`, `mcp`. Compiles `data`, `component`, dashboard `screen`, and `chat` to Rust and a native binary
- Compiled apps serve a web interface and an MCP server, and come with `.mcp.json` and agent definitions
- `row` lines in `data` blocks
- `spec/style-vocabulary.tsv`, read by both the compiler and the website
- `examples/crm.clear`, a whole product that runs directly

- Draft interface layer for v0.2 (`spec/interface.md`): `chat` and `component` keywords, dashboards, `filter` and `filter to`, `generate view`, and `render` and `budget` in `deploy`
- 3 example files: dashboard, chat workflow, components
- Rebuilt website in `website/` (not yet deployed), built from the spec and examples, with a playground that interprets `component`, `screen`, and `chat`

## [0.1.0] — 2025-06-16

### Added

- Initial language specification draft
- 12 core keywords: `product`, `data`, `screen`, `flow`, `rule`, `example`, `agent`, `skill`, `api`, `event`, `config`, `deploy`
- Syntax rules: indentation-based, PascalCase blocks, snake_case fields
- Type system: 8 primitives, 4 compound types, modifiers
- Execution model (conceptual)
- 6 example files: support agent, REST API, MCP server, product page, data pipeline, lead qualification
- Design decisions document
- Roadmap through v1.0
- Website at sahin.io/clear
