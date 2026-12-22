import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const FRONTEND_DIR = path.resolve(__dirname, '..');

function walkFiles(dir, ext) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === '_devkit' || entry.name === 'node_modules' || entry.name === 'target' || entry.name.startsWith('.')) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkFiles(full, ext));
    } else if (entry.isFile() && entry.name.endsWith(ext)) {
      out.push(full);
    }
  }
  return out.sort();
}

function findQmllint() {
  const candidates = [
    process.env.MIPO_QMLLINT,
    path.join(os.homedir(), 'Library/Caches/mipo-qt-sdk/macos-universal/6.10.2/macos/bin/qmllint'),
    path.join(os.homedir(), 'Library/Caches/mipo-qt-sdk/linux-x64/6.10.2/gcc_64/bin/qmllint'),
    '/opt/Qt/6.10.2/gcc_64/bin/qmllint',
    '/opt/homebrew/share/qt/libexec/qmllint',
    '/opt/homebrew/bin/qmllint',
    '/usr/bin/qmllint',
  ].filter(Boolean);
  for (const cand of candidates) {
    if (fs.existsSync(cand)) return cand;
  }
  const which = spawnSync(process.platform === 'win32' ? 'where' : 'which', ['qmllint'], { encoding: 'utf8' });
  if (which.status === 0 && which.stdout.trim()) {
    return which.stdout.trim().split(/\r?\n/)[0];
  }
  return null;
}

const ALL_QML_FILES = [
  ...walkFiles(path.join(FRONTEND_DIR, 'qml'), '.qml'),
  ...walkFiles(path.join(FRONTEND_DIR, 'runtime'), '.qml'),
  ...walkFiles(path.join(FRONTEND_DIR, 'apps'), '.qml'),
];

test('qmllint reports zero syntax/parse errors across all main, runtime, and sub-app QML files', () => {
  const qmllint = findQmllint();
  assert.ok(ALL_QML_FILES.length >= 100, `expected >=100 QML files, found ${ALL_QML_FILES.length}`);
  if (!qmllint) {
    // Only skip if running on a host without qmllint installed
    return;
  }
  const res = spawnSync(qmllint, ['--bare', '-I', path.join(FRONTEND_DIR, 'qml'), ...ALL_QML_FILES], {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  });
  const lines = `${res.stdout || ''}\n${res.stderr || ''}`.split(/\r?\n/);
  const errors = lines.filter((line) => /\bError:/i.test(line) && !/engineError/i.test(line));
  assert.deepEqual(errors, [], `qmllint found syntax errors:\n${errors.slice(0, 20).join('\n')}`);
});

test('all themeManager.colors.* tokens referenced in QML exist in theme.cpp', () => {
  const themeSrc = fs.readFileSync(path.join(FRONTEND_DIR, 'app/theme.cpp'), 'utf8');
  const validTokens = new Set();
  for (const m of themeSrc.matchAll(/\{"([A-Za-z0-9_]+)",\s*"#[0-9a-fA-F]{6,8}"\}/g)) {
    validTokens.add(m[1]);
  }
  assert.ok(validTokens.size >= 40, `expected >=40 color tokens in theme.cpp, got ${validTokens.size}`);

  const invalid = [];
  for (const fp of ALL_QML_FILES) {
    const src = fs.readFileSync(fp, 'utf8');
    const rel = path.relative(FRONTEND_DIR, fp);
    for (const m of src.matchAll(/\bthemeManager\.colors\.([A-Za-z0-9_]+)/g)) {
      if (!validTokens.has(m[1])) {
        invalid.push(`${rel}: themeManager.colors.${m[1]}`);
      }
    }
  }
  assert.deepEqual(invalid, [], `undefined themeManager.colors tokens:\n${invalid.join('\n')}`);
});

test('all static icon names referenced in main QML exist on disk and are registered in CMakeLists.txt', () => {
  const iconsDir = path.join(FRONTEND_DIR, 'qml/assets/icons');
  const diskIcons = new Set([
    'mark', // special-cased in Icon.qml -> mipo-mark-inverse.svg
    ...fs.readdirSync(iconsDir)
      .filter((f) => f.endsWith('.svg'))
      .map((f) => f.slice(0, -4)),
  ]);
  const cmakeSrc = fs.readFileSync(path.join(FRONTEND_DIR, 'CMakeLists.txt'), 'utf8');
  const registeredIcons = new Set(['mark']);
  for (const m of cmakeSrc.matchAll(/qml\/assets\/icons\/([A-Za-z0-9_-]+)\.svg/g)) {
    registeredIcons.add(m[1]);
  }

  const missingOnDisk = [];
  const missingInCmake = [];
  const mainQmlFiles = walkFiles(path.join(FRONTEND_DIR, 'qml'), '.qml');
  for (const fp of mainQmlFiles) {
    const src = fs.readFileSync(fp, 'utf8');
    const rel = path.relative(FRONTEND_DIR, fp);
    // Match `Icon { ... name: "foo" }` or `iconName: "foo"`
    for (const m of src.matchAll(/\biconName\s*:\s*"([a-z0-9_-]+)"/g)) {
      const name = m[1];
      if (!diskIcons.has(name)) missingOnDisk.push(`${rel}: iconName "${name}"`);
      if (!registeredIcons.has(name)) missingInCmake.push(`${rel}: iconName "${name}" not in CMakeLists.txt`);
    }
    for (const m of src.matchAll(/\bIcon\s*\{[^}]*\bname\s*:\s*"([a-z0-9_-]+)"/g)) {
      const name = m[1];
      if (!diskIcons.has(name)) missingOnDisk.push(`${rel}: Icon name "${name}"`);
      if (!registeredIcons.has(name)) missingInCmake.push(`${rel}: Icon name "${name}" not in CMakeLists.txt`);
    }
  }
  assert.deepEqual(missingOnDisk, [], `missing icon SVG files:\n${missingOnDisk.join('\n')}`);
  assert.deepEqual(missingInCmake, [], `icon SVGs missing from CMakeLists.txt:\n${missingInCmake.join('\n')}`);
});

test('custom MipoLogoTile never assigns non-existent property "radius"', () => {
  const violations = [];
  for (const fp of ALL_QML_FILES) {
    const src = fs.readFileSync(fp, 'utf8');
    const rel = path.relative(FRONTEND_DIR, fp);
    for (const m of src.matchAll(/\bMipoLogoTile\s*\{([^}]*)\}/g)) {
      if (/\bradius\s*:/.test(m[1])) {
        violations.push(`${rel}: MipoLogoTile uses "radius" instead of "cornerRadius"`);
      }
    }
  }
  assert.deepEqual(violations, [], `invalid MipoLogoTile property usage:\n${violations.join('\n')}`);
});
