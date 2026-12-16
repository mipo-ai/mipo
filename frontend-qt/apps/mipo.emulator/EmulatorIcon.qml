import QtQuick 6.8

/// Crisp monochrome vector icon renderer for mipo.emulator (replaces OS color emojis
/// with clean 1.6px outline geometry harmonized with MIPO AI's desktop visual system).
Item {
    id: iconRoot
    property string name: "device"
    property color color: "#F3F6FE"
    property real size: 16
    property real strokeWidth: 1.6

    width: size
    height: size
    implicitWidth: size
    implicitHeight: size

    onNameChanged: canvas.requestPaint()
    onColorChanged: canvas.requestPaint()
    onSizeChanged: canvas.requestPaint()
    onStrokeWidthChanged: canvas.requestPaint()

    Canvas {
        id: canvas
        anchors.fill: parent
        antialiasing: true
        renderTarget: Canvas.Image

        onPaint: {
            var ctx = getContext("2d");
            var w = width;
            var h = height;
            if (w <= 0 || h <= 0) return;
            ctx.reset();
            ctx.clearRect(0, 0, w, h);

            var s = Math.min(w, h) / 24.0;
            ctx.save();
            ctx.translate((w - 24 * s) / 2, (h - 24 * s) / 2);
            ctx.scale(s, s);
            ctx.strokeStyle = iconRoot.color;
            ctx.fillStyle = iconRoot.color;
            ctx.lineWidth = Math.max(1.2, iconRoot.strokeWidth / Math.max(0.65, s * 1.15));
            ctx.lineCap = "round";
            ctx.lineJoin = "round";

            function roundRectPath(x, y, rw, rh, r) {
                var rr = Math.min(r, rw / 2, rh / 2);
                ctx.beginPath();
                ctx.moveTo(x + rr, y);
                ctx.lineTo(x + rw - rr, y);
                ctx.quadraticCurveTo(x + rw, y, x + rw, y + rr);
                ctx.lineTo(x + rw, y + rh - rr);
                ctx.quadraticCurveTo(x + rw, y + rh, x + rw - rr, y + rh);
                ctx.lineTo(x + rr, y + rh);
                ctx.quadraticCurveTo(x, y + rh, x, y + rh - rr);
                ctx.lineTo(x, y + rr);
                ctx.quadraticCurveTo(x, y, x + rr, y);
                ctx.closePath();
            }

            var n = String(iconRoot.name || "");
            if (n === "device") {
                roundRectPath(6, 2.5, 12, 19, 2.6);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(10, 5.5); ctx.lineTo(14, 5.5);
                ctx.moveTo(10.8, 18.5); ctx.lineTo(13.2, 18.5);
                ctx.stroke();
            } else if (n === "refresh") {
                ctx.beginPath();
                ctx.arc(12, 12, 7.2, -0.35 * Math.PI, 1.35 * Math.PI, false);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(16.8, 4.2); ctx.lineTo(18.6, 8.2); ctx.lineTo(14.3, 8.2);
                ctx.stroke();
            } else if (n === "keyboard") {
                roundRectPath(2.5, 5.5, 19, 13, 2.2);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(6, 9.5); ctx.lineTo(7.2, 9.5);
                ctx.moveTo(10, 9.5); ctx.lineTo(11.2, 9.5);
                ctx.moveTo(14, 9.5); ctx.lineTo(15.2, 9.5);
                ctx.moveTo(17.5, 9.5); ctx.lineTo(18.5, 9.5);
                ctx.moveTo(6, 12.5); ctx.lineTo(7.2, 12.5);
                ctx.moveTo(10, 12.5); ctx.lineTo(14, 12.5);
                ctx.moveTo(17, 12.5); ctx.lineTo(18.5, 12.5);
                ctx.moveTo(8, 15.5); ctx.lineTo(16, 15.5);
                ctx.stroke();
            } else if (n === "vol_up") {
                ctx.beginPath();
                ctx.moveTo(3.5, 9.5); ctx.lineTo(7.5, 9.5); ctx.lineTo(12, 5.5);
                ctx.lineTo(12, 18.5); ctx.lineTo(7.5, 14.5); ctx.lineTo(3.5, 14.5);
                ctx.closePath();
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(13.5, 12, 3.6, -0.32 * Math.PI, 0.32 * Math.PI);
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(13.5, 12, 6.8, -0.34 * Math.PI, 0.34 * Math.PI);
                ctx.stroke();
            } else if (n === "vol_down") {
                ctx.beginPath();
                ctx.moveTo(4.5, 9.5); ctx.lineTo(8.5, 9.5); ctx.lineTo(13, 5.5);
                ctx.lineTo(13, 18.5); ctx.lineTo(8.5, 14.5); ctx.lineTo(4.5, 14.5);
                ctx.closePath();
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(14.5, 12, 3.8, -0.30 * Math.PI, 0.30 * Math.PI);
                ctx.stroke();
            } else if (n === "fullscreen") {
                ctx.beginPath();
                ctx.moveTo(4, 9); ctx.lineTo(4, 4); ctx.lineTo(9, 4);
                ctx.moveTo(15, 4); ctx.lineTo(20, 4); ctx.lineTo(20, 9);
                ctx.moveTo(20, 15); ctx.lineTo(20, 20); ctx.lineTo(15, 20);
                ctx.moveTo(9, 20); ctx.lineTo(4, 20); ctx.lineTo(4, 15);
                ctx.stroke();
            } else if (n === "record") {
                ctx.beginPath();
                ctx.arc(12, 12, 7.8, 0, Math.PI * 2);
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(12, 12, 3.4, 0, Math.PI * 2);
                ctx.fill();
            } else if (n === "stop_rec") {
                ctx.beginPath();
                ctx.arc(12, 12, 8.0, 0, Math.PI * 2);
                ctx.stroke();
                roundRectPath(8.8, 8.8, 6.4, 6.4, 1.3);
                ctx.fill();
            } else if (n === "sync") {
                ctx.beginPath();
                ctx.moveTo(4, 9); ctx.lineTo(19, 9);
                ctx.moveTo(15.5, 5.5); ctx.lineTo(19, 9); ctx.lineTo(15.5, 12.5);
                ctx.moveTo(20, 15); ctx.lineTo(5, 15);
                ctx.moveTo(8.5, 11.5); ctx.lineTo(5, 15); ctx.lineTo(8.5, 18.5);
                ctx.stroke();
            } else if (n === "package") {
                ctx.beginPath();
                ctx.moveTo(12, 3); ctx.lineTo(20, 7.3); ctx.lineTo(20, 16.7);
                ctx.lineTo(12, 21); ctx.lineTo(4, 16.7); ctx.lineTo(4, 7.3);
                ctx.closePath();
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(4, 7.3); ctx.lineTo(12, 11.8); ctx.lineTo(20, 7.3);
                ctx.moveTo(12, 11.8); ctx.lineTo(12, 21);
                ctx.stroke();
            } else if (n === "folder") {
                ctx.beginPath();
                ctx.moveTo(3.5, 6.5);
                ctx.lineTo(9.2, 6.5);
                ctx.lineTo(11.4, 8.8);
                ctx.lineTo(20.5, 8.8);
                ctx.lineTo(20.5, 18.5);
                ctx.lineTo(3.5, 18.5);
                ctx.closePath();
                ctx.stroke();
            } else if (n === "camera") {
                roundRectPath(3, 6.5, 18, 12.5, 2.4);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(8, 6.5); ctx.lineTo(9.6, 4.2); ctx.lineTo(14.4, 4.2); ctx.lineTo(16, 6.5);
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(12, 12.8, 3.2, 0, Math.PI * 2);
                ctx.stroke();
            } else if (n === "pin") {
                ctx.beginPath();
                ctx.arc(12, 10, 5.5, Math.PI * 0.85, Math.PI * 2.15, false);
                ctx.lineTo(12, 20.5);
                ctx.closePath();
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(12, 10, 2.0, 0, Math.PI * 2);
                ctx.stroke();
            } else if (n === "shake") {
                roundRectPath(8, 4.5, 8, 15, 1.8);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(4.5, 8.5); ctx.lineTo(3.2, 12); ctx.lineTo(4.5, 15.5);
                ctx.moveTo(19.5, 8.5); ctx.lineTo(20.8, 12); ctx.lineTo(19.5, 15.5);
                ctx.stroke();
            } else if (n === "rotate") {
                roundRectPath(5, 8, 9, 12, 1.8);
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(14, 10, 5.5, -0.55 * Math.PI, 0.1 * Math.PI, false);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(17.6, 7.6); ctx.lineTo(19.8, 10.6); ctx.lineTo(16.6, 11.4);
                ctx.stroke();
            } else if (n === "external") {
                ctx.beginPath();
                ctx.moveTo(13, 4.5); ctx.lineTo(19.5, 4.5); ctx.lineTo(19.5, 11);
                ctx.moveTo(19.5, 4.5); ctx.lineTo(10.5, 13.5);
                ctx.moveTo(17, 13.5); ctx.lineTo(17, 19); ctx.lineTo(5, 19); ctx.lineTo(5, 7); ctx.lineTo(10.5, 7);
                ctx.stroke();
            } else if (n === "reboot") {
                ctx.beginPath();
                ctx.arc(12, 12.5, 6.8, -0.3 * Math.PI, 1.3 * Math.PI, false);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(12, 3.8); ctx.lineTo(12, 11);
                ctx.stroke();
            } else if (n === "back") {
                ctx.beginPath();
                ctx.moveTo(15.5, 6.2); ctx.lineTo(8.5, 12); ctx.lineTo(15.5, 17.8);
                ctx.stroke();
            } else if (n === "home") {
                ctx.beginPath();
                ctx.arc(12, 12, 6.2, 0, Math.PI * 2);
                ctx.stroke();
            } else if (n === "recents") {
                roundRectPath(6.2, 6.2, 11.6, 11.6, 2.2);
                ctx.stroke();
            } else if (n === "tools") {
                ctx.beginPath();
                ctx.moveTo(4, 7); ctx.lineTo(20, 7);
                ctx.moveTo(4, 12); ctx.lineTo(20, 12);
                ctx.moveTo(4, 17); ctx.lineTo(20, 17);
                ctx.stroke();
                ctx.beginPath();
                ctx.arc(9, 7, 2.1, 0, Math.PI * 2); ctx.fill();
                ctx.beginPath();
                ctx.arc(15, 12, 2.1, 0, Math.PI * 2); ctx.fill();
                ctx.beginPath();
                ctx.arc(10.5, 17, 2.1, 0, Math.PI * 2); ctx.fill();
            } else if (n === "plus") {
                ctx.beginPath();
                ctx.moveTo(12, 5.5); ctx.lineTo(12, 18.5);
                ctx.moveTo(5.5, 12); ctx.lineTo(18.5, 12);
                ctx.stroke();
            } else if (n === "plug") {
                ctx.beginPath();
                ctx.moveTo(9, 4); ctx.lineTo(9, 8.5);
                ctx.moveTo(15, 4); ctx.lineTo(15, 8.5);
                ctx.moveTo(6.5, 8.5); ctx.lineTo(17.5, 8.5);
                ctx.lineTo(16.2, 13.5);
                ctx.quadraticCurveTo(15.5, 16, 12, 16);
                ctx.quadraticCurveTo(8.5, 16, 7.8, 13.5);
                ctx.closePath();
                ctx.moveTo(12, 16); ctx.lineTo(12, 20.5);
                ctx.stroke();
            } else if (n === "download") {
                ctx.beginPath();
                ctx.moveTo(12, 4.5); ctx.lineTo(12, 15);
                ctx.moveTo(8, 11.2); ctx.lineTo(12, 15.4); ctx.lineTo(16, 11.2);
                ctx.moveTo(5, 18.8); ctx.lineTo(19, 18.8);
                ctx.stroke();
            } else if (n === "play") {
                ctx.beginPath();
                ctx.moveTo(7.5, 5.5); ctx.lineTo(18.5, 12); ctx.lineTo(7.5, 18.5);
                ctx.closePath();
                ctx.fill();
            } else if (n === "stop") {
                roundRectPath(6.5, 6.5, 11, 11, 2.0);
                ctx.fill();
            } else if (n === "copy") {
                roundRectPath(8.5, 8.5, 10.5, 10.5, 2.0);
                ctx.stroke();
                ctx.beginPath();
                ctx.moveTo(15.5, 8.5); ctx.lineTo(15.5, 5.5);
                ctx.lineTo(5.5, 5.5); ctx.lineTo(5.5, 15.5); ctx.lineTo(8.5, 15.5);
                ctx.stroke();
            } else if (n === "close") {
                ctx.beginPath();
                ctx.moveTo(6.5, 6.5); ctx.lineTo(17.5, 17.5);
                ctx.moveTo(17.5, 6.5); ctx.lineTo(6.5, 17.5);
                ctx.stroke();
            } else if (n === "check") {
                ctx.beginPath();
                ctx.moveTo(5.2, 12.6); ctx.lineTo(9.8, 17.2); ctx.lineTo(18.8, 7.2);
                ctx.stroke();
            } else if (n === "send") {
                ctx.beginPath();
                ctx.moveTo(4, 12); ctx.lineTo(19.5, 5); ctx.lineTo(14.8, 19.5); ctx.lineTo(11.4, 13.4);
                ctx.closePath();
                ctx.stroke();
            }
            ctx.restore();
        }
    }
}
