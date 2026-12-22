#!/usr/bin/env node
// Packs every standalone MIPO application under frontend-qt/apps/ (except built-in mipo.browser)
// into a deterministic .mipoapp archive and generates MIPO-<release>-apps.json for GitHub Releases.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const FRONTEND_DIR = path.resolve(__dirname, "..");
const APPS_SOURCE_DIR = path.resolve(
  process.env.MIPO_APPS_SOURCE_DIR || path.join(FRONTEND_DIR, "apps")
);

const release = (process.argv[2] || "1.5.5").replace(/^v/, "");
const outDir = path.resolve(process.argv[3] || path.join(FRONTEND_DIR, "dist", "apps"));
const releaseRepo = process.argv[4] || process.env.MIPO_APPS_RELEASE_REPO || "mipo-ai/mipoapp";

if (!/^\d+\.\d+\.\d+$/.test(release)) {
  throw new Error(`Invalid release version: ${release}`);
}

// Fixed DOS date/time (2026-01-01 00:00:00) for reproducible .mipoapp archives
const DOS_TIME = 0x0000;
const DOS_DATE = ((2026 - 1980) << 9) | (1 << 5) | 1;

function buildDeterministicZip(fileEntries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const entry of fileEntries) {
    const nameBuf = Buffer.from(entry.name, "utf8");
    const rawBuf = entry.data;
    const crc = zlib.crc32(rawBuf) >>> 0;
    const deflated = zlib.deflateRawSync(rawBuf, { level: 9 });
    const useDeflate = deflated.length < rawBuf.length;
    const compBuf = useDeflate ? deflated : rawBuf;
    const method = useDeflate ? 8 : 0;

    const localHeader = Buffer.alloc(30);
    localHeader.writeUInt32LE(0x04034b50, 0);
    localHeader.writeUInt16LE(20, 4);
    localHeader.writeUInt16LE(0x0800, 6); // UTF-8
    localHeader.writeUInt16LE(method, 8);
    localHeader.writeUInt16LE(DOS_TIME, 10);
    localHeader.writeUInt16LE(DOS_DATE, 12);
    localHeader.writeUInt32LE(crc, 14);
    localHeader.writeUInt32LE(compBuf.length, 18);
    localHeader.writeUInt32LE(rawBuf.length, 22);
    localHeader.writeUInt16LE(nameBuf.length, 26);
    localHeader.writeUInt16LE(0, 28);

    localParts.push(localHeader, nameBuf, compBuf);

    const centralHeader = Buffer.alloc(46);
    centralHeader.writeUInt32LE(0x02014b50, 0);
    centralHeader.writeUInt16LE(0x0314, 4); // Unix, 2.0
    centralHeader.writeUInt16LE(20, 6);
    centralHeader.writeUInt16LE(0x0800, 8);
    centralHeader.writeUInt16LE(method, 10);
    centralHeader.writeUInt16LE(DOS_TIME, 12);
    centralHeader.writeUInt16LE(DOS_DATE, 14);
    centralHeader.writeUInt32LE(crc, 16);
    centralHeader.writeUInt32LE(compBuf.length, 20);
    centralHeader.writeUInt32LE(rawBuf.length, 24);
    centralHeader.writeUInt16LE(nameBuf.length, 28);
    centralHeader.writeUInt16LE(0, 30);
    centralHeader.writeUInt16LE(0, 32);
    centralHeader.writeUInt16LE(0, 34);
    centralHeader.writeUInt16LE(0, 36);
    const isExecutable = entry.executable === true
      || entry.name.startsWith("bin/")
      || entry.name.endsWith(".sh");
    const unixMode = isExecutable ? 0o100755 : 0o100644;
    centralHeader.writeUInt32LE((unixMode << 16) >>> 0, 38);
    centralHeader.writeUInt32LE(offset, 42);

    centralParts.push(centralHeader, nameBuf);
    offset += localHeader.length + nameBuf.length + compBuf.length;
  }

  const centralSize = centralParts.reduce((acc, b) => acc + b.length, 0);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(fileEntries.length, 8);
  eocd.writeUInt16LE(fileEntries.length, 10);
  eocd.writeUInt32LE(centralSize, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, ...centralParts, eocd]);
}

function collectFiles(rootDir, relPrefix = "") {
  const curDir = relPrefix ? path.join(rootDir, relPrefix) : rootDir;
  const items = fs
    .readdirSync(curDir, { withFileTypes: true })
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  const out = [];
  for (const item of items) {
    if ([".DS_Store", ".git", ".mipo-marketplace.json"].includes(item.name)) {
      continue;
    }
    const rel = relPrefix ? `${relPrefix}/${item.name}` : item.name;
    if (item.isSymbolicLink()) {
      throw new Error(`Symlink not allowed inside app package: ${rel}`);
    }
    if (item.isDirectory()) {
      out.push(...collectFiles(rootDir, rel));
    } else if (item.isFile()) {
      out.push({
        name: rel,
        data: fs.readFileSync(path.join(rootDir, rel)),
      });
    }
  }
  return out;
}

fs.mkdirSync(outDir, { recursive: true });

const appDirs = fs
  .readdirSync(APPS_SOURCE_DIR, { withFileTypes: true })
  .filter((d) => d.isDirectory() && d.name !== "_devkit" && d.name !== "mipo.browser" && d.name !== "com.mipo.browser")
  .map((d) => d.name)
  .sort();

const apps = [];
for (const dirName of appDirs) {
  const appDir = path.join(APPS_SOURCE_DIR, dirName);
  const v3ManifestPath = path.join(appDir, "manifest.json");
  const legacyManifestPath = path.join(appDir, "mipo-app.json");
  const manifestPath = fs.existsSync(v3ManifestPath) ? v3ManifestPath : legacyManifestPath;
  if (!fs.existsSync(manifestPath)) continue;

  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const id = String(manifest.app_id || manifest.id || "").trim();
  const version = String(manifest.version || "").trim();
  if (!id || id !== dirName) {
    throw new Error(`App folder ${dirName} does not match manifest id ${id}`);
  }
  if (!/^\d+\.\d+\.\d+$/.test(version)) {
    throw new Error(`Invalid version ${version} in ${manifestPath}`);
  }

  const isOfficial = manifest.official === true || id.startsWith("mipo.") || id.startsWith("com.mipo.");
  const appType = String(manifest.type || (typeof manifest.runtime === "string" ? manifest.runtime : "qml")).toLowerCase();
  const files = collectFiles(appDir).filter((f) => f.name !== "checksums.json");

  // MAPS v4: bundle compiled native sidecar binaries into bin/<os>-<arch>/ when provided via
  // MIPO_SIDECARS_DIRS_JSON='{"macos-arm64":"/dir",...}' or MIPO_SIDECARS_DIR='/dir'.
  const sidecarsDirsMap = (() => {
    const out = {};
    if (process.env.MIPO_SIDECARS_DIRS_JSON) {
      const parsed = JSON.parse(process.env.MIPO_SIDECARS_DIRS_JSON);
      if (parsed && typeof parsed === "object") {
        for (const [plat, dirPath] of Object.entries(parsed)) {
          if (typeof dirPath === "string" && dirPath.trim()) out[plat] = path.resolve(dirPath.trim());
        }
      }
    }
    if (process.env.MIPO_SIDECARS_DIR) {
      const osTag = process.platform === "darwin" ? "macos" : (process.platform === "win32" ? "windows" : "linux");
      const archTag = process.arch === "arm64" ? "arm64" : "x64";
      out[`${osTag}-${archTag}`] = path.resolve(process.env.MIPO_SIDECARS_DIR);
    }
    return out;
  })();
  if (manifest.sidecar && manifest.sidecar.platforms && typeof manifest.sidecar.platforms === "object") {
    const existingNames = new Set(files.map((f) => f.name));
    for (const [platKey, platCfg] of Object.entries(manifest.sidecar.platforms)) {
      const relEntry = String(platCfg?.entry || "").trim().replace(/^\/+/, "");
      const srcDir = sidecarsDirsMap[platKey];
      if (!relEntry || !srcDir || existingNames.has(relEntry)) continue;
      const candidate = path.join(srcDir, path.basename(relEntry));
      if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
        files.push({
          name: relEntry,
          data: fs.readFileSync(candidate),
          executable: !relEntry.toLowerCase().endsWith(".exe"),
        });
        existingNames.add(relEntry);
      }
    }
  }

  // Generate deterministic MAPS v3 checksums.json covering every packaged file
  const checksumMap = {};
  for (const fileEntry of files) {
    checksumMap[fileEntry.name] = crypto.createHash("sha256").update(fileEntry.data).digest("hex");
  }
  const checksumsBody = Buffer.from(
    `${JSON.stringify({ algorithm: "sha256", files: checksumMap }, null, 2)}\n`,
    "utf8"
  );
  files.push({ name: "checksums.json", data: checksumsBody });
  files.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));

  const zipBytes = buildDeterministicZip(files);
  const sha256 = crypto.createHash("sha256").update(zipBytes).digest("hex");
  const fileName = `MIPO-${release}-app-${id}-${version}.mipoapp`;
  const targetFile = path.join(outDir, fileName);
  fs.writeFileSync(targetFile, zipBytes);

  const downloadUrl = `https://github.com/${releaseRepo}/releases/download/v${release}/${fileName}`;
  const rawPerms = Array.isArray(manifest.permissions)
    ? manifest.permissions
    : manifest.permissions && typeof manifest.permissions === "object"
      ? Object.keys(manifest.permissions)
      : [];
  const permsList = Array.from(
    new Set(
      rawPerms
        .map((p) => String(p || "").trim().toLowerCase().replace(/[^a-z-]+/g, "-").replace(/^-+|-+$/g, ""))
        .filter((p) => p.length > 0 && p.length <= 32)
    )
  ).slice(0, 16);
  const declaredPlatforms = Array.isArray(manifest.platforms)
    ? manifest.platforms.map((p) => String(p || "").trim().toLowerCase()).filter(Boolean)
    : manifest.platforms && typeof manifest.platforms === "object"
      ? Object.keys(manifest.platforms).map((p) => String(p || "").trim().toLowerCase()).filter(Boolean)
      : [];
  const restrictedPlatforms = declaredPlatforms.filter((p) => p !== "any" && p !== "all" && p !== "*");
  const entryObj = {
    id,
    version,
    spec_version: manifest.spec_version || (manifest.schema_version === 4 ? "4.0" : (manifest.schema_version === 3 ? "3.0" : "2.0")),
    type: appType,
    kind: appType === "web" ? "web" : "local",
    category: manifest.category || "other",
    author: typeof manifest.publisher === "string"
      ? manifest.publisher
      : (typeof manifest.author === "string" ? manifest.author : "MIPO Official"),
    icon: typeof manifest.icon === "string" ? manifest.icon : "layers",
    official: isOfficial,
    store_visible: true,
    file: fileName,
    url: downloadUrl,
    size: zipBytes.length,
    sha256,
    min_app_version: manifest.compatibility?.min_platform_version || manifest.min_platform_version || "2.0.0",
    name: manifest.name,
    description: manifest.description,
    capabilities: permsList,
    runtime: manifest.runtime && typeof manifest.runtime === "object"
      ? manifest.runtime
      : { standalone: true, requires_mipo: false, single_instance: true, isolated_process: true },
  };
  if (manifest.beta === true) {
    entryObj.beta = true;
  }
  if (restrictedPlatforms.length > 0 && !declaredPlatforms.includes("any") && !declaredPlatforms.includes("all")) {
    entryObj.platforms = restrictedPlatforms;
  }
  apps.push(entryObj);
  console.log(`Packed ${fileName} (${zipBytes.length} bytes, sha256=${sha256})`);
}

// Native multi-platform sub-apps (mipo.openide openIDE) are built per OS/arch.
function appendNativeSubApp(envVar, manifestDirRel) {
  if (!process.env[envVar]) return;
  const inputs = JSON.parse(process.env[envVar]);
  if (!Array.isArray(inputs) || inputs.length === 0) throw new Error(`${envVar} must be a nonempty JSON array`);
  const subappDir = path.resolve(FRONTEND_DIR, manifestDirRel);
  const meta = JSON.parse(fs.readFileSync(path.join(subappDir, "mipo-app.json"), "utf8"));
  const seen = new Set();
  const nativePackages = inputs.map((input) => {
    if (typeof input !== "string") throw new Error(`${envVar} paths must be strings`);
    const source = path.resolve(input);
    const file = path.basename(source);
    const prefix = `MIPO-${release}-app-${meta.id}-${meta.version}-`;
    const match = file.startsWith(prefix) && file.slice(prefix.length).match(/^(macos|windows|linux)-(arm64|x64)\.mipoapp$/);
    if (!match || seen.has(`${match[1]}-${match[2]}`)) throw new Error(`Invalid or duplicate native package: ${file}`);
    seen.add(`${match[1]}-${match[2]}`);
    const bytes = fs.readFileSync(source);
    if (bytes.length === 0 || bytes.length > 200 * 1024 * 1024) throw new Error(`Invalid native package size: ${file}`);
    const destination = path.join(outDir, file);
    if (source !== destination) fs.copyFileSync(source, destination, fs.constants.COPYFILE_EXCL);
    return {
      platform: match[1],
      architecture: match[2],
      file,
      url: `https://github.com/${releaseRepo}/releases/download/v${release}/${file}`,
      size: bytes.length,
      sha256: crypto.createHash("sha256").update(bytes).digest("hex"),
    };
  });
  apps.push({
    id: meta.id,
    version: meta.version,
    spec_version: meta.spec_version || (meta.schema_version === 3 ? "3.0" : "2.0"),
    type: String(meta.type || "native").toLowerCase(),
    kind: "local",
    category: meta.category,
    author: typeof meta.author === "string" ? meta.author : (meta.author?.name || "MIPO Official"),
    icon: meta.icon || "window",
    official: true,
    store_visible: true,
    min_app_version: meta.compatibility?.min_platform_version || meta.min_platform_version || "1.7.0",
    name: meta.name,
    description: meta.description,
    capabilities: Array.from(new Set(
      (Array.isArray(meta.permissions) ? meta.permissions : Object.keys(meta.permissions || {}))
        .map((p) => String(p || "").trim().toLowerCase().replace(/[^a-z-]+/g, "-").replace(/^-+|-+$/g, ""))
        .filter((p) => p.length > 0 && p.length <= 32)
    )).slice(0, 16),
    runtime: meta.runtime && typeof meta.runtime === "object"
      ? meta.runtime
      : { standalone: true, requires_mipo: false, single_instance: true, isolated_process: true },
    native_packages: nativePackages,
  });
}

appendNativeSubApp("MIPO_OPENIDE_NATIVE_PACKAGES", "apps/_devkit/openide-subapp");

const manifestFileName = `MIPO-${release}-apps.json`;
const manifestOutPath = path.join(outDir, manifestFileName);
const manifestBody = `${JSON.stringify({ schema: 1, release, repository: releaseRepo, apps }, null, 2)}\n`;
fs.writeFileSync(manifestOutPath, manifestBody);
console.log(`Wrote ${manifestOutPath} (${apps.length} apps)`);
