(() => {
  "use strict";

  const SESSION_KEY = "mipo.remote.pwa.session.v1";
  const SERVER_KEY = "mipo.remote.pwa.server.v1";

  const $ = (id) => document.getElementById(id);

  const state = {
    token: "",
    email: "",
    customServer: "",
    authMode: "password", // password | code
    devices: [],
    selectedDeviceId: "",
    activeTab: "agent",
    ws: null,
    wsConnected: false,
    wsReconnectTimer: null,
    wsPingTimer: null,
    cmdSeq: 0,
    pendingCmds: new Map(),

    projectDir: "",
    recentProjects: [],
    agentId: "claude-code",
    useWorktree: false,
    agentSessionId: "",
    agentRunning: false,
    agentEvents: [],
    pendingPermissions: [],
    agentLastSeq: 0,

    gitStatus: null,
    selectedDiffFile: "",
    lastDiffText: "",

    ptySessions: [],
    activePtyId: "",
    ptyOutputs: {},

    screenStreaming: false,
    screenTarget: "desktop",
    screenMaxWidth: 720,
    screenQuality: 45,
    lastFrameHash: "",
    notificationsEnabled: false,
  };

  function apiBase() {
    const custom = (state.customServer || "").trim().replace(/\/+$/, "");
    if (custom) return custom + "/v1";
    return "/api";
  }

  function wsStreamUrl() {
    const custom = (state.customServer || "").trim().replace(/\/+$/, "");
    if (custom) {
      const wsOrigin = custom.replace(/^https:/i, "wss:").replace(/^http:/i, "ws:");
      return wsOrigin + "/v1/remote-agent/stream";
    }
    const proto = location.protocol === "https:" ? "wss:" : "ws:";
    return `${proto}//${location.host}/api/remote-agent/stream`;
  }

  function saveSession() {
    try {
      localStorage.setItem(SESSION_KEY, JSON.stringify({ token: state.token, email: state.email }));
      localStorage.setItem(SERVER_KEY, state.customServer || "");
    } catch (_) {}
  }

  function loadSession() {
    try {
      state.customServer = localStorage.getItem(SERVER_KEY) || "";
      const raw = localStorage.getItem(SESSION_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        state.token = String(parsed.token || "");
        state.email = String(parsed.email || "");
      }
    } catch (_) {}
  }

  function clearSession() {
    state.token = "";
    state.email = "";
    try { localStorage.removeItem(SESSION_KEY); } catch (_) {}
  }

  function showAuthError(msg) {
    const el = $("authError");
    if (!msg) { el.classList.add("hidden"); el.textContent = ""; }
    else { el.classList.remove("hidden"); el.textContent = msg; }
  }

  function showBanner(msg, isError) {
    const el = $("statusBanner");
    if (!msg) { el.classList.add("hidden"); return; }
    el.classList.remove("hidden");
    el.classList.toggle("error", Boolean(isError));
    $("statusBannerText").textContent = msg;
  }

  function notifyUser(title, body) {
    if (!state.notificationsEnabled) return;
    if (typeof Notification === "undefined" || Notification.permission !== "granted") return;
    try {
      if (document.hidden) new Notification(title, { body, icon: "/assets/mipo-logo.png" });
    } catch (_) {}
  }

  async function apiJson(path, opts = {}) {
    const headers = Object.assign({ "Content-Type": "application/json" }, opts.headers || {});
    if (state.token) headers["Authorization"] = `Bearer ${state.token}`;
    const res = await fetch(`${apiBase()}${path}`, {
      method: opts.method || "GET",
      headers,
      body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
    });
    const text = await res.text();
    let data = {};
    try { data = text ? JSON.parse(text) : {}; } catch (_) { data = { message: text }; }
    if (!res.ok) {
      const errObj = (data && data.error && typeof data.error === "object") ? data.error : data;
      const err = new Error(errObj.message || `HTTP ${res.status}`);
      err.code = errObj.code || `HTTP_${res.status}`;
      err.status = res.status;
      throw err;
    }
    return data;
  }

  async function invokeRemote(action, payload = {}) {
    if (!state.selectedDeviceId) {
      throw new Error("请先选择一台在线电脑");
    }
    if (state.ws && state.wsConnected && state.ws.readyState === WebSocket.OPEN) {
      const id = `m-${++state.cmdSeq}`;
      return await new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          state.pendingCmds.delete(id);
          reject(new Error(`操作超时 (${action})`));
        }, 35000);
        state.pendingCmds.set(id, { resolve, reject, timer });
        state.ws.send(JSON.stringify({
          type: "cmd",
          payload: { id, action, payload }
        }));
      });
    }
    const resp = await apiJson("/remote-agent/call", {
      method: "POST",
      body: { deviceId: state.selectedDeviceId, action, payload },
    });
    if (resp && resp.result !== undefined && resp.result !== null) return resp.result;
    return resp;
  }

  function fireStreamCmd(action, payload = {}) {
    if (state.ws && state.wsConnected && state.ws.readyState === WebSocket.OPEN) {
      state.ws.send(JSON.stringify({
        type: "cmd",
        payload: { id: `f-${++state.cmdSeq}`, action, payload }
      }));
      return true;
    }
    invokeRemote(action, payload).catch((e) => showBanner(e.message, true));
    return false;
  }

  // ---- WebSocket Full-Duplex Stream ----
  function closeStream() {
    if (state.wsReconnectTimer) { clearTimeout(state.wsReconnectTimer); state.wsReconnectTimer = null; }
    if (state.wsPingTimer) { clearInterval(state.wsPingTimer); state.wsPingTimer = null; }
    if (state.ws) {
      try { state.ws.onclose = null; state.ws.close(); } catch (_) {}
      state.ws = null;
    }
    state.wsConnected = false;
    state.screenStreaming = false;
    updateStreamPill();
    updateScreenStreamBtn();
    for (const [id, p] of state.pendingCmds.entries()) {
      clearTimeout(p.timer);
      p.reject(new Error("远程连接已切换"));
      state.pendingCmds.delete(id);
    }
  }

  function connectStream() {
    closeStream();
    if (!state.token || !state.selectedDeviceId) return;
    const dev = state.devices.find((d) => d.deviceId === state.selectedDeviceId);
    if (!dev || !dev.online) {
      updateStreamPill("offline");
      return;
    }
    updateStreamPill("connecting");
    const ws = new WebSocket(wsStreamUrl());
    state.ws = ws;

    ws.onopen = () => {
      ws.send(JSON.stringify({
        type: "hello",
        session: state.token,
        deviceId: state.selectedDeviceId,
      }));
    };

    ws.onmessage = (ev) => {
      let frame;
      try { frame = JSON.parse(ev.data); } catch (_) { return; }
      const ftype = frame.type || "";
      if (ftype === "ready") {
        state.wsConnected = true;
        updateStreamPill("online");
        if (state.wsPingTimer) clearInterval(state.wsPingTimer);
        state.wsPingTimer = setInterval(() => {
          if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: "ping" }));
        }, 20000);
        return;
      }
      if (ftype === "pong") return;
      if (ftype === "error") {
        showBanner(frame.message || "远程流连接失败", true);
        if (frame.code === "AUTH_REQUIRED") {
          handleSignOut();
        }
        return;
      }
      if (ftype === "event" && frame.event) {
        handleStreamEvent(frame.event);
      }
    };

    ws.onerror = () => {};
    ws.onclose = () => {
      const wasConnected = state.wsConnected;
      state.wsConnected = false;
      state.screenStreaming = false;
      if (state.wsPingTimer) { clearInterval(state.wsPingTimer); state.wsPingTimer = null; }
      updateStreamPill(wasConnected ? "reconnecting" : "compat");
      updateScreenStreamBtn();
      if (state.token && state.selectedDeviceId) {
        state.wsReconnectTimer = setTimeout(() => connectStream(), 3500);
      }
    };
  }

  function updateStreamPill(mode) {
    const pill = $("streamPill");
    const txt = $("streamPillText");
    pill.classList.remove("ok", "warn", "err");
    if (mode === "online" || (!mode && state.wsConnected)) {
      pill.classList.add("ok");
      txt.textContent = "实时流";
    } else if (mode === "offline") {
      pill.classList.add("err");
      txt.textContent = "设备离线";
    } else if (mode === "reconnecting" || mode === "connecting") {
      pill.classList.add("warn");
      txt.textContent = "连接中";
    } else {
      txt.textContent = "兼容模式";
    }
  }

  function handleStreamEvent(ev) {
    const kind = String(ev.kind || "");
    if (kind === "cmd_reply") {
      const id = String(ev.id || "");
      const pending = state.pendingCmds.get(id);
      if (pending) {
        clearTimeout(pending.timer);
        state.pendingCmds.delete(id);
        pending.resolve(ev.result || { ok: true });
      }
      return;
    }
    if (kind === "host_ready") {
      const probe = ev.probe || {};
      applyProbeData(probe);
      if (state.projectDir) refreshGitStatus(true);
      return;
    }
    if (kind === "pty_output") {
      const sid = String(ev.sessionId || "");
      const chunk = String(ev.chunk || "");
      if (!sid || !chunk) return;
      let cur = (state.ptyOutputs[sid] || "") + chunk;
      if (cur.length > 120000) cur = cur.slice(cur.length - 120000);
      state.ptyOutputs[sid] = cur;
      if (state.activePtyId === sid) renderTermOutput();
      return;
    }
    if (kind === "pty_exit") {
      const sid = String(ev.sessionId || "");
      state.ptyOutputs[sid] = (state.ptyOutputs[sid] || "") + `\n[进程已退出 exit=${ev.exitCode ?? 0}]\n`;
      if (state.activePtyId === sid) renderTermOutput();
      return;
    }
    if (kind === "agent_event") {
      const sid = String(ev.sessionId || "");
      if (state.agentSessionId && sid && sid !== state.agentSessionId) return;
      if (!state.agentSessionId && sid) state.agentSessionId = sid;
      const ae = ev.event || {};
      const et = String(ae.type || "");
      if (et === "assistant_text" || et === "thinking" || et === "tool_call" || et === "tool_result" || et === "error") {
        appendAgentEvent(ae);
        if (et === "error") {
          state.agentRunning = false;
          updateAgentControls();
          notifyUser("MIPO 远程 Agent 报错", String(ae.text || "执行出现错误").slice(0, 120));
        }
      } else if (et === "turn_done") {
        state.agentRunning = false;
        state.pendingPermissions = [];
        if (ae.text && String(ae.text).trim()) {
          const last = state.agentEvents[state.agentEvents.length - 1];
          if (!last || last.type !== "assistant_text") {
            appendAgentEvent({ type: "assistant_text", text: String(ae.text) });
          }
        }
        updateAgentControls();
        renderPermissions();
        refreshGitStatus(true);
        notifyUser("MIPO 远程任务完成", `${state.agentId} 已完成本轮回复，点击查看 Diff 或继续指令`);
      } else if (et === "permission_request") {
        const pr = {
          sessionId: sid,
          requestId: String(ae.requestId || ae.rpcId || ""),
          title: String(ae.title || "远程 Agent 请求执行操作"),
          detail: String(ae.detail || ""),
        };
        state.pendingPermissions = state.pendingPermissions.filter((x) => x.requestId !== pr.requestId).concat([pr]);
        renderPermissions();
        notifyUser("MIPO 远程权限待审批", pr.title);
      }
      return;
    }
    if (kind === "screen_frame") {
      if (ev.frameHash) state.lastFrameHash = String(ev.frameHash);
      if (!ev.unchanged && ev.dataUrl) {
        const img = $("screenImg");
        img.src = ev.dataUrl;
        img.classList.remove("hidden");
        $("screenEmpty").classList.add("hidden");
        const meta = $("screenMetaPill");
        meta.classList.remove("hidden");
        meta.textContent = `${ev.width || 0}×${ev.height || 0} · ${formatBytes(ev.bytes || 0)}`;
      }
      return;
    }
    if (kind === "screen_error") {
      state.screenStreaming = false;
      updateScreenStreamBtn();
      showBanner(ev.message || "远程画面流中断", true);
    }
  }

  function applyProbeData(probe) {
    if (!probe || typeof probe !== "object") return;
    if (Array.isArray(probe.recentProjects)) {
      state.recentProjects = probe.recentProjects;
      const sel = $("recentProjectsSelect");
      sel.innerHTML = `<option value="">近期项目</option>`;
      for (const p of probe.recentProjects) {
        const opt = document.createElement("option");
        opt.value = p.path || "";
        opt.textContent = p.name || (p.path || "").split(/[\\/]/).pop() || p.path;
        sel.appendChild(opt);
      }
    }
    if (!state.projectDir) {
      state.projectDir = (state.recentProjects[0] && state.recentProjects[0].path) || probe.homeDir || "";
      $("projectDirInput").value = state.projectDir;
    }
    if (Array.isArray(probe.ptySessions)) {
      state.ptySessions = probe.ptySessions;
      renderPtySelect();
    }
  }

  // ---- Devices & Auth ----
  async function loadDevices() {
    try {
      const data = await apiJson("/remote-agent/devices");
      state.devices = Array.isArray(data.devices) ? data.devices : [];
      const sel = $("deviceSelect");
      sel.innerHTML = "";
      if (state.devices.length === 0) {
        const opt = document.createElement("option");
        opt.value = "";
        opt.textContent = "暂无已登记电脑（请先在电脑登录 MIPO）";
        sel.appendChild(opt);
        state.selectedDeviceId = "";
        closeStream();
        return;
      }
      const urlDev = new URLSearchParams(location.search).get("device") || "";
      let pick = state.selectedDeviceId;
      if (!pick && urlDev && state.devices.some((d) => d.deviceId === urlDev)) pick = urlDev;
      if (!pick || !state.devices.some((d) => d.deviceId === pick)) {
        const firstOnline = state.devices.find((d) => d.online);
        pick = (firstOnline || state.devices[0]).deviceId;
      }
      for (const d of state.devices) {
        const opt = document.createElement("option");
        opt.value = d.deviceId;
        opt.textContent = `${d.online ? "● " : "○ "}${d.name || d.deviceId}${d.online ? "" : " (离线)"}`;
        sel.appendChild(opt);
      }
      sel.value = pick;
      if (state.selectedDeviceId !== pick || !state.wsConnected) {
        selectDevice(pick);
      }
    } catch (e) {
      if (e.status === 401 || e.code === "AUTH_REQUIRED") {
        handleSignOut();
        showAuthError("登录状态已过期，请重新登录");
        return;
      }
      showBanner(`获取设备列表失败：${e.message}`, true);
    }
  }

  function selectDevice(deviceId) {
    state.selectedDeviceId = deviceId;
    state.projectDir = "";
    $("projectDirInput").value = "";
    state.agentSessionId = "";
    state.agentRunning = false;
    state.agentEvents = [];
    state.pendingPermissions = [];
    state.ptySessions = [];
    state.activePtyId = "";
    state.ptyOutputs = {};
    state.gitStatus = null;
    state.selectedDiffFile = "";
    renderAgentTimeline();
    renderPermissions();
    updateAgentControls();
    renderPtySelect();
    renderGitStatus();
    connectStream();
    invokeRemote("probe", {}).then((res) => {
      if (res && res.ok !== false) {
        applyProbeData(res);
        if (state.projectDir) refreshGitStatus(true);
      }
    }).catch(() => {});
  }

  function showApp() {
    $("authScreen").classList.add("hidden");
    $("appShell").classList.remove("hidden");
    loadDevices();
  }

  function showLogin() {
    closeStream();
    $("appShell").classList.add("hidden");
    $("authScreen").classList.remove("hidden");
    $("customServerInput").value = state.customServer || "";
  }

  function handleSignOut() {
    clearSession();
    showLogin();
  }

  // ---- Agent Chat ----
  function appendAgentEvent(entry) {
    const t = String(entry.type || "assistant_text");
    const last = state.agentEvents[state.agentEvents.length - 1];
    if ((t === "assistant_text" || t === "thinking") && last && last.type === t) {
      last.text = String(last.text || "") + String(entry.text || "");
    } else {
      state.agentEvents.push(Object.assign({}, entry));
      if (state.agentEvents.length > 250) state.agentEvents = state.agentEvents.slice(-250);
    }
    renderAgentTimeline();
  }

  function updateAgentControls() {
    $("agentStatusPill").classList.toggle("hidden", !state.agentRunning);
    $("agentStopBtn").classList.toggle("hidden", !state.agentRunning);
    $("agentSendBtn").disabled = state.agentRunning;
    $("worktreeToggleBtn").classList.toggle("btn-active", state.useWorktree);
  }

  function renderPermissions() {
    const stack = $("permStack");
    const badge = $("agentPermBadge");
    if (state.pendingPermissions.length === 0) {
      stack.classList.add("hidden");
      stack.innerHTML = "";
      badge.classList.add("hidden");
      return;
    }
    badge.classList.remove("hidden");
    badge.textContent = String(state.pendingPermissions.length);
    stack.classList.remove("hidden");
    stack.innerHTML = "";
    for (const p of state.pendingPermissions) {
      const card = document.createElement("div");
      card.className = "perm-card";
      card.innerHTML = `
        <div class="perm-title">⚠ ${escapeHtml(p.title)}</div>
        ${p.detail ? `<div class="perm-detail">${escapeHtml(p.detail)}</div>` : ""}
        <div class="perm-actions">
          <button type="button" class="btn btn-sm btn-danger" data-act="deny">✕ 拒绝</button>
          <button type="button" class="btn btn-sm btn-success" data-act="allow">✓ 允许执行</button>
        </div>
      `;
      card.querySelector('[data-act="deny"]').onclick = () => sendPermissionDecision(p, false);
      card.querySelector('[data-act="allow"]').onclick = () => sendPermissionDecision(p, true);
      stack.appendChild(card);
    }
  }

  async function sendPermissionDecision(perm, allow) {
    state.pendingPermissions = state.pendingPermissions.filter((x) => x.requestId !== perm.requestId);
    renderPermissions();
    try {
      await invokeRemote("agent_approve", {
        sessionId: perm.sessionId || state.agentSessionId,
        requestId: perm.requestId,
        approve: allow,
      });
    } catch (e) {
      showBanner(`发送审批结果失败：${e.message}`, true);
    }
  }

  function renderAgentTimeline() {
    const el = $("agentTimeline");
    if (state.agentEvents.length === 0) {
      el.innerHTML = `<div class="empty-card"><h3>远程 Agent 已就绪</h3><p>支持 Claude Code / Codex / OpenCode / Gemini CLI 流式输出与远程权限一键审批，开启「🌿 隔离 Worktree」可在独立分支安全并行执行。</p></div>`;
      return;
    }
    el.innerHTML = "";
    for (const ev of state.agentEvents) {
      const t = String(ev.type || "assistant_text");
      const card = document.createElement("div");
      card.className = "msg-card" + (t === "user" ? " user" : t === "error" ? " error" : (t === "tool_call" || t === "tool_result") ? " tool" : "");
      const label = t === "user" ? "指令" : t === "thinking" ? "思考过程" : t === "tool_call" ? `工具调用: ${ev.name || ""}` : t === "tool_result" ? (ev.ok === false ? "工具报错" : "工具返回") : t === "error" ? "错误" : state.agentId;
      const bodyText = String(ev.text || ev.input || "");
      const isMono = t === "tool_call" || t === "tool_result" || t === "thinking";
      card.innerHTML = `
        <div class="msg-head"><span>${escapeHtml(label)}</span>${ev.meta ? `<span>· ${escapeHtml(ev.meta)}</span>` : ""}</div>
        <div class="msg-body ${isMono ? "mono" : ""}">${escapeHtml(bodyText)}</div>
      `;
      el.appendChild(card);
    }
    el.scrollTop = el.scrollHeight;
  }

  async function sendAgentPrompt() {
    const input = $("agentInput");
    const text = input.value.trim();
    if (!text || state.agentRunning) return;
    input.value = "";
    showBanner("");
    appendAgentEvent({
      type: "user",
      text,
      meta: `${state.projectDir || "~"} · ${state.agentId}${state.useWorktree && !state.agentSessionId ? " · Worktree" : ""}`,
    });
    state.agentRunning = true;
    updateAgentControls();
    try {
      if (!state.agentSessionId) {
        const startRes = await invokeRemote("agent_start", {
          agentId: state.agentId,
          projectDir: state.projectDir,
          useWorktree: state.useWorktree,
          name: text.slice(0, 24),
        });
        if (!startRes || startRes.ok === false) {
          throw new Error((startRes && startRes.message) || "启动 Agent 会话失败");
        }
        state.agentSessionId = String(startRes.sessionId || "");
        if (startRes.worktreePath) {
          state.projectDir = String(startRes.worktreePath);
          $("projectDirInput").value = state.projectDir;
          showBanner(`已自动创建隔离 Worktree 分支：${startRes.worktreeBranch || ""}`, false);
          refreshGitStatus(true);
        }
      }
      const sendRes = await invokeRemote("agent_send", {
        sessionId: state.agentSessionId,
        agentId: state.agentId,
        projectDir: state.projectDir,
        prompt: text,
      });
      if (!sendRes || sendRes.ok === false) {
        throw new Error((sendRes && sendRes.message) || "发送任务失败");
      }
    } catch (e) {
      state.agentRunning = false;
      updateAgentControls();
      appendAgentEvent({ type: "error", text: e.message });
      showBanner(e.message, true);
    }
  }

  // ---- Git Worktree & Diff ----
  async function refreshGitStatus(silent) {
    if (!state.selectedDeviceId || !state.projectDir) return;
    try {
      const st = await invokeRemote("git_status", { projectDir: state.projectDir });
      if (!st || st.ok === false) {
        if (!silent) showBanner((st && st.message) || "获取 Git 状态失败", true);
        return;
      }
      state.gitStatus = st;
      renderGitStatus();
      if (st.isGitRepo) {
        await refreshGitDiff(state.selectedDiffFile);
      }
    } catch (e) {
      if (!silent) showBanner(e.message, true);
    }
  }

  async function refreshGitDiff(file) {
    if (!state.selectedDeviceId || !state.projectDir) return;
    state.selectedDiffFile = file || "";
    $("diffFileLabel").textContent = state.selectedDiffFile || "全部变更";
    try {
      const df = await invokeRemote("git_diff", {
        projectDir: state.projectDir,
        file: state.selectedDiffFile,
      });
      state.lastDiffText = (df && df.ok && df.diff) ? String(df.diff) : "";
      renderDiffViewer();
    } catch (e) {
      $("diffViewer").textContent = `加载 Diff 失败：${e.message}`;
    }
  }

  function renderGitStatus() {
    const st = state.gitStatus;
    const bp = $("branchPill");
    const badge = $("diffCountBadge");
    if (!st || !st.isGitRepo) {
      bp.classList.add("hidden");
      badge.classList.add("hidden");
      $("wtList").innerHTML = `<div style="color:var(--muted);font-size:12px;">${escapeHtml((st && st.message) || "当前目录不是 Git 仓库")}</div>`;
      $("fileChips").innerHTML = "";
      $("diffViewer").textContent = "暂无代码变更";
      return;
    }
    bp.classList.remove("hidden");
    $("branchText").textContent = st.branch || "HEAD";
    const total = Number(st.totalChanged || 0);
    badge.classList.toggle("hidden", total === 0);
    badge.textContent = String(total);
    const statsPill = $("diffStatsPill");
    statsPill.classList.remove("hidden");
    statsPill.innerHTML = `<span class="stat-add">+${st.totalAdditions || 0}</span><span class="stat-del">-${st.totalDeletions || 0}</span>`;
    $("changedCountText").textContent = `${total} 个文件`;

    // Render Worktrees
    const wtList = $("wtList");
    wtList.innerHTML = "";
    const wts = Array.isArray(st.worktrees) ? st.worktrees : [];
    for (const w of wts) {
      const isCur = normalizePath(w.path) === normalizePath(st.repoRoot || state.projectDir);
      const row = document.createElement("div");
      row.className = "wt-row" + (isCur ? " active" : "");
      row.innerHTML = `
        <div class="wt-info">
          <div class="wt-branch">${w.isMain ? "🏠 " : "🌿 "}${escapeHtml(w.branch || w.label)}${w.dirtyCount > 0 ? ` <span class="pill warn" style="margin-left:4px;">${w.dirtyCount} 变更</span>` : ""}</div>
          <div class="wt-path">${escapeHtml(w.path)}</div>
        </div>
        <div class="wt-actions">
          ${!isCur ? `<button type="button" class="btn btn-sm" data-act="switch">切换</button>` : `<span class="pill accent">当前</span>`}
          ${!w.isMain ? `<button type="button" class="btn btn-sm btn-success" data-act="merge">合并</button>` : ""}
          ${!w.isMain ? `<button type="button" class="btn btn-sm btn-danger" data-act="remove">移除</button>` : ""}
        </div>
      `;
      const sw = row.querySelector('[data-act="switch"]');
      if (sw) sw.onclick = () => switchProjectDir(w.path);
      row.querySelector(".wt-info").onclick = () => { if (!isCur) switchProjectDir(w.path); };
      const mg = row.querySelector('[data-act="merge"]');
      if (mg) mg.onclick = () => mergeWorktree(w);
      const rm = row.querySelector('[data-act="remove"]');
      if (rm) rm.onclick = () => removeWorktree(w);
      wtList.appendChild(row);
    }

    // Render Changed Files
    const chips = $("fileChips");
    chips.innerHTML = "";
    const allBtn = document.createElement("button");
    allBtn.type = "button";
    allBtn.className = "file-chip" + (!state.selectedDiffFile ? " active" : "");
    allBtn.textContent = `全部 (${total})`;
    allBtn.onclick = () => { renderFileSelection(""); refreshGitDiff(""); };
    chips.appendChild(allBtn);

    for (const f of (st.files || [])) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "file-chip" + (state.selectedDiffFile === f.path ? " active" : "");
      btn.innerHTML = `${escapeHtml(f.path)}<span class="stat-add">+${f.additions || 0}</span><span class="stat-del">-${f.deletions || 0}</span>`;
      btn.onclick = () => { renderFileSelection(f.path); refreshGitDiff(f.path); };
      chips.appendChild(btn);
    }
  }

  function renderFileSelection(file) {
    state.selectedDiffFile = file;
    renderGitStatus();
  }

  function renderDiffViewer() {
    const el = $("diffViewer");
    if (!state.lastDiffText.trim()) {
      el.textContent = "工作区干净，暂无未提交代码变更。";
      return;
    }
    const frag = document.createDocumentFragment();
    for (const line of state.lastDiffText.split("\n")) {
      const span = document.createElement("span");
      span.className = "diff-line";
      if (line.startsWith("+++") || line.startsWith("---") || line.startsWith("diff --git")) {
        span.classList.add("diff-meta");
      } else if (line.startsWith("@@")) {
        span.classList.add("diff-hunk");
      } else if (line.startsWith("+")) {
        span.classList.add("diff-add");
      } else if (line.startsWith("-")) {
        span.classList.add("diff-del");
      }
      span.textContent = line;
      frag.appendChild(span);
    }
    el.innerHTML = "";
    el.appendChild(frag);
  }

  function switchProjectDir(nextPath) {
    state.projectDir = String(nextPath || "").trim();
    $("projectDirInput").value = state.projectDir;
    state.agentSessionId = "";
    state.selectedDiffFile = "";
    refreshGitStatus(false);
  }

  async function createWorktreeInteractive() {
    if (!state.projectDir) { showBanner("请先填写远程 Git 仓库目录", true); return; }
    const name = window.prompt("输入新隔离 Worktree 任务名称（例如 fix-login）：", "task") || "";
    if (!name.trim()) return;
    try {
      const res = await invokeRemote("worktree_create", { projectDir: state.projectDir, name: name.trim() });
      if (!res || res.ok === false) throw new Error((res && res.message) || "创建 Worktree 失败");
      showBanner(`已创建隔离 Worktree 分支：${res.branch}`, false);
      switchProjectDir(res.path);
    } catch (e) {
      showBanner(e.message, true);
    }
  }

  async function mergeWorktree(wt) {
    if (!window.confirm(`确认将隔离分支「${wt.branch}」的改动提交并合并回主分支？`)) return;
    const removeAfter = window.confirm("合并成功后是否自动清理该 Worktree 目录与临时分支？");
    try {
      const res = await invokeRemote("worktree_merge", {
        projectDir: state.projectDir,
        worktreePath: wt.path,
        removeAfterMerge: removeAfter,
      });
      if (!res || res.ok === false) throw new Error((res && res.message) || "合并失败");
      showBanner(`已将 ${res.mergedBranch} 合并至 ${res.targetBranch}`, false);
      if (removeAfter && res.mainRoot) switchProjectDir(res.mainRoot);
      else refreshGitStatus(false);
    } catch (e) {
      showBanner(e.message, true);
    }
  }

  async function removeWorktree(wt) {
    if (!window.confirm(`确认移除 Worktree「${wt.branch}」？`)) return;
    try {
      let res = await invokeRemote("worktree_remove", {
        projectDir: state.projectDir,
        worktreePath: wt.path,
        force: false,
      });
      if (res && res.ok === false && window.confirm(`${res.message}\n是否强制移除（丢弃未提交改动）？`)) {
        res = await invokeRemote("worktree_remove", {
          projectDir: state.projectDir,
          worktreePath: wt.path,
          force: true,
        });
      }
      if (!res || res.ok === false) throw new Error((res && res.message) || "移除失败");
      showBanner(`已移除 Worktree：${wt.branch}`, false);
      if (res.mainRoot && normalizePath(state.projectDir) === normalizePath(wt.path)) {
        switchProjectDir(res.mainRoot);
      } else {
        refreshGitStatus(false);
      }
    } catch (e) {
      showBanner(e.message, true);
    }
  }

  // ---- Interactive PTY Terminal ----
  function renderPtySelect() {
    const sel = $("ptySelect");
    sel.innerHTML = "";
    if (state.ptySessions.length === 0) {
      sel.innerHTML = `<option value="">未打开终端</option>`;
      $("ptyCloseBtn").classList.add("hidden");
      return;
    }
    for (const s of state.ptySessions) {
      const opt = document.createElement("option");
      opt.value = s.sessionId;
      opt.textContent = s.title || s.sessionId;
      sel.appendChild(opt);
    }
    if (!state.activePtyId || !state.ptySessions.some((s) => s.sessionId === state.activePtyId)) {
      state.activePtyId = state.ptySessions[0].sessionId;
    }
    sel.value = state.activePtyId;
    $("ptyCloseBtn").classList.remove("hidden");
    renderTermOutput();
  }

  function renderTermOutput() {
    const out = $("termOutput");
    out.textContent = (state.activePtyId && state.ptyOutputs[state.activePtyId]) || "// 等待远程终端输出…";
    out.scrollTop = out.scrollHeight;
  }

  async function openPty(command, title) {
    try {
      const res = await invokeRemote("pty_open", {
        cwd: state.projectDir,
        command: command || "",
        title: title || "",
        cols: 100,
        rows: 28,
      });
      if (!res || res.ok === false) throw new Error((res && res.message) || "启动远程终端失败");
      const sid = String(res.sessionId || "");
      state.ptySessions = state.ptySessions.filter((s) => s.sessionId !== sid).concat([{
        sessionId: sid,
        title: res.title || title || "shell",
        cwd: res.cwd || state.projectDir,
      }]);
      state.ptyOutputs[sid] = state.ptyOutputs[sid] || "";
      state.activePtyId = sid;
      renderPtySelect();
    } catch (e) {
      showBanner(e.message, true);
    }
  }

  function sendPtyData(data) {
    if (!state.activePtyId) { showBanner("请先点击「+ Shell」启动终端", true); return; }
    fireStreamCmd("pty_write", { sessionId: state.activePtyId, data });
  }

  // ---- Screen Control ----
  function updateScreenStreamBtn() {
    const btn = $("screenStreamBtn");
    btn.textContent = state.screenStreaming ? "⏸ 停止流" : "▶ 实时流";
    btn.classList.toggle("btn-success", state.screenStreaming);
  }

  async function captureSingleFrame() {
    try {
      const res = await invokeRemote("capture_view", {
        agentId: state.screenTarget,
        maxWidth: state.screenMaxWidth,
        quality: state.screenQuality,
        force: true,
      });
      if (!res || res.ok === false) throw new Error((res && res.message) || "抓帧失败");
      if (res.dataUrl) {
        const img = $("screenImg");
        img.src = res.dataUrl;
        img.classList.remove("hidden");
        $("screenEmpty").classList.add("hidden");
        const meta = $("screenMetaPill");
        meta.classList.remove("hidden");
        meta.textContent = `${res.width || 0}×${res.height || 0} · ${formatBytes(res.bytes || 0)}`;
      }
    } catch (e) {
      showBanner(e.message, true);
    }
  }

  function toggleScreenStream() {
    if (state.screenStreaming) {
      state.screenStreaming = false;
      updateScreenStreamBtn();
      fireStreamCmd("screen_stream_stop", {});
      return;
    }
    if (!state.wsConnected) {
      showBanner("实时流未连接，已为你抓取单帧快照", false);
      captureSingleFrame();
      return;
    }
    state.screenStreaming = true;
    updateScreenStreamBtn();
    fireStreamCmd("screen_stream_start", {
      agentId: state.screenTarget,
      maxWidth: state.screenMaxWidth,
      quality: state.screenQuality,
      fps: 3,
    });
  }

  // ---- Tab Switching & Helpers ----
  function switchTab(tab) {
    if (state.activeTab === "screen" && tab !== "screen" && state.screenStreaming) {
      toggleScreenStream();
    }
    state.activeTab = tab;
    for (const t of ["agent", "diff", "terminal", "screen"]) {
      const cap = t.charAt(0).toUpperCase() + t.slice(1);
      $(`stage${cap}`).classList.toggle("hidden", t !== tab);
    }
    document.querySelectorAll(".nav-btn").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === tab);
    });
    if (tab === "diff") refreshGitStatus(false);
    if (tab === "screen" && $("screenImg").classList.contains("hidden")) captureSingleFrame();
  }

  function normalizePath(p) {
    return String(p || "").trim().replace(/[\\/]+$/, "");
  }

  function formatBytes(n) {
    const v = Number(n || 0);
    if (v < 1024) return `${v} B`;
    if (v < 1024 * 1024) return `${(v / 1024).toFixed(1)} KB`;
    return `${(v / (1024 * 1024)).toFixed(2)} MB`;
  }

  function escapeHtml(str) {
    return String(str || "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  // ---- Event Bindings ----
  function bindEvents() {
    $("authTabPwd").onclick = () => {
      state.authMode = "password";
      $("authTabPwd").classList.add("active");
      $("authTabCode").classList.remove("active");
      $("pwdField").classList.remove("hidden");
      $("codeField").classList.add("hidden");
    };
    $("authTabCode").onclick = () => {
      state.authMode = "code";
      $("authTabCode").classList.add("active");
      $("authTabPwd").classList.remove("active");
      $("codeField").classList.remove("hidden");
      $("pwdField").classList.add("hidden");
    };

    $("sendCodeBtn").onclick = async () => {
      const email = $("authEmail").value.trim();
      if (!email) { showAuthError("请先输入账号邮箱"); return; }
      state.customServer = $("customServerInput").value.trim();
      showAuthError("");
      $("sendCodeBtn").disabled = true;
      try {
        await apiJson("/auth/sign-in-code", { method: "POST", body: { email } });
        let sec = 60;
        const iv = setInterval(() => {
          sec -= 1;
          $("sendCodeBtn").textContent = sec > 0 ? `${sec}s` : "重新发送";
          if (sec <= 0) { clearInterval(iv); $("sendCodeBtn").disabled = false; }
        }, 1000);
      } catch (e) {
        showAuthError(e.message || "发送验证码失败");
        $("sendCodeBtn").disabled = false;
      }
    };

    $("authForm").onsubmit = async (ev) => {
      ev.preventDefault();
      showAuthError("");
      const email = $("authEmail").value.trim();
      state.customServer = $("customServerInput").value.trim();
      const btn = $("loginSubmitBtn");
      btn.disabled = true;
      try {
        const deviceName = /iPhone|iPad|Android/i.test(navigator.userAgent) ? "MIPO Mobile PWA" : "MIPO Web Remote";
        let resp;
        if (state.authMode === "code") {
          const code = $("authCode").value.trim();
          if (!code) throw new Error("请输入邮箱验证码");
          resp = await apiJson("/auth/sign-in-code/verify", {
            method: "POST",
            body: { email, verification_code: code, device_name: deviceName, install_id: "pwa-remote" },
          });
        } else {
          const password = $("authPassword").value;
          if (!password) throw new Error("请输入账号密码");
          resp = await apiJson("/auth/sign-in", {
            method: "POST",
            body: { email, password, device_name: deviceName, install_id: "pwa-remote" },
          });
        }
        state.token = String(resp.token || "");
        state.email = (resp.user && resp.user.email) || email;
        saveSession();
        showApp();
      } catch (e) {
        showAuthError(e.message || "登录失败，请检查账号或密码");
      } finally {
        btn.disabled = false;
      }
    };

    $("deviceSelect").onchange = (e) => selectDevice(e.target.value);
    $("refreshDevicesBtn").onclick = () => loadDevices();
    $("signOutBtn").onclick = () => handleSignOut();
    $("closeBannerBtn").onclick = () => showBanner("");
    $("notifBtn").onclick = async () => {
      if (typeof Notification === "undefined") { showBanner("当前浏览器不支持系统推送通知", true); return; }
      const perm = await Notification.requestPermission();
      state.notificationsEnabled = perm === "granted";
      $("notifBtn").classList.toggle("btn-active", state.notificationsEnabled);
      showBanner(state.notificationsEnabled ? "已开启远程任务完成与权限审批提醒" : "未获得浏览器通知权限", !state.notificationsEnabled);
    };

    $("projectDirInput").onchange = (e) => switchProjectDir(e.target.value);
    $("recentProjectsSelect").onchange = (e) => { if (e.target.value) switchProjectDir(e.target.value); };

    $("agentSelect").onchange = (e) => {
      state.agentId = e.target.value;
      state.agentSessionId = "";
      state.agentRunning = false;
      updateAgentControls();
    };
    $("worktreeToggleBtn").onclick = () => {
      state.useWorktree = !state.useWorktree;
      updateAgentControls();
    };
    $("agentSendBtn").onclick = () => sendAgentPrompt();
    $("agentInput").onkeydown = (e) => {
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); sendAgentPrompt(); }
    };
    $("agentNewBtn").onclick = () => {
      if (state.agentSessionId) invokeRemote("agent_close", { sessionId: state.agentSessionId }).catch(() => {});
      state.agentSessionId = "";
      state.agentRunning = false;
      state.agentEvents = [];
      state.pendingPermissions = [];
      renderAgentTimeline();
      renderPermissions();
      updateAgentControls();
    };
    $("agentStopBtn").onclick = () => {
      if (state.agentSessionId) invokeRemote("agent_stop", { sessionId: state.agentSessionId }).catch(() => {});
      state.agentRunning = false;
      updateAgentControls();
    };

    $("diffRefreshBtn").onclick = () => refreshGitStatus(false);
    $("wtCreateBtn").onclick = () => createWorktreeInteractive();

    $("ptySelect").onchange = (e) => { state.activePtyId = e.target.value; renderTermOutput(); };
    $("ptyNewShellBtn").onclick = () => openPty("", "Shell");
    $("ptyNewClaudeBtn").onclick = () => openPty("claude", "Claude PTY");
    $("ptyNewCodexBtn").onclick = () => openPty("codex", "Codex PTY");
    $("ptyCloseBtn").onclick = () => {
      if (!state.activePtyId) return;
      const sid = state.activePtyId;
      invokeRemote("pty_close", { sessionId: sid }).catch(() => {});
      state.ptySessions = state.ptySessions.filter((s) => s.sessionId !== sid);
      delete state.ptyOutputs[sid];
      state.activePtyId = "";
      renderPtySelect();
    };
    $("termClearBtn").onclick = () => {
      if (state.activePtyId) { state.ptyOutputs[state.activePtyId] = ""; renderTermOutput(); }
    };
    $("termSendBtn").onclick = () => {
      const inp = $("termInput");
      const v = inp.value;
      inp.value = "";
      sendPtyData(v + "\r");
    };
    $("termInput").onkeydown = (e) => {
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); $("termSendBtn").click(); }
    };
    const VKEYS = { ctrl_c: "\u0003", ctrl_d: "\u0004", esc: "\u001b", tab: "\t", up: "\u001b[A", down: "\u001b[B", enter: "\r" };
    document.querySelectorAll("[data-vkey]").forEach((btn) => {
      btn.onclick = () => sendPtyData(VKEYS[btn.dataset.vkey] || "");
    });

    $("screenTargetSelect").onchange = (e) => {
      state.screenTarget = e.target.value;
      if (state.screenStreaming) { toggleScreenStream(); toggleScreenStream(); }
      else captureSingleFrame();
    };
    $("screenStreamBtn").onclick = () => toggleScreenStream();
    $("screenSnapBtn").onclick = () => captureSingleFrame();
    $("screenQualityBtn").onclick = () => {
      if (state.screenMaxWidth <= 720) { state.screenMaxWidth = 1080; state.screenQuality = 58; $("screenQualityBtn").textContent = "均衡 1080p"; }
      else { state.screenMaxWidth = 720; state.screenQuality = 45; $("screenQualityBtn").textContent = "省流 720p"; }
      captureSingleFrame();
    };
    $("screenImg").onclick = (ev) => {
      const rect = ev.target.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const nx = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
      const ny = Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height));
      const wrap = $("screenCanvasWrap");
      const wrapRect = wrap.getBoundingClientRect();
      const dot = document.createElement("div");
      dot.className = "click-ripple";
      dot.style.left = `${ev.clientX - wrapRect.left}px`;
      dot.style.top = `${ev.clientY - wrapRect.top}px`;
      wrap.appendChild(dot);
      setTimeout(() => dot.remove(), 600);
      fireStreamCmd("quick_action", { agentId: state.screenTarget, op: "window_click", x: nx, y: ny, button: "left" });
    };
    document.querySelectorAll("[data-wkey]").forEach((btn) => {
      btn.onclick = () => fireStreamCmd("quick_action", { agentId: state.screenTarget, op: "window_key", key: btn.dataset.wkey });
    });
    $("screenSendTextBtn").onclick = () => {
      const inp = $("screenTextInput");
      const txt = inp.value.trim();
      if (!txt) return;
      inp.value = "";
      invokeRemote("send_input", { agentId: state.screenTarget, channel: "gui", autoSubmit: true, text: txt })
        .then(() => { if (!state.screenStreaming) setTimeout(captureSingleFrame, 400); })
        .catch((e) => showBanner(e.message, true));
    };

    document.querySelectorAll(".nav-btn").forEach((btn) => {
      btn.onclick = () => switchTab(btn.dataset.tab);
    });
  }

  // Register Service Worker for installable PWA
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/remote/sw.js", { scope: "/remote/" }).catch(() => {});
  }

  loadSession();
  bindEvents();
  if (state.token) showApp();
  else showLogin();
})();
