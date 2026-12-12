// Builds website/index.html: one self-contained file, no external requests.
// Also builds compiler/assets/app.css, the stylesheet embedded in every compiled app.
// Keywords and examples are read from the repo, so the site cannot drift from the spec.
import { readFileSync, writeFileSync, readdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..');
const read = (...p) => readFileSync(join(...p), 'utf8');

// spec/style-vocabulary.tsv is the one vocabulary. The compiler reads the same file.
const VOCAB = {}, VARIANTS = {};
for (const line of read(repo, 'spec', 'style-vocabulary.tsv').split('\n')) {
    const [kind, phrase, output] = line.split('\t');
    if (kind === 'style') VOCAB[phrase] = output;
    if (kind === 'variant') VARIANTS[phrase] = output;
}

// spec/keywords.md -> [{ name, about, code }]
const keywords = read(repo, 'spec', 'keywords.md').split(/^## /m).slice(1).map((part) => {
    const name = part.match(/^`(\w+)`/)[1];
    const about = part.split('\n').slice(1).join('\n').split('```')[0].trim();
    const code = part.match(/```clear\n([\s\S]*?)```/)[1].trimEnd();
    return { name, about, code };
});

// examples/*.clear -> [{ file, source }], interface examples first
const first = ['crm.clear', 'dashboard.clear', 'chat-workflow.clear', 'components.clear'];
const files = readdirSync(join(repo, 'examples')).filter((f) => f.endsWith('.clear')).sort();
const examples = [...first, ...files.filter((f) => !first.includes(f))].map((file) => ({ file, source: read(repo, 'examples', file).trimEnd() }));

// Classes the playground builds at run time (variant prefix + vocabulary class).
const classes = [...new Set(Object.values(VOCAB).flatMap((c) => c.split(' ')))];
const safelist = `@source inline("{,${Object.values(VARIANTS).join(',')}}{${classes.join(',')}}");`;

const tmp = mkdtempSync(join(tmpdir(), 'clear-site-'));
const input = join(here, 'src', '.input.build.css');
writeFileSync(input, read(here, 'src', 'input.css').replace('/*__SAFELIST__*/', safelist));
execFileSync(join(here, 'node_modules', '.bin', 'tailwindcss'), ['-i', input, '-o', join(tmp, 'out.css'), '--minify'], { stdio: 'inherit' });
const css = read(tmp, 'out.css');

const js = [
    `const VOCAB = ${JSON.stringify(VOCAB)}; const VARIANTS = ${JSON.stringify(VARIANTS)};`,
    `const CLEAR_DATA = ${JSON.stringify({ keywords, examples }).replace(/</g, '\\u003c')};`,
    read(here, 'src', 'app.js'),
].join('\n');

const html = read(here, 'src', 'index.html')
    .replace('/*__CSS__*/', () => css)
    .replace('/*__JS__*/', () => js)
    .replace(/__KEYWORD_COUNT__/g, String(keywords.length))
    .replace(/__EXAMPLE_COUNT__/g, String(examples.length));

writeFileSync(join(here, 'index.html'), html);

// The stylesheet every compiled app embeds: the vocabulary plus the classes the runtime itself uses.
const appInput = join(here, 'src', '.app.build.css');
writeFileSync(appInput, `@import "tailwindcss" source(none);\n@source "../../compiler/runtime/runtime.rs";\n@source "../../compiler/src/gen.rs";\n${safelist}\n`);
execFileSync(join(here, 'node_modules', '.bin', 'tailwindcss'), ['-i', appInput, '-o', join(repo, 'compiler', 'assets', 'app.css'), '--minify'], { stdio: 'inherit' });
console.log(`Built index.html: ${(html.length / 1024).toFixed(0)} KB, ${keywords.length} keywords, ${examples.length} examples`);
