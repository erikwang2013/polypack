// tools/gen-ui-strings.mjs tests: deterministic output, three resource formats, XML escaping, validation errors.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { escapeXml, generate, loadUiStrings, renderOutputs } from '../gen-ui-strings.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const GENERATOR = path.join(ROOT, 'tools', 'gen-ui-strings.mjs');
const SOURCE = path.join(ROOT, 'apps', 'shared', 'ui-strings.json');

const srcDoc = JSON.parse(fs.readFileSync(SOURCE, 'utf8'));
const sortedKeys = Object.keys(srcDoc.strings).sort();

const BASE = fs.mkdtempSync(path.join(os.tmpdir(), 'polypack-ui-strings-'));
after(() => fs.rmSync(BASE, { recursive: true, force: true }));

function runCli(outDir) {
  return spawnSync(process.execPath, [GENERATOR, outDir], { encoding: 'utf8' });
}

function unescapeXml(text) {
  return text.replace(/&(amp|lt|gt|quot|apos);/g, (_, name) => ({
    amp: '&', lt: '<', gt: '>', quot: '"', apos: "'",
  })[name]);
}

test('CLI generates all three files deterministically into separate dirs', () => {
  const outA = path.join(BASE, 'a');
  const outB = path.join(BASE, 'b');
  const runA = runCli(outA);
  const runB = runCli(outB);
  assert.equal(runA.status, 0, runA.stderr);
  assert.equal(runB.status, 0, runB.stderr);
  assert.equal(runA.stdout.trim().split('\n').length, 3, 'CLI should print the three written paths');
  const rels = ['macos/Localizable.xcstrings', 'windows/Strings.resw', 'linux/strings.json'];
  for (const rel of rels) {
    const fileA = path.join(outA, rel);
    const fileB = path.join(outB, rel);
    assert.ok(fs.existsSync(fileA), `missing ${rel}`);
    const bytesA = fs.readFileSync(fileA);
    const bytesB = fs.readFileSync(fileB);
    assert.ok(bytesA.equals(bytesB), `${rel} differs between two runs`);
    const text = bytesA.toString('utf8');
    assert.ok(text.endsWith('\n'), `${rel} must end with a newline`);
    assert.equal(text.endsWith('\n\n'), false, `${rel} must end with exactly one newline`);
  }
  // custom out dir with trailing path segments is created recursively
  assert.ok(fs.existsSync(path.join(outA, 'macos', 'Localizable.xcstrings')));
});

test('macOS Localizable.xcstrings is a valid String Catalog with en/zh for every key', () => {
  const out = path.join(BASE, 'xc');
  assert.equal(runCli(out).status, 0);
  const text = fs.readFileSync(path.join(out, 'macos', 'Localizable.xcstrings'), 'utf8');
  const doc = JSON.parse(text);
  assert.deepEqual(Object.keys(doc), ['sourceLanguage', 'strings', 'version']);
  assert.equal(doc.version, '1.0');
  assert.equal(doc.sourceLanguage, 'en');
  assert.deepEqual(Object.keys(doc.strings), sortedKeys);
  for (const key of sortedKeys) {
    const entry = doc.strings[key];
    assert.equal(entry.extractionState, 'manual', `${key}: extractionState`);
    for (const locale of ['en', 'zh']) {
      const unit = entry.localizations[locale].stringUnit;
      assert.equal(unit.state, 'translated', `${key}/${locale}: state`);
      assert.equal(unit.value, srcDoc.strings[key][locale], `${key}/${locale}: value`);
    }
  }
  assert.equal(doc.strings['nav.home'].localizations.en.stringUnit.value, 'Home');
  assert.equal(doc.strings['nav.home'].localizations.zh.stringUnit.value, '首页');
  assert.equal(doc.strings['build.start_button'].localizations.en.stringUnit.value, 'Build {count} targets');
  assert.ok(text.includes('\n  "strings": {'), 'expected 2-space indent');
});

test('Windows Strings.resw is well-formed XML with escaped values and sorted keys', () => {
  const out = path.join(BASE, 'win');
  assert.equal(runCli(out).status, 0);
  const text = fs.readFileSync(path.join(out, 'windows', 'Strings.resw'), 'utf8');
  assert.ok(text.startsWith('<?xml version="1.0" encoding="UTF-8"?>\n<root>\n'));
  assert.ok(text.endsWith('</root>\n'));
  const names = [...text.matchAll(/<data name="([^"]+)">/g)].map((m) => unescapeXml(m[1]));
  assert.deepEqual(names, sortedKeys);
  assert.equal((text.match(/<data name="/g) ?? []).length, sortedKeys.length);
  assert.equal((text.match(/<value>/g) ?? []).length, sortedKeys.length);
  const values = new Map(
    [...text.matchAll(/<data name="([^"]+)">\n    <value>([^<]*)<\/value>\n  <\/data>/g)].map((m) => [unescapeXml(m[1]), unescapeXml(m[2])]),
  );
  assert.equal(values.size, sortedKeys.length, 'every data element must match the expected shape');
  for (const key of sortedKeys) {
    assert.equal(values.get(key), srcDoc.strings[key].en, `${key}: resw value must be the English neutral value`);
  }
  assert.equal(values.get('nav.home'), 'Home');
  assert.equal(values.get('build.start_button'), 'Build {count} targets');
  // real values containing & must be escaped in the XML
  assert.ok(text.includes('<value>Verify &amp; SBOM</value>'), 'ampersand must be escaped');
  assert.ok(text.includes('\n  <data name="nav.home">\n'), 'expected 2-space indent');
});

test('Linux strings.json is flat {zh, en} with sorted keys and matches the source', () => {
  const out = path.join(BASE, 'lin');
  assert.equal(runCli(out).status, 0);
  const text = fs.readFileSync(path.join(out, 'linux', 'strings.json'), 'utf8');
  const doc = JSON.parse(text);
  assert.deepEqual(Object.keys(doc), ['zh', 'en']);
  assert.deepEqual(Object.keys(doc.zh), sortedKeys);
  assert.deepEqual(Object.keys(doc.en), sortedKeys);
  for (const key of sortedKeys) {
    assert.equal(doc.zh[key], srcDoc.strings[key].zh);
    assert.equal(doc.en[key], srcDoc.strings[key].en);
  }
  assert.equal(text, `${JSON.stringify(doc, null, 2)}\n`, 'must be 2-space indented JSON with trailing newline');
});

test('XML escaping: synthetic values with & < > " \' are escaped in resw and preserved verbatim elsewhere', () => {
  const entries = [{ key: 'test.escape', zh: '中文 & < > " \' 结束', en: 'A & B < C > D " E \' F' }];
  const outputs = renderOutputs(entries);
  const resw = outputs['windows/Strings.resw'];
  assert.ok(resw.includes('<data name="test.escape">'));
  assert.ok(resw.includes('<value>A &amp; B &lt; C &gt; D &quot; E &apos; F</value>'));
  assert.equal(resw.includes('A & B'), false);
  assert.equal(resw.includes('< C'), false);
  const xc = JSON.parse(outputs['macos/Localizable.xcstrings']);
  assert.equal(xc.strings['test.escape'].localizations.en.stringUnit.value, 'A & B < C > D " E \' F');
  assert.equal(xc.strings['test.escape'].localizations.zh.stringUnit.value, '中文 & < > " \' 结束');
  const lin = JSON.parse(outputs['linux/strings.json']);
  assert.equal(lin.en['test.escape'], 'A & B < C > D " E \' F');
  assert.equal(lin.zh['test.escape'], '中文 & < > " \' 结束');
  assert.equal(escapeXml('&<>"\''), '&amp;&lt;&gt;&quot;&apos;');
});

test('validation errors: missing/empty zh or en fails clearly and writes nothing', () => {
  const bad = path.join(BASE, 'bad.json');
  fs.writeFileSync(bad, JSON.stringify({
    schema: 1,
    strings: {
      'bad.key': { zh: '只有中文', en: '' },
      'other.key': { zh: '也缺英文' },
      'third.key': { en: 'Only English' },
    },
  }));
  const outBad = path.join(BASE, 'out-bad');
  assert.throws(
    () => generate(outBad, bad),
    (err) => {
      assert.match(err.message, /bad\.key.*en/);
      assert.match(err.message, /other\.key.*en/);
      assert.match(err.message, /third\.key.*zh/);
      return true;
    },
  );
  assert.equal(fs.existsSync(outBad), false, 'no partial output on validation failure');

  const missingSchema = path.join(BASE, 'schema.json');
  fs.writeFileSync(missingSchema, JSON.stringify({ strings: {} }));
  assert.throws(() => loadUiStrings(missingSchema), /schema/);

  const broken = path.join(BASE, 'broken.json');
  fs.writeFileSync(broken, '{not json');
  assert.throws(() => loadUiStrings(broken), /无法读取/);

  // the real source is clean
  assert.equal(loadUiStrings(SOURCE).length, sortedKeys.length);
});

test('CLI exits nonzero with usage/error on misuse', () => {
  const noArg = spawnSync(process.execPath, [GENERATOR], { encoding: 'utf8' });
  assert.equal(noArg.status, 2);
  assert.match(noArg.stderr, /用法/);

  const blocker = path.join(BASE, 'not-a-dir');
  fs.writeFileSync(blocker, 'x');
  const failed = runCli(path.join(blocker, 'out'));
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /生成失败/);
});
