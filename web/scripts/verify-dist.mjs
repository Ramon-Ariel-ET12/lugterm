// Validates the built Starlight site before deployment:
// - required entry points and assets exist
// - every internal root-relative link resolves under the configured base path
// - local assets referenced by HTML exist
// - Pagefind search output and 404 page are present
// - no unbased absolute links or accidental dev-server URLs leak into the artifact

import { readdir, readFile, stat } from 'node:fs/promises';
import { join, relative, resolve } from 'node:path';

const root = resolve(import.meta.dir, '..');
const dist = join(root, 'dist');
const base = (process.env.BASE_PATH ?? '/lugterm').replace(/\/$/, '') || '';
const errors = [];
let htmlFiles = 0;
let checkedLinks = 0;
let checkedAssets = 0;

async function exists(path) {
  try {
    await stat(path);
    return true;
  } catch {
    return false;
  }
}

async function walk(dir) {
  const entries = await readdir(dir, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) files.push(...(await walk(path)));
    else files.push(path);
  }
  return files;
}

function stripBase(path) {
  if (base && path === base) return '/';
  if (base && path.startsWith(`${base}/`)) return path.slice(base.length);
  return path;
}

async function resolvesToFile(pathname) {
  const clean = decodeURIComponent(pathname);
  const rel = stripBase(clean).replace(/^\/+/, '');
  const candidates = rel === '' || rel.endsWith('/')
    ? [join(dist, rel, 'index.html')]
    : [join(dist, rel), join(dist, rel, 'index.html'), join(dist, `${rel}.html`)];
  for (const candidate of candidates) {
    if (await exists(candidate)) return true;
  }
  return false;
}

if (!(await exists(dist))) {
  console.error('verify: dist/ does not exist; run `bun run build` first');
  process.exit(1);
}

for (const required of ['index.html', '404.html', 'pagefind/pagefind.js', 'favicon.svg', '_astro']) {
  if (!(await exists(join(dist, required)))) errors.push(`missing required output: ${required}`);
}

const files = await walk(dist);
const html = files.filter((file) => file.endsWith('.html'));

for (const file of html) {
  htmlFiles += 1;
  const text = await readFile(file, 'utf8');
  const rel = relative(dist, file);
  if (text.includes('localhost:') || text.includes('127.0.0.1:')) {
    errors.push(`${rel}: contains local development URL`);
  }
  const refs = [...text.matchAll(/(?:href|src)=["']([^"'#]+)(#[^"']*)?["']/g)].map((m) => m[1]);
  for (const raw of refs) {
    if (!raw || raw.startsWith('http://') || raw.startsWith('https://') || raw.startsWith('mailto:') || raw.startsWith('data:') || raw.startsWith('javascript:')) {
      continue;
    }
    if (raw.startsWith('/')) {
      if (base && raw !== base && !raw.startsWith(`${base}/`)) {
        errors.push(`${rel}: link escapes base path ${base}: ${raw}`);
        continue;
      }
      checkedLinks += 1;
      if (!(await resolvesToFile(raw))) {
        errors.push(`${rel}: broken internal link or asset: ${raw}`);
      }
      if (raw.startsWith('/_astro/') || raw.endsWith('.svg') || raw.endsWith('.css') || raw.endsWith('.js')) checkedAssets += 1;
    } else {
      // Relative links are resolved by the browser against the page URL.
      const pageDir = `${base}/${rel.replace(/index\.html$/, '').replace(/[^/]+$/, '')}`;
      // Fallback relative resolution is checked via URL semantics.
      const resolved = new URL(raw, `https://example.invalid/${pageDir}`).pathname;
      checkedLinks += 1;
      if (!(await resolvesToFile(resolved))) {
        errors.push(`${rel}: broken relative link: ${raw}`);
      }
    }
  }
  // Basic accessibility sanity for generated pages.
  if (!/<html[^>]*lang=/.test(text)) errors.push(`${rel}: missing <html lang>`);
}

if (htmlFiles < 15) errors.push(`expected at least 15 HTML pages, found ${htmlFiles}`);
if (!(await exists(join(dist, '404.html')))) errors.push('404.html missing');

const index = await readFile(join(dist, 'index.html'), 'utf8');
if (!index.includes(`href="${base}/`) && !index.includes(`href="${base}"`)) {
  errors.push('landing page does not link through the configured base path');
}

if (errors.length > 0) {
  console.error(`verify: ${errors.length} issue(s) found`);
  for (const error of errors.slice(0, 50)) console.error(`  - ${error}`);
  if (errors.length > 50) console.error(`  ... and ${errors.length - 50} more`);
  process.exit(1);
}

console.log(
  `verify: ${htmlFiles} pages, ${checkedLinks} internal links and ${checkedAssets} assets checked under base "${base || '/'}" — OK`,
);
