(function () {
  var root = document.documentElement;
  root.classList.add('js-ready');

  var prefersReduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  var revealNodes = document.querySelectorAll('[data-reveal]');

  if (prefersReduced || !('IntersectionObserver' in window)) {
    revealNodes.forEach(function (el) {
      el.classList.add('is-visible');
    });
  } else {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add('is-visible');
          io.unobserve(entry.target);
        }
      });
    }, { threshold: 0.08, rootMargin: '0px 0px -24px 0px' });

    revealNodes.forEach(function (el) {
      io.observe(el);
    });
  }

  // Left Coordinate Rail ScrollSpy & Progress Gauge (cached offsets + rAF scroll throttle)
  var railTicks = Array.prototype.slice.call(document.querySelectorAll('.rail-tick[data-rail-target]'));
  var railFill = document.getElementById('railFill');
  var sectionOffsets = [];
  var railTickRaf = 0;

  function recomputeSectionOffsets() {
    sectionOffsets = railTicks.map(function (t) {
      var id = t.getAttribute('data-rail-target');
      var sec = document.getElementById(id);
      return { id: id, top: sec ? sec.offsetTop : Infinity };
    });
  }

  function updateRail() {
    railTickRaf = 0;
    var scrollY = window.scrollY || window.pageYOffset || 0;
    var docH = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
    if (railFill) {
      railFill.style.height = Math.min(100, Math.max(4, (scrollY / docH) * 100)).toFixed(1) + '%';
    }
    var activeId = sectionOffsets.length ? sectionOffsets[0].id : 'top';
    var offset = scrollY + window.innerHeight * 0.34;
    for (var idx = 0; idx < sectionOffsets.length; idx++) {
      if (sectionOffsets[idx].top <= offset) {
        activeId = sectionOffsets[idx].id;
      }
    }
    railTicks.forEach(function (tick) {
      tick.classList.toggle('is-active', tick.getAttribute('data-rail-target') === activeId);
    });
  }

  function scheduleRailUpdate() {
    if (!railTickRaf) {
      railTickRaf = requestAnimationFrame(updateRail);
    }
  }

  if (railTicks.length) {
    var resizeDebounce = 0;
    recomputeSectionOffsets();
    window.addEventListener('scroll', scheduleRailUpdate, { passive: true });
    window.addEventListener('resize', function () {
      clearTimeout(resizeDebounce);
      resizeDebounce = setTimeout(function () {
        recomputeSectionOffsets();
        scheduleRailUpdate();
      }, 150);
    }, { passive: true });
    window.addEventListener('load', function () {
      recomputeSectionOffsets();
      scheduleRailUpdate();
    }, { passive: true });
    updateRail();
  }

  // Interactive 3D Projected Celestial Memory Nebula Canvas
  var canvas = document.getElementById('nebulaCanvas');
  if (!canvas || !canvas.getContext) return;
  var ctx = canvas.getContext('2d');
  var statusEl = document.getElementById('nebulaStatus');
  var pauseBtn = document.getElementById('nebulaPauseBtn');
  var speedBtns = Array.prototype.slice.call(document.querySelectorAll('[data-nebula-speed]'));

  var CLUSTERS = [
    { label: 'CLAUDE', colorLight: '#2459e8', colorDark: '#7aa2ff', role: 'mcp' },
    { label: 'CODEX', colorLight: '#16a47d', colorDark: '#34d399', role: 'memory' },
    { label: 'CURSOR', colorLight: '#0284c7', colorDark: '#38bdf8', role: 'apps' },
    { label: 'ANTIGRAVITY', colorLight: '#7c3aed', colorDark: '#b49bff', role: 'skills' }
  ];

  var LABELS = [
    'PREF · LOCAL SYNC', 'TASK · RELEASE', 'MCP · PERMISSION', 'SKILL · WORKFLOW',
    'FACT · ARCH', 'DECISION · API', 'MEMORY · GRAPH', 'APP · SANDBOX',
    'AGENT · TOKEN', 'AUDIT · SCOPE', 'SPEC · V2', 'VERIFY · SHA256'
  ];

  var nodes = [];
  var NODE_COUNT = 38;
  for (var i = 0; i < NODE_COUNT; i++) {
    var phi = Math.acos(1 - (2 * (i + 0.5)) / NODE_COUNT);
    var theta = Math.PI * (1 + Math.sqrt(5)) * i;
    var r = 0.62 + ((i * 37) % 100) / 260;
    var c = CLUSTERS[i % CLUSTERS.length];
    nodes.push({
      id: i,
      x: r * Math.sin(phi) * Math.cos(theta),
      y: r * Math.cos(phi),
      z: r * Math.sin(phi) * Math.sin(theta),
      size: i < 12 ? 4.4 : (2.1 + (i % 3) * 0.65),
      cluster: c,
      tag: i < LABELS.length ? (c.label + ' · ' + LABELS[i]) : (c.label + ' · NODE-' + (i + 1)),
      major: i < 12
    });
  }

  var edges = [];
  for (var a = 0; a < NODE_COUNT; a++) {
    for (var b = a + 1; b < NODE_COUNT; b++) {
      var dx = nodes[a].x - nodes[b].x;
      var dy = nodes[a].y - nodes[b].y;
      var dz = nodes[a].z - nodes[b].z;
      var dist = Math.sqrt(dx * dx + dy * dy + dz * dz);
      if (dist < 0.64 && edges.length < 78) {
        edges.push([a, b]);
      }
    }
  }

  var rotY = 0.45;
  var rotX = 0.28;
  var speed = 1.0;
  var manualPaused = false;
  var selectedId = -1;
  var dragging = false;
  var lastX = 0;
  var lastY = 0;
  var width = 0;
  var height = 0;
  var projected = [];

  function resizeCanvas() {
    var rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    var dpr = Math.min(window.devicePixelRatio || 1, 2);
    width = rect.width;
    height = rect.height;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function updateStatus() {
    if (!statusEl) return;
    if (selectedId >= 0) {
      statusEl.textContent = 'LOCKED // ' + nodes[selectedId].tag;
    } else if (manualPaused) {
      statusEl.textContent = 'PAUSED // ' + speed.toFixed(1) + 'x';
    } else {
      statusEl.textContent = 'ORBIT // ' + speed.toFixed(1) + 'x · CLICK NODE';
    }
  }

  speedBtns.forEach(function (btn) {
    btn.addEventListener('click', function () {
      speed = parseFloat(btn.getAttribute('data-nebula-speed')) || 1.0;
      speedBtns.forEach(function (b) { b.classList.toggle('is-active', b === btn); });
      updateStatus();
    });
  });

  if (pauseBtn) {
    pauseBtn.addEventListener('click', function () {
      manualPaused = !manualPaused;
      pauseBtn.setAttribute('aria-pressed', manualPaused ? 'true' : 'false');
      pauseBtn.classList.toggle('is-active', manualPaused);
      pauseBtn.textContent = manualPaused ? '▶' : 'II';
      updateStatus();
    });
  }

  canvas.addEventListener('pointerdown', function (e) {
    dragging = true;
    lastX = e.clientX;
    lastY = e.clientY;
    canvas.setPointerCapture(e.pointerId);
  });

  canvas.addEventListener('pointermove', function (e) {
    if (!dragging) return;
    var dx = e.clientX - lastX;
    var dy = e.clientY - lastY;
    lastX = e.clientX;
    lastY = e.clientY;
    rotY += dx * 0.008;
    rotX = Math.max(-1.2, Math.min(1.2, rotX + dy * 0.008));
  });

  canvas.addEventListener('pointerup', function (e) {
    var wasDrag = Math.abs(e.clientX - lastX) > 4 || Math.abs(e.clientY - lastY) > 4;
    dragging = false;
    if (wasDrag) return;
    var rect = canvas.getBoundingClientRect();
    var mx = e.clientX - rect.left;
    var my = e.clientY - rect.top;
    var hit = -1;
    var best = 18;
    for (var i = 0; i < projected.length; i++) {
      var p = projected[i];
      var d = Math.hypot(p.sx - mx, p.sy - my);
      if (d < best) {
        best = d;
        hit = p.id;
      }
    }
    selectedId = (hit === selectedId) ? -1 : hit;
    updateStatus();
    if (selectedId >= 0) {
      var role = nodes[selectedId].cluster.role;
      var matchingTab = document.querySelector('[data-stage-tab="' + role + '"]');
      if (matchingTab) matchingTab.click();
    }
  });

  function isDark() {
    return root.getAttribute('data-theme') === 'dark';
  }

  var lastTime = performance.now();
  var inViewport = true;
  var rafId = 0;

  function render(now) {
    rafId = 0;
    var dt = Math.min(0.05, (now - lastTime) / 1000);
    lastTime = now;

    if (!width || !height) resizeCanvas();
    if (width && height) {
      if (!prefersReduced && !dragging && !manualPaused && selectedId < 0) {
        rotY += dt * 0.34 * speed;
        rotX += Math.sin(now * 0.00035) * dt * 0.04 * speed;
      }

      var dark = isDark();
      ctx.clearRect(0, 0, width, height);

      var cx = width * 0.5;
      var cy = height * 0.5;
      var radius = Math.min(width, height) * 0.42;

      // Subtle equatorial orbital rings
      ctx.save();
      ctx.translate(cx, cy);
      ctx.strokeStyle = dark ? 'rgba(91, 140, 255, 0.16)' : 'rgba(36, 89, 232, 0.12)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.ellipse(0, 0, radius * 1.06, radius * 0.36, -0.22, 0, Math.PI * 2);
      ctx.stroke();
      ctx.strokeStyle = dark ? 'rgba(52, 211, 153, 0.16)' : 'rgba(22, 164, 125, 0.14)';
      ctx.beginPath();
      ctx.ellipse(0, 0, radius * 0.88, radius * 0.88, 0, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();

      var cosY = Math.cos(rotY);
      var sinY = Math.sin(rotY);
      var cosX = Math.cos(rotX);
      var sinX = Math.sin(rotX);

      projected = nodes.map(function (n) {
        var x1 = n.x * cosY - n.z * sinY;
        var z1 = n.x * sinY + n.z * cosY;
        var y2 = n.y * cosX - z1 * sinX;
        var z2 = n.y * sinX + z1 * cosX;
        var perspective = 2.6 / (2.6 - z2);
        return {
          id: n.id,
          sx: cx + x1 * radius * perspective,
          sy: cy + y2 * radius * perspective,
          z: z2,
          scale: perspective,
          node: n
        };
      });

      var byId = [];
      for (var k = 0; k < projected.length; k++) byId[projected[k].id] = projected[k];

      // Draw constellation edges
      ctx.lineWidth = 0.9;
      for (var e = 0; e < edges.length; e++) {
        var pa = byId[edges[e][0]];
        var pb = byId[edges[e][1]];
        var depthAlpha = Math.max(0.05, ((pa.z + pb.z + 2.2) / 4.4) * (dark ? 0.28 : 0.2));
        var hi = (pa.id === selectedId || pb.id === selectedId);
        ctx.strokeStyle = hi
          ? (dark ? 'rgba(91, 140, 255, 0.78)' : 'rgba(36, 89, 232, 0.75)')
          : (dark ? 'rgba(148, 179, 255, ' + depthAlpha.toFixed(3) + ')' : 'rgba(36, 89, 232, ' + depthAlpha.toFixed(3) + ')');
        ctx.beginPath();
        ctx.moveTo(pa.sx, pa.sy);
        ctx.lineTo(pb.sx, pb.sy);
        ctx.stroke();
      }

      // Depth-sort & draw nodes
      projected.sort(function (u, v) { return u.z - v.z; });
      for (var j = 0; j < projected.length; j++) {
        var p = projected[j];
        var col = dark ? p.node.cluster.colorDark : p.node.cluster.colorLight;
        var alpha = Math.max(0.28, Math.min(1, (p.z + 1.25) / 2.0));
        var rDot = p.node.size * p.scale * (p.id === selectedId ? 1.45 : 1);

        if (p.node.major || p.id === selectedId) {
          ctx.save();
          ctx.globalAlpha = p.id === selectedId ? 0.42 : alpha * 0.22;
          ctx.fillStyle = col;
          ctx.beginPath();
          ctx.arc(p.sx, p.sy, rDot * 2.7, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }

        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.fillStyle = col;
        ctx.beginPath();
        ctx.arc(p.sx, p.sy, rDot, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();

        if (p.id === selectedId || (p.node.major && p.z > 0.58 && selectedId < 0)) {
          ctx.save();
          ctx.font = '600 10px ui-monospace, SFMono-Regular, Menlo, monospace';
          var labelText = p.id === selectedId ? p.node.tag : p.node.cluster.label;
          var tw = ctx.measureText(labelText).width;
          var lx = Math.max(10, Math.min(width - tw - 12, p.sx + rDot + 6));
          var ly = Math.max(36, Math.min(height - 38, p.sy + 3));
          ctx.fillStyle = dark ? 'rgba(238, 243, 255, 0.92)' : 'rgba(15, 23, 42, 0.85)';
          ctx.fillText(labelText, lx, ly);
          ctx.restore();
        }
      }
    }

    if (!prefersReduced && inViewport && !document.hidden) {
      rafId = requestAnimationFrame(render);
    }
  }

  function ensureCanvasRunning() {
    if (!prefersReduced && inViewport && !document.hidden && !rafId) {
      lastTime = performance.now();
      rafId = requestAnimationFrame(render);
    }
  }

  if ('IntersectionObserver' in window) {
    var canvasIo = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        inViewport = entry.isIntersecting;
        if (inViewport) {
          ensureCanvasRunning();
        } else if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
      });
    }, { threshold: 0.02 });
    canvasIo.observe(canvas);
  }

  document.addEventListener('visibilitychange', function () {
    if (document.hidden) {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    } else {
      ensureCanvasRunning();
    }
  });

  window.addEventListener('resize', resizeCanvas, { passive: true });
  resizeCanvas();
  updateStatus();
  render(performance.now());
})();
