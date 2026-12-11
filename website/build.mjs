// Builds website/index.html: one self-contained file, no external requests.
// Keywords and examples are read from the repo, so the site cannot drift from the spec.
import { readFileSync, writeFileSync, readdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..');
const read = (...p) => readFileSync(join(...p), 'utf8');
const { VOCAB, VARIANTS } = createRequire(import.meta.url)('./src/vocab.cjs');

// spec/keywords.md -> [{ name, about, code }]
const keywords = read(repo, 'spec', 'keywords.md').split(/^## /m).slice(1).map((part) => {
    const name = part.match(/^`(\w+)`/)[1];
    const about = part.split('\n').slice(1).join('\n').split('```')[0].trim();
    const code = part.match(/```clear\n([\s\S]*?)```/)[1].trimEnd();
    return { name, about, code };
});

// examples/*.clear -> [{ file, source }], interface examples first
const first = ['dashboard.clear', 'chat-workflow.clear', 'components.clear'];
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
    read(here, 'src', 'vocab.cjs'),
    `const CLEAR_DATA = ${JSON.stringify({ keywords, examples }).replace(/</g, '\\u003c')};`,
    read(here, 'src', 'app.js'),
].join('\n');

const html = read(here, 'src', 'index.html')
    .replace('/*__CSS__*/', () => css)
    .replace('/*__JS__*/', () => js)
    .replace(/__KEYWORD_COUNT__/g, String(keywords.length))
    .replace(/__EXAMPLE_COUNT__/g, String(examples.length));

writeFileSync(join(here, 'index.html'), html);
console.log(`Built index.html: ${(html.length / 1024).toFixed(0)} KB, ${keywords.length} keywords, ${examples.length} examples`);
