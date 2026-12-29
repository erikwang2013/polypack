// Shared desktop-side contract tests: fixtures, error-codes, ui-strings, protocol doc.
// Run: node --test tools/test/*.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SHARED = path.join(ROOT, 'apps', 'shared');
const FIXTURES = path.join(SHARED, 'fixtures');
const CODE_RE = /^polypack::E_[A-Z]+_\d{4}$/;
const CODE_SCAN_RE = /polypack::E_[A-Z]+_\d{4}/g;
const HEX64_RE = /^[0-9a-f]{64}$/;
const FIXTURE_NAMES = ['success', 'cached', 'warning', 'skip', 'failed', 'cancelled'];
const COMMAND_FIXTURE_NAMES = ['init', 'config_validate'];

const isString = (value) => typeof value === 'string';
const isStringArray = (value) => Array.isArray(value) && value.every(isString);
const isCount = (value) => Number.isInteger(value) && value >= 0;

const BUILD_EVENT_FIELDS = {
  planned: { required: { targets: isStringArray, excluded: isStringArray } },
  probed: { required: { found: isStringArray, missing: isStringArray } },
  compiled: { required: { crate_name: isString, triple: isString } },
  ui_bundled: { required: { adapter: isString } },
  signed: { required: { profile: isString }, optional: { target: isString } },
  packaged: {
    required: { format: isString, bytes: isCount },
    optional: { target: isString, path: isString },
  },
  budgeted: {
    required: {
      target: isString,
      format: isString,
      bytes: isCount,
      limit: isCount,
      policy: (v) => v === 'warn' || v === 'fail',
    },
    optional: { code: (v) => isString(v) && v === 'polypack::E_BUDGET_0001' },
  },
  verified: {
    required: { checker: isString, ok: (v) => typeof v === 'boolean' },
    optional: { target: isString },
  },
  published: { required: { channel: isString, submission: isString } },
  failed: {
    required: { stage: isString, code: (v) => isString(v) && CODE_RE.test(v) },
    optional: { hint: isString, message: isString, target: isString },
  },
  plugin_granted: {
    required: {
      plugin: isString,
      fs_read: isStringArray,
      fs_write: isStringArray,
      net: isStringArray,
    },
  },
  cached: {
    required: { key: (v) => isString(v) && HEX64_RE.test(v), hit: (v) => typeof v === 'boolean' },
    optional: {
      target: isString,
      branch: (v) => v === 'compile' || v === 'bundle' || v === 'bridge',
    },
  },
  skipped: {
    required: { stage: isString, target: isString, reason: isString },
  },
  warning: { required: { stage: isString, message: isString } },
};

function readFixture(name) {
  const raw = fs.readFileSync(path.join(FIXTURES, `${name}.jsonl`), 'utf8');
  const lines = raw.split('\n').filter((line) => line.length > 0);
  return lines.map((line, index) => {
    let event;
    assert.doesNotThrow(() => {
      event = JSON.parse(line);
    }, `${name}.jsonl:${index + 1} is not valid JSON`);
    assert.equal(typeof event, 'object', `${name}.jsonl:${index + 1} must be a JSON object`);
    assert.notEqual(event, null);
    return event;
  });
}

function validateBuildEvent(event, where) {
  const spec = BUILD_EVENT_FIELDS[event.event];
  assert.ok(spec, `${where}: unknown BuildEvent event "${event.event}"`);
  for (const [field, check] of Object.entries(spec.required)) {
    assert.ok(field in event, `${where}: missing field ${field}`);
    assert.ok(check(event[field]), `${where}: bad field ${field}=${JSON.stringify(event[field])}`);
  }
  for (const [field, check] of Object.entries(spec.optional ?? {})) {
    if (field in event) {
      assert.ok(check(event[field]), `${where}: bad optional field ${field}`);
    }
  }
  const allowed = new Set([...Object.keys(spec.required), ...Object.keys(spec.optional ?? {})]);
  for (const field of Object.keys(event)) {
    assert.ok(field === 'event' || allowed.has(field), `${where}: unexpected field ${field}`);
  }
}

function walk(dir, predicate) {
  const files = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) files.push(...walk(full, predicate));
    else if (predicate(full)) files.push(full);
  }
  return files;
}

test('all six fixtures exist and every line is a valid BuildEvent', () => {
  for (const name of FIXTURE_NAMES) {
    const file = path.join(FIXTURES, `${name}.jsonl`);
    assert.ok(fs.existsSync(file), `missing fixture ${file}`);
    const events = readFixture(name);
    assert.ok(events.length > 0, `${name}.jsonl is empty`);
    events.forEach((event, index) => {
      assert.ok(isString(event.event), `${name}.jsonl:${index + 1} event must be a string`);
      validateBuildEvent(event, `${name}.jsonl:${index + 1}`);
    });
    if (name !== 'skip') {
      assert.equal(new Set(events.map((e) => e.event)).has('skipped'), false, `${name}.jsonl: skipped event only appears in skip fixture`);
    }
    assert.equal(new Set(events.map((e) => e.event)).has('cancelled'), false, `${name}.jsonl: no cancelled event exists`);
  }
});

test('success fixture: clean pipeline with planned stage markers', () => {
  const events = readFixture('success');
  const names = events.map((e) => e.event);
  for (const required of ['plugin_granted', 'planned', 'probed', 'cached', 'compiled', 'ui_bundled', 'packaged', 'budgeted', 'verified']) {
    assert.ok(names.includes(required), `success.jsonl missing ${required}`);
  }
  assert.equal(names.includes('failed'), false);
  assert.equal(names.includes('warning'), false);
  // no code = within budget
  const budget = events.find((e) => e.event === 'budgeted');
  assert.equal('code' in budget, false, 'success budgeted must be within budget');
  assert.ok(budget.bytes <= budget.limit);
  // plugin_granted precedes planned; budgeted follows the packaged it judges (before verified)
  assert.ok(names.indexOf('plugin_granted') < names.indexOf('planned'));
  assert.equal(names.indexOf('budgeted'), names.indexOf('packaged') + 1);
  assert.ok(names.indexOf('budgeted') < names.indexOf('verified'));
  assert.ok(events.filter((e) => e.event === 'verified').every((e) => e.ok === true));
  assert.ok(events.filter((e) => e.event === 'verified').every((e) => e.target === 'linux'));
  assert.deepEqual(
    events.filter((e) => e.event === 'cached').map((e) => e.branch),
    ['compile', 'bundle'],
    'cached events carry explicit branch and target',
  );
  assert.ok(events.filter((e) => e.event === 'cached').every((e) => e.target === 'linux'));
});

test('cached fixture: cache hits still emit compiled and ui_bundled', () => {
  const events = readFixture('cached');
  const names = events.map((e) => e.event);
  const hits = events.filter((e) => e.event === 'cached');
  assert.equal(hits.length, 2);
  assert.ok(hits.every((e) => e.hit === true), 'cached.jsonl must be all cache hits');
  assert.ok(names.includes('compiled'), 'cache hit still emits compiled');
  assert.ok(names.includes('ui_bundled'), 'cache hit still emits ui_bundled');
  assert.ok(names.includes('verified'));
  assert.equal(names.includes('failed'), false);
  assert.equal(names.includes('warning'), false);
});

test('warning fixture: warnings, excluded target, over-budget warn policy, exit-0 success', () => {
  const events = readFixture('warning');
  const names = events.map((e) => e.event);
  const warnings = events.filter((e) => e.event === 'warning');
  assert.ok(warnings.length >= 3, 'warning.jsonl should carry several warnings');
  assert.ok(new Set(warnings.map((w) => w.stage)).size >= 3, 'warnings should cover several stages');
  assert.ok(events.some((e) => (e.event === 'planned' && e.excluded.length > 0)));
  const budget = events.find((e) => e.event === 'budgeted');
  assert.equal(budget.policy, 'warn');
  assert.equal(budget.code, 'polypack::E_BUDGET_0001');
  assert.ok(budget.bytes > budget.limit);
  assert.ok(names.includes('verified'));
  assert.equal(names.includes('failed'), false, 'warn policy does not fail the build');
});

test('skip fixture: skipped target is modeled with a package warning plus structured skipped event, not failed', () => {
  const events = readFixture('skip');
  const planned = events.find((e) => e.event === 'planned');
  assert.deepEqual(planned.targets, ['linux', 'android']);
  const skipWarnings = events.filter(
    (e) => e.event === 'warning' && e.stage === 'package' && e.message.startsWith('目标 android 未打包：'),
  );
  assert.equal(skipWarnings.length, 1, 'android skip must be named in a package warning');
  const skipped = events.filter((e) => e.event === 'skipped');
  assert.equal(skipped.length, 1, 'structured skipped event accompanies the warning');
  assert.equal(skipped[0].stage, 'package');
  assert.equal(skipped[0].target, 'android');
  assert.ok(isString(skipped[0].reason) && skipped[0].reason.length > 0 && !skipped[0].reason.startsWith('目标 '));
  assert.ok(
    events.indexOf(skipWarnings[0]) < events.indexOf(skipped[0]),
    'legacy warning precedes structured skipped event',
  );
  assert.equal(events.some((e) => e.event === 'failed'), false);
  assert.ok(events.some((e) => e.event === 'packaged'), 'linux still packages');
  assert.ok(events.some((e) => e.event === 'verified'));
  // No packaged/signed/verified event can be attributed to android.
});

test('failed fixture: ends on failed with a registered stable error code', () => {
  const events = readFixture('failed');
  const last = events[events.length - 1];
  assert.equal(last.event, 'failed');
  assert.equal(last.stage, 'compile');
  assert.ok(CODE_RE.test(last.code));
  assert.ok(isString(last.message) && last.message.length > 0, 'failed event carries diagnostic message');
  assert.equal(last.target, 'linux');
  assert.equal(events.filter((e) => e.event === 'failed').length, 1);
  assert.equal(events.some((e) => e.event === 'verified' || e.event === 'packaged'), false);
  const codes = JSON.parse(fs.readFileSync(path.join(SHARED, 'error-codes.json'), 'utf8'));
  assert.ok(last.code in codes.codes, `failed code ${last.code} must exist in error-codes.json`);
});

test('cancelled fixture: truncated stream with no terminal event', () => {
  const events = readFixture('cancelled');
  const names = events.map((e) => e.event);
  assert.deepEqual(names, ['planned', 'probed', 'cached']);
  assert.equal(names.includes('failed'), false);
  assert.equal(names.includes('compiled'), false);
  assert.equal(names.includes('verified'), false);
  assert.equal(events.at(-1).event, 'cached');
});

test('init fixture: command-level init event carries package identity', () => {
  const events = readFixture('init');
  assert.equal(events.length, 1, 'init.jsonl holds one event');
  const [event] = events;
  assert.equal(event.event, 'init');
  assert.ok(['app', 'watchos'].includes(event.target), `init target app|watchos: ${event.target}`);
  assert.ok(isString(event.root) && event.root.length > 0, 'init root must be a non-empty string');
  assert.equal(typeof event.package, 'object', 'init package must be an object');
  assert.notEqual(event.package, null);
  assert.ok(isString(event.package.name) && event.package.name.length > 0, 'init package.name');
  assert.ok(isString(event.package.version) && event.package.version.length > 0, 'init package.version');
  assert.ok(isStringArray(event.files) && event.files.length > 0, 'init files must be string[]');
  assert.ok(event.files.includes('polypack.toml'), 'init files must include polypack.toml');
  const allowed = new Set(['event', 'target', 'root', 'package', 'files']);
  for (const field of Object.keys(event)) {
    assert.ok(allowed.has(field), `init.jsonl: unexpected field ${field}`);
  }
});

function validateConfigValidateEvent(event, where, codes) {
  assert.equal(event.event, 'config_validate', `${where}: event must be config_validate`);
  assert.equal(typeof event.valid, 'boolean', `${where}: valid must be boolean`);
  assert.ok(isString(event.config) && event.config.length > 0, `${where}: config must be a string`);
  assert.equal(typeof event.package, 'object', `${where}: package must be an object`);
  assert.notEqual(event.package, null);
  assert.ok(isString(event.package.name), `${where}: package.name must be a string`);
  assert.ok(isString(event.package.version), `${where}: package.version must be a string`);
  assert.ok(Array.isArray(event.targets), `${where}: targets must be an array`);
  for (const [index, target] of event.targets.entries()) {
    assert.ok(isString(target.id), `${where}: targets[${index}].id must be a string`);
    assert.equal(typeof target.reachable, 'boolean', `${where}: targets[${index}].reachable must be boolean`);
    if ('reason' in target) assert.ok(isString(target.reason), `${where}: targets[${index}].reason must be a string`);
  }
  assert.ok(Array.isArray(event.errors), `${where}: errors must be an array`);
  for (const [index, error] of event.errors.entries()) {
    assert.ok(isString(error.code) && CODE_RE.test(error.code), `${where}: errors[${index}].code malformed`);
    assert.ok(isString(error.message) && error.message.length > 0, `${where}: errors[${index}].message`);
    if ('hint' in error) assert.ok(isString(error.hint), `${where}: errors[${index}].hint must be a string`);
    assert.ok(error.code in codes.codes, `${where}: errors[${index}].code ${error.code} not in error-codes.json`);
  }
  if (event.valid) assert.equal(event.errors.length, 0, `${where}: valid event must have empty errors`);
  if ('workspace' in event) {
    assert.equal(typeof event.workspace, 'object', `${where}: workspace must be an object`);
    assert.notEqual(event.workspace, null);
    assert.ok(Array.isArray(event.workspace.members), `${where}: workspace.members must be an array`);
    for (const [index, member] of event.workspace.members.entries()) {
      assert.ok(isString(member.id) && member.id.length > 0, `${where}: workspace.members[${index}].id`);
      assert.ok(isString(member.path) && member.path.length > 0, `${where}: workspace.members[${index}].path`);
    }
  }
  const allowed = new Set(['event', 'valid', 'config', 'package', 'targets', 'errors', 'workspace']);
  for (const field of Object.keys(event)) {
    assert.ok(allowed.has(field), `${where}: unexpected field ${field}`);
  }
}

test('config_validate fixture: valid report and workspace error report shapes', () => {
  const events = readFixture('config_validate');
  assert.equal(events.length, 2, 'config_validate.jsonl holds valid + workspace error samples');
  const codes = JSON.parse(fs.readFileSync(path.join(SHARED, 'error-codes.json'), 'utf8'));
  events.forEach((event, index) => {
    validateConfigValidateEvent(event, `config_validate.jsonl:${index + 1}`, codes);
  });
  assert.deepEqual(events.map((e) => e.valid), [true, false]);
  assert.ok(events[0].package.name.length > 0 && events[0].package.version.length > 0);
  assert.ok(events[0].targets.length > 0);
  assert.ok(events[1].errors.length > 0 && events[1].errors[0].code === 'polypack::E_WS_0002');
  assert.deepEqual(events[1].workspace.members, []);
});

test('error-codes.json covers every stable error code referenced in crates/**/*.rs', () => {
  const doc = JSON.parse(fs.readFileSync(path.join(SHARED, 'error-codes.json'), 'utf8'));
  assert.equal(doc.schema, 1);
  assert.ok(Array.isArray(doc.action_vocabulary) && doc.action_vocabulary.length > 0);
  const vocabulary = new Set(doc.action_vocabulary);

  const found = new Set();
  const rsFiles = walk(path.join(ROOT, 'crates'), (file) => file.endsWith('.rs'));
  assert.ok(rsFiles.length > 0, 'no Rust sources found under crates/');
  for (const file of rsFiles) {
    const text = fs.readFileSync(file, 'utf8');
    for (const match of text.matchAll(CODE_SCAN_RE)) found.add(match[0]);
  }
  assert.ok(found.size >= 80, `expected the full code table, found only ${found.size}`);

  const listed = Object.keys(doc.codes);
  const missing = [...found].filter((code) => !(code in doc.codes));
  assert.deepEqual(missing, [], `codes referenced in crates/ but missing from error-codes.json: ${missing.join(', ')}`);

  for (const [code, entry] of Object.entries(doc.codes)) {
    assert.ok(CODE_RE.test(code), `malformed code key ${code}`);
    assert.ok(isString(entry.zh) && entry.zh.trim().length > 0, `${code}: empty zh`);
    assert.ok(isString(entry.en) && entry.en.trim().length > 0, `${code}: empty en`);
    assert.ok(vocabulary.has(entry.action), `${code}: action "${entry.action}" not in action_vocabulary`);
  }

  const derivedPrefixes = new Set([...found].map((code) => code.match(/^polypack::(E_[A-Z]+)_\d{4}$/)[1]));
  const prefixKeys = Object.keys(doc.prefixes);
  assert.deepEqual([...derivedPrefixes].sort(), prefixKeys.sort(), 'prefixes must match the prefixes used by codes');
  for (const prefix of prefixKeys) {
    const entry = doc.prefixes[prefix];
    assert.ok(isString(entry.zh) && entry.zh.trim().length > 0, `prefix ${prefix}: empty zh`);
    assert.ok(isString(entry.en) && entry.en.trim().length > 0, `prefix ${prefix}: empty en`);
    assert.ok(vocabulary.has(entry.action), `prefix ${prefix}: action "${entry.action}" not in action_vocabulary`);
  }
});

test('ui-strings.json: complete zh/en coverage, key shape and groups', () => {
  const doc = JSON.parse(fs.readFileSync(path.join(SHARED, 'ui-strings.json'), 'utf8'));
  assert.equal(doc.schema, 1);
  assert.equal(typeof doc.strings, 'object');
  assert.notEqual(doc.strings, null);
  const keys = Object.keys(doc.strings);
  assert.ok(keys.length >= 150 && keys.length <= 450, `expected 150-450 keys, got ${keys.length}`);
  const keyRe = /^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$/;
  for (const key of keys) {
    assert.ok(keyRe.test(key), `bad key format: ${key}`);
    const entry = doc.strings[key];
    for (const locale of ['zh', 'en']) {
      assert.ok(isString(entry[locale]) && entry[locale].trim().length > 0, `${key}: missing/empty ${locale}`);
      assert.equal(/\b(TBD|TODO|FIXME)\b|待定/i.test(entry[locale]), false, `${key}: placeholder text in ${locale}`);
    }
    const placeholders = (text) => [...text.matchAll(/\{[a-zA-Z_][a-zA-Z0-9_]*\}/g)].map((m) => m[0]).sort();
    assert.deepEqual(placeholders(entry.zh), placeholders(entry.en), `${key}: placeholder mismatch zh/en`);
  }
  const groups = new Set(keys.map((key) => key.split('.')[0]));
  const requiredGroups = [
    'nav', 'common', 'onboarding', 'build', 'verify', 'signing', 'publish', 'release',
    'deploy', 'plugins', 'targets', 'farm', 'toolbox', 'history', 'settings', 'error', 'state', 'terms', 'help', 'notification',
  ];
  for (const group of requiredGroups) {
    assert.ok(groups.has(group), `ui-strings.json missing group ${group}`);
  }
  for (const key of ['nav.home', 'build.start_button', 'error.technical_details', 'error.copy_diagnostic', 'state.skipped', 'state.cancelled', 'terms.dry_run']) {
    assert.ok(key in doc.strings, `ui-strings.json missing key ${key}`);
  }
});

test('sidecar-protocol.md exists and documents every fixture, event and contract file', () => {
  const doc = fs.readFileSync(path.join(SHARED, 'sidecar-protocol.md'), 'utf8');
  assert.ok(doc.length > 2000, 'protocol doc looks empty');
  for (const name of [...FIXTURE_NAMES, ...COMMAND_FIXTURE_NAMES]) {
    assert.ok(doc.includes(`${name}.jsonl`), `protocol doc missing fixture ${name}.jsonl`);
  }
  for (const event of Object.keys(BUILD_EVENT_FIELDS)) {
    assert.ok(doc.includes(event), `protocol doc missing event ${event}`);
  }
  for (const name of ['error-codes.json', 'ui-strings.json', 'gen-ui-strings.mjs', 'config_validate', '--json', 'failed']) {
    assert.ok(doc.includes(name), `protocol doc missing reference to ${name}`);
  }
  const ui = JSON.parse(fs.readFileSync(path.join(SHARED, 'ui-strings.json'), 'utf8'));
  const keyCount = Object.keys(ui.strings).length;
  assert.ok(doc.includes(`${keyCount} 个键`), `protocol doc key count must match ui-strings.json (${keyCount})`);
});
