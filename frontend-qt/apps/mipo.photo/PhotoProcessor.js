.pragma library

function drawDemoSubject(ctx, w, h) {
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, w, h);

    ctx.fillStyle = "#e2e8f0";
    ctx.beginPath();
    ctx.ellipse(w * 0.24, h * 0.72, w * 0.52, h * 0.14);
    ctx.fill();

    var grad = ctx.createLinearGradient(w * 0.25, h * 0.15, w * 0.75, h * 0.75);
    grad.addColorStop(0, "#f59e0b");
    grad.addColorStop(0.55, "#d97706");
    grad.addColorStop(1, "#9a3412");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.roundedRect(w * 0.28, h * 0.16, w * 0.44, h * 0.56, 36, 36);
    ctx.fill();

    ctx.strokeStyle = "#fef3c7";
    ctx.lineWidth = 8;
    ctx.beginPath();
    ctx.arc(w * 0.5, h * 0.41, Math.min(w, h) * 0.13, 0, Math.PI * 2);
    ctx.stroke();

    ctx.fillStyle = "#451a03";
    ctx.beginPath();
    ctx.moveTo(w * 0.30, h * 0.66);
    ctx.lineTo(w * 0.44, h * 0.45);
    ctx.lineTo(w * 0.55, h * 0.56);
    ctx.lineTo(w * 0.63, h * 0.48);
    ctx.lineTo(w * 0.70, h * 0.66);
    ctx.closePath();
    ctx.fill();

    ctx.fillStyle = "#fffbeb";
    ctx.font = "bold 28px sans-serif";
    ctx.textAlign = "center";
    ctx.fillText("MIPO STUDIO", w * 0.5, h * 0.28);
}

function applyPixelEffects(ctx, width, height, opts) {
    var img = ctx.getImageData(0, 0, width, height);
    var d = img.data;
    var bri = opts.adjBrightness * 2.55;
    var conF = (259 * (opts.adjContrast + 255)) / (255 * (259 - opts.adjContrast));
    var satF = 1 + opts.adjSaturation / 100.0;
    var warm = opts.adjWarmth * 1.4;
    var tolSq = opts.removeBgTolerance * opts.removeBgTolerance * 3;

    for (var i = 0; i < d.length; i += 4) {
        var r = d[i];
        var g = d[i + 1];
        var b = d[i + 2];
        var a = d[i + 3];
        if (a === 0) continue;

        if (opts.removeBgEnabled) {
            var dr = r - opts.removeBgR;
            var dg = g - opts.removeBgG;
            var db = b - opts.removeBgB;
            if (dr * dr + dg * dg + db * db <= tolSq) {
                d[i + 3] = 0;
                continue;
            }
        }

        r = r + bri + warm;
        g = g + bri;
        b = b + bri - warm;

        if (opts.adjContrast !== 0) {
            r = conF * (r - 128) + 128;
            g = conF * (g - 128) + 128;
            b = conF * (b - 128) + 128;
        }

        if (opts.adjSaturation !== 0) {
            var lum = 0.299 * r + 0.587 * g + 0.114 * b;
            r = lum + (r - lum) * satF;
            g = lum + (g - lum) * satF;
            b = lum + (b - lum) * satF;
        }

        if (opts.filterPreset === "grayscale") {
            var gray = 0.299 * r + 0.587 * g + 0.114 * b;
            r = gray; g = gray; b = gray;
        } else if (opts.filterPreset === "sepia") {
            var sr = 0.393 * r + 0.769 * g + 0.189 * b;
            var sg = 0.349 * r + 0.686 * g + 0.168 * b;
            var sb = 0.272 * r + 0.534 * g + 0.131 * b;
            r = sr; g = sg; b = sb;
        } else if (opts.filterPreset === "vivid") {
            var vl = 0.299 * r + 0.587 * g + 0.114 * b;
            r = vl + (r - vl) * 1.45;
            g = vl + (g - vl) * 1.45;
            b = vl + (b - vl) * 1.45;
        } else if (opts.filterPreset === "cool") {
            r -= 12; g += 6; b += 22;
        } else if (opts.filterPreset === "invert") {
            r = 255 - r; g = 255 - g; b = 255 - b;
        }

        d[i] = Math.max(0, Math.min(255, r));
        d[i + 1] = Math.max(0, Math.min(255, g));
        d[i + 2] = Math.max(0, Math.min(255, b));
    }
    ctx.putImageData(img, 0, 0);
}

function paintOverlays(ctx, width, height, strokes, watermarkEnabled, watermarkText, watermarkColor, watermarkSize, watermarkX, watermarkY) {
    for (var s = 0; s < strokes.length; s++) {
        var st = strokes[s];
        if (!st.points || st.points.length < 2) continue;
        ctx.beginPath();
        ctx.strokeStyle = st.color || "#ef4444";
        ctx.lineWidth = st.size || 4;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.moveTo(st.points[0].x * width, st.points[0].y * height);
        for (var p = 1; p < st.points.length; p++) {
            ctx.lineTo(st.points[p].x * width, st.points[p].y * height);
        }
        ctx.stroke();
    }

    if (watermarkEnabled && String(watermarkText).trim().length > 0) {
        ctx.fillStyle = String(watermarkColor);
        ctx.font = "bold " + watermarkSize + "px sans-serif";
        ctx.textAlign = "left";
        ctx.textBaseline = "bottom";
        ctx.fillText(watermarkText, watermarkX * width, watermarkY * height);
    }
}
