<p align="center">
  <img src="docs/assets/clear-logo.png" alt="Clear" width="120" />
</p>

<h1 align="center">Clear</h1>

<p align="center">
  <strong>English to Machine Code. Nothing between.</strong>
</p>

<p align="center">
  <a href="https://sahin.io/clear">Website</a> ·
  <a href="https://github.com/sahin/clear/tree/main/spec">Language Spec</a> ·
  <a href="https://github.com/sahin/clear/tree/main/examples">Examples</a> ·
  <a href="https://github.com/sahin/clear/tree/main/docs">Docs</a>
</p>

---

## The Vision

Traditional software development has too many layers between what you want and what runs:

```
Traditional:    Idea → PRD → Design → Spec → Code (Language) → Assembly → Kernel → Build → Machine Code
Clear:          Idea → Clear → Machine Code
```

Clear eliminates the translation steps. You write what the system should do — in structured English — and it executes. No programming language in the middle. No spec that drifts from the implementation. **The spec is the code.**

---

Clear is a programming language where your **specification and implementation are the same file**. If you can describe what it should do, you have already written it.

Created by [Sahin](https://github.com/sahin) at [Lovie](https://lovie.com) — agentic banking. Used in production at Lovie.

## Goals

- **English, not code.** Write in structured natural language. No syntax to memorize, no abstractions to learn.
- **Directly executable.** What you write is what runs. No compilation step, no intermediate representation you need to understand.
- **Readable by anyone.** A product manager, a designer, or a new engineer can read a `.clear` file and understand what the system does.
- **One file, full system.** Products, data schemas, screens, flows, rules, agents, and skills — all expressed in the same syntax.
- **Agent-first.** Built for the era where humans describe intent and machines execute it.

## Status

Clear is early. The specification is a draft, and a first compiler exists. A file that is only a program compiles through [Blood](https://github.com/anomalyco/blood) to LLVM IR, then assembly and native code, or to WebAssembly with `--target wasm`. A product with screens, chats, or components still compiles through Rust, so the web interface and MCP server stay as they are. `--emit asm` writes the assembly for either path. The other keywords are specified and not compiled yet.

| Artifact | Status |
|----------|--------|
| Language spec | Draft (see `spec/`) |
| Examples | 12 use cases (see `examples/`) |
| Interface layer | Draft for v0.2 (see `spec/interface.md`) |
| Website | Live at [sahin.io/clear](https://sahin.io/clear). Rebuilt version in `website/`, not yet deployed |
| Compiler (`compiler/`) | Programs compile through Blood to assembly and native code, or to WebAssembly. Products with `data`, `component`, dashboard `screen`, and `chat` compile through Rust, and can emit that Rust as assembly |
| Core language | Draft for v0.3 (see `spec/core.md`). No modules or standard library yet |
| Compiled app | Web interface and MCP server in one binary |
| `flow`, `rule`, `skill` | Not compiled. Handed to the generated agent as instructions |
| `api`, `event`, `config`, `example` as tests | Planned |
| Metal and WebGPU rendering | Specified, not built |
| VS Code extension | Planned |

## Try It

You need a [Rust toolchain](https://rustup.rs). Programs also need [Blood](https://github.com/anomalyco/blood). Writing assembly needs Clang.

```sh
cargo install --path compiler
clear run examples/crm.clear
```

That compiles the file to Rust, builds a native binary, and starts it at http://127.0.0.1:4100. The same binary run with `mcp` is an MCP server, and the build writes `.mcp.json` and agent definitions next to it.

```sh
clear check examples/crm.clear   # find every problem, write nothing
clear emit  examples/crm.clear   # print the generated Rust
clear emit  examples/shapes.clear # print the generated Blood
clear build examples/shapes.clear --emit asm  # Blood, then LLVM IR, then assembly
clear build examples/crm.clear --emit asm     # Rust, then assembly
```

A file that starts with `#!/usr/bin/env clear` can be made executable and run directly: `./examples/crm.clear`.

A program is a file with a `main` function and no screens, chats, or components. The compiler turns that file into Blood. Blood turns the Blood into LLVM IR, and Clang turns the IR into assembly and native code. What the compiler cannot yet turn into running code, such as the steps of a `flow`, it lists and hands to the agent as instructions. See [spec/execution.md](spec/execution.md).

## The Core Language (Draft for v0.3)

Clear also has a general-purpose core, for when a product needs logic of its own. It takes safety from Rust and simplicity and concurrency from Go, and writes both in English. See [spec/core.md](spec/core.md).

```clear
choice Shape
    circle with radius (float)
    rectangle with width (float), height (float)
    point

function area
    takes shape (Shape)
    gives float
    match shape
        when circle
            give 3.14159 * radius * radius
        when rectangle
            give width * height
        when point
            give 0.0

function main
    let shapes be [circle with radius 2, rectangle with width 30, height 4, point]
    for each shape in shapes
        say area with shape shape
```

| You get | How |
|---------|-----|
| No null | `maybe`, handled with `match` or `otherwise` |
| Errors you cannot ignore | `can fail`, `try`, `otherwise`, `attempt` |
| Choices checked for completeness | `choice` and exhaustive `match` |
| Safe background work | `start`, `wait for`, channels. Tasks share nothing |
| No ownership rules to learn | Values are never shared, so there are no lifetimes |
| Dynamic data | `anything` |

```sh
clear run examples/shapes.clear
clear run examples/workers.clear
clear run examples/shapes.clear --target wasm
clear run examples/workers.clear --target wasm
clear build examples/shapes.clear --emit asm
```

WebAssembly needs `wasm-ld` to link and [wasmtime](https://wasmtime.dev) to run. On WebAssembly, tasks take turns on one thread: a `start` is queued, and the work runs when a `wait for` or a receive needs it.

## Quick Look

```clear
product NotificationService
    name "Notification Service"
    version "0.1"
    description "Sends transactional notifications across channels"

screen Preferences
    title "Notification Preferences"
    field channels
        type multi-select
        options ["email", "sms", "push", "slack"]
        default ["email"]

flow SendNotification
    trigger event.new_notification
    step validate
        check recipient exists
        check channel is enabled
    step deliver
        route to channel handler
        retry 3 times with backoff
    step confirm
        log delivery status
        notify sender on failure
```

```sh
$ clear run notification-service.clear
```

That's it. No boilerplate. No imports. No framework. Describe the system, run the file.

## Language Overview

Clear uses **12 keywords** to describe entire systems:

| Keyword | Purpose |
|---------|---------|
| `product` | Top-level system definition |
| `data` | Schema and data structures |
| `screen` | UI layout and components |
| `flow` | Business logic and workflows |
| `rule` | Constraints and validations |
| `example` | Test cases and documentation |
| `agent` | Autonomous AI behavior |
| `skill` | Reusable capabilities |
| `api` | External interface definitions |
| `event` | System triggers and signals |
| `config` | Environment and settings |
| `deploy` | Infrastructure targets |

## Interface Layer (Draft for v0.2)

A proposal for how a Clear product talks to people. It adds two keywords, `chat` and `component`, and extends `screen` and `deploy`. See [spec/interface.md](spec/interface.md).

| Feature | What you write |
|---------|----------------|
| Chat workflows | `chat` intents whose steps are `explain`, `confirm`, `do`, `show`. A chat must say what it will do before it acts |
| Components in English | `component` blocks styled with phrases such as `rounded corners, comfortable padding`, emitted as Tailwind classes |
| Dashboards and filters | `layout dashboard`, `filter` controls, and `filter to` conditions on a `screen` |
| Generated views | `generate view`, where an agent composes a screen from the components and data you list |
| Rendering | `render html` in `deploy`. `webgpu`, `metal`, and `budget` are specified and not built |

```clear
chat Accounts
    when user wants to pause a subscription
        example "Pause Globex"
        explain "I'll pause Globex. They are not billed while paused."
        confirm "Pause Globex?"
        do set Customer.status "paused" where name is "Globex"
        show Customer as table
            filter to name is "Globex"
```

## Examples

See the [`examples/`](examples/) directory for complete use cases:

- [Whole Product: dashboard, chat, agent](examples/crm.clear) (v0.2 draft, runnable)
- [Shapes: functions, choices, failure](examples/shapes.clear) (v0.3 draft, runnable)
- [Workers: tasks, channels, anything](examples/workers.clear) (v0.3 draft, runnable)
- [Dashboard with Filters](examples/dashboard.clear) (v0.2 draft)
- [Chat Workflow](examples/chat-workflow.clear) (v0.2 draft)
- [Components in English](examples/components.clear) (v0.2 draft)

- [Customer Support Agent](examples/support-agent.clear)
- [REST API](examples/rest-api.clear)
- [MCP Server](examples/mcp-server.clear)
- [E-commerce Product Page](examples/product-page.clear)
- [Data Pipeline](examples/data-pipeline.clear)
- [Lead Qualification Bot](examples/lead-qualification.clear)

## Documentation

- [Language Specification](spec/README.md) — formal grammar and semantics
- [Design Decisions](docs/design-decisions.md) — why Clear works this way
- [Roadmap](docs/roadmap.md) — what's coming next

## Website

A rebuilt site is in [`website/`](website/). It is not yet deployed to sahin.io/clear. It builds to one self-contained `website/index.html`. The keyword reference and examples on the page are read from `spec/keywords.md` and `examples/` at build time, so the site cannot drift from the spec.

```sh
cd website
npm install
npm run build
```

The build also writes `compiler/assets/app.css`, the stylesheet embedded in every compiled app, so run it after changing `spec/style-vocabulary.tsv` or the runtime's markup.

The playground on the page interprets `component`, `screen`, and `chat` blocks in the browser. It is a JavaScript copy of part of the compiler, not the compiler itself.

## Contributing

Clear is in early design. Contributions to the language spec, examples, and documentation are welcome.

1. Fork this repository
2. Create your branch (`git checkout -b my-proposal`)
3. Commit your changes (`git commit -am 'Propose: new keyword for X'`)
4. Push to the branch (`git push origin my-proposal`)
5. Open a Pull Request

See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## Community

- [GitHub Discussions](https://github.com/sahin/clear/discussions) — questions, proposals, ideas
- [Issues](https://github.com/sahin/clear/issues) — bug reports and feature requests

## License

Clear is distributed under the [MIT License](LICENSE).
