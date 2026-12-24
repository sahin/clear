# Interface

> **Status:** Draft for v0.2, subject to change. The compiler builds `chat` (including `ask` and `{placeholders}`), `component`, dashboards, and filters today. `generate view` with a model, `suggest`, `classes`, and the `metal` and `webgpu` backends are specified here and not built. The chat example below uses forms the compiler does not accept yet (`ask which Customer`, `{customer.name}`); see [core.md](core.md) for the forms that compile. See [execution.md](execution.md).

This chapter describes how a Clear file talks to people: chat workflows, components, dashboards, generated views, and how all of them are drawn.

It proposes two new top-level keywords, `chat` and `component`, and extends two existing ones, `screen` and `deploy`.

| Addition | Kind | Purpose |
|----------|------|---------|
| `chat` | new keyword | A conversation that explains what it will do, then does it |
| `component` | new keyword | A reusable piece of UI, styled in English |
| `filter`, `filter to` | inside `screen` | Controls and fixed conditions that narrow what is shown |
| `layout dashboard` | inside `screen` | A grid of numbers, charts, and tables |
| `generate view` | inside `chat` and `screen` | UI composed at run time from declared components |
| `render`, `budget` | inside `deploy` | Which drawing backend to use and how fast it must be |

## `chat`

A `chat` block declares a conversational workflow. The user says what they want; the chat matches it to a declared intent and runs that intent's steps.

```clear
chat Accounts
    greeting "Ask me about customers, or tell me what to change."
    agent Support
    tone "Direct and plain. No jargon."

    when user wants to see customers on a plan
        example "Show enterprise customers"
        explain "I'll list customers on the Enterprise plan, highest revenue first."
        show Customer as table
            filter to plan is "Enterprise"
            sort by mrr descending

    when user wants to pause a subscription
        example "Pause Globex"
        ask which Customer
        explain "I'll pause {customer.name}. They keep their data and are not billed."
        confirm "Pause {customer.name}?"
        do set customer.status "paused"
        show customer as CustomerCard
        undo within 10 minutes

    otherwise
        explain "I don't have a prepared answer, so I'll build a view from your data."
        generate view
            from components StatCard, CustomerCard
            from data Customer
```

### Steps

An intent starts with `when user wants to <intent in English>` and contains steps. Steps run top to bottom.

| Step | Meaning |
|------|---------|
| `example "<phrase>"` | A sample message for this intent. Used for matching, as a suggestion chip, and as a test |
| `ask name (type) "question"` | Collect a value from the user. The type is `string`, `integer`, `float` or `boolean`. The answer fills `{name}` in later text and can be passed to a function |
| `explain "<text>"` | Tell the user what is about to happen, before it happens |
| `confirm "<question>"` | Wait for a yes. A no ends the intent with nothing changed |
| `do <action>` | Change something: `do set` a field, or `do run <function>` from the [core language](core.md) |
| `show <what> as <component>` | Display a result |
| `generate view` | Compose a view at run time (see [Generated views](#generated-views)) |
| `undo within <duration>` | Offer to reverse the `do` steps for this long |
| `suggest "<phrase>"` | Offer a follow-up |

`otherwise` handles messages that match no intent. A chat with no `otherwise` replies that it cannot help and lists its examples.

### The explain-then-act contract

These rules are checked at validation time. A file that breaks one does not run.

1. Every intent that contains `do` or `generate view` must contain `explain` before it.
2. Every `do` that changes or deletes data, sends a message, or moves money must have `confirm` before it.
3. `explain` text is shown to the user verbatim, with `{placeholders}` filled in. The runtime may not paraphrase it.
4. A chat may only `do` things the file declares: flows, skills, and fields of declared data.

The result is that a reader of the file, and a user of the chat, both know what will happen before it does.

### Why `chat` is not a `flow`

A `flow` is started by an event and runs to completion. A chat is turn-based and directed by a person: it must find out what they mean, collect what is missing, and get consent. Those are different guarantees, so they are different keywords. A chat step can still run a flow: `do run flow RefundInvoice`.

## `component`

A `component` block declares a reusable piece of UI. Its appearance is written in English and resolved to design tokens. On the web those tokens are emitted as Tailwind CSS classes.

```clear
component StatCard
    input label (string)
    input value (string)
    input change (float, optional)
    looks
        white background, thin border, rounded corners
        comfortable padding, stacked, small gap
    contains
        text label
            small, muted, medium weight
        text value
            extra large, bold
        badge change
            format percent
            green when change >= 0
            red when change < 0
    on phone
        compact padding
```

The web output for the outer element is:

```
bg-white border border-gray-200 rounded-lg p-6 flex flex-col gap-2 max-sm:p-3
```

### Members

| Member | Meaning |
|--------|---------|
| `input <name> (<type>)` | A value the component receives. Same form as `skill` inputs |
| `looks` | Style phrases for the component's outer element |
| `contains` | The elements inside, in order |
| `on phone`, `on tablet`, `on desktop` | Style phrases that apply at that screen size |
| `on hover`, `on focus`, `when disabled` | Style phrases that apply in that state |
| `in dark mode` | Style phrases that apply in dark mode |

Elements inside `contains` are `text`, `heading`, `badge`, `button`, `image`, `icon`, `input`, `row`, `stack`, or the name of another component. Lines indented under an element are its style phrases and properties.

`<phrase> when <condition>` applies a phrase only when the condition holds.

### Style vocabulary

A style line is one or more phrases separated by commas. Every phrase must be in the vocabulary or defined in the product's theme. An unknown phrase is a validation error that names the nearest known phrase. There is no guessing.

| Group | Phrase | Tailwind output |
|-------|--------|-----------------|
| Surface | `white background` | `bg-white` |
| | `subtle background` | `bg-gray-50` |
| | `dark background` | `bg-gray-900` |
| | `accent background` | `bg-blue-600` |
| | `thin border` | `border border-gray-200` |
| | `rounded corners` | `rounded-lg` |
| | `very rounded corners` | `rounded-2xl` |
| | `pill shape` | `rounded-full px-2.5 py-0.5` |
| | `soft shadow` | `shadow-sm` |
| | `raised shadow` | `shadow-lg` |
| Spacing | `compact padding` | `p-3` |
| | `comfortable padding` | `p-6` |
| | `spacious padding` | `p-10` |
| | `small gap`, `medium gap`, `large gap` | `gap-2`, `gap-4`, `gap-8` |
| Text | `tiny`, `small`, `large`, `extra large`, `huge` | `text-xs`, `text-sm`, `text-lg`, `text-3xl`, `text-5xl` |
| | `medium weight`, `bold` | `font-medium`, `font-bold` |
| | `muted` | `text-gray-500` |
| | `light text` | `text-white` |
| | `accent text` | `text-blue-600` |
| | `uppercase` | `uppercase tracking-wide` |
| | `monospace` | `font-mono` |
| Tone | `green`, `red`, `amber`, `blue`, `gray` | `bg-<tone>-50 text-<tone>-700` |
| Layout | `stacked` | `flex flex-col` |
| | `side by side` | `flex flex-row items-center` |
| | `space between` | `justify-between` |
| | `centered` | `items-center justify-center text-center` |
| | `full width` | `w-full` |
| | `fits content` | `w-fit` |

Conditions map to Tailwind variants: `on phone` to `max-sm:`, `on tablet` to `md:`, `on desktop` to `lg:`, `on hover` to `hover:`, `on focus` to `focus:`, `when disabled` to `disabled:`, `in dark mode` to `dark:`.

When the vocabulary is not enough, a component may name classes directly:

```clear
component Hero
    looks
        classes "bg-gradient-to-br from-blue-600 to-indigo-700"
```

`classes` only works with the `html` render backend. A file that uses it and deploys to another backend fails validation.

## Dashboards and filters

A dashboard is a `screen` with `layout dashboard`. It shows numbers, charts, and tables, and its filters narrow all of them at once.

```clear
screen Overview
    title "Customers"
    layout dashboard 3 columns

    filter plan
        type select
        options from Customer.plan
    filter search
        type text
        matches Customer.name

    section headline
        show sum of Customer.mrr as StatCard
            label "Monthly revenue"
            format currency
        show count of Customer as StatCard
            label "Customers"

    section breakdown
        show sum of Customer.mrr by plan as bar chart
            title "Revenue by plan"
            span 3 columns

    section accounts
        show Customer as table
            columns name, plan, seats, mrr, status
            filter to status is not "churned"
            sort by mrr descending
            limit 8
            span 3 columns

    refresh every 30 seconds
```

### Rows

A `data` block may carry rows. A compiled app starts with them and keeps its own saved data afterwards.

```clear
data Customer
    field name
        type string
    field seats
        type integer
        min 1
    row name "Acme Corp", seats 140
    row name "Globex", seats 95
```

Rows are checked against the fields when the file is compiled.

### What can be shown

| Form | Result |
|------|--------|
| `show count of <Data>` | One number |
| `show sum of <Data.field>`, `average of`, `min of`, `max of` | One number |
| `show <measure> by <field> as bar chart` | One bar per value of the field |
| `show <measure> by <time field> as line chart` | A trend over time |
| `show <Data> as table` | Rows, with `columns`, `sort by`, `limit` |
| `show <anything> as <Component>` | The value is passed to the component's `value` input |
| `show <function> with ... as <Component>` | What a [function](core.md) gives. It must not fail or change stored data |

### `filter` and `filter to`

There are two kinds of filter and they do different jobs.

`filter <name>` at the top of a screen is a **control**. The user changes it. It applies to every `show` on the screen whose data has the matching field.

| Property | Meaning |
|----------|---------|
| `type select`, `multi-select`, `text`, `date range`, `toggle` | The kind of control |
| `options from <Data.field>` | Choices are the field's values |
| `matches <Data.field>, ...` | For `text`: the fields searched |
| `default <value>` | The starting value |

`filter to <condition>` under a `show` is a **fixed condition**. The user cannot change it. It applies only to that `show`.

```clear
show Customer as table
    filter to plan is "Enterprise"
    filter to mrr >= 1000
```

Several `filter to` lines combine with *and*. Conditions use `is`, `is not`, `>`, `>=`, `<`, `<=`, and `contains`.

## Generated views

`generate view` lets an agent compose UI at run time, for questions nobody wrote a screen for.

```clear
generate view
    from components StatCard, CustomerCard
    from data Customer
    allow table, bar chart, line chart
    allow filter, sort
    never show Customer.card_number
    limit 1 screen
```

### What the agent produces

The agent does not write HTML, CSS, or code. It writes a Clear `screen` fragment, the same thing a person would write by hand. The fragment is validated like any other Clear, and only then drawn.

This gives generated UI three properties:

1. **Bounded.** The fragment may only use the components, data, and view types listed. Anything else fails validation and is never drawn.
2. **Explainable.** The fragment is readable English. A user can ask to see it.
3. **Keepable.** `pin` saves the fragment into the file as a normal `screen`. A view that was generated once becomes a view that is specified.

| Property | Meaning |
|----------|---------|
| `from components <names>` | The only components that may appear |
| `from data <names>` | The only data that may be read |
| `allow <view types or interactions>` | Built-in views and interactions that may appear |
| `never show <fields>` | Fields that may not appear, whatever the user asks |
| `limit <n> screen` | Upper bound on size |

In a `chat`, `generate view` falls under the explain-then-act contract: it needs an `explain` first.

## Rendering

The `deploy` block chooses how screens are drawn.

```clear
deploy apple
    platforms macos, ios
    render metal
    fallback webgpu, html
    budget
        first paint under 100 ms
        frame under 8 ms
        chat first response under 300 ms
```

| Backend | Draws with | Use for |
|---------|-----------|---------|
| `html` | DOM and Tailwind CSS | Web. The default |
| `webgpu` | The browser's GPU API | Dense dashboards on the web |
| `metal` | Apple's Metal GPU API | Native macOS and iOS |
| `auto` | The fastest backend the device supports | When you do not want to choose |

`fallback` lists backends to try, in order, when the first is not available.

### One vocabulary, several backends

Style phrases resolve to design tokens: a colour, a radius, a spacing step. Tailwind classes are how the `html` backend expresses those tokens. The `metal` and `webgpu` backends draw the same tokens directly on the GPU. A component written once looks the same on each.

### Why this can be fast

1. Components are compiled when the file is built, not when a screen opens.
2. A screen, hand-written or generated, is a small tree of component references. Drawing it runs no generated code.
3. On GPU backends, a frame is one batched pass over that tree.

### `budget`

`budget` states how fast the product must be. Budgets are checked when the product is built and measured while it runs. A build that misses a budget fails. A deployed product that misses one emits a `budget.exceeded` event.

Budgets are requirements, not measurements. Only the `html` backend is built, and budgets are not checked yet.
