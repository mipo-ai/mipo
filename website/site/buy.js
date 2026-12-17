(() => {
  const API_BASE = "/api/billing";
  const STORAGE_KEY = "mipo.billing.activeOrder";

  let catalog = null;
  let activeTab = "cn-qr"; // "cn-qr" | "paypal" | "contribute"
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

  function primaryProduct() {
    if (!catalog || !Array.isArray(catalog.products) || catalog.products.length === 0) return null;
    return catalog.products.find((p) => p.productCode === "mipo.pro.perpetual") || catalog.products[0];
  }

  function saveOrderSession(orderNo, orderSecret, productCode, provider) {
    try {
      sessionStorage.setItem(STORAGE_KEY, JSON.stringify({ orderNo, orderSecret, productCode, provider }));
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

  function switchTab(nextTab) {
    if (!["cn-qr", "paypal", "contribute"].includes(nextTab)) return;
    activeTab = nextTab;
    document.querySelectorAll("[data-lic-tab]").forEach((btn) => {
      const match = btn.getAttribute("data-lic-tab") === activeTab;
      btn.classList.toggle("active", match);
      btn.setAttribute("aria-selected", match ? "true" : "false");
    });
    for (const id of ["cn-qr", "paypal", "contribute"]) {
      const panel = $(`panel-${id}`);
      if (panel) panel.hidden = id !== activeTab;
    }
    renderPassCard();
  }

  function renderPassCard() {
    const prod = primaryProduct();
    const primaryEl = $("passPricePrimary");
    const subEl = $("passPriceSecondary");
    if (!primaryEl || !subEl) return;

    if (!prod) {
      primaryEl.textContent = t("赞助 / 贡献", "Sponsor / PR");
      subEl.textContent = t("统一单机永久买断 · 零订阅费", "One-time unified license · No subscription");
      return;
    }

    const hasCny = Number(prod.priceCnyCents || 0) > 0;
    const hasUsd = Number(prod.priceUsdCents || 0) > 0;

    if (activeTab === "contribute") {
      primaryEl.textContent = t("免费兑换", "Free via PR");
      subEl.textContent = t(
        "提交合并 PR 或原创技术文章 / 视频即可免费获取",
        "Earn a perpetual pass with a merged PR or original post"
      );
      return;
    }

    if (activeTab === "paypal" && hasUsd) {
      primaryEl.textContent = `${formatMoney(prod.priceUsdCents, "USD")} USD`;
      subEl.textContent = hasCny
        ? t(`一次性买断 · 国内参考 ${formatMoney(prod.priceCnyCents, "CNY")}`, `One-time purchase · CN ref ${formatMoney(prod.priceCnyCents, "CNY")}`)
        : t("一次性买断 · PayPal 自动签发永久授权码", "One-time purchase · Instant PayPal perpetual key");
      return;
    }

    if (hasCny) {
      primaryEl.textContent = formatMoney(prod.priceCnyCents, "CNY");
      subEl.textContent = hasUsd
        ? t(`一次性买断 · 海外 PayPal ${formatMoney(prod.priceUsdCents, "USD")} USD`, `One-time purchase · International ${formatMoney(prod.priceUsdCents, "USD")} USD`)
        : t("参考赞助额度 · 统一单机永久买断", "Suggested sponsorship · One-time unified license");
    } else if (hasUsd) {
      primaryEl.textContent = `${formatMoney(prod.priceUsdCents, "USD")} USD`;
      subEl.textContent = t("一次性买断 · 统一单机永久授权", "One-time purchase · Unified perpetual license");
    } else {
      primaryEl.textContent = t("赞助 / 贡献", "Sponsor / PR");
      subEl.textContent = t("统一单机永久买断 · 零订阅费", "One-time unified license · No subscription");
    }
  }

  function renderQrPanel() {
    const mc = (catalog && catalog.manualContact) || {};
    const prod = primaryProduct();
    const wx = typeof mc.cnWechatQrDataUrl === "string" && mc.cnWechatQrDataUrl.startsWith("data:image/") ? mc.cnWechatQrDataUrl : "";
    const ali = typeof mc.cnAlipayQrDataUrl === "string" && mc.cnAlipayQrDataUrl.startsWith("data:image/") ? mc.cnAlipayQrDataUrl : "";

    const wxImg = $("manualWechatImg");
    const wxPh = $("manualWechatPlaceholder");
    if (wxImg && wxPh) {
      if (wx) {
        wxImg.src = wx;
        wxImg.hidden = false;
        wxPh.hidden = true;
      } else {
        wxImg.hidden = true;
        wxPh.hidden = false;
      }
    }

    const aliImg = $("manualAlipayImg");
    const aliPh = $("manualAlipayPlaceholder");
    if (aliImg && aliPh) {
      if (ali) {
        aliImg.src = ali;
        aliImg.hidden = false;
        aliPh.hidden = true;
      } else {
        aliImg.hidden = true;
        aliPh.hidden = false;
      }
    }

    const cnyText = prod && prod.priceCnyCents > 0
      ? t(`参考赞助 ${formatMoney(prod.priceCnyCents, "CNY")}`, `Suggested ${formatMoney(prod.priceCnyCents, "CNY")}`)
      : "";

    for (const badgeId of ["wechatPriceBadge", "alipayPriceBadge"]) {
      const el = $(badgeId);
      if (!el) continue;
      if (cnyText) {
        el.textContent = cnyText;
        el.hidden = false;
      } else {
        el.hidden = true;
      }
    }

    const strip = $("manualContactStrip");
    const instEl = $("manualSponsorInstructions");
    const contactEl = $("manualSponsorContact");
    const instructions = String(mc.instructions || "").trim();
    const contactVal = String(mc.contactValue || "").trim();
    const contactChan = String(mc.contactChannel || "").trim();
    if (strip) {
      if (instructions || contactVal) {
        strip.hidden = false;
        if (instEl) {
          instEl.textContent = instructions || t(
            "扫码赞赏后请打开客户端「设置 → 授权管理」提交联系方式与备注核验发码。",
            "After scanning, open Settings → Authorization in MIPO Desktop to submit your verification note."
          );
        }
        if (contactEl) {
          if (contactVal) {
            contactEl.hidden = false;
            contactEl.textContent = contactChan ? `${contactChan}: ${contactVal}` : contactVal;
          } else {
            contactEl.hidden = true;
          }
        }
      } else {
        strip.hidden = true;
      }
    }
  }

  function renderPayPalPanel() {
    if (!catalog) return;
    const prod = primaryProduct();
    const globalMethods = catalog.globalMethods || [];
    const hasPayPal = globalMethods.some((m) => m && m.id === "paypal");
    const availableInGlobal = Boolean(prod && prod.availableInGlobal === true && prod.priceUsdCents > 0);

    const priceChip = $("paypalCardPrice");
    if (priceChip) {
      if (prod && prod.priceUsdCents > 0) {
        priceChip.textContent = `${formatMoney(prod.priceUsdCents, "USD")} USD`;
        priceChip.hidden = false;
      } else {
        priceChip.hidden = true;
      }
    }

    const submitBtn = $("createOrderBtn");
    const hint = $("methodUnavailableHint");
    const hintText = $("methodUnavailableText");
    if (submitBtn && hint) {
      if (!hasPayPal) {
        submitBtn.hidden = true;
        submitBtn.disabled = true;
        hint.hidden = false;
        if (hintText) {
          hintText.textContent = t(
            "当前海外 PayPal 在线通道尚未开启，你可以直接使用微信 / 支付宝扫码赞赏，或通过提交 GitHub PR / 原创文章免费兑换。",
            "PayPal checkout is currently disabled on this server. Please use WeChat/Alipay QR or redeem via a GitHub PR or article contribution."
          );
        }
      } else if (!availableInGlobal) {
        submitBtn.hidden = true;
        submitBtn.disabled = true;
        hint.hidden = false;
        if (hintText) {
          hintText.textContent = t(
            "当前统一许可证暂未配置美元价格，请切换到微信 / 支付宝扫码或贡献兑换通道。",
            "USD pricing is not configured yet. Please use WeChat/Alipay QR or contribute to earn a pass."
          );
        }
      } else {
        submitBtn.hidden = false;
        submitBtn.disabled = false;
        hint.hidden = true;
      }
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
    showError("");
  }

  function showPendingOrder(order) {
    activeOrder = order;
    $("orderFormSection").hidden = true;
    $("fulfilledSection").hidden = true;
    $("pendingOrderSection").hidden = false;
    $("pendingOrderNo").textContent = order.orderNo || "";
    $("pendingTitle").textContent = t(
      "请前往 PayPal 完成美元支付",
      "Complete Payment with PayPal"
    );
    $("pendingDesc").textContent = t(
      "在 PayPal 授权付款后会自动返回本页并扣款签发你的专属永久授权码。",
      "After approving on PayPal you will return here automatically to capture and receive your key."
    );

    const link = $("openCheckoutLink");
    if (order.checkoutUrl && order.checkoutUrl.startsWith("http")) {
      link.hidden = false;
      link.href = order.checkoutUrl;
    } else {
      link.hidden = true;
    }

    stopPolling();
    pollTimer = setInterval(() => pollOrderStatus(false), 2500);
  }

  async function capturePayPalOrder(manual) {
    if (!activeOrder || !activeOrder.orderNo || !activeOrder.orderSecret) return;
    try {
      const resp = await fetch(`${API_BASE}/orders/${encodeURIComponent(activeOrder.orderNo)}/capture`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ orderSecret: activeOrder.orderSecret }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        if (manual) {
          showError((data.error && data.error.message) || t("暂未确认 PayPal 扣款，请在 PayPal 完成付款后再试。", "PayPal payment not approved yet. Complete checkout on PayPal and try again."));
        }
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
      } else if (manual) {
        showError(t("PayPal 订单尚未完成，请稍后重试。", "PayPal payment not completed yet."));
      }
    } catch (_) {
      if (manual) {
        showError(t("确认 PayPal 订单时网络出错，请点击重试。", "Network error while capturing PayPal order."));
      }
    }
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
        await capturePayPalOrder(true);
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
        if (data.activationKey) {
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
    const prod = primaryProduct();
    if (!prod) return;
    const email = ($("buyerEmailInput").value || "").trim();
    const btn = $("createOrderBtn");
    btn.disabled = true;
    try {
      const resp = await fetch(`${API_BASE}/orders`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          productCode: prod.productCode,
          region: "GLOBAL",
          payMethod: "paypal",
          buyerEmail: email,
          language: isZh() ? "zh-CN" : "en-US",
          source: "web",
        }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        showError((data.error && data.error.message) || t("下单失败，请稍后重试。", "Could not create PayPal order."));
        return;
      }
      saveOrderSession(data.orderNo, data.orderSecret, data.productCode, "paypal");
      showPendingOrder(data);
      if (data.checkoutUrl && data.checkoutUrl.startsWith("http")) {
        window.location.href = data.checkoutUrl;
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

      renderQrPanel();
      renderPayPalPanel();

      const params = new URLSearchParams(window.location.search);
      const isPayPalReturn = params.get("paypal_return") === "1";
      const isPayPalCancel = params.get("paypal_cancel") === "1";
      const returnOrderNo = params.get("order_no") || params.get("order");
      const saved = loadOrderSession();
      const hasPayPal = (catalog.globalMethods || []).some((m) => m && m.id === "paypal");
      const isGlobalVisitor = String(catalog.region || "").toUpperCase() === "GLOBAL";

      if (isPayPalReturn || isPayPalCancel || (saved && saved.orderNo)) {
        switchTab("paypal");
      } else if (isGlobalVisitor && hasPayPal) {
        switchTab("paypal");
      } else {
        switchTab("cn-qr");
      }

      if (isPayPalCancel) {
        resetOrderUi();
        showError(t("你已取消本次 PayPal 付款，可随时重新发起支付。", "PayPal checkout was cancelled. You can start again anytime."));
        return;
      }

      if (saved && saved.orderNo && saved.orderSecret && (!returnOrderNo || returnOrderNo === saved.orderNo)) {
        activeOrder = saved;
        $("orderFormSection").hidden = true;
        $("pendingOrderSection").hidden = false;
        $("pendingOrderNo").textContent = saved.orderNo;
        $("pendingTitle").textContent = isPayPalReturn
          ? t("正在向 PayPal 确认并完成扣款…", "Capturing Your PayPal Payment…")
          : t("正在确认订单入账状态…", "Confirming Your Payment…");

        if (isPayPalReturn) {
          await capturePayPalOrder(true);
        } else {
          await pollOrderStatus(false);
        }
        if (activeOrder && $("fulfilledSection").hidden) {
          stopPolling();
          pollTimer = setInterval(() => pollOrderStatus(false), 2500);
        }
      }
    } catch (_) {
      renderPassCard();
      showError(t("暂时无法读取实时收款配置，请稍后刷新或直接在客户端「设置 → 授权管理」查看最新授权信息。", "Could not load live catalog right now. Please refresh or view details inside MIPO Desktop → Settings → Authorization."));
    }
  }

  document.addEventListener("mipo:lang", () => {
    renderPassCard();
    renderQrPanel();
    renderPayPalPanel();
  });

  document.addEventListener("DOMContentLoaded", () => {
    document.querySelectorAll("[data-lic-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        showError("");
        switchTab(btn.getAttribute("data-lic-tab"));
      });
    });
    document.querySelectorAll("[data-switch-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        showError("");
        switchTab(btn.getAttribute("data-switch-tab"));
      });
    });

    $("createOrderBtn").addEventListener("click", createOrder);
    $("checkNowBtn").addEventListener("click", () => capturePayPalOrder(true));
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
