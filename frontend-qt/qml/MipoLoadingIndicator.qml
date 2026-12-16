import QtQuick 6.8

Item {
    id: indicator
    property bool active: true
    property int orbSize: 136
    property real phase: 0.0
    visible: active
    implicitWidth: orbSize
    implicitHeight: orbSize

    onVisibleChanged: if (visible) orbCanvas.requestPaint()
    Component.onCompleted: if (visible) orbCanvas.requestPaint()

    Connections {
        target: themeManager
        function onDarkChanged() {
            if (indicator.visible) orbCanvas.requestPaint();
        }
    }

    Timer {
        id: animTimer
        interval: 16
        repeat: true
        running: indicator.visible && !themeManager.reducedMotion
        onTriggered: {
            indicator.phase = (indicator.phase + 0.022) % (Math.PI * 2);
            orbCanvas.requestPaint();
        }
    }

    Canvas {
        id: orbCanvas
        anchors.fill: parent
        renderTarget: Canvas.Image
        renderStrategy: Canvas.Immediate
        onWidthChanged: if (indicator.visible) requestPaint()
        onHeightChanged: if (indicator.visible) requestPaint()

        function rgbaStr(r, g, b, a) {
            return "rgba(" + r + "," + g + "," + b + "," + Math.max(0, Math.min(1, a)).toFixed(3) + ")";
        }

        function project3d(x, y, z, yaw, pitch, cx, cy, R) {
            var cosY = Math.cos(yaw), sinY = Math.sin(yaw);
            var x1 = x * cosY + z * sinY;
            var z1 = -x * sinY + z * cosY;
            var cosP = Math.cos(pitch), sinP = Math.sin(pitch);
            var y2 = y * cosP - z1 * sinP;
            var z2 = y * sinP + z1 * cosP;
            var scale = 2.6 / (2.6 - z2);
            return { x: cx + x1 * R * scale, y: cy + y2 * R * scale, z: z2, s: scale };
        }

        function bandPoint(angle, latitude, tilt) {
            var ringRadius = Math.sqrt(Math.max(0.05, 1.0 - latitude * latitude));
            var px = Math.cos(angle) * ringRadius;
            var py = latitude;
            var pz = Math.sin(angle) * ringRadius;
            var cosT = Math.cos(tilt), sinT = Math.sin(tilt);
            return {
                x: px * cosT - py * sinT,
                y: px * sinT + py * cosT,
                z: pz
            };
        }

        onPaint: {
            if (width <= 0 || height <= 0) return;
            var ctx = getContext("2d");
            if (!ctx) return;
            ctx.clearRect(0, 0, width, height);

            var dark = themeManager.dark;
            var phase = indicator.phase;
            var minSide = Math.min(width, height);
            // Proportional scale factor relative to the full 136px loading orb so
            // compact indicators (22-36px) match the exact smooth look of the full
            // loading animation instead of clipping or blinking oversized pixels.
            var sf = Math.max(0.18, minSide / 136.0);
            var compact = minSide < 52;
            var cx = width * 0.5;
            var cy = height * 0.5;
            var R = minSide * (compact ? 0.36 : 0.34);
            var yaw = phase;
            var pitch = 0.42 + 0.14 * Math.sin(phase * 0.5);

            // 1. Ambient nebula radial glow
            var aura = ctx.createRadialGradient(cx, cy, R * 0.12, cx, cy, minSide * 0.49);
            if (dark) {
                aura.addColorStop(0.0, rgbaStr(112, 92, 230, 0.28));
                aura.addColorStop(0.55, rgbaStr(56, 189, 248, 0.11));
                aura.addColorStop(1.0, rgbaStr(16, 22, 46, 0.0));
            } else {
                aura.addColorStop(0.0, rgbaStr(56, 189, 248, 0.22));
                aura.addColorStop(0.55, rgbaStr(99, 102, 241, 0.10));
                aura.addColorStop(1.0, rgbaStr(240, 249, 255, 0.0));
            }
            ctx.fillStyle = aura;
            ctx.beginPath();
            ctx.arc(cx, cy, minSide * 0.49, 0, Math.PI * 2);
            ctx.fill();

            // 2. Concentric holographic radar rings + proportionally scaled degree ticks
            var radarR = R * 1.24;
            var radarRot = phase * 0.35;
            ctx.save();
            ctx.strokeStyle = dark ? rgbaStr(56, 189, 248, 0.26) : rgbaStr(14, 165, 233, 0.28);
            ctx.lineWidth = Math.max(0.65, 1.0 * sf);
            if (ctx.setLineDash) {
                var dash = Math.max(1.5, 4.0 * sf);
                ctx.setLineDash([dash, dash]);
            }
            ctx.beginPath();
            ctx.arc(cx, cy, radarR, radarRot, radarRot + Math.PI * 2);
            ctx.stroke();
            if (ctx.setLineDash) ctx.setLineDash([]);
            ctx.strokeStyle = dark ? rgbaStr(140, 122, 245, 0.20) : rgbaStr(99, 102, 241, 0.20);
            ctx.lineWidth = Math.max(0.55, 0.8 * sf);
            ctx.beginPath();
            ctx.arc(cx, cy, R * 1.11, 0, Math.PI * 2);
            ctx.stroke();

            var degStep = compact ? 45 : 15;
            for (var deg = 0; deg < 360; deg += degStep) {
                var rad = deg * Math.PI / 180.0 + radarRot;
                var cardinal = (deg % 45 === 0);
                var tickLen = (cardinal ? 6.5 : 3.2) * sf;
                ctx.strokeStyle = cardinal
                    ? (dark ? rgbaStr(167, 139, 250, 0.55) : rgbaStr(99, 102, 241, 0.46))
                    : (dark ? rgbaStr(56, 189, 248, 0.30) : rgbaStr(14, 165, 233, 0.28));
                ctx.lineWidth = Math.max(0.65, (cardinal ? 1.3 : 0.85) * sf);
                ctx.beginPath();
                ctx.moveTo(cx + Math.cos(rad) * radarR, cy + Math.sin(rad) * radarR);
                ctx.lineTo(cx + Math.cos(rad) * (radarR + tickLen), cy + Math.sin(rad) * (radarR + tickLen));
                ctx.stroke();
            }
            ctx.restore();

            // 3. Translucent 3D sphere glass body + rim
            var body = ctx.createRadialGradient(cx - R * 0.22, cy - R * 0.22, R * 0.1, cx, cy, R);
            if (dark) {
                body.addColorStop(0.0, rgbaStr(42, 68, 128, 0.22));
                body.addColorStop(0.72, rgbaStr(18, 26, 58, 0.34));
                body.addColorStop(1.0, rgbaStr(112, 92, 230, 0.24));
            } else {
                body.addColorStop(0.0, rgbaStr(240, 249, 255, 0.55));
                body.addColorStop(0.72, rgbaStr(99, 102, 241, 0.10));
                body.addColorStop(1.0, rgbaStr(14, 165, 233, 0.18));
            }
            ctx.fillStyle = body;
            ctx.beginPath();
            ctx.arc(cx, cy, R, 0, Math.PI * 2);
            ctx.fill();
            ctx.strokeStyle = dark ? rgbaStr(140, 122, 245, 0.34) : rgbaStr(14, 165, 233, 0.36);
            ctx.lineWidth = Math.max(0.7, 1.0 * sf);
            ctx.stroke();

            // 4. 3D-projected rotating tilted orbital latitude shells & meridians
            var latitudes = compact ? [-0.36, 0.36] : [-0.62, -0.20, 0.22, 0.64];
            var tilts = compact ? [-0.48, 0.48] : [-0.55, 0.38, -0.35, 0.58];
            var samples = compact ? 32 : 48;
            for (var ri = 0; ri < latitudes.length; ri++) {
                ctx.beginPath();
                for (var si = 0; si <= samples; si++) {
                    var a = (Math.PI * 2 * si) / samples;
                    var bp = bandPoint(a, latitudes[ri], tilts[ri]);
                    var pr = project3d(bp.x, bp.y, bp.z, yaw, pitch, cx, cy, R);
                    if (si === 0) ctx.moveTo(pr.x, pr.y);
                    else ctx.lineTo(pr.x, pr.y);
                }
                if (ri % 3 === 0) ctx.strokeStyle = dark ? rgbaStr(245, 196, 92, 0.46) : rgbaStr(217, 119, 6, 0.42);
                else if (ri % 2 === 0) ctx.strokeStyle = dark ? rgbaStr(56, 189, 248, 0.42) : rgbaStr(14, 165, 233, 0.40);
                else ctx.strokeStyle = dark ? rgbaStr(140, 122, 245, 0.44) : rgbaStr(99, 102, 241, 0.40);
                ctx.lineWidth = Math.max(0.75, 1.05 * sf);
                ctx.stroke();
            }

            if (!compact) {
                for (var mi = 0; mi < 2; mi++) {
                    var phi = mi * Math.PI * 0.5;
                    ctx.beginPath();
                    for (var ms = 0; ms <= samples; ms++) {
                        var th = (Math.PI * 2 * ms) / samples;
                        var mp = project3d(Math.cos(phi) * Math.sin(th), Math.cos(th), Math.sin(phi) * Math.sin(th), yaw, pitch, cx, cy, R);
                        if (ms === 0) ctx.moveTo(mp.x, mp.y);
                        else ctx.lineTo(mp.x, mp.y);
                    }
                    ctx.strokeStyle = dark ? rgbaStr(56, 189, 248, 0.20) : rgbaStr(14, 165, 233, 0.22);
                    ctx.lineWidth = Math.max(0.6, 0.85 * sf);
                    ctx.stroke();
                }
            }

            // 5. Smoothly orbiting memory nodes + constellation links + steady luminous core
            var nodeSpecs = compact ? [
                { lat: -0.36, tilt: -0.48, base: 0.4, speed: 1.25, rgb: dark ? [245, 196, 92] : [217, 119, 6] },
                { lat: 0.36, tilt: 0.48, base: 2.5, speed: -1.15, rgb: dark ? [56, 189, 248] : [14, 165, 233] },
                { lat: 0.02, tilt: -0.20, base: 4.4, speed: 1.35, rgb: dark ? [167, 139, 250] : [99, 102, 241] }
            ] : [
                { lat: -0.52, tilt: -0.50, base: 0.3, speed: 1.4, rgb: dark ? [245, 196, 92] : [217, 119, 6] },
                { lat: -0.18, tilt: 0.40, base: 1.7, speed: -1.1, rgb: dark ? [56, 189, 248] : [14, 165, 233] },
                { lat: 0.24, tilt: -0.35, base: 2.9, speed: 1.25, rgb: dark ? [167, 139, 250] : [99, 102, 241] },
                { lat: 0.58, tilt: 0.55, base: 4.1, speed: -1.35, rgb: dark ? [245, 196, 92] : [217, 119, 6] },
                { lat: 0.05, tilt: 0.12, base: 5.0, speed: 1.6, rgb: dark ? [56, 189, 248] : [14, 165, 233] },
                { lat: -0.38, tilt: 0.62, base: 3.6, speed: -0.95, rgb: dark ? [167, 139, 250] : [99, 102, 241] },
                { lat: 0.42, tilt: -0.60, base: 0.9, speed: 1.15, rgb: dark ? [244, 114, 182] : [14, 165, 233] }
            ];
            var projected = [];
            for (var ni = 0; ni < nodeSpecs.length; ni++) {
                var sp = nodeSpecs[ni];
                var np3 = bandPoint(sp.base + phase * sp.speed, sp.lat, sp.tilt);
                var np2 = project3d(np3.x, np3.y, np3.z, yaw, pitch, cx, cy, R);
                np2.rgb = sp.rgb;
                projected.push(np2);
            }

            if (!compact) {
                for (var i = 0; i < projected.length; i++) {
                    for (var j = i + 1; j < projected.length; j++) {
                        var aNode = projected[i], bNode = projected[j];
                        if (aNode.z < -0.25 || bNode.z < -0.25) continue;
                        var dx = aNode.x - bNode.x, dy = aNode.y - bNode.y;
                        if (dx * dx + dy * dy <= (R * 1.15) * (R * 1.15)) {
                            ctx.strokeStyle = dark ? rgbaStr(140, 170, 255, 0.22) : rgbaStr(99, 102, 241, 0.20);
                            ctx.lineWidth = Math.max(0.6, 0.8 * sf);
                            ctx.beginPath();
                            ctx.moveTo(aNode.x, aNode.y);
                            ctx.lineTo(bNode.x, bNode.y);
                            ctx.stroke();
                        }
                    }
                }
            }

            projected.sort(function(u, v) { return u.z - v.z; });
            var nodeScale = Math.max(0.38, Math.pow(sf, 0.72));
            for (var pk = 0; pk < projected.length; pk++) {
                var pt = projected[pk];
                var depthAlpha = Math.max(0.36, Math.min(1.0, (pt.z + 1.1) / 1.9));
                var dotR = (2.1 + 1.2 * pt.s) * 0.85 * nodeScale;
                var glowR = dotR * 2.8;
                var ng = ctx.createRadialGradient(pt.x, pt.y, 0.1, pt.x, pt.y, glowR);
                ng.addColorStop(0.0, rgbaStr(pt.rgb[0], pt.rgb[1], pt.rgb[2], 0.80 * depthAlpha));
                ng.addColorStop(0.5, rgbaStr(pt.rgb[0], pt.rgb[1], pt.rgb[2], 0.22 * depthAlpha));
                ng.addColorStop(1.0, rgbaStr(pt.rgb[0], pt.rgb[1], pt.rgb[2], 0.0));
                ctx.fillStyle = ng;
                ctx.beginPath();
                ctx.arc(pt.x, pt.y, glowR, 0, Math.PI * 2);
                ctx.fill();

                ctx.fillStyle = rgbaStr(255, 255, 255, 0.88 * depthAlpha);
                ctx.beginPath();
                ctx.arc(pt.x, pt.y, Math.max(0.7, dotR * 0.52), 0, Math.PI * 2);
                ctx.fill();
            }

            // Steady gentle luminous core (smooth breathing, zero strobing/flashing)
            var breath = 0.94 + 0.06 * Math.sin(phase * 0.5);
            var coreGlowR = Math.max(2.2, R * 0.28 * breath);
            var cg = ctx.createRadialGradient(cx, cy, Math.max(0.2, 0.5 * sf), cx, cy, coreGlowR);
            if (dark) {
                cg.addColorStop(0.0, rgbaStr(255, 245, 214, 0.95));
                cg.addColorStop(0.38, rgbaStr(245, 196, 92, 0.55));
                cg.addColorStop(1.0, rgbaStr(245, 196, 92, 0.0));
            } else {
                cg.addColorStop(0.0, rgbaStr(255, 255, 255, 0.96));
                cg.addColorStop(0.38, rgbaStr(14, 165, 233, 0.48));
                cg.addColorStop(1.0, rgbaStr(14, 165, 233, 0.0));
            }
            ctx.fillStyle = cg;
            ctx.beginPath();
            ctx.arc(cx, cy, coreGlowR, 0, Math.PI * 2);
            ctx.fill();
        }
    }
}
