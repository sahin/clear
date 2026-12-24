# Changelog

All notable changes to the Clear language specification will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Chats ask the user for values with `ask`, fill `{placeholders}` from the answers, and pass them to functions
- `for each stored <row> in <Data>` changes rows in place, and `forget` removes one
- `use "other.clear"` splits a program across files
- Flows run functions: `run <function>` lines are compiled, and a flow is an MCP tool and an app command
- Built-ins `date_text` and `to_json`

### Changed

- Reading a value no longer copies it first. A benchmark that took over 9 seconds now takes 0.05

- Functions read and change stored data: `all <Data>`, `keep`, `replace all`
- Dashboards show what a function gives; chats run functions with `do run`, under the explain-then-act contract
- Built-in functions for text, sorting, numbers, files, arguments, input and time
- `clear run file.clear -- arguments` passes arguments to the program
- Examples `inventory.clear` and `wordcount.clear`
- CI workflow that runs the compiler's tests

- Core language, draft for v0.3 (`spec/core.md`): `function` and `choice` keywords, typed values, `maybe`, failure handling with `try`, `otherwise` and `attempt`, exhaustive `match`, tasks and channels, and the `anything` type. Compiled to Rust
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
