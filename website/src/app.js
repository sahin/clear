// Clear playground: a small interpreter for the interface subset of Clear
// (component, screen, chat). VOCAB and VARIANTS come from vocab.cjs, and
// CLEAR_DATA (keywords and example files) is injected by build.mjs.

const KEYWORDS = ['product', 'data', 'screen', 'flow', 'rule', 'example', 'agent', 'skill', 'api', 'event', 'config', 'deploy'];
const DRAFT_KEYWORDS = ['chat', 'component'];
const ELEMENTS = ['text', 'heading', 'badge', 'button', 'row', 'stack'];
const INNER = ['field', 'type', 'step', 'show', 'filter', 'when', 'otherwise', 'explain', 'confirm', 'do', 'ask',
    'generate', 'undo', 'suggest', 'input', 'looks', 'contains', 'section', 'layout', 'title', 'trigger', 'on',
    'if', 'else', 'require', 'given', 'then', 'render', 'fallback', 'budget', 'greeting', 'apply'];

// Rows the playground supplies. A data block declares a shape, not rows.
const SAMPLE = {
    Customer: [
        { name: 'Acme Corp', plan: 'Enterprise', seats: 140, mrr: 8400, status: 'active' },
        { name: 'Globex', plan: 'Enterprise', seats: 95, mrr: 5700, status: 'active' },
        { name: 'Initech', plan: 'Team', seats: 32, mrr: 1280, status: 'active' },
        { name: 'Umbrella Labs', plan: 'Enterprise', seats: 210, mrr: 12600, status: 'paused' },
        { name: 'Hooli', plan: 'Team', seats: 48, mrr: 1920, status: 'active' },
        { name: 'Stark Supply', plan: 'Team', seats: 21, mrr: 840, status: 'churned' },
        { name: 'Wonka Foods', plan: 'Starter', seats: 6, mrr: 114, status: 'active' },
        { name: 'Pied Piper', plan: 'Starter', seats: 9, mrr: 171, status: 'active' },
        { name: 'Soylent Co', plan: 'Starter', seats: 4, mrr: 76, status: 'churned' },
        { name: 'Wayne Freight', plan: 'Team', seats: 27, mrr: 1080, status: 'active' },
        { name: 'Tyrell Systems', plan: 'Enterprise', seats: 76, mrr: 4560, status: 'active' },
        { name: 'Duff Brewing', plan: 'Starter', seats: 12, mrr: 228, status: 'paused' },
    ],
};

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

// ---------- Parsing ----------

function stripComment(line) {
    let quoted = false;
    for (let i = 0; i < line.length - 1; i++) {
        if (line[i] === '"') quoted = !quoted;
        if (!quoted && line[i] === '/' && line[i + 1] === '/') return line.slice(0, i);
    }
    return line;
}

function parse(src) {
    const errors = [];
    const root = { text: '', children: [], indent: -1 };
    const stack = [root];
    src.split('\n').forEach((raw, i) => {
        const line = stripComment(raw).replace(/\s+$/, '');
        if (!line.trim()) return;
        const lead = line.match(/^[ \t]*/)[0];
        if (lead.includes('\t')) return errors.push({ line: i + 1, msg: 'Tabs are not valid. Indent with 4 spaces.' });
        if (lead.length % 4) return errors.push({ line: i + 1, msg: `Indentation is ${lead.length} spaces. Use multiples of 4.` });
        const indent = lead.length / 4;
        while (stack[stack.length - 1].indent >= indent) stack.pop();
        const parent = stack[stack.length - 1];
        if (indent > parent.indent + 1) return errors.push({ line: i + 1, msg: 'Indented too far under the line above.' });
        const node = { text: line.trim(), line: i + 1, indent, children: [] };
        parent.children.push(node);
        stack.push(node);
    });
    const blocks = [];
    for (const n of root.children) {
        const [kw, ...rest] = n.text.split(/\s+/);
        if (![...KEYWORDS, ...DRAFT_KEYWORDS].includes(kw)) {
            errors.push({ line: n.line, msg: `"${kw}" is not a keyword.${nearest(kw, [...KEYWORDS, ...DRAFT_KEYWORDS])}` });
            continue;
        }
        blocks.push({ kw, name: rest.join(' '), node: n });
    }
    if (blocks.length && blocks[0].kw !== 'product') errors.push({ line: blocks[0].node.line, msg: 'A file must begin with a product block.' });
    return { blocks, errors };
}

function distance(a, b) {
    const d = Array.from({ length: a.length + 1 }, (_, i) => [i]);
    for (let j = 1; j <= b.length; j++) d[0][j] = j;
    for (let i = 1; i <= a.length; i++)
        for (let j = 1; j <= b.length; j++)
            d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    return d[a.length][b.length];
}

function nearest(word, options) {
    let best = null, bestD = Infinity;
    for (const o of options) {
        const d = distance(word, o);
        if (d < bestD) { best = o; bestD = d; }
    }
    return best && bestD <= Math.max(2, Math.floor(word.length / 2)) ? ` Did you mean "${best}"?` : '';
}

const unquote = (s) => { const m = s.trim().match(/^"(.*)"$/); return m ? m[1] : null; };

// ---------- Values and conditions ----------

function fmt(value, format) {
    if (value === null || value === undefined || value === '') return '';
    if (typeof value !== 'number') return String(value);
    if (format === 'currency') return '$' + Math.round(value).toLocaleString('en-US');
    if (format === 'percent') return (value >= 0 ? '+' : '') + (value * 100).toFixed(1) + '%';
    return Number.isInteger(value) ? value.toLocaleString('en-US') : value.toFixed(1);
}

function literal(s) {
    const q = unquote(s);
    if (q !== null) return q;
    if (/^-?\d+(\.\d+)?$/.test(s.trim())) return Number(s);
    if (s.trim() === 'true') return true;
    if (s.trim() === 'false') return false;
    return undefined;
}

// "status is not "churned"", "mrr >= 1000", "name contains "co""
function parseCond(text, ctx, line) {
    const m = text.match(/^([\w.]+)\s+(is not|is|contains|>=|<=|>|<)\s+(.+)$/);
    if (!m) { ctx.errors.push({ line, msg: `Cannot read the condition "${text}". Use is, is not, contains, >, >=, <, <=.` }); return null; }
    const value = literal(m[3]);
    if (value === undefined) { ctx.errors.push({ line, msg: `"${m[3]}" is not a value. Put text in double quotes.` }); return null; }
    return { field: m[1].split('.').pop(), op: m[2], value };
}

function test(cond, row) {
    const v = row[cond.field];
    switch (cond.op) {
        case 'is': return v === cond.value;
        case 'is not': return v !== cond.value;
        case 'contains': return String(v ?? '').toLowerCase().includes(String(cond.value).toLowerCase());
        case '>=': return v >= cond.value;
        case '<=': return v <= cond.value;
        case '>': return v > cond.value;
        case '<': return v < cond.value;
    }
    return false;
}

// ---------- Styles ----------

// One line of comma-separated phrases to a list of Tailwind classes.
function styleLine(node, ctx, scope, prefix = '') {
    const out = [];
    for (let phrase of node.text.split(',').map((p) => p.trim()).filter(Boolean)) {
        let cond = null;
        const w = phrase.match(/^(.+?)\s+when\s+(.+)$/);
        if (w) { phrase = w[1].trim(); cond = parseCond(w[2], ctx, node.line); if (!cond) continue; }
        const raw = phrase.match(/^classes\s+"(.*)"$/);
        const classes = raw ? raw[1] : VOCAB[phrase];
        if (classes === undefined) {
            ctx.errors.push({ line: node.line, msg: `"${phrase}" is not in the style vocabulary.${nearest(phrase, Object.keys(VOCAB))}` });
            continue;
        }
        if (cond && scope && !test(cond, scope)) continue;
        for (const c of classes.split(/\s+/)) out.push(prefix + c);
    }
    return out;
}

function compileComponent(block, ctx) {
    const comp = { name: block.name, inputs: [], looks: [], contains: [], variants: [], line: block.node.line };
    for (const n of block.node.children) {
        const input = n.text.match(/^input\s+(\w+)\s*\((.*)\)$/);
        if (input) comp.inputs.push({ name: input[1], optional: /optional/.test(input[2]) });
        else if (n.text === 'looks') comp.looks = n.children;
        else if (n.text === 'contains') comp.contains = n.children;
        else if (VARIANTS[n.text]) comp.variants.push({ prefix: VARIANTS[n.text], lines: n.children });
        else ctx.errors.push({ line: n.line, msg: `"${n.text.split(' ')[0]}" does not belong in a component. Use input, looks, contains, or a condition such as "on phone".` });
    }
    return comp;
}

const isElement = (node, ctx) => ELEMENTS.includes(node.text.split(/\s+/)[0]) || ctx.components[node.text.split(/\s+/)[0]];

function outerClasses(comp, ctx, scope) {
    const cls = comp.looks.flatMap((n) => styleLine(n, ctx, scope));
    for (const v of comp.variants) cls.push(...v.lines.flatMap((n) => styleLine(n, ctx, scope, v.prefix)));
    return cls;
}

function renderComponent(comp, scope, ctx, extra = '') {
    for (const input of comp.inputs)
        if (!input.optional && (scope[input.name] === undefined || scope[input.name] === ''))
            ctx.errors.push({ line: scope.__line || comp.line, msg: `${comp.name} needs "${input.name}".` });
    const cls = outerClasses(comp, ctx, scope);
    ctx.classes.push({ label: comp.name, classes: cls });
    return `<div class="${esc(cls.join(' '))} ${extra}">${comp.contains.map((n) => renderElement(n, scope, ctx, comp)).join('')}</div>`;
}

function renderElement(node, scope, ctx, comp) {
    const [kind, ...restWords] = node.text.split(/\s+/);
    const rest = restWords.join(' ');
    if (ctx.components[kind]) return renderComponent(ctx.components[kind], scope, ctx);
    let format = null;
    const styleNodes = [], childNodes = [];
    for (const c of node.children) {
        const f = c.text.match(/^format\s+(\w+)$/);
        if (f) format = f[1];
        else if (isElement(c, ctx)) childNodes.push(c);
        else styleNodes.push(c);
    }
    const cls = styleNodes.flatMap((n) => styleLine(n, ctx, scope));
    ctx.classes.push({ label: `${comp.name} › ${node.text}`, classes: cls });
    const c = esc(cls.join(' '));
    if (kind === 'row' || kind === 'stack') {
        const dir = kind === 'row' ? 'flex flex-row items-center' : 'flex flex-col';
        return `<div class="${dir} ${c}">${childNodes.map((n) => renderElement(n, scope, ctx, comp)).join('')}</div>`;
    }
    let value = unquote(rest);
    if (value === null) {
        if (!comp.inputs.some((i) => i.name === rest)) {
            ctx.errors.push({ line: node.line, msg: `"${rest}" is not an input of ${comp.name}.${nearest(rest, comp.inputs.map((i) => i.name))}` });
            return '';
        }
        value = scope[rest];
        if (value === undefined || value === '') return '';
    }
    const shown = esc(fmt(value, format));
    if (kind === 'heading') return `<h3 class="${c}">${shown}</h3>`;
    if (kind === 'badge') return `<span class="inline-block self-start rounded-full px-2 py-0.5 text-xs font-medium ${c}">${shown}</span>`;
    if (kind === 'button') return `<button type="button" class="px-3 py-1.5 cursor-pointer ${c}">${shown}</button>`;
    return `<div class="${c}">${shown}</div>`;
}

// ---------- show ----------

function props(node, ctx) {
    const p = { conds: [], span: 1, line: node.line, raw: {} };
    for (const c of node.children) {
        let m;
        if ((m = c.text.match(/^filter to\s+(.+)$/))) { const cond = parseCond(m[1], ctx, c.line); if (cond) p.conds.push(cond); }
        else if ((m = c.text.match(/^span\s+(\d+)\s+columns?$/))) p.span = Number(m[1]);
        else if ((m = c.text.match(/^columns\s+(.+)$/))) p.columns = m[1].split(',').map((s) => s.trim());
        else if ((m = c.text.match(/^sort by\s+(\w+)(\s+(ascending|descending))?$/))) p.sort = { field: m[1], desc: m[3] === 'descending' };
        else if ((m = c.text.match(/^limit\s+(\d+)$/))) p.limit = Number(m[1]);
        else if ((m = c.text.match(/^format\s+(\w+)$/))) p.format = m[1];
        else if ((m = c.text.match(/^(\w+)\s+(.+)$/)) && literal(m[2]) !== undefined) p.raw[m[1]] = literal(m[2]);
        else ctx.errors.push({ line: c.line, msg: `Cannot read "${c.text}" under show.` });
    }
    return p;
}

function rowsFor(dataName, p, ctx, line) {
    if (!ctx.data.includes(dataName)) { ctx.errors.push({ line, msg: `No data block named ${dataName}.${nearest(dataName, ctx.data)}` }); return []; }
    let rows = ctx.rows[dataName];
    if (!rows) { ctx.errors.push({ line, msg: `The playground has no sample rows for ${dataName}. It supplies rows for: ${Object.keys(SAMPLE).join(', ')}.` }); return []; }
    for (const f of ctx.filters || []) {
        const v = ctx.filterState[f.name];
        if (v === undefined || v === '') continue;
        if (f.type === 'text') rows = rows.filter((r) => f.matches.some((m) => String(r[m] ?? '').toLowerCase().includes(v.toLowerCase())));
        else rows = rows.filter((r) => !(f.name in r) || String(r[f.name]) === v);
    }
    return rows.filter((r) => p.conds.every((c) => test(c, r)));
}

function measure(fn, rows, field) {
    if (fn === 'count') return rows.length;
    const vals = rows.map((r) => r[field]).filter((v) => typeof v === 'number');
    if (!vals.length) return 0;
    if (fn === 'sum') return vals.reduce((a, b) => a + b, 0);
    if (fn === 'average') return vals.reduce((a, b) => a + b, 0) / vals.length;
    return fn === 'min' ? Math.min(...vals) : Math.max(...vals);
}

const SPAN = { 1: 'col-span-1', 2: 'sm:col-span-2', 3: 'sm:col-span-3', 4: 'sm:col-span-4' };
const frame = 'bg-white border border-gray-200 rounded-lg';

function renderShow(node, ctx) {
    const m = node.text.match(/^show\s+(.+?)\s+as\s+(.+)$/);
    if (!m) { ctx.errors.push({ line: node.line, msg: 'A show line reads: show <what> as <view>.' }); return ''; }
    const [, expr, view] = m;
    const p = props(node, ctx);
    const span = SPAN[p.span] || SPAN[1];
    let value, groups = null, rows = null, e;

    if (unquote(expr) !== null) value = unquote(expr);
    else if ((e = expr.match(/^count of (\w+)$/))) value = measure('count', rowsFor(e[1], p, ctx, node.line));
    else if ((e = expr.match(/^(sum|average|min|max) of (\w+)\.(\w+)(?:\s+by\s+(\w+))?$/))) {
        const all = rowsFor(e[2], p, ctx, node.line);
        if (e[4]) {
            const keys = [...new Set(all.map((r) => r[e[4]]))];
            groups = keys.map((k) => ({ key: k, value: measure(e[1], all.filter((r) => r[e[4]] === k), e[3]) }));
        } else value = measure(e[1], all, e[3]);
    } else if (/^\w+$/.test(expr)) rows = rowsFor(expr, p, ctx, node.line);
    else { ctx.errors.push({ line: node.line, msg: `Cannot read "${expr}". Try "count of Customer" or "sum of Customer.mrr by plan".` }); return ''; }

    if (view === 'table') {
        if (!rows) { ctx.errors.push({ line: node.line, msg: 'A table shows a data block, for example: show Customer as table.' }); return ''; }
        if (p.sort) rows = [...rows].sort((a, b) => (a[p.sort.field] > b[p.sort.field] ? 1 : a[p.sort.field] < b[p.sort.field] ? -1 : 0) * (p.sort.desc ? -1 : 1));
        const total = rows.length;
        if (p.limit) rows = rows.slice(0, p.limit);
        const cols = p.columns || Object.keys(rows[0] || {});
        const tone = { active: 'bg-emerald-50 text-emerald-700', paused: 'bg-amber-50 text-amber-700', churned: 'bg-gray-100 text-gray-600' };
        const cell = (r, c) => c === 'status'
            ? `<span class="rounded-full px-2 py-0.5 text-xs font-medium ${tone[r[c]] || ''}">${esc(r[c])}</span>`
            : esc(fmt(r[c], c === 'mrr' ? 'currency' : null));
        return `<div class="${frame} ${span} overflow-x-auto"><table class="w-full text-sm">
            <thead><tr>${cols.map((c) => `<th class="px-4 py-2.5 text-left text-xs font-medium uppercase tracking-wide text-gray-500 border-b border-gray-200">${esc(c)}</th>`).join('')}</tr></thead>
            <tbody>${rows.map((r) => `<tr class="border-b border-gray-100 last:border-0">${cols.map((c) => `<td class="px-4 py-2.5 ${typeof r[c] === 'number' ? 'tabular-nums' : ''}">${cell(r, c)}</td>`).join('')}</tr>`).join('')
            || `<tr><td class="px-4 py-6 text-gray-500" colspan="${cols.length}">No rows match.</td></tr>`}</tbody></table>
            <div class="px-4 py-2 text-xs text-gray-500 border-t border-gray-100">${rows.length} of ${total} rows</div></div>`;
    }
    if (view === 'bar chart') {
        if (!groups) { ctx.errors.push({ line: node.line, msg: 'A bar chart needs "by", for example: show sum of Customer.mrr by plan as bar chart.' }); return ''; }
        const top = Math.max(...groups.map((g) => g.value), 1);
        return `<div class="${frame} ${span} p-6">${p.raw.title ? `<div class="text-sm font-medium text-gray-500 mb-4">${esc(p.raw.title)}</div>` : ''}
            <div class="flex flex-col gap-3">${groups.map((g) => `<div class="flex items-center gap-3 text-sm">
                <div class="w-24 shrink-0 text-gray-700">${esc(g.key)}</div>
                <div class="flex-1 h-5 rounded bg-gray-100"><div class="h-5 rounded bg-blue-600" style="width:${(g.value / top * 100).toFixed(1)}%"></div></div>
                <div class="w-20 shrink-0 text-right tabular-nums">${esc(fmt(g.value, p.format))}</div></div>`).join('')
            || '<div class="text-sm text-gray-500">No rows match.</div>'}</div></div>`;
    }
    if (view === 'line chart') { ctx.errors.push({ line: node.line, msg: 'The playground does not draw line charts yet. Use bar chart.' }); return ''; }
    const comp = ctx.components[view];
    if (!comp) { ctx.errors.push({ line: node.line, msg: `No component named ${view}.${nearest(view, [...Object.keys(ctx.components), 'table', 'bar chart'])}` }); return ''; }
    if (groups || rows) { ctx.errors.push({ line: node.line, msg: `${view} shows one value. Use table or bar chart for many.` }); return ''; }
    return renderComponent(comp, { value: fmt(value, p.format), ...p.raw, __line: node.line }, ctx, span);
}

// ---------- screen ----------

function compileScreen(block, ctx) {
    const s = { name: block.name, title: block.name, columns: 1, filters: [], shows: [] };
    for (const n of block.node.children) {
        let m;
        if ((m = n.text.match(/^title\s+"(.*)"$/))) s.title = m[1];
        else if ((m = n.text.match(/^layout dashboard\s+(\d+)\s+columns?$/))) s.columns = Number(m[1]);
        else if (n.text.startsWith('layout ')) ctx.errors.push({ line: n.line, msg: 'The playground draws "layout dashboard <n> columns".' });
        else if ((m = n.text.match(/^filter\s+(\w+)$/))) {
            const f = { name: m[1], type: 'select', options: [], matches: [], line: n.line };
            for (const c of n.children) {
                let k;
                if ((k = c.text.match(/^type\s+(.+)$/))) f.type = k[1];
                else if ((k = c.text.match(/^options from\s+(\w+)\.(\w+)$/))) f.options = [...new Set((SAMPLE[k[1]] || []).map((r) => r[k[2]]))];
                else if ((k = c.text.match(/^options\s+\[(.*)\]$/))) f.options = k[1].split(',').map((o) => unquote(o) ?? o.trim());
                else if ((k = c.text.match(/^matches\s+(.+)$/))) f.matches = k[1].split(',').map((x) => x.trim().split('.').pop());
                else if ((k = c.text.match(/^default\s+(.+)$/))) f.default = String(literal(k[1]) ?? '');
                else ctx.errors.push({ line: c.line, msg: `Cannot read "${c.text}" under filter.` });
            }
            if (!['select', 'text'].includes(f.type)) ctx.errors.push({ line: n.line, msg: `The playground draws select and text filters, not "${f.type}".` });
            s.filters.push(f);
        } else if (n.text.startsWith('section ')) s.shows.push(...n.children);
        else if (n.text.startsWith('show ')) s.shows.push(n);
        else if (!n.text.startsWith('refresh ')) ctx.errors.push({ line: n.line, msg: `Cannot read "${n.text}" in a screen.` });
    }
    return s;
}

const GRID = { 1: 'grid-cols-1', 2: 'grid-cols-1 sm:grid-cols-2', 3: 'grid-cols-1 sm:grid-cols-3', 4: 'grid-cols-1 sm:grid-cols-4' };

function screenGrid(s, ctx) {
    ctx.filters = s.filters;
    const html = s.shows.map((n) => (n.text.startsWith('show ') ? renderShow(n, ctx) : '')).join('');
    ctx.filters = null;
    return `<div class="grid ${GRID[s.columns] || GRID[1]} gap-4">${html}</div>`;
}

// ---------- chat ----------

function compileChat(block, ctx) {
    const chat = { name: block.name, greeting: 'How can I help?', intents: [], otherwise: null };
    for (const n of block.node.children) {
        let m;
        if ((m = n.text.match(/^greeting\s+"(.*)"$/))) chat.greeting = m[1];
        else if ((m = n.text.match(/^when user wants to\s+(.+)$/))) chat.intents.push(checkIntent({ title: m[1], steps: n.children, line: n.line }, ctx));
        else if (n.text === 'otherwise') chat.otherwise = checkIntent({ title: 'anything else', steps: n.children, line: n.line }, ctx);
        else if (!/^(agent|tone)\s/.test(n.text)) ctx.errors.push({ line: n.line, msg: `Cannot read "${n.text}" in a chat. Intents start with "when user wants to".` });
    }
    return chat;
}

// The explain-then-act contract.
function checkIntent(intent, ctx) {
    let explained = false, confirmed = false;
    intent.examples = [];
    for (const s of intent.steps) {
        const ex = s.text.match(/^example\s+"(.*)"$/);
        if (ex) intent.examples.push(ex[1]);
        if (s.text.startsWith('explain ')) explained = true;
        if (s.text.startsWith('confirm ')) confirmed = true;
        if ((s.text.startsWith('do ') || s.text === 'generate view') && !explained)
            ctx.errors.push({ line: s.line, msg: `"${s.text.split(' ').slice(0, 2).join(' ')}" needs an explain step before it. A chat must say what it will do first.` });
        if (s.text.startsWith('do set ') && !confirmed)
            ctx.errors.push({ line: s.line, msg: 'This step changes data, so it needs a confirm step before it.' });
    }
    return intent;
}

// ---------- Run ----------

let run = 0;

function runClear(src, out) {
    const myRun = ++run;
    const { blocks, errors } = parse(src);
    const ctx = { errors, classes: [], components: {}, data: [], rows: JSON.parse(JSON.stringify(SAMPLE)), filterState: {} };
    for (const b of blocks) if (b.kw === 'data') ctx.data.push(b.name);
    for (const b of blocks) if (b.kw === 'component') ctx.components[b.name] = compileComponent(b, ctx);
    const screens = blocks.filter((b) => b.kw === 'screen').map((b) => compileScreen(b, ctx));
    const chats = blocks.filter((b) => b.kw === 'chat').map((b) => compileChat(b, ctx));
    const product = blocks.find((b) => b.kw === 'product');
    const deploys = blocks.filter((b) => b.kw === 'deploy').map((b) => {
        const r = b.node.children.find((c) => c.text.startsWith('render '));
        return `${b.name}${r ? ' · ' + r.text : ''}`;
    });

    const preview = $('#pg-preview', out);
    preview.innerHTML = '';
    if (!screens.length && !chats.length)
        preview.innerHTML = '<p class="text-sm text-gray-500">Nothing to draw. Add a screen or a chat block.</p>';

    for (const chat of chats) preview.append(mountChat(chat, ctx, () => myRun === run && report(ctx, out)));
    for (const s of screens) preview.append(mountScreen(s, ctx, () => myRun === run && report(ctx, out)));

    $('#pg-meta', out).textContent = [product ? product.name : '', ...deploys.map((d) => 'deploy ' + d)].filter(Boolean).join('  ·  ');
    report(ctx, out);
}

function report(ctx, out) {
    const seen = new Set();
    const errs = ctx.errors.filter((e) => !seen.has(e.line + e.msg) && seen.add(e.line + e.msg)).sort((a, b) => a.line - b.line);
    $('#pg-count', out).textContent = errs.length;
    $('#pg-count', out).className = `ml-1 rounded-full px-1.5 text-xs ${errs.length ? 'bg-red-100 text-red-700' : 'bg-gray-100 text-gray-500'}`;
    $('#pg-problems', out).innerHTML = errs.length
        ? errs.map((e) => `<li class="flex gap-3 py-2 border-b border-gray-100 last:border-0"><span class="shrink-0 font-mono text-xs text-red-700 pt-0.5">line ${e.line}</span><span>${esc(e.msg)}</span></li>`).join('')
        : '<li class="py-2 text-gray-500">No problems. Every line was understood.</li>';
    const uniq = new Map();
    for (const c of ctx.classes) if (c.classes.length) uniq.set(c.label, c.classes.join(' '));
    $('#pg-classes', out).innerHTML = uniq.size
        ? [...uniq].map(([label, cls]) => `<div class="py-2 border-b border-gray-100 last:border-0"><div class="text-xs text-gray-500 mb-1">${esc(label)}</div><code class="font-mono text-xs text-gray-900 break-words">${esc(cls)}</code></div>`).join('')
        : '<p class="py-2 text-sm text-gray-500">No components were drawn.</p>';
}

function mountScreen(s, ctx, done) {
    const el = document.createElement('section');
    el.className = 'mb-8 last:mb-0';
    for (const f of s.filters) ctx.filterState[f.name] = f.default || '';
    el.innerHTML = `<h3 class="text-lg font-semibold mb-3">${esc(s.title)}</h3>
        ${s.filters.length ? `<div class="flex flex-wrap gap-2 mb-4">${s.filters.map((f) => f.type === 'text'
            ? `<input data-filter="${esc(f.name)}" type="search" placeholder="Search ${esc(f.matches.join(', '))}" aria-label="${esc(f.name)}" class="h-9 rounded-lg border border-gray-300 bg-white px-3 text-sm">`
            : `<select data-filter="${esc(f.name)}" aria-label="${esc(f.name)}" class="h-9 rounded-lg border border-gray-300 bg-white px-2 text-sm">
                <option value="">All ${esc(f.name)}</option>${f.options.map((o) => `<option ${o === f.default ? 'selected' : ''}>${esc(o)}</option>`).join('')}</select>`).join('')}</div>` : ''}
        <div data-grid></div>`;
    const draw = () => {
        ctx.classes.length = 0;
        ctx.errors = ctx.errors.filter((e) => !e.fromGrid);
        const before = ctx.errors.length;
        $('[data-grid]', el).innerHTML = screenGrid(s, ctx);
        ctx.errors.slice(before).forEach((e) => (e.fromGrid = true));
        done();
    };
    $$('[data-filter]', el).forEach((input) => input.addEventListener('input', () => { ctx.filterState[input.dataset.filter] = input.value; draw(); }));
    draw();
    return el;
}

const words = (s) => s.toLowerCase().replace(/[^a-z0-9 ]/g, '').split(/\s+/).filter(Boolean);

function matchIntent(chat, message) {
    const said = new Set(words(message));
    let best = null, bestScore = 0;
    for (const intent of chat.intents) {
        for (const phrase of [...intent.examples, intent.title]) {
            const w = words(phrase);
            const score = w.filter((x) => said.has(x)).length / Math.max(w.length, said.size);
            if (score > bestScore) { best = intent; bestScore = score; }
        }
    }
    return bestScore >= 0.5 ? best : chat.otherwise;
}

function mountChat(chat, ctx, done) {
    const el = document.createElement('section');
    el.className = 'mb-8 last:mb-0';
    el.innerHTML = `<div class="rounded-xl border border-gray-200 bg-gray-50">
        <div data-log class="flex flex-col gap-3 p-4 max-h-[30rem] overflow-y-auto" aria-live="polite"></div>
        <div class="border-t border-gray-200 p-3">
            <div class="flex flex-wrap gap-2 mb-2">${chat.intents.flatMap((i) => i.examples).map((x) => `<button type="button" data-chip class="rounded-full border border-gray-300 bg-white px-3 py-1 text-xs hover:border-blue-600 hover:text-blue-600 cursor-pointer">${esc(x)}</button>`).join('')}</div>
            <form class="flex gap-2"><input name="q" autocomplete="off" placeholder="Say what you want" aria-label="Message" class="h-9 flex-1 min-w-0 rounded-lg border border-gray-300 bg-white px-3 text-sm">
            <button class="h-9 rounded-lg bg-gray-900 px-4 text-sm font-medium text-white cursor-pointer">Send</button></form>
        </div></div>`;
    const log = $('[data-log]', el);
    const say = (who, html, tag) => {
        const b = document.createElement('div');
        b.className = who === 'user' ? 'self-end max-w-[85%] rounded-2xl rounded-br-sm bg-gray-900 px-3.5 py-2 text-sm text-white'
            : who === 'note' ? 'self-center text-xs text-gray-500'
            : 'self-start max-w-full rounded-2xl rounded-bl-sm border border-gray-200 bg-white px-3.5 py-2 text-sm';
        b.innerHTML = (tag ? `<div class="mb-1 text-[11px] font-medium uppercase tracking-wide text-blue-600">${tag}</div>` : '') + html;
        log.append(b);
        log.scrollTop = log.scrollHeight;
        return b;
    };
    say('bot', esc(chat.greeting));

    async function handle(message) {
        say('user', esc(message));
        const intent = matchIntent(chat, message);
        if (!intent) return say('bot', 'I cannot help with that. Try one of the suggestions below.');
        let snapshot = null;
        for (const step of intent.steps) {
            let m;
            if ((m = step.text.match(/^explain\s+"(.*)"$/))) say('bot', esc(m[1]), 'explain');
            else if ((m = step.text.match(/^confirm\s+"(.*)"$/))) {
                const b = say('bot', `${esc(m[1])}<div class="mt-2 flex gap-2"><button type="button" data-yes class="rounded-lg bg-blue-600 px-3 py-1 text-xs font-medium text-white cursor-pointer">Yes</button><button type="button" data-no class="rounded-lg border border-gray-300 px-3 py-1 text-xs font-medium cursor-pointer">No</button></div>`, 'confirm');
                const yes = await new Promise((res) => { $('[data-yes]', b).onclick = () => res(true); $('[data-no]', b).onclick = () => res(false); });
                $$('button', b).forEach((x) => (x.disabled = true));
                say('user', yes ? 'Yes' : 'No');
                if (!yes) return say('note', 'Nothing was changed.');
            } else if ((m = step.text.match(/^do set (\w+)\.(\w+)\s+(.+?)\s+where\s+(.+)$/))) {
                const cond = parseCond(m[4], ctx, step.line), value = literal(m[3]);
                const rows = (ctx.rows[m[1]] || []).filter((r) => cond && test(cond, r));
                snapshot = JSON.stringify(ctx.rows);
                rows.forEach((r) => (r[m[2]] = value));
                say('note', `do · set ${esc(m[2])} to ${esc(value)} on ${rows.length} ${esc(m[1])} row${rows.length === 1 ? '' : 's'}`);
            } else if (step.text.startsWith('do ')) say('note', `do · ${esc(step.text.slice(3))} (the playground only runs "do set")`);
            else if (step.text.startsWith('show ')) {
                const html = renderShow(step, ctx);
                if (html) say('bot', `<div class="grid grid-cols-1 gap-3 min-w-0">${html}</div>`, 'show');
            } else if (step.text === 'generate view') {
                const allowed = step.children.map((c) => esc(c.text)).join('<br>');
                say('bot', `A runtime would now ask the agent for a Clear <code class="font-mono text-xs">screen</code> fragment, validate it, and draw it. The playground has no model, so nothing is generated here.<div class="mt-2 rounded-lg bg-gray-50 p-2 font-mono text-xs text-gray-600">${allowed}</div>`, 'generate view');
            } else if ((m = step.text.match(/^undo within\s+(.+)$/)) && snapshot) {
                const b = say('bot', `You can undo this for ${esc(m[1])}. <button type="button" class="ml-1 underline text-blue-600 cursor-pointer">Undo</button>`);
                const saved = snapshot;
                $('button', b).onclick = (e) => { ctx.rows = JSON.parse(saved); e.target.disabled = true; say('note', 'Undone. The data is as it was.'); };
            }
        }
        done();
    }
    $$('[data-chip]', el).forEach((c) => (c.onclick = () => handle(c.textContent)));
    $('form', el).onsubmit = (e) => { e.preventDefault(); const q = e.target.q.value.trim(); if (q) { e.target.q.value = ''; handle(q); } };
    return el;
}

// ---------- Highlighting ----------

function highlight(src) {
    return src.split('\n').map((line) => {
        const code = stripComment(line), comment = line.slice(code.length);
        const lead = code.match(/^\s*/)[0];
        let body = esc(code.slice(lead.length)).replace(/&quot;.*?&quot;/g, (s) => `<span class="text-emerald-700">${s}</span>`);
        const first = code.trim().split(/\s+/)[0];
        if (!lead && [...KEYWORDS, ...DRAFT_KEYWORDS].includes(first))
            body = body.replace(first, `<span class="font-semibold text-blue-600">${first}</span>`).replace(/(<\/span> )([A-Z]\w*)/, '$1<span class="text-violet-700">$2</span>');
        else if (INNER.includes(first)) body = body.replace(first, `<span class="text-blue-600">${first}</span>`);
        return lead + body + (comment ? `<span class="text-gray-400">${esc(comment)}</span>` : '');
    }).join('\n');
}

// ---------- Page ----------

function tabs(root, onChange) {
    const buttons = $$('[role=tab]', root);
    const select = (b) => {
        buttons.forEach((x) => { x.setAttribute('aria-selected', x === b); x.tabIndex = x === b ? 0 : -1; });
        onChange(b.dataset.value);
    };
    buttons.forEach((b, i) => {
        b.addEventListener('click', () => select(b));
        b.addEventListener('keydown', (e) => {
            const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
            if (!d) return;
            const next = buttons[(i + d + buttons.length) % buttons.length];
            next.focus(); select(next);
        });
    });
    select(buttons[0]);
}

function init() {
    $$('[data-highlight]').forEach((el) => (el.innerHTML = highlight(el.textContent)));

    // Keywords, read from spec/keywords.md at build time.
    const kw = $('#keywords');
    $('[role=tablist]', kw).innerHTML = CLEAR_DATA.keywords.map((k) => `<button role="tab" data-value="${k.name}" class="tab font-mono">${k.name}</button>`).join('');
    tabs(kw, (name) => {
        const k = CLEAR_DATA.keywords.find((x) => x.name === name);
        $('#kw-about', kw).innerHTML = esc(k.about).replace(/`([^`]+)`/g, '<code class="font-mono text-sm">$1</code>');
        $('#kw-code', kw).innerHTML = highlight(k.code);
    });

    // Examples, read from examples/*.clear at build time.
    const ex = $('#examples');
    $('[role=tablist]', ex).innerHTML = CLEAR_DATA.examples.map((e) => `<button role="tab" data-value="${e.file}" class="tab font-mono">${e.file}</button>`).join('');
    tabs(ex, (file) => {
        const e = CLEAR_DATA.examples.find((x) => x.file === file);
        $('#ex-code', ex).innerHTML = highlight(e.source);
        $('#ex-link', ex).href = `https://github.com/sahin/clear/blob/main/examples/${file}`;
    });

    // Playground.
    const pg = $('#playground');
    const editor = $('#pg-editor', pg);
    let timer;
    const go = () => runClear(editor.value, pg);
    editor.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(go, 250); });
    editor.addEventListener('keydown', (e) => {
        if (e.key !== 'Tab' || e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
        e.preventDefault();
        editor.setRangeText('    ', editor.selectionStart, editor.selectionEnd, 'end');
        go();
    });
    tabs($('#pg-presets', pg), (file) => {
        editor.value = CLEAR_DATA.examples.find((x) => x.file === file).source;
        editor.scrollTop = 0;
        go();
    });
    tabs($('#pg-views', pg), (view) => $$('[data-view]', pg).forEach((p) => (p.hidden = p.dataset.view !== view)));
}

if (typeof document !== 'undefined') document.addEventListener('DOMContentLoaded', init);
