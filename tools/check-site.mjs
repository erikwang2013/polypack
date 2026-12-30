#!/usr/bin/env node
/**
 * check-site.mjs — static site gate for site/.
 *
 * Checks local asset references, bilingual data pairs, required SEO/OG files,
 * local vendor scripts (three.js), and JS syntax. Read-only; exit 1 on drift.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SITE = path.join(ROOT, 'site');
const PAGES = ['index.html', 'downloads/index.html'];

let failed = 0;
const ok = (message) => console.log(`ok   ${message}`);
const bad = (message) => { failed += 1; console.error(`ERROR ${message}`); };
const read = (rel) => fs.readFileSync(path.join(SITE, rel), 'utf8');

const pages = PAGES.map((rel) => ({ rel, html: read(rel) }));
const html = pages[0].html;

// 1) Local references exist in every HTML page.
for (const page of pages) {
  const refs = new Set([...page.html.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1]));
  for (const ref of refs) {
    if (/^(https?:|#|mailto:|data:|\/\/)/.test(ref)) continue;
    const clean = ref.split(/[?#]/)[0];
    const target = path.resolve(path.dirname(path.join(SITE, page.rel)), clean);
    if (!fs.existsSync(target)) bad(`${page.rel} references missing local asset: ${ref}`);
  }
}
ok(`${pages.length} HTML pages resolve local assets`);

// 2) Bilingual attributes are paired on every page.
const count = (text, attr) => [...text.matchAll(new RegExp(`${attr}="([^"]*)"`, 'g'))].length;
const zh = pages.reduce((n, page) => n + count(page.html, 'data-zh'), 0);
const en = pages.reduce((n, page) => n + count(page.html, 'data-en'), 0);
const zhHtml = pages.reduce((n, page) => n + count(page.html, 'data-zh-html'), 0);
const enHtml = pages.reduce((n, page) => n + count(page.html, 'data-en-html'), 0);
if (zh !== en) bad(`data-zh (${zh}) and data-en (${en}) counts differ`);
if (zhHtml !== enHtml) bad(`data-zh-html (${zhHtml}) and data-en-html (${enHtml}) counts differ`);
if (zh + zhHtml === 0) bad('no bilingual text attributes found');
else ok(`bilingual attributes paired (${zh + zhHtml} entries)`);

// 3) Required SEO / PWA-ish files and metadata.
for (const file of ['robots.txt', 'sitemap.xml', 'manifest.webmanifest', 'llms.txt', 'downloads/index.html', 'assets/og/cover.png', 'vendor/three.min.js', 'vendor/three.LICENSE']) {
  if (!fs.existsSync(path.join(SITE, file))) bad(`missing ${file}`);
}
for (const needle of ['<link rel="canonical"', 'application/ld+json', 'og:image', 'hreflang="en"']) {
  if (!html.includes(needle)) bad(`missing SEO marker: ${needle}`);
}
if (!read('js/site.js').includes('perf-output')) bad('missing perf marker: perf-output');
if (!read('downloads/index.html').includes('canonical')) bad('downloads page missing canonical');
if (!read('downloads/index.html').includes('pan.baidu.com/s/1Jgi5Z-sgoAIkHqGbSekePw?pwd=3128')) bad('downloads page missing Baidu mirror');
for (const page of pages) {
  if (!page.html.includes('hreflang="x-default"')) bad(`${page.rel}: missing x-default hreflang`);
  if (!page.html.includes('max-image-preview:large')) bad(`${page.rel}: missing max-image-preview robots directive`);
}
if (!read('sitemap.xml').includes('hreflang="x-default"')) bad('sitemap.xml missing x-default hreflang');
if (read('llms.txt').trim().length < 100 || !read('llms.txt').includes('https://package.erik.xyz/polypack/')) bad('llms.txt missing or malformed');
ok('SEO, sitemap, OG and perf markers present');

// 4) No remote runtime assets.
const remoteScripts = pages.flatMap((page) => [...page.html.matchAll(/<script[^>]+src="([^"]+)"/g)].map((m) => m[1]).filter((u) => /^https?:/.test(u)));
const remoteCss = pages.flatMap((page) => [...page.html.matchAll(/<link[^>]+href="(https?:[^"]+\.css[^"]*)"/g)].map((m) => m[1]));
if (remoteScripts.length || remoteCss.length) bad(`remote runtime assets found: ${[...remoteScripts, ...remoteCss].join(', ')}`);
else ok('no remote runtime assets (three.js is vendored)');

// 5) JS syntax.
for (const file of ['js/site.js', 'js/downloads.js', 'js/three-worker.js']) {
  const result = spawnSync(process.execPath, ['--check', path.join(SITE, file)], { encoding: 'utf8' });
  if (result.status !== 0) bad(`${file}: ${result.stderr.trim() || 'syntax error'}`);
}
ok('site JavaScript parses');

// 5b) Interaction / accessibility regression markers.
const siteJs = read('js/site.js');
const downloadsJs = read('js/downloads.js');
const BUSUANZI_SRC = 'https://busuanzi.ibruce.info/busuanzi/2.3/busuanzi.pure.mini.js';
if (html.match(/data-busuanzi-src="([^"]+)"/)?.[1] !== BUSUANZI_SRC) {
  bad('busuanzi stats host missing or changed');
}
if (/busuanzi/i.test(read('downloads/index.html') + downloadsJs)) {
  bad('busuanzi must stay on the home page only');
}
if (!siteJs.includes('statsHost.dataset.busuanziSrc')) {
  bad('site.js missing lazy busuanzi loader');
}
if (/https?:\/\//.test(siteJs) || /https?:\/\//.test(downloadsJs)) {
  bad('site JavaScript must not reference remote runtime assets');
}
const tabs = [...html.matchAll(/<button class="tab"[^>]*>/g)].map((m) => m[0]);
if (!tabs.length) bad('no installation tabs found');
if (tabs.some((tag) => !/tabindex="(?:0|-1)"/.test(tag))) bad('every install tab must declare tabindex');
if ((html.match(/role="tab"[^>]*tabindex="0"/g) || []).length !== 1) bad('exactly one tab must be in the tab order');
for (const needle of ['ArrowRight', 'modalFocusables', 'copyLabel']) {
  if (!siteJs.includes(needle)) bad(`site.js missing interaction logic: ${needle}`);
}
for (const page of pages) {
  if (!/id="navToggle"[^>]+data-zh-aria=/.test(page.html)) bad(`${page.rel}: nav toggle missing bilingual aria-label`);
  if (!/id="copyStatus"[^>]+aria-live="polite"/.test(page.html)) bad(`${page.rel}: copy status live region missing`);
  if (/<button class="copy"[^>]*>Copy<\/button>/.test(page.html)) bad(`${page.rel}: copy buttons must start in Chinese`);
}
if (!downloadsJs.includes('copyFailed')) bad('downloads.js missing copy failure feedback');
ok('interaction and accessibility markers present');

// 6) Donation QR images are real local PNGs provided by the maintainer.
for (const file of ['assets/img/weixinpay.png', 'assets/img/alipay.png']) {
  const full = path.join(SITE, file);
  if (!fs.existsSync(full)) bad(`missing donation QR ${file}`);
  else if (fs.statSync(full).size < 10_000) bad(`${file} looks like a placeholder (too small)`);
}
ok('donation QR images present');

// 7) Downloads are served from site/downloads/, never from the release page.
const DOWNLOADS = [
  'polypack_2.1.0_amd64.deb',
  'polypack-2.1.0-x86_64.AppImage',
  'polypack-2.1.0-x86_64.msi',
  'polypack-2.1.0-aarch64.pkg',
  'polypack-x86_64-unknown-linux-gnu.tar.gz',
  'polypack-aarch64-apple-darwin.tar.gz',
  'polypack-x86_64-pc-windows-msvc.zip',
  'SHA256SUMS.txt',
];
const pkgVersion = fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)?.[1];
if (!pkgVersion) bad('cannot read workspace version from Cargo.toml');
else {
  if (!read('downloads/index.html').includes(`v${pkgVersion}`)) bad(`downloads page version does not match Cargo.toml v${pkgVersion}`);
  for (const file of DOWNLOADS) {
    if (/(?:\.deb|\.AppImage|\.msi|\.pkg)$/.test(file) && !downloadsJs.includes(file)) bad(`downloads.js missing ${file}`);
  }
}
for (const file of DOWNLOADS) {
  const full = path.join(SITE, 'downloads', file);
  if (!fs.existsSync(full)) bad(`missing download file: downloads/${file}`);
  else if (fs.statSync(full).size < (file === 'SHA256SUMS.txt' ? 100 : 1_000_000)) bad(`downloads/${file} looks truncated`);
}
const externalDownloads = pages.filter((page) => /releases\/(download|tag)/.test(page.html)).map((page) => page.rel);
if (externalDownloads.length) bad(`external release download links in: ${externalDownloads.join(', ')}`);
else ok('all downloads are local to site/downloads/');

// 8) The canonical social preview lives in docs/assets/og; site/ holds the deployed copy.
const OG_FILES = ['cover.svg', 'cover.png', 'pax.png'];
for (const file of OG_FILES) {
  const canonical = path.join(ROOT, 'docs', 'assets', 'og', file);
  const deployed = path.join(SITE, 'assets', 'og', file);
  if (!fs.existsSync(canonical)) bad(`missing canonical social preview: docs/assets/og/${file}`);
  else if (!fs.existsSync(deployed)) bad(`missing deployed social preview: assets/og/${file}`);
  else if (!fs.readFileSync(canonical).equals(fs.readFileSync(deployed))) {
    bad(`assets/og/${file} drifted from docs/assets/og/${file}; copy it over`);
  }
}
ok('social preview matches docs/assets/og (cover.svg/png + pax.png)');

// 9) Size budget for page assets; release binaries are excluded (downloaded, not painted).
const budget = 4 * 1024 * 1024;
const binary = /\.(?:deb|AppImage|msi|pkg|tar\.gz|zip)$/;
const size = (dir) => fs.readdirSync(dir, { withFileTypes: true }).reduce((sum, entry) => {
  if (entry.isFile() && binary.test(entry.name)) return sum;
  const p = path.join(dir, entry.name);
  return sum + (entry.isDirectory() ? size(p) : fs.statSync(p).size);
}, 0);
const bytes = size(SITE);
if (bytes > budget) bad(`site assets ${(bytes / 1048576).toFixed(2)} MiB exceed budget ${(budget / 1048576).toFixed(2)} MiB`);
else ok(`site assets ${(bytes / 1048576).toFixed(2)} MiB (budget ${(budget / 1048576).toFixed(2)} MiB)`);

if (failed) {
  console.error(`\n${failed} site check error(s)`);
  process.exit(1);
}
console.log('\nstatic site clean');
