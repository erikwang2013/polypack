#!/usr/bin/env node
// 从 apps/shared/ui-strings.json 生成三端本地化资源（零依赖，确定性输出）。
// 用法：node tools/gen-ui-strings.mjs <out-dir>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const DEFAULT_SOURCE = path.resolve(HERE, '..', 'apps', 'shared', 'ui-strings.json');
const REQUIRED_LOCALES = ['zh', 'en'];

class UiStringsError extends Error {}

function fail(message) {
  throw new UiStringsError(message);
}

/** 读取并校验 ui-strings.json；返回按 key 排序的 [{ key, zh, en }]。 */
export function loadUiStrings(file = DEFAULT_SOURCE) {
  let doc;
  try {
    doc = JSON.parse(readFileSync(file, 'utf8'));
  } catch (err) {
    fail(`无法读取 UI 文案源文件 ${file}: ${err.message}`);
  }
  if (doc?.schema !== 1) fail(`UI 文案源文件 ${file} 的 schema 必须为 1`);
  if (typeof doc.strings !== 'object' || doc.strings === null || Array.isArray(doc.strings)) {
    fail(`UI 文案源文件 ${file} 缺少 strings 对象`);
  }
  const entries = [];
  const problems = [];
  for (const key of Object.keys(doc.strings).sort()) {
    const entry = doc.strings[key];
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) {
      problems.push(`${key}: 不是对象`);
      continue;
    }
    let ok = true;
    for (const locale of REQUIRED_LOCALES) {
      if (typeof entry[locale] !== 'string' || entry[locale].trim() === '') {
        problems.push(`${key}: 缺少非空的 ${locale}`);
        ok = false;
      }
    }
    if (ok) entries.push({ key, zh: entry.zh, en: entry.en });
  }
  if (problems.length > 0) {
    fail(`UI 文案校验失败（${problems.length} 处）:\n  ${problems.join('\n  ')}`);
  }
  return entries;
}

export function escapeXml(text) {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&apos;');
}

// shortcut: 单一 Strings.resw 落英文中性资源；按语言分目录（zh-CN/Strings.resw）留待 Windows 打包步骤，故只取 en
function renderResw(entries) {
  const lines = ['<?xml version="1.0" encoding="UTF-8"?>', '<root>'];
  for (const { key, en } of entries) {
    lines.push(`  <data name="${escapeXml(key)}">`);
    lines.push(`    <value>${escapeXml(en)}</value>`);
    lines.push('  </data>');
  }
  lines.push('</root>', '');
  return lines.join('\n');
}

function renderXcstrings(entries) {
  const strings = {};
  for (const { key, zh, en } of entries) {
    strings[key] = {
      extractionState: 'manual',
      localizations: {
        en: { stringUnit: { state: 'translated', value: en } },
        zh: { stringUnit: { state: 'translated', value: zh } },
      },
    };
  }
  return `${JSON.stringify({ sourceLanguage: 'en', strings, version: '1.0' }, null, 2)}\n`;
}

function renderLinux(entries) {
  const zh = {};
  const en = {};
  for (const { key, zh: zhValue, en: enValue } of entries) {
    zh[key] = zhValue;
    en[key] = enValue;
  }
  return `${JSON.stringify({ zh, en }, null, 2)}\n`;
}

/** 纯函数：entries → { 相对路径: 文件内容 }。 */
export function renderOutputs(entries) {
  return {
    'macos/Localizable.xcstrings': renderXcstrings(entries),
    'windows/Strings.resw': renderResw(entries),
    'linux/strings.json': renderLinux(entries),
  };
}

/** 生成全部三端资源到 outDir，返回写出的绝对路径列表。 */
export function generate(outDir, source = DEFAULT_SOURCE) {
  const entries = loadUiStrings(source);
  const outputs = renderOutputs(entries);
  const written = [];
  for (const [rel, text] of Object.entries(outputs)) {
    const target = path.join(outDir, rel);
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, text, 'utf8');
    written.push(target);
  }
  return written;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const outDir = process.argv[2];
  if (!outDir) {
    console.error('用法: node tools/gen-ui-strings.mjs <out-dir>');
    process.exit(2);
  }
  try {
    const written = generate(outDir);
    for (const file of written) console.log(file);
  } catch (err) {
    console.error(err instanceof UiStringsError ? err.message : `生成失败: ${err.message}`);
    process.exit(1);
  }
}
