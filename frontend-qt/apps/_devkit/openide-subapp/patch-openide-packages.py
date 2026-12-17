#!/usr/bin/env python3
"""Patch cached mipo.openide .mipoapp packages for MIPO HUB:
1. Expose window.__mipoNativeBridge from #mipo_bridge, #mipo_bridge_token, and #mipo_win_id in boot.js
   for:
   - Native OS file/folder/save dialogs (including Windows WSL \\\\wsl.localhost\\\\... paths)
   - Cross-platform PhpStorm-style native multi-window management (/v1/window/*)
   - Live window title & active project sync with MIPO host OS windows
2. Patch web-dist/assets/platformInfo-*.js so OpenIDE's window_* IPC commands and plugin:window|* calls
   route cleanly through window.__mipoNativeBridge when hosted inside MIPO HUB (while preserving
   100% isolated per-window WebSocket sessions, editors, terminals, and Agent contexts).
3. Remove the 60-second startup timeout error watchdog from boot.js and never cover an
   already-rendered #root UI with a boot-error overlay.
4. Sync 10-language manifest.json / mipo-app.json metadata, bump version, and recompute
   checksums.json while preserving Unix executable permissions on server/openide-server.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile
from pathlib import Path

TARGETS = ("macos-arm64", "macos-x64", "windows-x64", "linux-x64")

PRE_PAINT_OLD_MARKERS = (
    "/* MIPO Host Theme & Locale Pre-Paint Sync */",
    "/* MIPO Host Theme, Locale & Native Dialog Bridge Sync */",
    "/* MIPO Host Theme, Locale, Multi-Window & Native Dialog Bridge Sync */",
)

NEW_PRE_PAINT_BLOCK = r"""/* MIPO Host Theme, Locale, Multi-Window & Native Dialog Bridge Sync */
(() => {
  try {
    const hash = window.location.hash ? window.location.hash.slice(1) : "";
    const params = new URLSearchParams(hash);
    const ht = params.get("mipo_theme");
    const hl = params.get("mipo_locale");
    const hb = params.get("mipo_bridge");
    const hbt = params.get("mipo_bridge_token");
    const hwid = params.get("mipo_win_id");
    if (ht === "dark" || ht === "light") sessionStorage.setItem("mipo.host.theme", ht);
    if (hl) sessionStorage.setItem("mipo.host.locale", hl);
    if (hb && /^http:\/\/(?:127\.0\.0\.1|localhost):\d+$/.test(hb)) {
      sessionStorage.setItem("mipo.host.bridge", hb);
    }
    if (hbt) sessionStorage.setItem("mipo.host.bridgeToken", hbt);
    if (hwid) sessionStorage.setItem("mipo.host.windowId", hwid);
    if (ht || hl || hb || hbt || hwid) {
      params.delete("mipo_theme");
      params.delete("mipo_locale");
      params.delete("mipo_bridge");
      params.delete("mipo_bridge_token");
      params.delete("mipo_win_id");
      const rest = params.toString();
      window.history.replaceState(null, "", window.location.pathname + window.location.search + (rest ? "#" + rest : ""));
    }
    const activeTheme = sessionStorage.getItem("mipo.host.theme");
    if (activeTheme === "dark" || activeTheme === "light") {
      document.documentElement.dataset.theme = activeTheme;
      document.documentElement.style.background = activeTheme === "dark" ? "#070b16" : "#f3f6fc";
    }
  } catch {}
  let wslCache = null;
  const postJson = async (path, body) => {
    const url = window.__mipoNativeBridge.url;
    const token = window.__mipoNativeBridge.token;
    if (!url || !token) return null;
    try {
      const resp = await fetch(url + path, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Mipo-Bridge-Token": token,
        },
        body: JSON.stringify(body || {}),
      });
      if (!resp.ok) return null;
      return await resp.json();
    } catch {
      return null;
    }
  };
  const getJson = async (path) => {
    const url = window.__mipoNativeBridge.url;
    const token = window.__mipoNativeBridge.token;
    if (!url || !token) return null;
    try {
      const resp = await fetch(url + path, {
        headers: { "X-Mipo-Bridge-Token": token },
      });
      if (!resp.ok) return null;
      return await resp.json();
    } catch {
      return null;
    }
  };
  window.__mipoNativeBridge = {
    get url() {
      try { return sessionStorage.getItem("mipo.host.bridge") || ""; } catch { return ""; }
    },
    get token() {
      try { return sessionStorage.getItem("mipo.host.bridgeToken") || ""; } catch { return ""; }
    },
    get windowId() {
      try { return sessionStorage.getItem("mipo.host.windowId") || "main"; } catch { return "main"; }
    },
    get available() {
      return Boolean(this.url && this.token);
    },
    async pickPath(opts) {
      return await postJson("/v1/dialog/pick", opts || {});
    },
    async listWslDistros() {
      if (wslCache) return wslCache;
      const res = await getJson("/v1/wsl/distros");
      if (!res) return { ok: false, platform: "", distros: [] };
      wslCache = res;
      return wslCache;
    },
    async openWindow(opts) {
      return await postJson("/v1/window/open", {
        ...(opts || {}),
        sourceWindowId: this.windowId,
        baseUrl: window.location.origin,
      });
    },
    async updateWindow(opts) {
      return await postJson("/v1/window/update", {
        ...(opts || {}),
        windowId: this.windowId,
      });
    },
    async focusWindow(opts) {
      return await postJson("/v1/window/focus", {
        ...(opts || {}),
        sourceWindowId: this.windowId,
      });
    },
    async listWindows() {
      return (await getJson("/v1/window/list")) || { ok: false, windows: [] };
    },
    async cycleWindow(forward) {
      return await postJson("/v1/window/cycle", {
        windowId: this.windowId,
        forward: Boolean(forward),
      });
    },
    async windowAction(action) {
      return await postJson("/v1/window/action", {
        windowId: this.windowId,
        action: String(action || ""),
      });
    },
    async importIdeaProject(projectDir, force) {
      return await postJson("/v1/idea/import", {
        projectDir: String(projectDir || ""),
        force: Boolean(force),
      });
    },
  };
  // Intercept same-origin window.open() so OpenIDE "Open in New Window" opens a genuine
  // MIPO-owned native OS window instead of being blocked by embedded WebView popups.
  const origWindowOpen = window.open;
  window.open = function(url, target, features) {
    try {
      const bridge = window.__mipoNativeBridge;
      if (bridge && bridge.available && url) {
        const parsed = new URL(String(url), window.location.href);
        if (parsed.origin === window.location.origin) {
          const proj = parsed.searchParams.get("project") || "";
          const wLabel = parsed.searchParams.get("window") || "";
          bridge.openWindow({
            url: parsed.toString(),
            project: proj,
            windowLabel: wLabel,
            newWindow: true,
          });
          return { closed: false, focus() {}, close() {} };
        }
      }
    } catch {}
    return typeof origWindowOpen === "function" ? origWindowOpen.call(window, url, target, features) : null;
  };
  // Sync <title> changes to the native OS window title (for taskbar/Dock/window switcher previews).
  let titleTimer = null;
  let lastSyncedTitle = "";
  const syncTitle = () => {
    const bridge = window.__mipoNativeBridge;
    if (!bridge || !bridge.available) return;
    const t = String(document.title || "").trim();
    if (!t || t === lastSyncedTitle) return;
    lastSyncedTitle = t;
    bridge.updateWindow({ title: t });
  };
  const observeTitle = () => {
    syncTitle();
    const head = document.head || document.documentElement;
    if (!head) return;
    try {
      const mo = new MutationObserver(() => {
        if (titleTimer) clearTimeout(titleTimer);
        titleTimer = setTimeout(syncTitle, 80);
      });
      mo.observe(head, { subtree: true, childList: true, characterData: true });
    } catch {}
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", observeTitle, { once: true });
  else observeTitle();
})();
"""


def check_js_syntax(code: str, label: str, is_module: bool = False) -> None:
    cmd = ["node", "--input-type=module", "--check"] if is_module else ["node", "--check"]
    res = subprocess.run(cmd, input=code, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"JS syntax check failed for {label}:\n{res.stderr}")


def patch_boot_js(src: str) -> str:
    # 1. Replace pre-paint sync IIFE with extended bridge + multi-window sync IIFE
    marker_idx = -1
    for mk in PRE_PAINT_OLD_MARKERS:
        pos = src.find(mk)
        if pos >= 0:
            marker_idx = pos
            break
    global_idx = src.find("/* global document, localStorage, navigator, window */")
    if marker_idx >= 0 and global_idx > marker_idx:
        src = NEW_PRE_PAINT_BLOCK + src[global_idx:]
    elif "window.__mipoNativeBridge" not in src:
        src = NEW_PRE_PAINT_BLOCK + src

    # 1b. Respect mipo.host.locale in boot.js error screen
    old_zh = 'const zh = navigator.language.toLowerCase().startsWith("zh");'
    new_zh = 'const zh = ((() => { try { return sessionStorage.getItem("mipo.host.locale") || ""; } catch { return ""; } })() || navigator.language || "").toLowerCase().startsWith("zh");'
    if old_zh in src:
        src = src.replace(old_zh, new_zh, 1)

    # 2. Guard show(reason) so it never covers an already-rendered #root UI
    old_show = "  const show = (reason) => {\n    if (failed || ready) return;"
    new_show = (
        "  const show = (reason) => {\n"
        "    const rootEl = document.getElementById(\"root\");\n"
        "    if (rootEl && rootEl.childElementCount > 0) {\n"
        "      ready = true;\n"
        "      document.getElementById(\"splash\")?.remove();\n"
        "      return;\n"
        "    }\n"
        "    if (failed || ready) return;"
    )
    if old_show in src:
        src = src.replace(old_show, new_show, 1)

    # 3. Disable the 60-second startup timeout watchdog completely & auto-dismiss splash once #root renders
    arm_pattern = re.compile(
        r"  const arm = \(\) => \{\n"
        r"    if \(failed \|\| ready \|\| timer !== undefined \|\| document\.hidden \|\| questions > 0\) return;\n"
        r"    armedAt = Date\.now\(\);\n"
        r"    timer = window\.setTimeout\(\n"
        r"      \(\) => show\(rejection === undefined \? text\.timeout : `\$\{text\.timeout\}\\n\\nUnhandled rejection: \$\{rejection\}`\),\n"
        r"      remaining,\n"
        r"    \);\n"
        r"  \};"
    )
    arm_replacement = (
        "  // MIPO patch: do not fail startup with a 60s timeout screen.\n"
        "  const arm = () => {};\n"
        "  const watchRoot = () => {\n"
        "    const rootEl = document.getElementById(\"root\");\n"
        "    if (!rootEl) return;\n"
        "    if (rootEl.childElementCount > 0) { onReady(); document.getElementById(\"splash\")?.remove(); return; }\n"
        "    try {\n"
        "      const mo = new MutationObserver(() => {\n"
        "        if (rootEl.childElementCount > 0) {\n"
        "          mo.disconnect();\n"
        "          onReady();\n"
        "          document.getElementById(\"splash\")?.remove();\n"
        "        }\n"
        "      });\n"
        "      mo.observe(rootEl, { childList: true });\n"
        "    } catch {}\n"
        "  };\n"
        "  if (document.readyState === \"loading\") document.addEventListener(\"DOMContentLoaded\", watchRoot, { once: true });\n"
        "  else watchRoot();"
    )
    if "  const arm = () => {};" not in src:
        new_src, count = arm_pattern.subn(arm_replacement, src, count=1)
        if count != 1:
            raise RuntimeError("Failed to patch 60s timeout watchdog in web-dist/boot.js")
        src = new_src
    check_js_syntax(src, "web-dist/boot.js", is_module=False)
    return src


def patch_choose_path_js(src: str) -> str:
    if "__mipoPick" in src and src.count("__mipoPick") >= 4:
        return src
    expected = (
        'async function s(t,r){if(!e()||r?.aborted)return null;if(a())return(await i?.({...t,signal:r}))?.[0]??null;'
    )
    if expected not in src:
        raise RuntimeError("Unexpected choosePath single-open signature in openIDE bundle")

    helper = (
        'async function __mipoPick(opts,sig){'
        'if(r())return{used:!1};'
        'let b=globalThis.__mipoNativeBridge;'
        'if(!b||!b.available)return{used:!1};'
        'let res=await b.pickPath(opts);'
        'if(!res||res.ok!==!0)return{used:!1};'
        'if(sig?.aborted)return{used:!0,cancelled:!0,path:null,paths:[]};'
        'return{used:!0,cancelled:!!res.cancelled,path:res.path??null,paths:Array.isArray(res.paths)?res.paths:(res.path?[res.path]:[])};'
        '}'
    )

    out = src.replace(
        'function o(e){return i=e,()=>{i===e&&(i=null)}}',
        'function o(e){return i=e,()=>{i===e&&(i=null)}}' + helper,
        1,
    )
    out = out.replace(
        'async function s(t,r){if(!e()||r?.aborted)return null;if(a())return(await i?.({...t,signal:r}))?.[0]??null;',
        'async function s(t,nSig){if(!e()||nSig?.aborted)return null;if(a()){let m=await __mipoPick({...t,multiple:!1,save:!1},nSig);if(m.used)return m.cancelled?null:m.path;return(await i?.({...t,signal:nSig}))?.[0]??null;}',
        1,
    )
    out = out.replace(
        'if(r?.aborted)return null;let s=await o({...t,multiple:!1,defaultPath:t.defaultPath||void 0});return(Array.isArray(s)?s[0]:s)??null}',
        'if(nSig?.aborted)return null;let s=await o({...t,multiple:!1,defaultPath:t.defaultPath||void 0});return(Array.isArray(s)?s[0]:s)??null}',
        1,
    )
    out = out.replace(
        'async function c(t){if(!e())return[];if(a())return await i?.({...t,multiple:!0})??[];',
        'async function c(t){if(!e())return[];if(a()){let m=await __mipoPick({...t,multiple:!0,save:!1});if(m.used)return m.cancelled?[]:m.paths;return await i?.({...t,multiple:!0})??[];}',
        1,
    )
    out = out.replace(
        'async function l(e,t){if(t?.aborted)return null;if(a())return(await i?.({...e,directory:!1,save:!0,...t&&{signal:t}}))?.[0]??null;',
        'async function l(e,t){if(t?.aborted)return null;if(a()){let m=await __mipoPick({...e,directory:!1,multiple:!1,save:!0},t);if(m.used)return m.cancelled?null:m.path;return(await i?.({...e,directory:!1,save:!0,...t&&{signal:t}}))?.[0]??null;}',
        1,
    )
    if "__mipoPick" not in out or out.count("__mipoPick") < 4:
        raise RuntimeError("Failed to patch all 3 pick functions in choosePath bundle")
    check_js_syntax(out, "choosePath.js", is_module=True)
    return out


def patch_platform_info_js(src: str) -> str:
    if "__mipoHandleWindowCmd" in src:
        check_js_syntax(src, "platformInfo.js", is_module=True)
        return src

    # 1. Hook plugin:window|set_title and window control actions inside O(t,n)
    old_title = 'case`plugin:window|set_title`:return typeof n.title==`string`&&(document.title=n.title),null;'
    new_title = (
        'case`plugin:window|set_title`:return typeof n.title==`string`&&(document.title=n.title,'
        'window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.updateWindow({title:n.title,windowLabel:e})),null;'
    )
    if old_title not in src:
        raise RuntimeError("Unexpected plugin:window|set_title signature in platformInfo bundle")
    out = src.replace(old_title, new_title, 1)

    old_focus = 'case`plugin:window|set_focus`:return window.focus(),null;'
    new_focus = (
        'case`plugin:window|set_focus`:return window.focus(),window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`focus`),null;'
        'case`plugin:window|minimize`:return window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`minimize`),null;'
        'case`plugin:window|unminimize`:return window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`unminimize`),null;'
        'case`plugin:window|maximize`:return window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`maximize`),null;'
        'case`plugin:window|toggle_maximize`:return window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`toggleMaximize`),null;'
        'case`plugin:window|close`:return window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.windowAction(`close`),null;'
    )
    if old_focus not in out:
        raise RuntimeError("Unexpected plugin:window|set_focus signature in platformInfo bundle")
    out = out.replace(old_focus, new_focus, 1)

    # 2. Hook OpenIDE window_* IPC commands & project open/close tracking in __TAURI_INTERNALS__.invoke
    old_invoke = (
        'Object.assign(window,{__TAURI_INTERNALS__:{invoke:(e,t)=>{let n=t??{};'
        'if(e.startsWith(`plugin:`)){let t=O(e,n);if(t!==void 0)return Promise.resolve(t)}'
    )
    window_cmd_helper = (
        'let __mipoPendingOpenFiles=(()=>{try{return new URLSearchParams(window.location.search).getAll(`openFile`).filter(Boolean)}catch{return[]}})();'
        'const __mipoIdeaImported=new Set;'
        'const __mipoSyncIdeaProject=(projPath)=>{'
        'const b=window.__mipoNativeBridge;'
        'const p=String(projPath||``).trim();'
        'if(!b||!b.available||!p||__mipoIdeaImported.has(p))return;'
        '__mipoIdeaImported.add(p);'
        'b.importIdeaProject(p,!1).then(async res=>{'
        'if(!res||!res.ok||!res.detected)return;'
        'const inv=(c,a)=>window.__TAURI_INTERNALS__?.invoke?window.__TAURI_INTERNALS__.invoke(c,a):Promise.reject();'
        'if(res.imported){'
        'try{'
        'const cur=await inv(`settings_get`,{}).catch(()=>null);'
        'const curGlobal=await inv(`settings_get_global`,{}).catch(()=>null);'
        'if(Array.isArray(res.sshConfigs)&&res.sshConfigs.length>0){'
        'const existingSsh=Array.isArray(curGlobal?.ssh?.configs)?curGlobal.ssh.configs:[];'
        'const seen=new Set(existingSsh.map(x=>String(x?.name||x?.id||``)));'
        'const merged=[...existingSsh];'
        'for(const sc of res.sshConfigs){'
        'const k=String(sc?.name||sc?.id||``);'
        'if(!k||seen.has(k))continue;'
        'seen.add(k);'
        'merged.push({id:String(sc.id||k),name:String(sc.name||k),host:String(sc.host||``),port:Number(sc.port||22),user:String(sc.user||``),auth:String(sc.auth||sc.authType||`password`),keyFile:String(sc.keyFile||sc.privateKeyPath||``)});'
        '}'
        'if(merged.length>existingSsh.length)await inv(`settings_set`,{scope:`global`,key:`ssh.configs`,value:merged}).catch(()=>{});'
        '}'
        'if(Array.isArray(res.deploymentServers)&&res.deploymentServers.length>0){'
        'const existingSrv=Array.isArray(cur?.deployment?.servers)?cur.deployment.servers:[];'
        'const seenSrv=new Set(existingSrv.map(x=>String(x?.name||x?.id||``)));'
        'const mergedSrv=[...existingSrv];'
        'for(const srv of res.deploymentServers){'
        'const k=String(srv?.name||srv?.id||``);'
        'if(!k||seenSrv.has(k))continue;'
        'seenSrv.add(k);'
        'mergedSrv.push(srv);'
        '}'
        'if(mergedSrv.length>existingSrv.length)await inv(`settings_set`,{scope:`project`,key:`deployment.servers`,value:mergedSrv}).catch(()=>{});'
        'if(res.defaultServerId&&!cur?.deployment?.defaultServer)await inv(`settings_set`,{scope:`project`,key:`deployment.defaultServer`,value:String(res.defaultServerId)}).catch(()=>{});'
        '}'
        'if(Array.isArray(res.excludedFolders)&&res.excludedFolders.length>0){'
        'const existingEx=Array.isArray(cur?.files?.exclude)?cur.files.exclude:[];'
        'const seenEx=new Set(existingEx);'
        'const mergedEx=[...existingEx];'
        'for(const ex of res.excludedFolders){'
        'const pat=String(ex||``).replace(/^\\/+|\\/+$/g,``);'
        'if(!pat)continue;'
        'const glob=`**/`+pat;'
        'if(!seenEx.has(glob)&&!seenEx.has(pat)){seenEx.add(glob);mergedEx.push(glob);}'
        '}'
        'if(mergedEx.length>existingEx.length)await inv(`settings_set`,{scope:`project`,key:`files.exclude`,value:mergedEx}).catch(()=>{});'
        '}'
        'if(Number(res.indentSize)>0){'
        'await inv(`settings_set`,{scope:`project`,key:`editor.tabSize`,value:Number(res.indentSize)}).catch(()=>{});'
        'await inv(`settings_set`,{scope:`project`,key:`editor.insertSpaces`,value:!Boolean(res.useTabs)}).catch(()=>{});'
        '}'
        'const sources=await inv(`run_import_sources`,{}).catch(()=>[]);'
        'if(Array.isArray(sources)&&sources.includes(`jetbrains`)){'
        'const existingRuns=await inv(`run_list`,{}).catch(()=>[]);'
        'const existingList=Array.isArray(existingRuns)?existingRuns:(Array.isArray(existingRuns?.configs)?existingRuns.configs:[]);'
        'const imp=await inv(`run_import_configs`,{source:`jetbrains`,existing:existingList}).catch(()=>null);'
        'if(imp&&Array.isArray(imp.imported)&&imp.imported.length>0){'
        'const added=imp.imported.map(x=>x?.config).filter(Boolean);'
        'if(added.length>0)await inv(`run_save_configs`,{configs:[...existingList,...added],removedDetectedIds:[]}).catch(()=>{});'
        '}'
        '}'
        '}catch{}'
        '}'
        '}).catch(()=>{});'
        '};'
        'const __mipoHandleWindowCmd=(cmd,args)=>{'
        'const b=window.__mipoNativeBridge;'
        'if(!b||!b.available)return void 0;'
        'const wl=r.getState().windowLabel||e;'
        'if(cmd===`window_new`)return b.openWindow({newWindow:!0,blank:!0}).then(()=>({kind:`opened`}));'
        'if(cmd===`window_open_project`){'
        'const p=String(args.path??``),nw=Boolean(args.newWindow),files=Array.isArray(args.files)?args.files:[];'
        'if(nw)return b.openWindow({project:p,files,newWindow:!0}).then(res=>(res&&res.kind)?res:{kind:`opened`});'
        'return b.focusWindow({project:p,onlyOtherWindow:!0}).then(res=>(res&&res.focused)?{kind:`focused`}:{kind:`current`});'
        '}'
        'if(cmd===`window_open_remote`){'
        'const p=String(args.path??``),nw=Boolean(args.newWindow),remote=args.target??null;'
        'if(nw)return b.openWindow({project:p,remote,newWindow:!0}).then(res=>(res&&res.kind)?res:{kind:`opened`});'
        'return b.focusWindow({project:p,remote,onlyOtherWindow:!0}).then(res=>(res&&res.focused)?{kind:`focused`}:{kind:`current`});'
        '}'
        'if(cmd===`window_open_file_in_new_window`){'
        'const p=String(args.project??``),f=args.file?String(args.file):``;'
        'return b.openWindow({project:p,files:f?[f]:[],newWindow:!0}).then(res=>(res&&res.kind)?res:{kind:`opened`});'
        '}'
        'if(cmd===`window_open_projects`){'
        'return b.listWindows().then(res=>{'
        'const ws=Array.isArray(res?.windows)?res.windows:[];'
        'const seen=new Set;'
        'const norm=p=>{let s=String(p||``).trim().replace(/\\\\/g,`/`);if(/^\\/\\/\\?\\/unc\\//i.test(s))s=`//`+s.slice(8);else if(/^\\/\\/\\?\\//.test(s))s=s.slice(4);while(s.length>1&&s.endsWith(`/`)&&!/^[a-zA-Z]:\\/$/.test(s))s=s.slice(0,-1);return/^(?:[a-zA-Z]:|\\/\\/)/.test(s)?s.toLowerCase():s;};'
        'const out=[];'
        'for(const w of ws){'
        'if(!w||!w.project)continue;'
        'const k=norm(w.project);'
        'if(!k||seen.has(k))continue;'
        'seen.add(k);'
        'out.push({root:String(w.project),name:String(w.projectName||w.project.replace(/[\\\\/]+$/,``).split(/[\\\\/]/).pop()||w.title||`MIPO openIDE`),label:String(w.windowLabel||w.windowId||`main`),remote:w.remote||null,active:Boolean(w.active),windowId:String(w.windowId||``)});'
        '}'
        'return out;'
        '});'
        '}'
        'if(cmd===`window_cycle`)return b.cycleWindow(Boolean(args.forward)).then(()=>null);'
        'if(cmd===`window_take_launch`&&__mipoPendingOpenFiles.length>0){'
        'const fl=__mipoPendingOpenFiles.slice();__mipoPendingOpenFiles=[];'
        'return Promise.resolve({files:fl,positions:[]});'
        '}'
        'if(cmd===`project_open`&&args.path){const pp=String(args.path);b.updateWindow({project:pp,windowLabel:wl});setTimeout(()=>__mipoSyncIdeaProject(pp),900);}'
        'else if(cmd===`project_close`){b.updateWindow({project:``,clearProject:!0,windowLabel:wl});}'
        'return void 0;'
        '};'
    )
    new_invoke = (
        window_cmd_helper
        + 'Object.assign(window,{__TAURI_INTERNALS__:{invoke:(e,t)=>{let n=t??{};'
        + 'if(e.startsWith(`plugin:`)){let t=O(e,n);if(t!==void 0)return Promise.resolve(t)}'
        + 'let __mw=__mipoHandleWindowCmd(e,n);if(__mw!==void 0)return __mw;'
    )
    if old_invoke not in out:
        raise RuntimeError("Unexpected __TAURI_INTERNALS__.invoke signature in platformInfo bundle")
    out = out.replace(old_invoke, new_invoke, 1)

    # 3. Sync initial windowLabel & project on WebSocket ready (never overwrite existing project with empty string)
    old_ready = 'r.setState({active:!0,status:`connected`,windowLabel:t.window,serverHome:t.server.home,serverOs:t.server.os})'
    new_ready = (
        'r.setState({active:!0,status:`connected`,windowLabel:t.window,serverHome:t.server.home,serverOs:t.server.os}),'
        '(()=>{const ip=(new URLSearchParams(window.location.search).get(`project`)||``).trim();'
        'const payload={windowLabel:t.window,title:document.title||`MIPO openIDE`};'
        'if(ip)payload.project=ip;'
        'window.__mipoNativeBridge?.available&&window.__mipoNativeBridge.updateWindow(payload);'
        'if(ip)setTimeout(()=>__mipoSyncIdeaProject(ip),1200);})()'
    )
    if old_ready not in out:
        raise RuntimeError("Unexpected WebSocket ready signature in platformInfo bundle")
    out = out.replace(old_ready, new_ready, 1)

    check_js_syntax(out, "platformInfo.js", is_module=True)
    return out


def patch_project_store_js(src: str) -> str:
    if "__mipoBridgeProjectSync" in src:
        check_js_syntax(src, "project.js", is_module=True)
        return src
    marker = 'D.subscribe(e=>r(`projectOpening`,e.openingPath!==null));'
    if marker not in src:
        raise RuntimeError("Unexpected project store subscribe signature in project bundle")
    replacement = (
        marker
        + 'let __mipoBridgeProjectSync=``;'
        + 'D.subscribe(e=>{'
        + 'const b=window.__mipoNativeBridge;'
        + 'if(!b||!b.available)return;'
        + 'const p=String(e?.project?.root||``).trim();'
        + 'if(p&&p!==__mipoBridgeProjectSync){__mipoBridgeProjectSync=p;b.updateWindow({project:p});}'
        + '});'
    )
    out = src.replace(marker, replacement, 1)
    check_js_syntax(out, "project.js", is_module=True)
    return out


def patch_project_popup_js(src: str) -> str:
    if "__mipoIdeaProjectPopup" in src:
        check_js_syntax(src, "ProjectPopup.js", is_module=True)
        return src

    # Add project store import so the active window's open project is always included in Open Projects
    old_import = 'import{i as _}from"./projectWindow-DI1tEaYJ.js";'
    new_import = (
        old_import
        + 'import{h as __mipoUseProject}from"./project-BKsXj17l.js";'
    )
    if old_import not in src:
        raise RuntimeError("Unexpected ProjectPopup import signature")
    out = src.replace(old_import, new_import, 1)

    # Replace the ProjectPopup component body with IntelliJ IDEA-style section rendering:
    # Actions -> Separator -> Open Projects (all open windows, deduplicated, current highlighted)
    #         -> Separator -> Recent Projects (strictly deduplicated, excluding open projects, clean paths).
    old_fn_start = 'function I({anchor:e,onClose:r}){'
    old_fn_end = 'function L({first:e,children:t}){'
    start_idx = out.find(old_fn_start)
    end_idx = out.find(old_fn_end)
    if start_idx < 0 or end_idx <= start_idx:
        raise RuntimeError("Unexpected ProjectPopup function boundaries")

    new_fn = r"""/* __mipoIdeaProjectPopup */
function __mipoNormProjPath(raw){
  let s=String(raw||``).trim().replace(/\\/g,`/`);
  if(/^\/\/\?\/unc\//i.test(s))s=`//`+s.slice(8);
  else if(/^\/\/\?\//.test(s))s=s.slice(4);
  while(s.length>1&&s.endsWith(`/`)&&!/^[a-zA-Z]:\/$/.test(s))s=s.slice(0,-1);
  if(/^(?:[a-zA-Z]:|\/\/)/.test(s))s=s.toLowerCase();
  return s;
}
function __mipoPrettyProjPath(raw){
  let s=String(raw||``);
  if(/^\/\/\?\/unc\//i.test(s)||/^\\\\\?\\unc\\/i.test(s))return`\\\\`+s.slice(8).replace(/\//g,`\\`);
  if(/^\/\/\?\//.test(s)||/^\\\\\?\\/.test(s))return s.slice(4);
  return s;
}
function I({anchor:e,onClose:r}){
  let i=p(e=>e.actions),a=A(e=>e.projects),l=A(e=>e.groups),S=A(e=>e.home),C=F(),
      curProj=__mipoUseProject(e=>e.project),
      [T,O]=(0,j.useState)(``),[k,I]=(0,j.useState)(-1),R=(0,j.useRef)(null);
  (0,j.useEffect)(()=>void E(),[]);
  let {V,actionItems,openItems,recentItems,defaultIndex}=(0,j.useMemo)(()=>{
    let toKey=it=>it.remote?`remote:${h(it.remote,it.root)}`:__mipoNormProjPath(it.root);
    let recKey=it=>g(it.path)?`remote:${it.path}`:__mipoNormProjPath(it.path);
    let recByKey=new Map;
    let dedupRecent=[];
    for(let item of a){
      let rk=recKey(item);
      if(!rk||recByKey.has(rk))continue;
      let cleaned={...item,path:item.path};
      recByKey.set(rk,cleaned);
      dedupRecent.push(cleaned);
    }
    let openRaw=[];
    let openSeen=new Set;
    let curKey=curProj?.root?__mipoNormProjPath(curProj.root):``;
    if(curProj?.root&&curKey){
      openSeen.add(curKey);
      openRaw.push({root:curProj.root,name:curProj.name||curProj.root.replace(/[\\/]+$/,``).split(/[\\/]/).pop()||curProj.root,remote:null,isCurrent:!0});
    }
    for(let w of C){
      if(!w||!w.root)continue;
      let wk=toKey(w);
      if(!wk||openSeen.has(wk))continue;
      openSeen.add(wk);
      openRaw.push({...w,isCurrent:!1});
    }
    let openProjs=openRaw.map(w=>{
      let wk=toKey(w);
      let fullPath=w.remote?h(w.remote,w.root):w.root;
      let hit=recByKey.get(wk);
      let base=hit?{...hit,name:hit.name||w.name}:{path:fullPath,name:w.name,openedAtMs:null,branch:null};
      return {...base,_isCurrent:Boolean(w.isCurrent)};
    });
    let prettyMatch=m=>m.remote?m:{...m,displayPath:__mipoPrettyProjPath(m.displayPath)};
    let openList=b(openProjs,T,S).map(m=>({kind:`project`,open:!0,isCurrent:Boolean(m.project._isCurrent),m:prettyMatch(m),dedupKey:recKey(m.project)}));
    let grpExpanded=l.map(gItem=>({...gItem,expanded:!0}));
    let nonOpenRecent=dedupRecent.filter(item=>!openSeen.has(recKey(item)));
    let recentSeen=new Set;
    let recentList=x(nonOpenRecent,grpExpanded,T,S,[]).flatMap(entry=>{
      if(entry.kind!==`project`)return[];
      let dk=recKey(entry.m.project);
      if(!dk||recentSeen.has(dk)||openSeen.has(dk))return[];
      recentSeen.add(dk);
      return[{kind:`project`,open:!1,isCurrent:!1,m:prettyMatch(entry.m),group:entry.group,hostGroup:entry.hostGroup??null,dedupKey:dk}];
    });
    let actList=T?[]:P.filter(act=>i.has(act.id)).map(act=>({kind:`action`,...act}));
    let all=[...actList,...openList,...recentList];
    let curIdx=all.findIndex(item=>item.kind===`project`&&item.open&&item.isCurrent);
    let defIdx=curIdx>=0?curIdx:(openList.length>0?actList.length:0);
    return{V:all,actionItems:actList,openItems:openList,recentItems:recentList,defaultIndex:defIdx};
  },[i,a,l,S,C,curProj,T]);
  let effIdx=k<0?defaultIndex:k;
  let H=V.length?Math.max(0,Math.min(effIdx,V.length-1)):0;
  (0,j.useEffect)(()=>{R.current?.querySelector(`[data-index="${H}"]`)?.scrollIntoView({block:`nearest`})},[H]);
  let U=(item,mod=null)=>{item&&(r(),item.kind===`action`?m(item.id):item.open&&!g(item.m.project.path)?n(t.windowOpenProject(item.m.project.path,!1,[])).catch(()=>void 0):w(item.m.project,mod))},
      W=ev=>{let len=V.length;if(ev.key===`ArrowDown`||ev.key===`ArrowUp`)ev.preventDefault(),len&&I((H+(ev.key===`ArrowDown`?1:len-1))%len);else if(ev.key===`Home`||ev.key===`End`)ev.preventDefault(),I(ev.key===`Home`?0:len-1);else if(ev.key===`Enter`)ev.preventDefault(),U(V[H],_(ev));else if(ev.key===`Escape`&&T)ev.preventDefault(),ev.stopPropagation(),O(``),I(-1);else if(ev.key===`Backspace`&&T)ev.preventDefault(),O(s=>ev.metaKey?``:s.slice(0,-1)),I(-1);else if(ev.key===`Delete`||ev.key===`Backspace`&&ev.metaKey){let cur=V[H];cur?.kind===`project`&&!cur.open&&(ev.preventDefault(),v(cur.m.project,r))}else if(ev.key.length===1&&!ev.metaKey&&!ev.ctrlKey&&(T||ev.key!==` `)){ev.preventDefault();let ch=ev.key;O(s=>s+ch),I(-1)}};
  let openOffset=actionItems.length,recentOffset=actionItems.length+openItems.length;
  let renderRow=(item,idx)=>(0,N.jsx)(`div`,{role:`option`,"aria-selected":idx===H,"data-index":idx,className:c(M.row,item.kind===`project`&&M.projectRow,idx===H&&M.active),onMouseMove:()=>idx!==H&&I(idx),onClick:ev=>U(item,_(ev)),onContextMenu:ev=>{item.kind===`project`&&(ev.preventDefault(),I(idx),o(ev,item.open?D(item.m.project):y(item.m.project,r,r)))},children:item.kind===`action`?(0,N.jsxs)(N.Fragment,{children:[(0,N.jsx)(s,{name:item.icon,size:16,className:M.actionIcon}),(0,N.jsx)(`span`,{className:M.label,children:f(item.label)})]}):(0,N.jsx)(B,{m:item.m,active:idx===H,hideHost:!item.open&&item.hostGroup!=null})},item.kind===`action`?`act:${item.id}`:`${item.open?`open`:`recent`}:${item.dedupKey}`);
  return(0,N.jsx)(u,{open:!0,anchor:e,onClose:r,role:`dialog`,"aria-label":`Projects`,className:M.popup,children:(0,N.jsxs)(`div`,{ref:R,tabIndex:-1,"data-autofocus":!0,onKeyDown:W,className:M.inner,role:`listbox`,"aria-label":f(`Projects`),children:[T&&(0,N.jsxs)(`div`,{className:M.search,"aria-live":`polite`,children:[(0,N.jsx)(s,{name:`search`,size:14}),(0,N.jsx)(`span`,{children:T})]}),actionItems.map((item,idx)=>renderRow(item,idx)),openItems.length>0&&(0,N.jsxs)(N.Fragment,{children:[(0,N.jsx)(L,{first:actionItems.length===0,children:(0,N.jsx)(d,{children:`Open Projects`})}),openItems.map((item,idx)=>renderRow(item,openOffset+idx))]}),recentItems.length>0&&(0,N.jsxs)(N.Fragment,{children:[(0,N.jsx)(L,{first:actionItems.length===0&&openItems.length===0,children:(0,N.jsx)(d,{children:`Recent Projects`})}),recentItems.map((item,idx)=>(0,N.jsxs)(N.Fragment,{children:[(0,N.jsx)(z,{entry:item,previous:idx>0?recentItems[idx-1]:void 0}),renderRow(item,recentOffset+idx)]},`recwrap:${item.dedupKey}`))]}),T&&!V.length&&(0,N.jsx)(`div`,{className:M.empty,children:(0,N.jsx)(d,{children:`No matching projects`})})]})})}"""

    out = out[:start_idx] + new_fn + out[end_idx:]
    check_js_syntax(out, "ProjectPopup.js", is_module=True)
    return out


def patch_archive(src_zip: Path, dst_zip: Path, new_version: str) -> None:
    dst_zip.parent.mkdir(parents=True, exist_ok=True)
    tmp_zip = dst_zip.with_suffix(".mipoapp.part")

    entries: list[tuple[zipfile.ZipInfo, bytes]] = []
    checksums: dict[str, str] = {}
    boot_patched = False
    choose_patched = False
    platform_patched = False
    project_store_patched = False
    project_popup_patched = False

    with zipfile.ZipFile(src_zip, "r") as zin:
        for info in zin.infolist():
            name = info.filename
            if name == "checksums.json":
                continue
            data = zin.read(name)
            if name.endswith("/"):
                entries.append((info, b""))
                continue

            if name == "web-dist/boot.js":
                patched = patch_boot_js(data.decode("utf-8"))
                data = patched.encode("utf-8")
                boot_patched = True
            elif name.startswith("web-dist/assets/choosePath-") and name.endswith(".js"):
                patched = patch_choose_path_js(data.decode("utf-8"))
                data = patched.encode("utf-8")
                choose_patched = True
            elif name.startswith("web-dist/assets/platformInfo-") and name.endswith(".js"):
                patched = patch_platform_info_js(data.decode("utf-8"))
                data = patched.encode("utf-8")
                platform_patched = True
            elif name.startswith("web-dist/assets/project-") and name.endswith(".js"):
                patched = patch_project_store_js(data.decode("utf-8"))
                data = patched.encode("utf-8")
                project_store_patched = True
            elif name.startswith("web-dist/assets/ProjectPopup-") and name.endswith(".js"):
                patched = patch_project_popup_js(data.decode("utf-8"))
                data = patched.encode("utf-8")
                project_popup_patched = True
            elif name in ("manifest.json", "mipo-app.json"):
                meta = json.loads(data.decode("utf-8"))
                repo_meta_path = Path(__file__).resolve().parent / name
                if repo_meta_path.is_file():
                    repo_meta = json.loads(repo_meta_path.read_text("utf-8"))
                    for field in ("name", "description"):
                        if isinstance(repo_meta.get(field), dict):
                            meta[field] = repo_meta[field]
                meta["version"] = new_version
                data = (json.dumps(meta, ensure_ascii=False, indent=2) + "\n").encode("utf-8")

            checksums[name] = hashlib.sha256(data).hexdigest()
            entries.append((info, data))

    if not boot_patched:
        raise RuntimeError(f"web-dist/boot.js not found in {src_zip}")
    if not choose_patched:
        raise RuntimeError(f"web-dist/assets/choosePath-*.js not found in {src_zip}")
    if not platform_patched:
        raise RuntimeError(f"web-dist/assets/platformInfo-*.js not found in {src_zip}")
    if not project_store_patched:
        raise RuntimeError(f"web-dist/assets/project-*.js not found in {src_zip}")
    if not project_popup_patched:
        raise RuntimeError(f"web-dist/assets/ProjectPopup-*.js not found in {src_zip}")

    checksums_bytes = (
        json.dumps({"algorithm": "sha256", "files": dict(sorted(checksums.items()))}, indent=2) + "\n"
    ).encode("utf-8")

    with zipfile.ZipFile(tmp_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zout:
        for orig_info, data in entries:
            ni = zipfile.ZipInfo(orig_info.filename, date_time=orig_info.date_time)
            ni.compress_type = zipfile.ZIP_STORED if orig_info.filename.endswith("/") else zipfile.ZIP_DEFLATED
            ni.external_attr = orig_info.external_attr
            ni.create_system = orig_info.create_system
            zout.writestr(ni, data)

        ci = zipfile.ZipInfo("checksums.json")
        ci.compress_type = zipfile.ZIP_DEFLATED
        ci.external_attr = 0o644 << 16
        zout.writestr(ci, checksums_bytes)

    os.replace(tmp_zip, dst_zip)
    h = hashlib.sha256(dst_zip.read_bytes()).hexdigest()
    print(f"[OK] {dst_zip.name} ({dst_zip.stat().st_size:,} bytes) sha256={h}")


def main() -> int:
    src_ver = sys.argv[1] if len(sys.argv) > 1 else "2.1.0"
    dst_ver = sys.argv[2] if len(sys.argv) > 2 else "2.1.5"
    cache_root = Path.home() / ".cache" / "mipo-qt-release" / "native-subapps"
    src_dir = cache_root / f"mipo.openide-{src_ver}"
    dst_dir = cache_root / f"mipo.openide-{dst_ver}"

    for tgt in TARGETS:
        src_zip = src_dir / f"mipo.openide-{src_ver}-{tgt}.mipoapp"
        if not src_zip.is_file():
            raise FileNotFoundError(f"Missing source package: {src_zip}")
        dst_zip = dst_dir / f"mipo.openide-{dst_ver}-{tgt}.mipoapp"
        patch_archive(src_zip, dst_zip, dst_ver)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
