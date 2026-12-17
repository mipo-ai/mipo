(() => {
  const API_BASE = "/api/selfhost";
  const SESSION_KEY = "mipo.selfhost.ticket";

  let downloadToken = "";
  let manifestData = null;
  let subjectLabel = "";
  let expiresAt = 0;
  let packagesReady = false;
  let activePkgTab = "docker";
  let mirrorPref = "auto";

  const $ = (id) => document.getElementById(id);

  function isZh() {
    const lang = (document.documentElement.lang || navigator.language || "zh-CN").toLowerCase();
    return lang.startsWith("zh");
  }

  function t(zh, en) {
    return isZh() ? zh : en;
  }

  function showError(msg) {
    const el = $("selfhostError");
    if (!el) return;
    if (!msg) {
      el.hidden = true;
      el.textContent = "";
    } else {
      el.hidden = false;
      el.textContent = msg;
    }
  }

  function formatBytes(n) {
    const bytes = Number(n || 0);
    if (!Number.isFinite(bytes) || bytes <= 0) return "--";
    if (bytes >= 1024 * 1024 * 1024) return (bytes / (1024 * 1024 * 1024)).toFixed(2) + " GB";
    if (bytes >= 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + " MB";
    if (bytes >= 1024) return (bytes / 1024).toFixed(1) + " KB";
    return bytes + " B";
  }

  const TARGET_CATALOG = {
    docker: [
      {
        id: "docker-linux-amd64",
        titleZh: "Docker 离线单包 · Linux x86_64 (amd64)",
        titleEn: "Docker Offline Bundle · Linux x86_64 (amd64)",
        descZh: "适用于主流 x86_64 云服务器、企业物理机、群晖 x86 / 飞牛 NAS。内置完整离线镜像 + Nginx + deploy.sh。",
        descEn: "For x86_64 cloud VMs, enterprise servers, and x86 NAS. Includes prebuilt offline images, Nginx, and deploy.sh.",
        badge: "推荐 · amd64",
      },
      {
        id: "docker-linux-arm64",
        titleZh: "Docker 离线单包 · Linux ARM64 (arm64)",
        titleEn: "Docker Offline Bundle · Linux ARM64 (arm64)",
        descZh: "适用于 ARM64 云机、树莓派 4/5、群晖 ARM NAS 及 Apple Silicon Mac Docker Desktop。",
        descEn: "For ARM64 cloud servers, Raspberry Pi, ARM NAS, and Apple Silicon Docker Desktop.",
        badge: "ARM64",
      },
    ],
    native: [
      {
        id: "native-linux-amd64",
        titleZh: "原生绿色包 · Linux x86_64 (amd64)",
        titleEn: "Native Standalone · Linux x86_64 (amd64)",
        descZh: "无需 Docker，内置 SQLite WAL，含 mipo-server.sh 与 systemd 开机自启安装命令（.tar.gz）。",
        descEn: "Zero Docker required. Includes stripped binary, mipo-server.sh, and systemd installer (.tar.gz).",
        badge: "Linux x64",
      },
      {
        id: "native-linux-arm64",
        titleZh: "原生绿色包 · Linux ARM64 (aarch64)",
        titleEn: "Native Standalone · Linux ARM64 (aarch64)",
        descZh: "无需 Docker，适用于 ARM64 Linux 云服务器、树莓派与国产 ARM 主机（.tar.gz）。",
        descEn: "Zero Docker required. For ARM64 Linux servers and SBCs (.tar.gz).",
        badge: "Linux ARM64",
      },
      {
        id: "native-macos-arm64",
        titleZh: "原生绿色包 · macOS Apple Silicon (M1–M4)",
        titleEn: "Native Standalone · macOS Apple Silicon (arm64)",
        descZh: "无需 Docker，解压即跑，适合 Mac mini / 本机家庭服务器常驻运行（.tar.gz）。",
        descEn: "Zero Docker required. Ideal for Mac mini or local home server deployments (.tar.gz).",
        badge: "macOS ARM64",
      },
      {
        id: "native-windows-x64",
        titleZh: "原生绿色包 · Windows x64",
        titleEn: "Native Standalone · Windows x64",
        descZh: "无需 Docker，含 mipo-account-server.exe 与 mipo-server.bat / PowerShell 管理脚本（.zip）。",
        descEn: "Zero Docker required. Includes mipo-account-server.exe and PowerShell/batch scripts (.zip).",
        badge: "Windows x64",
      },
    ],
  };

  function saveTicketSession(token) {
    try {
      sessionStorage.setItem(SESSION_KEY, token);
    } catch (_) {}
  }

  function loadTicketSession() {
    try {
      return sessionStorage.getItem(SESSION_KEY) || "";
    } catch (_) {
      return "";
    }
  }

  function clearTicketSession() {
    try {
      sessionStorage.removeItem(SESSION_KEY);
    } catch (_) {}
  }

  function downloadUrlFor(targetId) {
    const params = new URLSearchParams({ token: downloadToken });
    if (mirrorPref && mirrorPref !== "auto") {
      params.set("source", mirrorPref);
    }
    return `${API_BASE}/download/${encodeURIComponent(targetId)}?${params.toString()}`;
  }

  function renderPackageGrid(kind, containerId) {
    const grid = $(containerId);
    if (!grid) return;
    grid.innerHTML = "";
    const files = (manifestData && manifestData.files) || {};
    for (const meta of TARGET_CATALOG[kind]) {
      const file = files[meta.id];
      const card = document.createElement("div");
      card.className = "sh-pkg";

      const head = document.createElement("div");
      head.className = "sh-pkg-head";
      const title = document.createElement("h3");
      title.className = "sh-pkg-title";
      title.textContent = t(meta.titleZh, meta.titleEn);
      const badge = document.createElement("span");
      badge.className = "sh-badge";
      badge.textContent = meta.badge;
      head.appendChild(title);
      head.appendChild(badge);
      card.appendChild(head);

      const desc = document.createElement("p");
      desc.className = "sh-muted";
      desc.textContent = t(meta.descZh, meta.descEn);
      card.appendChild(desc);

      if (file) {
        const metaLine = document.createElement("div");
        metaLine.className = "sh-pkg-meta";
        metaLine.textContent = `${file.name} · ${formatBytes(file.size)}`;
        card.appendChild(metaLine);

        const actions = document.createElement("div");
        actions.className = "sh-pkg-actions";

        const dlLink = document.createElement("a");
        dlLink.className = "btn btn-primary btn-sm";
        dlLink.href = downloadUrlFor(meta.id);
        dlLink.setAttribute("rel", "noopener noreferrer");
        dlLink.textContent = t("下载离线部署包", "Download Package");
        actions.appendChild(dlLink);

        const copyShaBtn = document.createElement("button");
        copyShaBtn.type = "button";
        copyShaBtn.className = "btn btn-secondary btn-sm";
        copyShaBtn.textContent = t("复制校验码", "Checksum");
        copyShaBtn.title = file.sha256 || "";
        copyShaBtn.addEventListener("click", () => {
          if (navigator.clipboard && file.sha256) {
            navigator.clipboard.writeText(file.sha256);
            copyShaBtn.textContent = t("已复制校验码", "Copied");
            setTimeout(() => { copyShaBtn.textContent = t("复制校验码", "Checksum"); }, 1600);
          }
        });
        actions.appendChild(copyShaBtn);
        card.appendChild(actions);
      } else {
        const pending = document.createElement("div");
        pending.className = "sh-pkg-meta";
        pending.textContent = t("该平台构建包同步中…", "Package syncing…");
        card.appendChild(pending);
      }
      grid.appendChild(card);
    }
  }

  function renderUnlockedState() {
    const badge = $("vaultStatusBadge");
    if (!downloadToken) {
      $("lockedGate").hidden = false;
      $("unlockedDeck").hidden = true;
      badge.className = "sh-badge warn";
      badge.textContent = t("🔒 支付验证后展开下载", "🔒 Locked · Payment Required");
      return;
    }

    $("lockedGate").hidden = true;
    $("unlockedDeck").hidden = false;
    badge.className = "sh-badge ok";
    badge.textContent = t("✓ 已解锁 · 可下载全平台离线包", "✓ Unlocked · Downloads Ready");

    $("unlockedSummary").textContent = t(
      `授权已验证（${subjectLabel || "永久授权"}）`,
      `Verified (${subjectLabel || "Perpetual License"})`
    );
    const ver = (manifestData && manifestData.version) ? `v${manifestData.version}` : t("同步中", "Syncing");
    $("unlockedVersionBadge").textContent = ver;

    if (expiresAt > 0) {
      const remainMin = Math.max(1, Math.round((expiresAt - Date.now()) / 60000));
      $("unlockedExpiryText").textContent = t(
        `当前安全下载凭证剩余约 ${remainMin} 分钟`,
        `Download ticket valid for ~${remainMin} min`
      );
    } else {
      $("unlockedExpiryText").textContent = "";
    }

    $("packagesSyncingNotice").hidden = Boolean(packagesReady && manifestData);
    $("packageTabsWrap").hidden = !Boolean(packagesReady && manifestData);

    if (packagesReady && manifestData) {
      renderPackageGrid("docker", "dockerPkgGrid");
      renderPackageGrid("native", "nativePkgGrid");
      $("dockerPkgGrid").hidden = activePkgTab !== "docker";
      $("nativePkgGrid").hidden = activePkgTab !== "native";
    }
  }

  async function verifyExistingToken(token) {
    showError("");
    try {
      const resp = await fetch(`${API_BASE}/manifest?token=${encodeURIComponent(token)}`, {
        cache: "no-store",
      });
      const data = await resp.json();
      if (!resp.ok || !data.unlocked) {
        clearTicketSession();
        downloadToken = "";
        renderUnlockedState();
        showError((data.error && data.error.message) || t("下载凭证无效或已过期，请重新验证。", "Download ticket expired. Please verify again."));
        return false;
      }
      downloadToken = token;
      subjectLabel = data.subjectLabel || "";
      expiresAt = Number(data.expiresAt || 0);
      packagesReady = data.packagesReady === true;
      manifestData = data.manifest || null;
      saveTicketSession(token);
      renderUnlockedState();
      return true;
    } catch (_) {
      showError(t("暂时无法连接官方验证服务，请稍后重试。", "Could not reach verification server."));
      return false;
    }
  }

  async function unlockWithPayload(payload) {
    showError("");
    const btn = $("unlockBtn");
    if (btn) btn.disabled = true;
    try {
      const resp = await fetch(`${API_BASE}/unlock`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const data = await resp.json();
      if (!resp.ok || !data.unlocked || !data.downloadToken) {
        showError((data.error && data.error.message) || t("验证失败：仅限已支付永久授权用户下载私有部署离线包。", "Verification failed: perpetual buyout license required."));
        return false;
      }
      downloadToken = data.downloadToken;
      subjectLabel = data.subjectLabel || "";
      expiresAt = Number(data.expiresAt || 0);
      packagesReady = data.packagesReady === true;
      manifestData = data.manifest || null;
      saveTicketSession(downloadToken);
      renderUnlockedState();
      return true;
    } catch (_) {
      showError(t("网络异常，请检查网络连接后重试。", "Network error while verifying license."));
      return false;
    } finally {
      if (btn) btn.disabled = false;
    }
  }

  function parseHashParams() {
    const raw = (window.location.hash || "").replace(/^#/, "");
    return new URLSearchParams(raw);
  }

  function scrubSensitiveHash() {
    try {
      if (window.location.hash) {
        history.replaceState(null, "", window.location.pathname + window.location.search);
      }
    } catch (_) {}
  }

  function bindTabsAndCopy() {
    document.querySelectorAll("[data-pkg-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        activePkgTab = btn.getAttribute("data-pkg-tab") || "docker";
        document.querySelectorAll("[data-pkg-tab]").forEach((b) => {
          b.classList.toggle("active", b === btn);
        });
        renderUnlockedState();
      });
    });

    document.querySelectorAll("[data-guide-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const chosen = btn.getAttribute("data-guide-tab");
        document.querySelectorAll("[data-guide-tab]").forEach((b) => {
          b.classList.toggle("active", b === btn);
        });
        document.querySelectorAll("[data-guide-panel]").forEach((panel) => {
          panel.hidden = panel.getAttribute("data-guide-panel") !== chosen;
        });
      });
    });

    document.querySelectorAll("[data-copy-code]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const pre = btn.parentElement && btn.parentElement.querySelector("pre");
        if (!pre) return;
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(pre.textContent || "");
        }
        const prev = btn.textContent;
        btn.textContent = t("已复制", "Copied");
        setTimeout(() => { btn.textContent = prev; }, 1600);
      });
    });
  }

  async function boot() {
    bindTabsAndCopy();

    $("unlockBtn").addEventListener("click", () => {
      const key = ($("unlockKeyInput").value || "").trim();
      if (!key) {
        showError(t("请先输入你的永久买断授权码（如 MIPO-XXXX-XXXX-XXXX-XXXX）。", "Please enter your perpetual activation key."));
        return;
      }
      unlockWithPayload({ activationKey: key });
    });

    $("unlockKeyInput").addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        $("unlockBtn").click();
      }
    });

    $("mirrorSelect").addEventListener("change", (ev) => {
      mirrorPref = ev.target.value || "auto";
      renderUnlockedState();
    });

    $("relockBtn").addEventListener("click", () => {
      clearTicketSession();
      downloadToken = "";
      manifestData = null;
      packagesReady = false;
      $("unlockKeyInput").value = "";
      showError("");
      renderUnlockedState();
    });

    // Auto-unlock priority:
    // 1. Client jump hash: #token=<2h signed download ticket>
    // 2. Post-payment jump from buy.html: #key=<activationKey> or #orderNo=...&orderSecret=...
    // 3. Previously verified sessionStorage ticket in this tab
    const hashParams = parseHashParams();
    const hashToken = hashParams.get("token");
    const hashKey = hashParams.get("key");
    const hashOrderNo = hashParams.get("orderNo");
    const hashOrderSecret = hashParams.get("orderSecret");

    if (hashToken) {
      scrubSensitiveHash();
      await verifyExistingToken(hashToken);
      return;
    }
    if (hashKey) {
      scrubSensitiveHash();
      await unlockWithPayload({ activationKey: hashKey });
      return;
    }
    if (hashOrderNo && hashOrderSecret) {
      scrubSensitiveHash();
      await unlockWithPayload({ orderNo: hashOrderNo, orderSecret: hashOrderSecret });
      return;
    }
    const saved = loadTicketSession();
    if (saved) {
      await verifyExistingToken(saved);
      return;
    }
    renderUnlockedState();
  }

  document.addEventListener("DOMContentLoaded", boot);
})();
