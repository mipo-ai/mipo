import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

test('native release manifest rejects duplicate platform packages', () => {
  const root = mkdtempSync(path.join(tmpdir(), 'mipo-native-dup-test-'));
  try {
    const openIdeMeta = JSON.parse(readFileSync(fileURLToPath(new URL('../apps/_devkit/openide-subapp/mipo-app.json', import.meta.url)), 'utf8'));
    const openIdeVer = openIdeMeta.version;
    const source = path.join(root, 'apps'), out = path.join(root, 'out');
    mkdirSync(source);
    const archive = path.join(root, `MIPO-2.2.0-app-mipo.openide-${openIdeVer}-macos-arm64.mipoapp`);
    writeFileSync(archive, 'test package');
    const script = fileURLToPath(new URL('../packaging/pack-qt-apps.mjs', import.meta.url));
    const run = packages => spawnSync(process.execPath, [script, '2.2.0', out], { encoding: 'utf8', env: { ...process.env, MIPO_APPS_SOURCE_DIR: source, MIPO_OPENIDE_NATIVE_PACKAGES: JSON.stringify(packages) } });
    const result = run([archive]);
    assert.equal(result.status, 0, result.stderr);
    const manifest = JSON.parse(readFileSync(path.join(out, 'MIPO-2.2.0-apps.json'), 'utf8'));
    assert.equal(manifest.apps[0].id, 'mipo.openide');
    assert.equal(manifest.apps[0].store_visible, true);
    assert.equal(manifest.apps[0].native_packages[0].architecture, 'arm64');
    assert.equal(manifest.apps[0].native_packages[0].platform, 'macos');
    assert.equal(manifest.apps[0].url, undefined);
    const duplicate = run([archive, archive]);
    assert.notEqual(duplicate.status, 0);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('native openIDE release manifest identifies openIDE and platform packages', () => {
  const root = mkdtempSync(path.join(tmpdir(), 'mipo-openide-release-test-'));
  try {
    const openIdeMeta = JSON.parse(readFileSync(fileURLToPath(new URL('../apps/_devkit/openide-subapp/mipo-app.json', import.meta.url)), 'utf8'));
    const openIdeVer = openIdeMeta.version;
    const source = path.join(root, 'apps'), out = path.join(root, 'out');
    mkdirSync(source);
    const macArm = path.join(root, `MIPO-1.7.0-app-mipo.openide-${openIdeVer}-macos-arm64.mipoapp`);
    const winX64 = path.join(root, `MIPO-1.7.0-app-mipo.openide-${openIdeVer}-windows-x64.mipoapp`);
    writeFileSync(macArm, 'openide-mac-arm64');
    writeFileSync(winX64, 'openide-win-x64');
    const script = fileURLToPath(new URL('../packaging/pack-qt-apps.mjs', import.meta.url));
    const result = spawnSync(process.execPath, [script, '1.7.0', out], {
      encoding: 'utf8',
      env: {
        ...process.env,
        MIPO_APPS_SOURCE_DIR: source,
        MIPO_OPENIDE_NATIVE_PACKAGES: JSON.stringify([macArm, winX64])
      }
    });
    assert.equal(result.status, 0, result.stderr);
    const manifest = JSON.parse(readFileSync(path.join(out, 'MIPO-1.7.0-apps.json'), 'utf8'));
    const entry = manifest.apps.find(app => app.id === 'mipo.openide');
    assert.ok(entry, 'expected mipo.openide in apps manifest');
    assert.equal(entry.name['zh-CN'], 'openIDE');
    assert.equal(entry.name['en-US'], 'openIDE');
    assert.equal(entry.version, openIdeVer);
    assert.equal(entry.store_visible, true);
    assert.equal(entry.native_packages.length, 2);
    assert.equal(entry.native_packages[0].platform, 'macos');
    assert.equal(entry.native_packages[0].architecture, 'arm64');
    assert.equal(entry.native_packages[1].platform, 'windows');
    assert.equal(entry.native_packages[1].architecture, 'x64');
  } finally { rmSync(root, { recursive: true, force: true }); }
});
