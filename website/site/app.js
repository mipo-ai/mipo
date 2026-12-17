(function () {
  var THEME_KEY = 'mipo-theme';
  var LANG_KEY = 'mipo-lang';
  var RELEASE_FALLBACK_URL = '#downloads';
  var ASSET_VERSION = '?v=dev';

  var SUPPORTED_LANGS = [
    { code: 'zh-CN', name: '简体中文', short: '简中', htmlLang: 'zh-CN' },
    { code: 'zh-TW', name: '繁體中文', short: '繁中', htmlLang: 'zh-TW' },
    { code: 'en',    name: 'English',  short: 'EN',   htmlLang: 'en' },
    { code: 'ja',    name: '日本語',   short: '日本語', htmlLang: 'ja' },
    { code: 'ko',    name: '한국어',   short: '한국어', htmlLang: 'ko' },
    { code: 'fr',    name: 'Français', short: 'FR',   htmlLang: 'fr' },
    { code: 'de',    name: 'Deutsch',  short: 'DE',   htmlLang: 'de' },
    { code: 'es',    name: 'Español',  short: 'ES',   htmlLang: 'es' },
    { code: 'pt-BR', name: 'Português (Brasil)', short: 'PT', htmlLang: 'pt-BR' },
    { code: 'ru',    name: 'Русский',  short: 'RU',   htmlLang: 'ru' }
  ];

  var BUILTIN_UI = {
    'zh-CN': {
      'ui.langButtonAria': '切换语言',
      'ui.langMenuAria': '选择界面语言',
      'ui.themeToLight': '切换到浅色主题',
      'ui.themeToDark': '切换到深色主题',
      'ui.verified': '官方校验通过',
      'ui.downloadFor': '下载 {platform}',
      'ui.downloadDesktop': '下载桌面端',
      'ui.detectedBanner': '已自动识别你的设备：{platform} — 推荐直接安装下方高亮版本',
      'ui.detectedMacUnknown': '已识别你的设备为 macOS — 请根据芯片类型选择 Apple Silicon（M1–M4）或 Intel 版本',
      'ui.detectedMobile': '当前为移动设备访问 — 请在 macOS / Windows / Linux 电脑上下载安装 MIPO HUB 桌面端',
      'ui.detectedFallback': '选择与你电脑操作系统匹配的官方安装包进行下载',
      'ui.recommendedBadge': '推荐安装 · 当前设备',
      'ui.qqCopied': '已复制 QQ 群号 1138175054',
      'ui.mirrorCnActive': '国内镜像线路 (Gitee)',
      'ui.mirrorGlobalActive': '海外直连线路 (GitHub)',
      'ui.mirrorSwitchCn': '切换国内线路',
      'ui.mirrorSwitchGlobal': '切换海外线路',
      'ui.platform.macos-arm64': 'macOS (Apple Silicon)',
      'ui.platform.macos-x64': 'macOS (Intel)',
      'ui.platform.windows-x64': 'Windows 10/11 (x64)',
      'ui.platform.linux-x64': 'Linux (x64 .deb)'
    },
    'en': {
      'ui.langButtonAria': 'Switch language',
      'ui.langMenuAria': 'Select language',
      'ui.themeToLight': 'Switch to light theme',
      'ui.themeToDark': 'Switch to dark theme',
      'ui.verified': 'Verified',
      'ui.downloadFor': 'Download for {platform}',
      'ui.downloadDesktop': 'Download Desktop',
      'ui.detectedBanner': 'Detected your device: {platform} — highlighted installer recommended below',
      'ui.detectedMacUnknown': 'Detected macOS — choose Apple Silicon (M1–M4) or Intel based on your Mac chip',
      'ui.detectedMobile': 'Viewing on a mobile device — download MIPO HUB Desktop on your macOS, Windows, or Linux computer',
      'ui.detectedFallback': 'Choose the official installer matching your operating system',
      'ui.recommendedBadge': 'Recommended · Your Device',
      'ui.qqCopied': 'Copied QQ Group 1138175054',
      'ui.mirrorCnActive': 'China Mirror (Gitee)',
      'ui.mirrorGlobalActive': 'Global Route (GitHub)',
      'ui.mirrorSwitchCn': 'Switch to China Mirror',
      'ui.mirrorSwitchGlobal': 'Switch to Global Route',
      'ui.platform.macos-arm64': 'macOS (Apple Silicon)',
      'ui.platform.macos-x64': 'macOS (Intel)',
      'ui.platform.windows-x64': 'Windows 10/11 (x64)',
      'ui.platform.linux-x64': 'Linux (x64 .deb)'
    }
  };

  var localeCache = {};
  var currentLang = 'zh-CN';
  var latestReleaseData = null;
  var mirrorOverride = null;
  var detectedState = { platform: null, kind: 'unknown', macUncertain: false };

  function normalizeLangCode(raw) {
    if (!raw || typeof raw !== 'string') return null;
    var s = raw.trim().replace(/_/g, '-').toLowerCase();
    if (!s) return null;
    if (s === 'zh' || s === 'zh-cn' || s === 'zh-sg' || s.indexOf('zh-hans') === 0) return 'zh-CN';
    if (s === 'zh-tw' || s === 'zh-hk' || s === 'zh-mo' || s.indexOf('zh-hant') === 0) return 'zh-TW';
    if (s === 'en' || s.indexOf('en-') === 0) return 'en';
    if (s === 'ja' || s.indexOf('ja-') === 0) return 'ja';
    if (s === 'ko' || s.indexOf('ko-') === 0) return 'ko';
    if (s === 'fr' || s.indexOf('fr-') === 0) return 'fr';
    if (s === 'de' || s.indexOf('de-') === 0) return 'de';
    if (s === 'es' || s.indexOf('es-') === 0) return 'es';
    if (s === 'pt' || s.indexOf('pt-') === 0) return 'pt-BR';
    if (s === 'ru' || s.indexOf('ru-') === 0) return 'ru';
    return null;
  }

  function langMeta(code) {
    for (var i = 0; i < SUPPORTED_LANGS.length; i++) {
      if (SUPPORTED_LANGS[i].code === code) return SUPPORTED_LANGS[i];
    }
    return SUPPORTED_LANGS[0];
  }

  function getUrlLang() {
    try {
      var params = new URLSearchParams(window.location.search || '');
      return normalizeLangCode(params.get('lang'));
    } catch (e) {
      return null;
    }
  }

  function getStoredLang() {
    var fromUrl = getUrlLang();
    if (fromUrl) return fromUrl;
    try {
      var saved = normalizeLangCode(localStorage.getItem(LANG_KEY));
      if (saved) return saved;
    } catch (e) {}
    var navList = (navigator.languages && navigator.languages.length) ? navigator.languages : [navigator.language || 'zh-CN'];
    for (var i = 0; i < navList.length; i++) {
      var mapped = normalizeLangCode(navList[i]);
      if (mapped) return mapped;
    }
    return 'en';
  }

  function t(key, vars) {
    var dict = localeCache[currentLang];
    var val = (dict && dict[key])
      || (BUILTIN_UI[currentLang] && BUILTIN_UI[currentLang][key])
      || (localeCache['en'] && localeCache['en'][key])
      || (BUILTIN_UI['en'] && BUILTIN_UI['en'][key])
      || (BUILTIN_UI['zh-CN'] && BUILTIN_UI['zh-CN'][key])
      || '';
    if (vars && val) {
      Object.keys(vars).forEach(function (k) {
        val = val.replace(new RegExp('\\{' + k + '\\}', 'g'), vars[k]);
      });
    }
    return val;
  }

  function loadLocaleDict(lang) {
    if (lang === 'zh-CN' || lang === 'en') {
      return Promise.resolve(localeCache[lang] || BUILTIN_UI[lang]);
    }
    if (localeCache[lang]) return Promise.resolve(localeCache[lang]);
    return fetch('/locales/' + lang + '.json' + ASSET_VERSION)
      .then(function (r) {
        if (!r.ok) throw new Error('locale status ' + r.status);
        return r.json();
      })
      .then(function (json) {
        localeCache[lang] = json || {};
        return localeCache[lang];
      })
      .catch(function () {
        return null;
      });
  }

  function getStoredTheme() {
    try {
      var v = localStorage.getItem(THEME_KEY);
      if (v === 'light' || v === 'dark') return v;
    } catch (e) {}
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }

  function updateThemeButtonLabel(theme) {
    var btn = document.getElementById('themeToggle');
    if (!btn) return;
    btn.setAttribute('aria-label', theme === 'dark' ? t('ui.themeToLight') : t('ui.themeToDark'));
    btn.textContent = theme === 'dark' ? '☀' : '☾';
  }

  function applyTheme(theme) {
    document.documentElement.setAttribute('data-theme', theme);
    try { localStorage.setItem(THEME_KEY, theme); } catch (e) {}
    updateThemeButtonLabel(theme);
  }

  function renderDomForLang(lang, dict) {
    var meta = langMeta(lang);
    document.documentElement.lang = meta.htmlLang;

    var nodes = document.querySelectorAll('[data-i18n], [data-zh][data-en]');
    nodes.forEach(function (el) {
      var key = el.getAttribute('data-i18n');
      var text = null;
      if (lang === 'zh-CN') {
        text = el.getAttribute('data-zh');
      } else if (lang === 'en') {
        text = el.getAttribute('data-en');
      } else if (dict && key && dict[key]) {
        text = dict[key];
      } else {
        text = el.getAttribute('data-en') || el.getAttribute('data-zh');
      }
      if (text !== null && text !== undefined) {
        el.textContent = text;
      }
    });

    var phNodes = document.querySelectorAll('[data-i18n-ph], [data-zh-ph][data-en-ph]');
    phNodes.forEach(function (el) {
      var key = el.getAttribute('data-i18n-ph');
      var ph = null;
      if (lang === 'zh-CN') {
        ph = el.getAttribute('data-zh-ph');
      } else if (lang === 'en') {
        ph = el.getAttribute('data-en-ph');
      } else if (dict && key && dict[key]) {
        ph = dict[key];
      } else {
        ph = el.getAttribute('data-en-ph') || el.getAttribute('data-zh-ph');
      }
      if (ph !== null && ph !== undefined) {
        el.setAttribute('placeholder', ph);
      }
    });

    var body = document.body;
    if (body) {
      var titleKey = body.getAttribute('data-i18n-title');
      var title = lang === 'zh-CN'
        ? body.getAttribute('data-title-zh')
        : (lang === 'en'
          ? body.getAttribute('data-title-en')
          : ((dict && titleKey && dict[titleKey]) || body.getAttribute('data-title-en')));
      if (title) document.title = title;

      var descKey = body.getAttribute('data-i18n-desc');
      var desc = lang === 'zh-CN'
        ? body.getAttribute('data-desc-zh')
        : (lang === 'en'
          ? body.getAttribute('data-desc-en')
          : ((dict && descKey && dict[descKey]) || body.getAttribute('data-desc-en')));
      var metaDesc = document.querySelector('meta[name="description"]');
      if (desc && metaDesc) metaDesc.setAttribute('content', desc);
    }

    var langLabel = document.getElementById('langLabel');
    var langBtn = document.getElementById('langToggle');
    var langMenu = document.getElementById('langMenu');
    if (langLabel) {
      langLabel.textContent = meta.name;
    } else if (langBtn) {
      langBtn.textContent = meta.short;
    }
    if (langBtn) langBtn.setAttribute('aria-label', t('ui.langButtonAria'));
    if (langMenu) {
      langMenu.setAttribute('aria-label', t('ui.langMenuAria'));
      var opts = langMenu.querySelectorAll('[data-lang-opt]');
      opts.forEach(function (opt) {
        var active = opt.getAttribute('data-lang-opt') === lang;
        opt.classList.toggle('active', active);
        opt.setAttribute('aria-selected', active ? 'true' : 'false');
      });
    }

    var curTheme = document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light';
    updateThemeButtonLabel(curTheme);
    renderPlatformRecommendation();
    renderReleaseCards();

    document.dispatchEvent(new CustomEvent('mipo:lang', { detail: { lang: lang } }));
  }

  function applyLang(rawLang, persist) {
    var lang = normalizeLangCode(rawLang) || 'zh-CN';
    currentLang = lang;
    if (persist !== false) {
      try { localStorage.setItem(LANG_KEY, lang); } catch (e) {}
    }

    if (lang === 'zh-CN' || lang === 'en' || localeCache[lang]) {
      renderDomForLang(lang, localeCache[lang] || null);
      return Promise.resolve(lang);
    }

    // Immediate non-blocking fallback while fetching locale JSON
    renderDomForLang('en', null);
    currentLang = lang;
    return loadLocaleDict(lang).then(function (dict) {
      if (currentLang === lang) {
        renderDomForLang(lang, dict);
      }
      return lang;
    });
  }

  function initLangPicker() {
    var picker = document.getElementById('langPicker');
    var btn = document.getElementById('langToggle');
    var menu = document.getElementById('langMenu');
    if (!btn) return;

    if (!menu || !picker) {
      btn.addEventListener('click', function () {
        applyLang(currentLang === 'en' ? 'zh-CN' : 'en', true);
      });
      return;
    }

    menu.innerHTML = '';
    SUPPORTED_LANGS.forEach(function (item) {
      var opt = document.createElement('button');
      opt.type = 'button';
      opt.className = 'lang-option';
      opt.setAttribute('role', 'option');
      opt.setAttribute('data-lang-opt', item.code);
      opt.setAttribute('aria-selected', item.code === currentLang ? 'true' : 'false');
      opt.innerHTML = '<span class="lang-opt-name"></span><span class="lang-opt-check" aria-hidden="true">✓</span>';
      opt.querySelector('.lang-opt-name').textContent = item.name;
      opt.addEventListener('click', function () {
        closeMenu();
        applyLang(item.code, true);
      });
      menu.appendChild(opt);
    });

    function openMenu() {
      menu.hidden = false;
      btn.setAttribute('aria-expanded', 'true');
      picker.classList.add('open');
    }

    function closeMenu() {
      menu.hidden = true;
      btn.setAttribute('aria-expanded', 'false');
      picker.classList.remove('open');
    }

    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      if (menu.hidden) openMenu(); else closeMenu();
    });

    document.addEventListener('click', function (e) {
      if (!menu.hidden && !picker.contains(e.target)) closeMenu();
    });

    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && !menu.hidden) {
        closeMenu();
        btn.focus();
      }
    });
  }

  function bindStageTabs() {
    var tabs = document.querySelectorAll('[data-stage-tab]');
    if (!tabs.length) return;
    function activate(key) {
      if (!key) return;
      tabs.forEach(function (tBtn) {
        var match = tBtn.getAttribute('data-stage-tab') === key;
        tBtn.classList.toggle('active', match);
        tBtn.setAttribute('aria-selected', match ? 'true' : 'false');
      });
      document.querySelectorAll('[data-stage-panel]').forEach(function (panel) {
        panel.classList.toggle('active', panel.getAttribute('data-stage-panel') === key);
      });
      if (typeof window.requestAnimationFrame === 'function') {
        window.requestAnimationFrame(function () {
          window.dispatchEvent(new Event('resize'));
        });
      }
    }
    tabs.forEach(function (tab) {
      tab.addEventListener('click', function () {
        activate(tab.getAttribute('data-stage-tab'));
      });
    });
    document.querySelectorAll('[data-stage-jump]').forEach(function (btn) {
      btn.addEventListener('click', function () {
        activate(btn.getAttribute('data-stage-jump'));
      });
    });
    document.querySelectorAll('[data-app-demo-install]').forEach(function (row) {
      row.addEventListener('click', function () {
        row.classList.toggle('is-installed');
        row.setAttribute('aria-pressed', row.classList.contains('is-installed') ? 'true' : 'false');
      });
    });
  }

  function probeMacArchViaWebGL() {
    try {
      var canvas = document.createElement('canvas');
      var gl = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
      if (!gl) return null;
      var ext = gl.getExtension('WEBGL_debug_renderer_info');
      if (!ext) return null;
      var renderer = String(gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) || '');
      if (/apple\s*m\d|apple\s+gpu/i.test(renderer)) return 'macos-arm64';
      if (/intel|amd|radeon|nvidia/i.test(renderer)) return 'macos-x64';
    } catch (e) {}
    return null;
  }

  function detectClientPlatformSync(env) {
    var nav = env || navigator;
    var ua = String((nav && nav.userAgent) || '').toLowerCase();
    var plat = String((nav && nav.platform) || '').toLowerCase();
    var maxTouch = Number((nav && nav.maxTouchPoints) || 0);

    if (/iphone|ipad|ipod|android|mobile|harmonyos/i.test(ua) || (plat === 'macintel' && maxTouch > 1)) {
      return { platform: null, kind: 'mobile', macUncertain: false };
    }
    if (ua.indexOf('win') !== -1 || plat.indexOf('win') !== -1) {
      return { platform: 'windows-x64', kind: 'desktop', macUncertain: false };
    }
    if ((ua.indexOf('linux') !== -1 || plat.indexOf('linux') !== -1) && ua.indexOf('android') === -1) {
      return { platform: 'linux-x64', kind: 'desktop', macUncertain: false };
    }
    if (plat.indexOf('mac') !== -1 || ua.indexOf('mac') !== -1) {
      var glGuess = env ? null : probeMacArchViaWebGL();
      if (glGuess === 'macos-x64') {
        return { platform: 'macos-x64', kind: 'desktop', macUncertain: false };
      }
      if (glGuess === 'macos-arm64') {
        return { platform: 'macos-arm64', kind: 'desktop', macUncertain: false };
      }
      return { platform: 'macos-arm64', kind: 'desktop', macUncertain: true };
    }
    return { platform: null, kind: 'unknown', macUncertain: false };
  }

  function refineClientPlatformAsync(onUpdate) {
    if (!navigator.userAgentData || typeof navigator.userAgentData.getHighEntropyValues !== 'function') {
      return;
    }
    navigator.userAgentData.getHighEntropyValues(['platform', 'architecture', 'mobile'])
      .then(function (vals) {
        if (!vals) return;
        if (vals.mobile) {
          onUpdate({ platform: null, kind: 'mobile', macUncertain: false });
          return;
        }
        var p = String(vals.platform || '').toLowerCase();
        var arch = String(vals.architecture || '').toLowerCase();
        if (p.indexOf('win') !== -1) {
          onUpdate({ platform: 'windows-x64', kind: 'desktop', macUncertain: false });
        } else if (p.indexOf('mac') !== -1) {
          if (arch === 'x86') {
            onUpdate({ platform: 'macos-x64', kind: 'desktop', macUncertain: false });
          } else if (arch === 'arm') {
            onUpdate({ platform: 'macos-arm64', kind: 'desktop', macUncertain: false });
          }
        } else if (p.indexOf('linux') !== -1) {
          onUpdate({ platform: 'linux-x64', kind: 'desktop', macUncertain: false });
        }
      })
      .catch(function () {});
  }

  function formatBytes(bytes) {
    if (!bytes || typeof bytes !== 'number') return '—';
    return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
  }

  function platformLabel(platform) {
    return t('ui.platform.' + platform) || platform;
  }

  function resolveDownloadHref(platform, overrideSource) {
    if (!platform) return '#downloads';
    var base = '/download/' + platform;
    if (overrideSource === 'gitee' || overrideSource === 'github') {
      return base + '?source=' + overrideSource;
    }
    return base;
  }

  function getActiveDownloadSource() {
    if (!latestReleaseData || !latestReleaseData.giteeAvailable) {
      return 'github';
    }
    if (mirrorOverride === 'gitee' || mirrorOverride === 'github') {
      return mirrorOverride;
    }
    return latestReleaseData.downloadSource === 'gitee' ? 'gitee' : 'github';
  }

  function renderMirrorSelector() {
    var wrap = document.getElementById('dlMirrorWrap');
    var badge = document.getElementById('dlMirrorBadge');
    var btn = document.getElementById('dlMirrorSwitch');
    if (!wrap || !badge || !btn) return;
    if (!latestReleaseData || !latestReleaseData.giteeAvailable) {
      wrap.hidden = true;
      return;
    }
    var active = getActiveDownloadSource();
    wrap.hidden = false;
    badge.textContent = active === 'gitee' ? t('ui.mirrorCnActive') : t('ui.mirrorGlobalActive');
    btn.textContent = active === 'gitee' ? t('ui.mirrorSwitchGlobal') : t('ui.mirrorSwitchCn');
    btn.setAttribute('data-target-source', active === 'gitee' ? 'github' : 'gitee');
  }

  function renderPlatformRecommendation() {
    var dlCards = document.querySelectorAll('[data-dl-card]');
    var primaryBtn = document.querySelector('[data-primary-dl]');
    var detectBar = document.getElementById('dlDetectBar');
    var detectText = document.getElementById('dlDetectText');
    var detected = detectedState.platform;

    dlCards.forEach(function (card) {
      var key = card.getAttribute('data-dl-card');
      var isRec = Boolean(detected && key === detected);
      card.classList.toggle('featured', isRec);

      var badge = card.querySelector('[data-dl-rec]');
      if (badge) {
        badge.hidden = !isRec;
        if (isRec) {
          badge.textContent = t('ui.recommendedBadge');
        }
      }

      var link = card.querySelector('a[data-dl-link]');
      if (link) {
        link.classList.toggle('btn-primary', isRec);
        link.classList.toggle('btn-secondary', !isRec);
      }
    });

    if (detectBar && detectText) {
      detectBar.classList.toggle('is-detected', Boolean(detected));
      detectBar.classList.toggle('is-mobile', detectedState.kind === 'mobile');
      if (detectedState.kind === 'mobile') {
        detectText.textContent = t('ui.detectedMobile');
      } else if (detected && detectedState.macUncertain) {
        detectText.textContent = t('ui.detectedMacUnknown');
      } else if (detected) {
        detectText.textContent = t('ui.detectedBanner', { platform: platformLabel(detected) });
      } else {
        detectText.textContent = t('ui.detectedFallback');
      }
    }

    if (primaryBtn) {
      var span = primaryBtn.querySelector('.primary-dl-label');
      if (detected) {
        primaryBtn.href = resolveDownloadHref(detected, mirrorOverride);
        if (span) {
          span.textContent = t('ui.downloadFor', { platform: platformLabel(detected) });
        }
      } else {
        primaryBtn.href = '#downloads';
        if (span) {
          span.textContent = t('ui.downloadDesktop');
        }
      }
    }
    renderMirrorSelector();
  }

  function renderReleaseCards() {
    if (!latestReleaseData) return;
    var data = latestReleaseData;
    var verNodes = document.querySelectorAll('[data-release-version]');
    var dateNodes = document.querySelectorAll('[data-release-date]');
    var dlCards = document.querySelectorAll('[data-dl-card]');

    var ver = data.version ? 'v' + String(data.version).replace(/^v/, '') : 'v4.5.0';
    verNodes.forEach(function (el) { el.textContent = ver; });

    if (data.publishedAt) {
      var dateStr = String(data.publishedAt).slice(0, 10);
      dateNodes.forEach(function (el) { el.textContent = dateStr; });
    }

    var files = data.files || {};
    var okLabel = t('ui.verified');
    dlCards.forEach(function (card) {
      var key = card.getAttribute('data-dl-card');
      var info = files[key];
      var link = card.querySelector('a[data-dl-link]');
      var meta = card.querySelector('[data-dl-meta]');
      if (info && link) {
        link.href = resolveDownloadHref(key, mirrorOverride);
        if (meta) {
          meta.innerHTML = '';
          var nameEl = document.createElement('span');
          nameEl.className = 'dl-filename';
          nameEl.textContent = info.name;
          var infoEl = document.createElement('span');
          infoEl.className = 'dl-fileinfo';
          infoEl.textContent = formatBytes(info.size) + ' · ' + okLabel;
          meta.appendChild(nameEl);
          meta.appendChild(infoEl);
        }
      } else if (link) {
        link.href = RELEASE_FALLBACK_URL;
      }
    });
    renderMirrorSelector();
  }

  function hydrateDownloads() {
    var verNodes = document.querySelectorAll('[data-release-version]');
    var dlCards = document.querySelectorAll('[data-dl-card]');
    var primaryBtn = document.querySelector('[data-primary-dl]');
    if (!verNodes.length && !dlCards.length && !primaryBtn) return;

    var mirrorBtn = document.getElementById('dlMirrorSwitch');
    if (mirrorBtn) {
      mirrorBtn.addEventListener('click', function () {
        var next = mirrorBtn.getAttribute('data-target-source');
        if (next === 'gitee' || next === 'github') {
          mirrorOverride = next;
          renderPlatformRecommendation();
          renderReleaseCards();
        }
      });
    }

    detectedState = detectClientPlatformSync();
    renderPlatformRecommendation();
    refineClientPlatformAsync(function (next) {
      if (next.platform !== detectedState.platform
          || next.kind !== detectedState.kind
          || next.macUncertain !== detectedState.macUncertain) {
        detectedState = next;
        renderPlatformRecommendation();
      }
    });

    fetch('/api/latest', { cache: 'no-store' })
      .then(function (r) {
        if (!r.ok) throw new Error('status ' + r.status);
        return r.json();
      })
      .then(function (data) {
        latestReleaseData = data || {};
        renderPlatformRecommendation();
        renderReleaseCards();
      })
      .catch(function () {
        verNodes.forEach(function (el) {
          if (!el.textContent.trim()) el.textContent = 'v4.5.0';
        });
        dlCards.forEach(function (card) {
          var link = card.querySelector('a[data-dl-link]');
          if (link && !link.getAttribute('href')) link.href = RELEASE_FALLBACK_URL;
        });
      });
  }

  function bindCopyQq() {
    var btns = document.querySelectorAll('[data-copy-qq]');
    if (!btns.length) return;
    btns.forEach(function (btn) {
      btn.addEventListener('click', function (e) {
        if (btn.tagName === 'A' && btn.getAttribute('href') === '#copy-qq') {
          e.preventDefault();
        }
        var qq = btn.getAttribute('data-copy-qq') || '1138175054';
        var copyDone = function () {
          var badge = btn.querySelector('.copy-qq-status') || btn;
          var prev = badge.getAttribute('data-prev-text') || badge.textContent;
          badge.setAttribute('data-prev-text', prev);
          badge.textContent = t('ui.qqCopied');
          btn.classList.add('is-copied');
          setTimeout(function () {
            badge.textContent = badge.getAttribute('data-prev-text') || prev;
            btn.classList.remove('is-copied');
          }, 1800);
        };
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(qq).then(copyDone).catch(copyDone);
        } else {
          try {
            var ta = document.createElement('textarea');
            ta.value = qq;
            ta.style.position = 'fixed';
            ta.style.opacity = '0';
            document.body.appendChild(ta);
            ta.select();
            document.execCommand('copy');
            document.body.removeChild(ta);
          } catch (_) {}
          copyDone();
        }
      });
    });
  }

  function trackPageVisit() {
    if (typeof fetch !== 'function') return;
    try {
      var pagePath = (typeof window !== 'undefined' && window.location && window.location.pathname) ? String(window.location.pathname) : '/';
      var ref = (typeof document !== 'undefined' && document.referrer) ? String(document.referrer) : '';
      fetch('/api/visit', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path: pagePath, referer: ref }),
        keepalive: true
      }).catch(function () {});
    } catch (_) {}
  }

  document.addEventListener('DOMContentLoaded', function () {
    currentLang = getStoredLang();
    initLangPicker();
    applyTheme(getStoredTheme());
    applyLang(currentLang, false);

    var themeBtn = document.getElementById('themeToggle');
    if (themeBtn) {
      themeBtn.addEventListener('click', function () {
        var cur = document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light';
        applyTheme(cur === 'dark' ? 'light' : 'dark');
      });
    }

    bindStageTabs();
    bindCopyQq();
    hydrateDownloads();
    trackPageVisit();
  });

  window.MIPO = {
    getLang: function () { return currentLang; },
    applyLang: applyLang,
    supportedLanguages: SUPPORTED_LANGS,
    normalizeLangCode: normalizeLangCode,
    detectClientPlatformSync: detectClientPlatformSync,
    resolveDownloadHref: resolveDownloadHref
  };
})();
