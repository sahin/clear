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

Clear is in **v0.1** — active language design. The specification is being written. No compiler or runtime exists yet.

| Artifact | Status |
|----------|--------|
| Language spec | Draft (see `spec/`) |
| Examples | 9 use cases (see `examples/`) |
| Interface layer | Draft for v0.2 (see `spec/interface.md`) |
| Website | Live at [sahin.io/clear](https://sahin.io/clear). Rebuilt version in `website/`, not yet deployed |
| CLI | Planned |
| VS Code extension | Planned |
| Runtime | Planned |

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
| Rendering | `render html`, `webgpu`, or `metal` in `deploy`, with a `budget` for speed |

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

The playground on the page interprets `component`, `screen`, and `chat` blocks in the browser. It is a demonstration, not the Clear runtime.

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
