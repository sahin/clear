# Core Language

> **Status:** Draft for v0.3. Everything on this page is compiled by `compiler/` today, except where a section says otherwise.

The core is the general-purpose part of Clear: functions, values, choices, errors, tasks. It is what you write when a product needs logic of its own.

It takes ideas from two languages and writes them in English.

| Idea | From | In Clear |
|------|------|----------|
| No null | Rust | A value that may be missing has the type `maybe`, and must be handled before use |
| Errors are values you must handle | Rust, Go | A function that `can fail` is called with `try` or `otherwise` |
| Choices with exhaustive matching | Rust | `choice`, and `match` that must cover every option |
| Fixed unless you say otherwise | Rust | `let` is fixed, `let changeable` can change |
| Lightweight tasks and channels | Go | `start`, `wait for`, `channel of`, `send`, `receive from` |
| A small language | Go | About thirty words |
| Dynamic data | Scripting languages | The type `anything` |

It adds two top-level keywords, `function` and `choice`, and uses `data` blocks as records.

## A first program

```clear
product Hello
    name "Hello"

function greeting
    takes name (string)
    gives string
    give "Hello, {name}"

function main
    say greeting with name "world"
```

```sh
$ clear run hello.clear
Hello, world
```

A program starts at `function main`. A file with a `main` and no screen or chat runs it; a file with both gets a `run` command on its binary.

## Functions

```clear
function price_with_tax
    takes amount (float), rate (float)
    gives float
    give amount + amount * rate
```

| Line | Meaning |
|------|---------|
| `takes a (type), b (type)` | What the function needs |
| `gives type` | What it gives back. Leave out for a function that gives nothing |
| `can fail` | Calling it may fail. See [Failure](#failure) |
| `give value` | Gives the value back and ends the function |

A function that `gives` a value must reach `give` on every path. The compiler checks this.

### Calling

Arguments are named, and may come in any order.

```clear
let total be price_with_tax with amount 100, rate 0.2
```

A call inside a larger expression goes in parentheses:

```clear
change sum to sum + (price_with_tax with amount 100, rate 0.2)
```

A comma continues a call only when the next word is another of that call's names. So calls can sit inside a list:

```clear
let shapes be [circle with radius 2, rectangle with width 30, height 4, point]
```

## Values and types

| Type | Example |
|------|---------|
| `string` | `"hello"` |
| `integer` | `42` |
| `float` | `3.14` |
| `boolean` | `true`, `false` |
| `list of T` | `[1, 2, 3]`, `empty list of integer` |
| `map of K to V` | `{"a": 1}`, `empty map of string to integer` |
| `maybe T` | A `T`, or `nothing` |
| a `data` block | `Order with id 7, customer "Ada"` |
| a `choice` | `circle with radius 2` |
| `anything` | See [Anything](#anything) |
| `channel of T`, `task of T` | See [Tasks and channels](#tasks-and-channels) |

Types are worked out from values. Write one only where there is nothing to work it out from:

```clear
let found (maybe integer) be nothing
```

Integers and floats do not mix silently. `count * 1.5` is an error when `count` is an integer; write `(count as float) * 1.5`. A written whole number next to a float is read as a float, so `amount * 2` works.

### Text

`{name}` inside text is replaced by the value. A field path works too: `"Order {order.id}"`. Inside text, `\"` is a double quote, `\\` is a backslash, and `\n` starts a new line.

### Variables

```clear
let rate be 0.2                 // fixed
let changeable total be 0.0     // can change
change total to total + 1
```

Changing a fixed value is a compile error.

### Values are never shared

Giving a value another name, passing it to a function, or sending it to a task hands over a copy. Changing one never changes another.

```clear
let changeable a be [1, 2]
let changeable b be a
add 3 to b
// a is still [1, 2]
```

This is why Clear needs no ownership rules or lifetimes, and why two tasks cannot corrupt each other's data. The compiler copies a value when it is given a new name, passed, or sent, and reads it in place otherwise. Copies it could prove unnecessary, such as the last use of a value, are still made.

## Operators

| Kind | Written |
|------|---------|
| Arithmetic | `+`, `-`, `*`, `/`, `mod` |
| Comparison | `is`, `is not`, `>`, `>=`, `<`, `<=` |
| Logic | `and`, `or`, `not` |
| Membership | `contains` for text, lists and map keys |
| Joining text | `+` |

Integer arithmetic that overflows, and integer division by zero, stop the program with a message. They do not wrap around or give a wrong answer.

## Lists and maps

```clear
let changeable names be ["Ada", "Grace"]
add "Linus" to names
change names at 0 to "Ada Lovelace"

let changeable ages be {"Ada": 36}
change ages at "Grace" to 85

say length of names
say keys of ages
```

Reading a position or a key gives a `maybe`, because it may not be there:

```clear
let first be names at 0 otherwise "nobody"
```

Changing a list position that does not exist stops the program with a message.

## Control

```clear
if size > 100
    say "large"
else if size > 0
    say "small"
else
    say "empty"

while count < 10
    change count to count + 1

for each name in names
    say name

for each n from 1 to 5
    say n
```

`stop` leaves a loop. `skip` goes to its next round.

## Choices

A `choice` is one of several options. Each option may carry fields.

```clear
choice Shape
    circle with radius (float)
    rectangle with width (float), height (float)
    point
```

`match` handles each option. Inside `when`, the option's fields are available by name.

```clear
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
```

A `match` must cover every option, or end with `otherwise`. Add an option to a choice later, and the compiler names every `match` that needs updating.

## Maybe

A `maybe` cannot be used until the missing case is dealt with. There are two ways.

```clear
let first be names at 0 otherwise "nobody"

match names at 0
    when value
        say "First is {value}"
    when nothing
        say "The list is empty"
```

## Failure

A function that can fail says so, and says why when it does.

```clear
function parse_side
    takes written (string)
    gives float
    can fail
    match written as float
        when value
            give value
        when nothing
            fail with "Not a number: {written}"
```

Calling it without handling the failure is a compile error. There are three ways to handle it.

```clear
// Pass it on. Only inside a function that can fail, or inside an attempt.
let side be try parse_side with written text

// Give a fallback.
let side be (parse_side with written text) otherwise 1.0

// Catch it. The reason is available as "problem".
attempt
    let side be try parse_side with written text
    say side
on failure
    say "Could not read the side. {problem}"
```

If `main` can fail and does, the program prints the reason and exits with status 1.

## Converting with `as`

| From | To | Gives |
|------|----|-------|
| `integer` | `float` | `float` |
| `float` | `integer` | `integer`, dropping the fraction |
| `string` | `integer`, `float`, `boolean` | `maybe`, because the text may not hold one |
| `anything` | `string`, `integer`, `float`, `boolean` | `maybe` |
| most values | `anything` | `anything` |
| `string` | `anything` | The text read as JSON, or the text itself if it is not JSON |

## Anything

`anything` holds a value whose shape is only known when the program runs: a reply from a service, a file, a message from an agent.

```clear
let reply be "{\"city\": \"Izmir\", \"temps\": [18, 21]}" as anything

let city be (reply.city as string) otherwise "unknown"
let first be (reply.temps at 0 as integer) otherwise 0
```

Reading a field or a position of `anything` gives `anything`. A field that is not there gives an empty `anything`, and converting it gives `nothing`. So dynamic data never crashes a program; it turns into a `maybe` at the point where you ask for a real type.

Records, lists and maps become `anything` with `as anything`.

## Tasks and channels

`start` runs a function in the background and gives a task. `wait for` gives what the function gave.

```clear
let first be start slow_sum with numbers [1, 2, 3, 4]
let second be start slow_sum with numbers [10, 20, 30]
say (wait for first) + (wait for second)
```

Tasks share nothing. A channel is how they hand values to each other. Any task may send to it and any task may receive from it.

```clear
function worker
    takes orders (channel of Order), totals (channel of float)
    for each order received from orders
        send (price_with_tax with amount order.amount, rate 0.2) to totals

function main
    let orders be channel of Order
    let totals be channel of float
    let job be start worker with orders orders, totals totals
    send (Order with id 1, customer "Ada", amount 10) to orders
    close orders
    wait for job
```

| Written | Meaning |
|---------|---------|
| `channel of T` | A new channel |
| `send value to ch` | Adds a value |
| `receive from ch` | Waits for a value. Gives `nothing` once the channel is closed and empty |
| `for each x received from ch` | Runs for each value until the channel is closed and empty |
| `close ch` | No more values will be sent |

A task is waited for once. Sending to a closed channel stops the program with a message.

Tasks are operating-system threads today. Lighter tasks are planned.

## Records

A `data` block is a record type.

```clear
let order be Order with id 7, customer "Ada", amount 12.5
say order.customer

let changeable draft be order
change draft.amount to 20.0
change draft.status to "paid"
```

Fields that are not required, or that have a default, may be left out. An enum field takes one of its options, written out, and the compiler checks the spelling.

## Stored data

A function can read and change the rows a product stores.

```clear
function stock_value
    gives float
    let changeable total be 0.0
    for each item in all Item
        change total to total + (item.stock as float) * item.price
    give total
```

| Written | Meaning |
|---------|---------|
| `all Item` | A copy of every stored `Item`, as a list |
| `keep record` | Adds one record |
| `replace all Item with list` | Replaces every stored `Item` with the list |

`keep` and `replace all` check each record against its data block: `required`, `min`, `max`, and enum options. A record that does not fit makes them fail, so they are written in a function that `can fail`, or inside an `attempt`.

### Changing and removing rows

A stored loop goes through the rows themselves. Inside it the row can be changed, and `forget` removes it.

```clear
function restock
    takes name (string), amount (integer)
    can fail
    for each stored item in Item
        if item.name is name
            change item.stock to item.stock + amount

function clear_out
    gives integer
    can fail
    let changeable removed be 0
    for each stored item in Item
        if item.stock is 0
            forget item
            change removed to removed + 1
    give removed
```

Each changed row is checked against its data block, so a stored loop is written in a function that `can fail`, or inside an `attempt`. The loop is all or nothing: if a row does not fit, or the function fails or gives a value part-way through, no row is changed. A stored loop cannot be inside another stored loop.

A program whose `main` changes stored data saves it when `main` ends without failing. A function started as a background task cannot use stored data yet.

## Functions in chats and screens

A dashboard can show what a function works out. The function must not fail and must not change stored data, and it gives a string, an integer or a float.

```clear
screen Stock
    layout dashboard 2 columns
    show stock_value as StatCard
        label "Value of stock"
        format currency
    show running_low with below 5 as StatCard
        label "Running low"
```

A flow can run functions. A line that starts with `run` is compiled; any other line is left for an agent.

```clear
flow NightlyClose
    trigger schedule every day at 23:00
    step totals
        run total_sales
    step tidy
        run archive_small_sales
        email the summary to the owner
```

A flow with at least one `run` line becomes an MCP tool, `flow_<name>`, and a command on the app: `shop flow NightlyClose`. The result lists each line as done, failed, or left for an agent. A failed line ends the flow. Nothing runs a flow on its trigger yet: something outside has to call it.

A chat can run a function as a step.

```clear
when user wants to restock cables
    example "Order 20 more cables"
    explain "I'll add 20 to the stock of Cable."
    confirm "Add 20 Cable to stock?"
    do run restock with name "Cable", amount 20
```

A chat can ask the user for what a function needs. The answers fill `{placeholders}` in the text and can be passed as arguments.

```clear
when user wants to restock an item
    example "Restock an item"
    ask item (string) "Which item?"
    ask amount (integer) "How many should I add?"
    explain "I'll add {amount} to the stock of {item}."
    confirm "Add {amount} {item} to stock?"
    do run restock with name item, amount amount
```

In the app, the chat asks each question in turn and asks again if the answer is not of the right type. As an MCP tool, the questions become the tool's arguments, so an agent fills them from what the user said. `ask` comes before `explain`, so the explanation can say exactly what will happen.

The explain-then-act contract reaches into the function. If it changes stored data, directly or through a function it calls, the step needs a `confirm` before it, and a file without one does not compile. If the function fails, the chat reports the reason and stops the intent.

## Built-in functions

These are called like any other function.

| Function | Takes | Gives |
|----------|-------|-------|
| `uppercase`, `lowercase`, `trim` | `text` | `string` |
| `split` | `text`, `by` | `list of string` |
| `join` | `items`, `separator` | `string` |
| `replace_text` | `text`, `find`, `put` | `string` |
| `starts_with` | `text`, `prefix` | `boolean` |
| `ends_with` | `text`, `suffix` | `boolean` |
| `sort_strings`, `sort_integers` | `items` | The list, sorted |
| `round`, `floor` | `number` | `integer` |
| `square_root`, `absolute` | `number` | `float` |
| `read_file` | `path` | `string`. Can fail |
| `write_file` | `path`, `text` | Nothing. Can fail |
| `arguments` | | `list of string`: what was typed after `--` |
| `ask` | `prompt` | `maybe string`: one line typed by the user |
| `now` | | `integer`: seconds since the start of 1970 |
| `date_text` | `seconds` | `string`: that moment in UTC, such as `2026-12-24 18:30:05` |
| `to_json` | `value` (`anything`) | `string` |
| `sleep` | `seconds` | Nothing |

```clear
let words be split with text "a, b, c", by ", "
let shout be uppercase with text (join with items words, separator " ")
let saved be try read_file with path "notes.txt"
```

Their names cannot be used for your own functions.

## More than one file

`use` brings in the functions, choices and data of another file. The path is relative to the file that names it.

```clear
product Shop
    name "Shop"

use "lib/money.clear"
```

A used file does not need a `product`, and if it has one it is ignored: the product is the file being built. A file is brought in once, however many files use it. Mistakes are reported against the file they are in. Everything shares one set of names; there are no namespaces yet.

## Functions as tools

A function that takes only strings, numbers and booleans is exposed as an MCP tool named `run_<function>` when the app runs with `mcp`. An agent can call it directly. A tool whose function changes stored data says so in its description, and saves after it runs. Unlike a chat step, the tool itself does not ask first: that is left to the agent and to the person approving its tool calls.

## How it compiles

| Clear | Rust |
|-------|------|
| `function f` | `fn f_f(...)` |
| `can fail` | `Result<T, String>` |
| `try` | `?` |
| `maybe T` | `Option<T>` |
| `choice` | `enum` with named fields |
| `match` | `match`, exhaustive |
| `list`, `map` | `Vec`, `BTreeMap` |
| `anything` | `serde_json::Value` |
| `start` | A thread |
| `channel of T` | A shared queue with a condition variable |

Every mistake is reported against the `.clear` file, in English, before any Rust is written. If the generated Rust ever fails to compile, that is a bug in the Clear compiler.

## Not built yet

- Nothing runs a flow on its trigger. A chat's `ask` collects one value at a time; the app's chat does not pull values out of a sentence, though an agent using the tool does.
- No namespaces: used files share one set of names.
- A background task cannot use stored data.
- No closures, no generic functions, no methods, no interfaces.
- The built-in functions are a start, not a standard library: no network, no date arithmetic or time zones, and sorting only for strings and integers.
- `task of T` cannot name a task that can fail. Wait for such a task where you start it.
- Tasks are threads, and some unnecessary copies remain. On one small benchmark (recursion, list reads, map updates) a Clear program took 0.05 s where hand-written Rust took 0.03 s. That is one measurement, not a general claim.
