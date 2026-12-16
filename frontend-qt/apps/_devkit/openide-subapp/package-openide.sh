#!/usr/bin/env bash
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
RELEASE="${1:-2.0.0}"
OUT_DIR="${2:-$HERE/../../../dist/openide-subapp}"
UPSTREAM_VER="${MIPO_OPENIDE_UPSTREAM_VERSION:-0.1.57}"
DL_CACHE="${MIPO_OPENIDE_DL_CACHE:-/tmp/mipo-openide-dl-${UPSTREAM_VER}}"
BASE_URL="https://github.com/l0ng-ai/openidea/releases/download/v${UPSTREAM_VER}"

mkdir -p "$OUT_DIR" "$DL_CACHE"
OUT_ABS="$(cd "$OUT_DIR" && pwd)"

download_if_missing() {
  local asset="$1"
  local dest="$DL_CACHE/$asset"
  if [[ ! -s "$dest" ]]; then
    echo "[openIDE] Downloading ${asset}..."
    curl -fL --retry 3 --retry-delay 2 -o "$dest.part" "${BASE_URL}/${asset}"
    mv "$dest.part" "$dest"
  fi
}

write_manifests_and_checksums() {
  local stage="$1"
  local entry="$2"
  cp "$HERE/LICENSE" "$stage/LICENSE"
  cp "$HERE/NOTICE" "$stage/NOTICE"
  node -e '
    const fs = require("fs");
    const path = require("path");
    const crypto = require("crypto");
    const [srcManifest, srcLegacy, stageDir, entryPath, appVer] = process.argv.slice(1);
    const m3 = JSON.parse(fs.readFileSync(srcManifest, "utf8"));
    m3.version = appVer;
    m3.entry = entryPath;
    if (m3.web_server) {
      m3.web_server.entry = entryPath;
    }
    fs.writeFileSync(path.join(stageDir, "manifest.json"), JSON.stringify(m3, null, 2) + "\n", "utf8");

    const m2 = JSON.parse(fs.readFileSync(srcLegacy, "utf8"));
    m2.version = appVer;
    m2.entry = entryPath;
    if (m2.web_server) {
      m2.web_server.entry = entryPath;
    }
    fs.writeFileSync(path.join(stageDir, "mipo-app.json"), JSON.stringify(m2, null, 2) + "\n", "utf8");

    const files = {};
    function walk(dir, rel) {
      for (const d of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
        const full = path.join(dir, d.name);
        const r = rel ? `${rel}/${d.name}` : d.name;
        if (d.isSymbolicLink() || r === "checksums.json") continue;
        if (d.isDirectory()) walk(full, r);
        else if (d.isFile()) {
          const h = crypto.createHash("sha256");
          h.update(fs.readFileSync(full));
          files[r] = h.digest("hex");
        }
      }
    }
    walk(stageDir, "");
    fs.writeFileSync(path.join(stageDir, "checksums.json"), JSON.stringify({ algorithm: "sha256", files }, null, 2) + "\n", "utf8");
  ' "$HERE/manifest.json" "$HERE/mipo-app.json" "$stage" "$entry" "$UPSTREAM_VER"
}

pack_macos() {
  local arch="$1"
  local upstream_arch="$2"
  local asset="OpenIDEA_${upstream_arch}.app.tar.gz"
  download_if_missing "$asset"

  local stage
  stage="$(mktemp -d "${TMPDIR:-/tmp}/mipo-openide-${arch}.XXXXXXXX")"
  trap 'rm -rf "$stage"' RETURN
  tar -xzf "$DL_CACHE/$asset" -C "$stage"
  mv "$stage/OpenIDEA.app" "$stage/openIDE.app"

  # Preserve upstream Apple Developer ID signature & stapled notarization ticket intact!
  if [[ "$(uname -s)" == "Darwin" ]] && command -v codesign >/dev/null 2>&1; then
    codesign --verify --deep --strict "$stage/openIDE.app"
  fi

  write_manifests_and_checksums "$stage" "openIDE.app/Contents/MacOS/openidea"
  local out_pkg="${OUT_ABS}/MIPO-${RELEASE}-app-mipo.openide-${UPSTREAM_VER}-macos-${arch}.mipoapp"
  rm -f "$out_pkg"
  (cd "$stage" && zip -qry "$out_pkg" "openIDE.app" manifest.json mipo-app.json checksums.json LICENSE NOTICE)
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$out_pkg"; else sha256sum "$out_pkg"; fi
}

pack_windows() {
  local asset="OpenIDEA_${UPSTREAM_VER}_windows_x64_portable.zip"
  download_if_missing "$asset"

  local stage
  stage="$(mktemp -d "${TMPDIR:-/tmp}/mipo-openide-win.XXXXXXXX")"
  trap 'rm -rf "$stage"' RETURN
  mkdir -p "$stage/openIDE"
  unzip -q "$DL_CACHE/$asset" -d "$stage/openIDE"

  write_manifests_and_checksums "$stage" "openIDE/openidea.exe"
  local out_pkg="${OUT_ABS}/MIPO-${RELEASE}-app-mipo.openide-${UPSTREAM_VER}-windows-x64.mipoapp"
  rm -f "$out_pkg"
  (cd "$stage" && zip -qry "$out_pkg" "openIDE" manifest.json mipo-app.json checksums.json LICENSE NOTICE)
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$out_pkg"; else sha256sum "$out_pkg"; fi
}

pack_linux() {
  local asset="OpenIDEA_${UPSTREAM_VER}_amd64.AppImage"
  download_if_missing "$asset"

  local stage
  stage="$(mktemp -d "${TMPDIR:-/tmp}/mipo-openide-linux.XXXXXXXX")"
  trap 'rm -rf "$stage"' RETURN
  mkdir -p "$stage/openIDE"
  cp "$DL_CACHE/$asset" "$stage/openIDE/openIDE.AppImage"
  chmod +x "$stage/openIDE/openIDE.AppImage"

  write_manifests_and_checksums "$stage" "openIDE/openIDE.AppImage"
  local out_pkg="${OUT_ABS}/MIPO-${RELEASE}-app-mipo.openide-${UPSTREAM_VER}-linux-x64.mipoapp"
  rm -f "$out_pkg"
  (cd "$stage" && zip -qry "$out_pkg" "openIDE" manifest.json mipo-app.json checksums.json LICENSE NOTICE)
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$out_pkg"; else sha256sum "$out_pkg"; fi
}

TARGETS="${MIPO_OPENIDE_TARGETS:-macos-arm64,macos-x64,windows-x64,linux-x64}"
IFS=',' read -r -a TARGET_ARR <<< "$TARGETS"
for t in "${TARGET_ARR[@]}"; do
  case "$t" in
    macos-arm64) pack_macos "arm64" "aarch64" ;;
    macos-x64)   pack_macos "x64" "x64" ;;
    windows-x64) pack_windows ;;
    linux-x64)   pack_linux ;;
    *) echo "Unknown target: $t" >&2; exit 1 ;;
  esac
done

ls -lh "$OUT_ABS"/MIPO-"${RELEASE}"-app-mipo.openide-*.mipoapp
