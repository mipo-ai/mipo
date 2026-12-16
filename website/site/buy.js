(() => {
  const API_BASE = "/api/billing";
  const STORAGE_KEY = "mipo.billing.activeOrder";

  let catalog = null;
  let region = "CN";
  let selectedProductCode = "";
  let selectedMethod = "";
  let activeOrder = null;
  let pollTimer = null;

  const $ = (id) => document.getElementById(id);

  function isZh() {
    const lang = (document.documentElement.lang || navigator.language || "zh-CN").toLowerCase();
    return lang.startsWith("zh");
  }

  function t(zh, en) {
    return isZh() ? zh : en;
  }

  function showError(msg) {
    const box = $("buyError");
    if (!box) return;
    if (!msg) {
      box.hidden = true;
      box.textContent = "";
    } else {
      box.hidden = false;
      box.textContent = msg;
    }
  }

  function formatMoney(cents, currency) {
    if (!cents || cents <= 0) return t("暂未定价", "Not priced");
    const sym = currency === "USD" ? "$" : "¥";
    const n = Number(cents) / 100;
    return sym + (cents % 100 === 0 ? String(Math.round(n)) : n.toFixed(2));
  }

  function methodLabel(id) {
    if (id === "wechat") return t("微信支付", "WeChat Pay");
    if (id === "alipay") return t("支付宝", "Alipay");
    return t("国际信用卡 / Apple Pay / PayPal", "Card / Apple Pay / PayPal");
  }

  function currentMethods() {
    if (!catalog) return [];
    return region === "CN" ? (catalog.cnMethods || []) : (catalog.globalMethods || []);
  }

  function currentProduct() {
    if (!catalog || !Array.isArray(catalog.products)) return null;
    return catalog.products.find((p) => p.productCode === selectedProductCode) || null;
  }

  function saveOrderSession(orderNo, orderSecret, productCode) {
    try {
      sessionStorage.setItem(STORAGE_KEY, JSON.stringify({ orderNo, orderSecret, productCode }));
    } catch (_) {}
  }

  function loadOrderSession() {
    try {
      const raw = sessionStorage.getItem(STORAGE_KEY);
      return raw ? JSON.parse(raw) : null;
    } catch (_) {
      return null;
    }
  }

  function clearOrderSession() {
    try {
      sessionStorage.removeItem(STORAGE_KEY);
    } catch (_) {}
  }

  function renderRegionTabs() {
    $("regionCnBtn").classList.toggle("active", region === "CN");
    $("regionGlobalBtn").classList.toggle("active", region === "GLOBAL");
    const note = $("regionDetectedNote");
    if (note && catalog) {
      note.textContent = catalog.country
        ? t(`已自动识别地区：${catalog.country}`, `Detected region: ${catalog.country}`)
        : t("可随时手动切换人民币 / 美元结算", "Switch between CNY and USD billing anytime");
    }
  }

  function renderManualSponsor() {
    const panel = $("manualSponsorPanel");
    if (!panel || !catalog) return;
    const mc = catalog.manualContact || {};
    const wx = typeof mc.cnWechatQrDataUrl === "string" && mc.cnWechatQrDataUrl.startsWith("data:image/") ? mc.cnWechatQrDataUrl : "";
    const ali = typeof mc.cnAlipayQrDataUrl === "string" && mc.cnAlipayQrDataUrl.startsWith("data:image/") ? mc.cnAlipayQrDataUrl : "";
    const contactVal = String(mc.contactValue || "").trim();
    const contactChan = String(mc.contactChannel || "").trim();
    const instructions = String(mc.instructions || "").trim();

    if (!wx && !ali && !contactVal && !instructions) {
      panel.hidden = true;
      return;
    }
    panel.hidden = false;
    if (instructions && $("manualSponsorInstructions")) {
      $("manualSponsorInstructions").textContent = instructions;
    }
    const badge = $("manualSponsorContact");
    if (badge) {
      if (contactVal) {
        badge.hidden = false;
        badge.textContent = contactChan ? `${contactChan}: ${contactVal}` : contactVal;
      } else {
        badge.hidden = true;
      }
    }
    const wxWrap = $("manualWechatWrap");
    const wxImg = $("manualWechatImg");
    if (wxWrap && wxImg) {
      wxWrap.hidden = !wx;
      if (wx) wxImg.src = wx;
    }
    const aliWrap = $("manualAlipayWrap");
    const aliImg = $("manualAlipayImg");
    if (aliWrap && aliImg) {
      aliWrap.hidden = !ali;
      if (ali) aliImg.src = ali;
    }
  }

  function renderProducts() {
    renderManualSponsor();
    const grid = $("productGrid");
    const bar = $("buyBar");
    if (!grid || !catalog) return;
    const list = catalog.products || [];
    const hasAnyMethods = ((catalog.cnMethods || []).length + (catalog.globalMethods || []).length) > 0;
    if (list.length === 0 || !hasAnyMethods) {
      grid.innerHTML = "";
      grid.hidden = true;
      if (bar) bar.hidden = true;
      $("checkoutPanel").hidden = true;
      return;
    }
    grid.hidden = false;
    if (bar) bar.hidden = false;
    if (!selectedProductCode || !list.some((p) => p.productCode === selectedProductCode)) {
      selectedProductCode = list[0].productCode;
    }
    grid.innerHTML = "";
    for (const p of list) {
      const card = document.createElement("div");
      card.className = "prod-card" + (p.productCode === selectedProductCode ? " selected" : "");
      const cents = region === "CN" ? p.priceCnyCents : p.priceUsdCents;
      const cur = region === "CN" ? "CNY" : "USD";
      const badgeText = p.kind === "subapp"
        ? (p.billingMode === "one_time" ? t("子应用 · 一次性付费", "Sub-App · One-Time") : t("子应用 · 买断", "Sub-App · Buyout"))
        : t("全能单机永久买断", "Perpetual All-Access");
      card.innerHTML = `
        <span class="prod-badge"></span>
        <strong style="font-size:17px;"></strong>
        <div class="prod-price"></div>
        <p class="buy-muted" style="margin:0;"></p>
      `;
      card.querySelector(".prod-badge").textContent = badgeText;
      card.querySelector("strong").textContent = p.name || p.productCode;
      card.querySelector(".prod-price").textContent = formatMoney(cents, cur);
      card.querySelector(".buy-muted").textContent = p.description || "";
      card.addEventListener("click", () => {
        selectedProductCode = p.productCode;
        resetOrderUi();
        renderProducts();
        renderCheckout();
      });
      grid.appendChild(card);
    }
    renderCheckout();
  }

  function renderCheckout() {
    const panel = $("checkoutPanel");
    const prod = currentProduct();
    if (!panel || !prod) {
      if (panel) panel.hidden = true;
      return;
    }
    panel.hidden = false;
    const cents = region === "CN" ? prod.priceCnyCents : prod.priceUsdCents;
    const cur = region === "CN" ? "CNY" : "USD";
    $("selectedProductName").textContent = prod.name || prod.productCode;
    $("selectedProductDesc").textContent = prod.description || "";
    $("selectedProductPrice").textContent = formatMoney(cents, cur);

    const methods = currentMethods();
    if (!methods.some((m) => m.id === selectedMethod)) {
      selectedMethod = methods.length > 0 ? methods[0].id : "";
    }
    const container = $("methodButtons");
    container.innerHTML = "";
    for (const m of methods) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "method-btn" + (m.id === selectedMethod ? " active" : "");
      btn.textContent = methodLabel(m.id);
      btn.addEventListener("click", () => {
        selectedMethod = m.id;
        renderCheckout();
      });
      container.appendChild(btn);
    }

    const available = region === "CN" ? prod.availableInCn : prod.availableInGlobal;
    const hint = $("methodUnavailableHint");
    const submitBtn = $("createOrderBtn");
    if (methods.length === 0) {
      hint.hidden = false;
      hint.textContent = region === "CN"
        ? t("当前暂未配置国内支付网关，可切换为海外国际卡结算。", "Domestic China gateway is not configured yet; you can switch to International USD.")
        : t("当前暂未配置海外收款网关，可切换为中国大陆结算。", "International MoR gateway is not configured yet; you can switch to China CNY.");
      submitBtn.disabled = true;
    } else if (!available) {
      hint.hidden = false;
      hint.textContent = t("该商品暂未在当前地区设置价格或外部商品 ID。", "This product is not priced for the selected region yet.");
      submitBtn.disabled = true;
    } else {
      hint.hidden = true;
      submitBtn.disabled = false;
    }
  }

  function stopPolling() {
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function resetOrderUi() {
    stopPolling();
    activeOrder = null;
    clearOrderSession();
    $("orderFormSection").hidden = false;
    $("pendingOrderSection").hidden = true;
    $("fulfilledSection").hidden = true;
    $("qrBox").hidden = true;
    $("qrBox").innerHTML = "";
    showError("");
  }

  function showPendingOrder(order) {
    activeOrder = order;
    $("orderFormSection").hidden = true;
    $("fulfilledSection").hidden = true;
    $("pendingOrderSection").hidden = false;
    $("pendingOrderNo").textContent = order.orderNo || "";

    const qrBox = $("qrBox");
    const link = $("openCheckoutLink");
    if (order.qrSvg && order.qrSvg.startsWith("<svg")) {
      qrBox.hidden = false;
      qrBox.innerHTML = order.qrSvg;
      $("pendingTitle").textContent = t("请使用手机扫码完成支付", "Scan the QR Code to Complete Payment");
      $("pendingDesc").textContent = t("支付成功后页面将自动签发并展示你的专属永久授权码。", "Your activation key will appear here automatically once payment clears.");
    } else {
      qrBox.hidden = true;
      qrBox.innerHTML = "";
      $("pendingTitle").textContent = t("请前往安全收银台完成支付", "Complete Payment on the Checkout Page");
      $("pendingDesc").textContent = t("完成支付后会自动返回本页并签发你的专属永久授权码。", "You will return here automatically once payment clears to receive your key.");
    }

    if (order.checkoutUrl && order.checkoutUrl.startsWith("http")) {
      link.hidden = false;
      link.href = order.checkoutUrl;
    } else {
      link.hidden = true;
    }

    stopPolling();
    pollTimer = setInterval(() => pollOrderStatus(false), 2500);
  }

  async function pollOrderStatus(manual) {
    if (!activeOrder || !activeOrder.orderNo || !activeOrder.orderSecret) return;
    try {
      const url = `${API_BASE}/orders/${encodeURIComponent(activeOrder.orderNo)}?secret=${encodeURIComponent(activeOrder.orderSecret)}`;
      const resp = await fetch(url, { cache: "no-store" });
      const data = await resp.json();
      if (!resp.ok) {
        if (manual) showError((data.error && data.error.message) || t("查询订单失败", "Failed to check order status"));
        return;
      }
      if (data.status === "fulfilled") {
        stopPolling();
        if (data.keyReady) {
          await claimKey(activeOrder.orderNo, activeOrder.orderSecret, data.emailSent);
        } else {
          $("orderFormSection").hidden = true;
          $("pendingOrderSection").hidden = true;
          $("fulfilledSection").hidden = false;
          $("claimedKeyText").textContent = data.keyPreview || t("授权码已领取（请查收邮箱备份）", "Key already claimed (check your email backup)");
          clearOrderSession();
        }
      } else if (data.status === "expired" || data.status === "failed") {
        stopPolling();
        showError(t("订单已过期或失效，请重新下单。", "This order expired. Please start a new checkout."));
      } else if (data.status === "refunded") {
        stopPolling();
        showError(t("该订单已退款，关联授权已吊销。", "This order was refunded and its license was revoked."));
      } else if (manual) {
        showError(t("暂未检测到入账，如刚刚完成付款请稍等几秒再试。", "Payment not confirmed yet. Please wait a few seconds and try again."));
      }
    } catch (_) {
      if (manual) showError(t("网络请求失败，请检查网络连接。", "Network error while checking order status."));
    }
  }

  async function claimKey(orderNo, orderSecret, emailSent) {
    try {
      const resp = await fetch(`${API_BASE}/orders/${encodeURIComponent(orderNo)}/claim`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ orderSecret }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        showError((data.error && data.error.message) || t("提取授权码失败，请检查邮件备份。", "Failed to claim activation key."));
        return;
      }
      clearOrderSession();
      $("orderFormSection").hidden = true;
      $("pendingOrderSection").hidden = true;
      $("fulfilledSection").hidden = false;
      $("claimedKeyText").textContent = data.activationKey || "";
      const selfhostBtn = $("goSelfhostBtn");
      if (selfhostBtn) {
        const isMainBuyout = !selectedProductCode || !selectedProductCode.startsWith("mipo.subapp.");
        if (isMainBuyout && data.activationKey) {
          selfhostBtn.href = `/selfhost.html#key=${encodeURIComponent(data.activationKey)}`;
          selfhostBtn.hidden = false;
        } else {
          selfhostBtn.hidden = true;
        }
      }
      if (emailSent) {
        $("fulfilledHint").textContent = t(
          "已同时向你填写的邮箱发送授权码备份。打开 MIPO 客户端 → 进入「设置 → 授权管理」→ 粘贴上方授权码并激活。",
          "A backup copy was also emailed to you. Open MIPO Desktop → Settings → Authorization → paste the key and activate."
        );
      }
    } catch (_) {
      showError(t("提取授权码时网络中断，请点击重试。", "Network error while claiming activation key."));
    }
  }

  async function createOrder() {
    showError("");
    const prod = currentProduct();
    if (!prod || !selectedMethod) return;
    const email = ($("buyerEmailInput").value || "").trim();
    const btn = $("createOrderBtn");
    btn.disabled = true;
    try {
      const resp = await fetch(`${API_BASE}/orders`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          productCode: prod.productCode,
          region,
          payMethod: selectedMethod,
          buyerEmail: email,
          language: isZh() ? "zh-CN" : "en-US",
          source: "web",
        }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        showError((data.error && data.error.message) || t("下单失败，请稍后重试。", "Could not create order."));
        return;
      }
      saveOrderSession(data.orderNo, data.orderSecret, data.productCode);
      showPendingOrder(data);
      if (!data.qrSvg && data.checkoutUrl && data.checkoutUrl.startsWith("http")) {
        window.open(data.checkoutUrl, "_blank", "noopener,noreferrer");
      }
    } catch (_) {
      showError(t("无法连接收款服务，请稍后重试。", "Could not reach billing service."));
    } finally {
      btn.disabled = false;
    }
  }

  async function loadCatalog() {
    try {
      const resp = await fetch(`${API_BASE}/catalog`, { cache: "no-store" });
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      catalog = await resp.json();
      region = String(catalog.region || "CN").toUpperCase() === "GLOBAL" ? "GLOBAL" : "CN";
      if (region === "CN" && (catalog.cnMethods || []).length === 0 && (catalog.globalMethods || []).length > 0) {
        region = "GLOBAL";
      } else if (region === "GLOBAL" && (catalog.globalMethods || []).length === 0 && (catalog.cnMethods || []).length > 0) {
        region = "CN";
      }
      renderRegionTabs();
      renderProducts();

      // Resume order automatically after returning from checkout redirect (?order=MPO...).
      const params = new URLSearchParams(window.location.search);
      const returnOrderNo = params.get("order");
      const saved = loadOrderSession();
      if (saved && saved.orderNo && saved.orderSecret && (!returnOrderNo || returnOrderNo === saved.orderNo)) {
        if (saved.productCode) selectedProductCode = saved.productCode;
        renderProducts();
        activeOrder = saved;
        $("orderFormSection").hidden = true;
        $("pendingOrderSection").hidden = false;
        $("pendingOrderNo").textContent = saved.orderNo;
        $("pendingTitle").textContent = t("正在确认订单入账状态…", "Confirming Your Payment…");
        await pollOrderStatus(false);
        if (activeOrder && $("fulfilledSection").hidden) {
          stopPolling();
          pollTimer = setInterval(() => pollOrderStatus(false), 2500);
        }
      }
    } catch (_) {
      showError(t("暂时无法读取商品定价目录，请刷新页面重试。", "Could not load pricing catalog. Please refresh and try again."));
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    $("regionCnBtn").addEventListener("click", () => {
      region = "CN";
      renderRegionTabs();
      renderProducts();
    });
    $("regionGlobalBtn").addEventListener("click", () => {
      region = "GLOBAL";
      renderRegionTabs();
      renderProducts();
    });
    $("createOrderBtn").addEventListener("click", createOrder);
    $("checkNowBtn").addEventListener("click", () => pollOrderStatus(true));
    $("cancelOrderBtn").addEventListener("click", resetOrderUi);
    $("copyKeyBtn").addEventListener("click", () => {
      const key = $("claimedKeyText").textContent.trim();
      if (!key) return;
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(key);
      }
      $("copyKeyBtn").textContent = t("已复制", "Copied");
      setTimeout(() => { $("copyKeyBtn").textContent = t("复制授权码", "Copy Key"); }, 1800);
    });
    loadCatalog();
  });
})();
