# Changelog

All notable changes to the Clear language specification will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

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
