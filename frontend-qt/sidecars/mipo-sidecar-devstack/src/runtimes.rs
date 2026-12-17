//! Multi-language runtime discovery, project-level `.mipo-env.json`/`.nvmrc`/`.php-version`
//! resolution, PHP extension toggling, and cross-platform PATH shim generation.

use crate::catalog::full_catalog;
use crate::platform::{command_hidden, set_executable_file_mode};
use crate::state::{DevStackState, WorkspacePaths, save_json_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredRuntime {
    pub lang_id: String,
    pub version: String,
    pub bin_dir: String,
    pub executable: String,
    pub source: String, // "managed" | "homebrew" | "system" | "toolchain" | "custom"
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSummary {
    pub id: String,
    pub name: String,
    pub versions: Vec<DiscoveredRuntime>,
    pub default_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhpExtensionInfo {
    pub name: String,
    pub enabled: bool,
    pub line_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEnvSpec {
    #[serde(default)]
    pub runtimes: BTreeMap<String, String>,
    #[serde(default)]
    pub stack_id: String,
}

fn exe_suffix() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

fn primary_binary_name(lang_id: &str) -> &'static str {
    match lang_id {
        "php" => "php",
        "node" => "node",
        "python" => {
            if cfg!(windows) {
                "python"
            } else {
                "python3"
            }
        }
        "go" => "go",
        "java" => "java",
        "rust" => "rustc",
        "ruby" => "ruby",
        "bun" => "bun",
        "deno" => "deno",
        _ => "",
    }
}

fn extra_bins_for_lang(lang_id: &str) -> &'static [&'static str] {
    match lang_id {
        "php" => &["php", "php-fpm", "composer"],
        "node" => &["node", "npm", "npx", "pnpm", "yarn"],
        "python" => &["python3", "python", "pip3", "pip", "uv"],
        "go" => &["go", "gofmt"],
        "java" => &["java", "javac", "jar"],
        "rust" => &["rustc", "cargo", "rustfmt"],
        "ruby" => &["ruby", "gem", "bundle"],
        "bun" => &["bun", "bunx"],
        "deno" => &["deno"],
        _ => &[],
    }
}

fn candidate_search_dirs(ws: &WorkspacePaths, custom_paths: &[String]) -> Vec<(PathBuf, &'static str)> {
    let mut out: Vec<(PathBuf, &'static str)> = Vec::new();

    // 1. MIPO isolated runtimes
    if let Ok(langs) = fs::read_dir(&ws.runtimes_dir) {
        for lang_entry in langs.flatten() {
            if !lang_entry.path().is_dir() {
                continue;
            }
            if let Ok(vers) = fs::read_dir(lang_entry.path()) {
                for v_entry in vers.flatten() {
                    let vp = v_entry.path();
                    if vp.join("bin").is_dir() {
                        out.push((vp.join("bin"), "managed"));
                    } else if vp.is_dir() {
                        out.push((vp, "managed"));
                    }
                }
            }
        }
    }

    // 2. Custom user paths
    for p in custom_paths {
        let pb = PathBuf::from(p.trim());
        if pb.is_dir() {
            out.push((pb, "custom"));
        }
    }

    // 3. Home toolchain managers (fnm, nvm, pyenv, rustup, sdkman, bun, deno, scoop)
    if let Some(home) = home_dir() {
        for sub in [
            ".cargo/bin",
            ".bun/bin",
            ".deno/bin",
            ".local/bin",
            ".pyenv/shims",
            ".rbenv/shims",
            ".goenv/shims",
            "sdk/go/bin",
        ] {
            let p = home.join(sub);
            if p.is_dir() {
                out.push((p, "toolchain"));
            }
        }
        // nvm/fnm/sdkman versioned subdirs
        for mgr_root in [
            ".nvm/versions/node",
            ".local/share/fnm/node-versions",
            "Library/Application Support/fnm/node-versions",
            ".pyenv/versions",
            ".sdkman/candidates/java",
        ] {
            let base = home.join(mgr_root);
            if let Ok(entries) = fs::read_dir(&base) {
                for e in entries.flatten() {
                    let ep = e.path();
                    if ep.join("installation/bin").is_dir() {
                        out.push((ep.join("installation/bin"), "toolchain"));
                    } else if ep.join("bin").is_dir() {
                        out.push((ep.join("bin"), "toolchain"));
                    }
                }
            }
        }
        #[cfg(windows)]
        {
            let scoop = home.join("scoop/apps");
            if let Ok(entries) = fs::read_dir(&scoop) {
                for e in entries.flatten() {
                    let cur = e.path().join("current");
                    if cur.join("bin").is_dir() {
                        out.push((cur.join("bin"), "toolchain"));
                    } else if cur.is_dir() {
                        out.push((cur, "toolchain"));
                    }
                }
            }
        }
    }

    // 4. Homebrew versioned Cellar / opt & system paths
    #[cfg(unix)]
    {
        for brew_opt in ["/opt/homebrew/opt", "/usr/local/opt"] {
            if let Ok(entries) = fs::read_dir(brew_opt) {
                for e in entries.flatten() {
                    let bin = e.path().join("bin");
                    if bin.is_dir() {
                        out.push((bin, "homebrew"));
                    }
                    let sbin = e.path().join("sbin");
                    if sbin.is_dir() {
                        out.push((sbin, "homebrew"));
                    }
                }
            }
        }
        for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/usr/local/go/bin"] {
            let p = PathBuf::from(sys);
            if p.is_dir() {
                out.push((p, "system"));
            }
        }
    }
    #[cfg(windows)]
    {
        for base in [r"C:\Program Files", r"C:\tools"] {
            let pb = PathBuf::from(base);
            if let Ok(entries) = fs::read_dir(&pb) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.join("bin").is_dir() {
                        out.push((p.join("bin"), "system"));
                    } else if p.is_dir() {
                        out.push((p, "system"));
                    }
                }
            }
        }
    }

    // 5. Current PATH
    if let Some(path_os) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&path_os) {
            if p.is_dir() && !p.ends_with("shims") {
                out.push((p, "system"));
            }
        }
    }

    out
}

pub fn discover_runtimes(ws: &WorkspacePaths, state: &DevStackState) -> Vec<RuntimeSummary> {
    let dirs = candidate_search_dirs(ws, &state.custom_paths);
    let runtime_catalog: Vec<_> = full_catalog()
        .into_iter()
        .filter(|c| c.kind == "runtime")
        .collect();

    let mut summaries = Vec::new();
    for item in runtime_catalog {
        let bin_base = primary_binary_name(&item.id);
        let exe_name = format!("{bin_base}{}", exe_suffix());
        let mut found: Vec<DiscoveredRuntime> = Vec::new();
        let mut seen_paths: BTreeSet<String> = BTreeSet::new();

        for (dir, source) in &dirs {
            let cand = dir.join(&exe_name);
            if !cand.is_file() {
                continue;
            }
            let canon = fs::canonicalize(&cand).unwrap_or_else(|_| cand.clone());
            let canon_str = canon.to_string_lossy().into_owned();
            if !seen_paths.insert(canon_str.clone()) {
                continue;
            }
            let version = probe_binary_version(&item.id, &canon).unwrap_or_else(|| {
                infer_version_from_path(&canon).unwrap_or_else(|| "detected".into())
            });
            let bin_dir_str = dir.to_string_lossy().into_owned();
            let default_ver = state
                .default_runtimes
                .get(&item.id)
                .map(String::as_str)
                .unwrap_or("");
            let is_default = !default_ver.is_empty()
                && (default_ver == version || default_ver == bin_dir_str);
            found.push(DiscoveredRuntime {
                lang_id: item.id.clone(),
                version,
                bin_dir: bin_dir_str,
                executable: canon_str,
                source: (*source).to_string(),
                is_default,
            });
        }

        // Fallback mark first as default if none explicitly selected yet
        let explicit_default = state
            .default_runtimes
            .get(&item.id)
            .cloned()
            .unwrap_or_else(|| found.first().map(|f| f.version.clone()).unwrap_or_default());
        if !explicit_default.is_empty() && !found.iter().any(|f| f.is_default)
            && let Some(first) = found.first_mut()
        {
            first.is_default = true;
        }

        summaries.push(RuntimeSummary {
            id: item.id,
            name: item.name,
            versions: found,
            default_version: explicit_default,
        });
    }
    summaries
}

fn infer_version_from_path(path: &Path) -> Option<String> {
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy();
        let trimmed = s.trim_start_matches('v');
        if trimmed
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
            && trimmed.contains('.')
        {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn probe_binary_version(lang_id: &str, exe: &Path) -> Option<String> {
    let args: &[&str] = match lang_id {
        "php" => &["-r", "echo PHP_VERSION;"],
        "node" => &["--version"],
        "python" => &["--version"],
        "go" => &["version"],
        "java" => &["-version"],
        "rust" => &["--version"],
        "ruby" => &["-e", "puts RUBY_VERSION"],
        "bun" => &["--version"],
        "deno" => &["--version"],
        _ => &["--version"],
    };
    let out = command_hidden(exe).args(args).output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    extract_semver_token(&combined)
}

pub fn extract_semver_token(raw: &str) -> Option<String> {
    for word in raw.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')) {
        let clean = word.trim_start_matches('v').trim_start_matches("go");
        let dot_count = clean.chars().filter(|&c| c == '.').count();
        if dot_count >= 1
            && clean.chars().next().is_some_and(|c| c.is_ascii_digit())
            && clean.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Some(clean.to_string());
        }
    }
    None
}

/// Resolves effective runtime versions for `project_dir` by reading `.mipo-env.json` first,
/// followed by standard dotfiles (`.nvmrc`, `.node-version`, `.php-version`, `.python-version`, `.tool-versions`, `go.mod`).
pub fn resolve_project_runtimes(project_dir: &Path) -> BTreeMap<String, String> {
    let mut resolved = BTreeMap::new();
    if !project_dir.is_dir() {
        return resolved;
    }

    if let Ok(raw) = fs::read_to_string(project_dir.join(".tool-versions")) {
        for line in raw.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && !parts[0].starts_with('#') {
                let key = match parts[0] {
                    "nodejs" => "node",
                    "golang" => "go",
                    other => other,
                };
                resolved.insert(key.to_string(), parts[1].trim_start_matches('v').to_string());
            }
        }
    }

    for (fname, lang) in [
        (".nvmrc", "node"),
        (".node-version", "node"),
        (".php-version", "php"),
        (".python-version", "python"),
        (".ruby-version", "ruby"),
    ] {
        if let Ok(raw) = fs::read_to_string(project_dir.join(fname)) {
            let val = raw.lines().next().unwrap_or("").trim().trim_start_matches('v');
            if !val.is_empty() {
                resolved.insert(lang.to_string(), val.to_string());
            }
        }
    }

    if let Ok(raw) = fs::read_to_string(project_dir.join("go.mod")) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(ver) = trimmed.strip_prefix("go ") {
                let v = ver.trim();
                if !v.is_empty() {
                    resolved.insert("go".to_string(), v.to_string());
                }
                break;
            }
        }
    }

    // Highest priority: `.mipo-env.json`
    if let Ok(raw) = fs::read_to_string(project_dir.join(".mipo-env.json"))
        && let Ok(spec) = serde_json::from_str::<ProjectEnvSpec>(&raw)
    {
        for (k, v) in spec.runtimes {
            if !v.trim().is_empty() {
                resolved.insert(k, v.trim().to_string());
            }
        }
    }

    resolved
}

pub fn write_project_runtime(
    project_dir: &Path,
    lang_id: &str,
    version: &str,
    stack_id: Option<&str>,
) -> Result<BTreeMap<String, String>, String> {
    if !project_dir.is_dir() {
        return Err(format!(
            "Project directory does not exist: {}",
            project_dir.display()
        ));
    }
    let env_path = project_dir.join(".mipo-env.json");
    let mut spec = fs::read_to_string(&env_path)
        .ok()
        .and_then(|s| serde_json::from_str::<ProjectEnvSpec>(&s).ok())
        .unwrap_or_default();
    if version.trim().is_empty() {
        spec.runtimes.remove(lang_id.trim());
    } else {
        spec.runtimes
            .insert(lang_id.trim().to_string(), version.trim().to_string());
    }
    if let Some(sid) = stack_id {
        spec.stack_id = sid.to_string();
    }
    save_json_atomic(&env_path, &spec)?;
    Ok(spec.runtimes)
}

/// Generates directory-aware PATH shims in `ws.shims_dir` for all supported languages.
/// When invoked in any directory, each shim inspects `.mipo-env.json`/`.nvmrc`/`.php-version`
/// up the directory tree before falling back to the MIPO DevStack global default.
pub fn generate_shims(ws: &WorkspacePaths, state: &DevStackState) -> Result<Value, String> {
    let summaries = discover_runtimes(ws, state);
    fs::create_dir_all(&ws.shims_dir).map_err(|e| e.to_string())?;

    let mut version_map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut defaults_map: BTreeMap<String, String> = BTreeMap::new();
    for s in &summaries {
        let mut by_ver = BTreeMap::new();
        for inst in &s.versions {
            by_ver
                .entry(inst.version.clone())
                .or_insert_with(|| inst.bin_dir.clone());
        }
        if !s.default_version.is_empty()
            && let Some(dir) = by_ver.get(&s.default_version)
        {
            defaults_map.insert(s.id.clone(), dir.clone());
        } else if let Some(first) = s.versions.first() {
            defaults_map.insert(s.id.clone(), first.bin_dir.clone());
        }
        version_map.insert(s.id.clone(), by_ver);
    }

    let index_path = ws.shims_dir.join("runtime-map.json");
    save_json_atomic(
        &index_path,
        &json!({
            "defaults": defaults_map,
            "versions": version_map,
        }),
    )?;

    let mut created_shims = Vec::new();
    for s in &summaries {
        let Some(default_bin_dir) = defaults_map.get(&s.id) else {
            continue;
        };
        for &bin in extra_bins_for_lang(&s.id) {
            let target_bin = Path::new(default_bin_dir).join(format!("{bin}{}", exe_suffix()));
            if !target_bin.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                let shim_path = ws.shims_dir.join(bin);
                let map_json = index_path.to_string_lossy();
                let template = r#"#!/bin/sh
# Managed by MIPO DevStack — resolves per-project runtime version before global fallback
MIPO_MAP="__MIPO_MAP__"
TARGET_BIN=""
if command -v python3 >/dev/null 2>&1; then
  TARGET_BIN="$(python3 -c 'import json,os,sys
lang,bin_name,map_p=sys.argv[1],sys.argv[2],sys.argv[3]
data=json.load(open(map_p))
ver_map=data.get("versions",{}).get(lang,{})
d=os.getcwd()
wanted=""
while True:
  envp=os.path.join(d,".mipo-env.json")
  if os.path.isfile(envp):
    try:
      wanted=str(json.load(open(envp)).get("runtimes",{}).get(lang,"")).strip()
    except Exception: pass
    if wanted: break
  for fn,l in [(".nvmrc","node"),(".node-version","node"),(".php-version","php"),(".python-version","python")]:
    if l==lang and os.path.isfile(os.path.join(d,fn)):
      wanted=open(os.path.join(d,fn)).readline().strip().lstrip("v")
      if wanted: break
  if wanted: break
  parent=os.path.dirname(d)
  if parent==d: break
  d=parent
chosen=""
if wanted:
  for k,bd in ver_map.items():
    if k==wanted or k.startswith(wanted+"."):
      cand=os.path.join(bd,bin_name)
      if os.path.isfile(cand): chosen=cand; break
print(chosen)' "__LANG__" "__BIN__" "$MIPO_MAP" 2>/dev/null)"
fi
if [ -n "$TARGET_BIN" ] && [ -x "$TARGET_BIN" ]; then
  exec "$TARGET_BIN" "$@"
fi
exec "__FALLBACK__" "$@"
"#;
                let script = template
                    .replace("__MIPO_MAP__", &map_json)
                    .replace("__LANG__", &s.id)
                    .replace("__BIN__", bin)
                    .replace("__FALLBACK__", &target_bin.to_string_lossy());
                fs::write(&shim_path, script).map_err(|e| e.to_string())?;
                set_executable_file_mode(&shim_path);
                created_shims.push(shim_path.to_string_lossy().into_owned());
            }
            #[cfg(windows)]
            {
                let shim_path = ws.shims_dir.join(format!("{bin}.cmd"));
                let script = format!(
                    "@echo off\r\n\"{}\" %*\r\n",
                    target_bin.to_string_lossy()
                );
                fs::write(&shim_path, script).map_err(|e| e.to_string())?;
                created_shims.push(shim_path.to_string_lossy().into_owned());
            }
        }
    }

    let shims_dir_str = ws.shims_dir.to_string_lossy().into_owned();
    let export_snippet = if cfg!(windows) {
        format!("$env:PATH = \"{shims_dir_str};\" + $env:PATH")
    } else {
        format!("export PATH=\"{shims_dir_str}:$PATH\"")
    };

    Ok(json!({
        "shimsDir": shims_dir_str,
        "count": created_shims.len(),
        "shims": created_shims,
        "shellExport": export_snippet,
    }))
}

pub fn list_php_extensions(php_bin: &str) -> Result<Value, String> {
    let exe = Path::new(php_bin);
    if !exe.is_file() {
        return Err(format!("PHP binary not found: {php_bin}"));
    }
    let m_out = command_hidden(exe).args(["-m"]).output().map_err(|e| e.to_string())?;
    let mut loaded = BTreeSet::new();
    for line in String::from_utf8_lossy(&m_out.stdout).lines() {
        let t = line.trim();
        if !t.is_empty() && !t.starts_with('[') {
            loaded.insert(t.to_string());
        }
    }

    let ini_out = command_hidden(exe)
        .args(["--ini"])
        .output()
        .map_err(|e| e.to_string())?;
    let ini_raw = String::from_utf8_lossy(&ini_out.stdout);
    let ini_path = ini_raw
        .lines()
        .find_map(|l| l.split("Loaded Configuration File:").nth(1))
        .map(str::trim)
        .filter(|s| *s != "(none)" && !s.is_empty())
        .unwrap_or("")
        .to_string();

    let mut items: Vec<PhpExtensionInfo> = loaded
        .iter()
        .map(|name| PhpExtensionInfo {
            name: name.clone(),
            enabled: true,
            line_hint: "loaded".into(),
        })
        .collect();

    if !ini_path.is_empty()
        && let Ok(ini_txt) = fs::read_to_string(&ini_path)
    {
        for line in ini_txt.lines() {
            let trimmed = line.trim();
            if let Some(commented) = trimmed.strip_prefix(';').map(str::trim)
                && let Some(ext) = commented
                    .strip_prefix("extension=")
                    .or_else(|| commented.strip_prefix("zend_extension="))
            {
                let clean = ext.trim().trim_matches('"').trim_end_matches(".so").trim_end_matches(".dll").to_string();
                if !clean.is_empty() && !loaded.contains(&clean) {
                    items.push(PhpExtensionInfo {
                        name: clean,
                        enabled: false,
                        line_hint: ini_path.clone(),
                    });
                }
            }
        }
    }

    Ok(json!({
        "iniPath": ini_path,
        "extensions": items,
    }))
}

pub fn toggle_php_extension(ini_path: &str, ext_name: &str, enable: bool) -> Result<bool, String> {
    let p = Path::new(ini_path);
    if !p.is_file() {
        return Err(format!("php.ini not found: {ini_path}"));
    }
    let raw = fs::read_to_string(p).map_err(|e| e.to_string())?;
    let mut changed = false;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let norm = trimmed.trim_start_matches(';').trim();
        let matches = norm
            .strip_prefix("extension=")
            .or_else(|| norm.strip_prefix("zend_extension="))
            .is_some_and(|rhs| {
                let val = rhs.trim().trim_matches('"');
                val == ext_name || val.trim_end_matches(".so") == ext_name || val.trim_end_matches(".dll") == ext_name
            });
        if matches {
            changed = true;
            if enable {
                out.push(norm.to_string());
            } else if trimmed.starts_with(';') {
                out.push(trimmed.to_string());
            } else {
                out.push(format!(";{trimmed}"));
            }
        } else {
            out.push(line.to_string());
        }
    }
    if !changed && enable {
        out.push(format!("extension={ext_name}"));
    }
    fs::write(p, out.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(true)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_project_versions_with_mipo_env_priority() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(".nvmrc"), "v20.11.0\n").unwrap();
        fs::write(tmp.path().join(".php-version"), "8.2\n").unwrap();
        fs::write(tmp.path().join("go.mod"), "module example.com/app\n\ngo 1.24.0\n").unwrap();
        write_project_runtime(tmp.path(), "php", "8.3", Some("stk-1")).unwrap();

        let map = resolve_project_runtimes(tmp.path());
        assert_eq!(map.get("node").map(String::as_str), Some("20.11.0"));
        assert_eq!(map.get("php").map(String::as_str), Some("8.3"));
        assert_eq!(map.get("go").map(String::as_str), Some("1.24.0"));
    }

    #[test]
    fn generates_shim_index_without_crashing() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let st = DevStackState::default();
        let res = generate_shims(&ws, &st).unwrap();
        assert!(ws.shims_dir.join("runtime-map.json").is_file());
        assert!(res.get("shellExport").is_some());
    }
}
