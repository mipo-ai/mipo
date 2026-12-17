import QtQuick 6.8

/// Crisp monochrome vector SVG icon renderer for mipo.emulator.
/// Uses native SVG image decoding instead of QML Canvas so all buttons and
/// tool rails render sharply at any DPI across macOS, Windows, and Linux.
Item {
    id: iconRoot
    property string name: "device"
    property color color: "#F3F6FE"
    property real size: 16
    property real strokeWidth: 1.75

    width: size
    height: size
    implicitWidth: size
    implicitHeight: size

    function hex2(v) {
        var n = Math.max(0, Math.min(255, Math.round(v * 255)));
        return (n < 16 ? "0" : "") + n.toString(16);
    }

    readonly property string hexColor: "#" + hex2(iconRoot.color.r) + hex2(iconRoot.color.g) + hex2(iconRoot.color.b)

    function svgBodyFor(n, c) {
        switch (String(n || "")) {
        case "device":
            return '<rect x="6" y="2.5" width="12" height="19" rx="2.6"/>'
                + '<line x1="10" y1="5.5" x2="14" y2="5.5"/>'
                + '<line x1="10.8" y1="18.5" x2="13.2" y2="18.5"/>';
        case "refresh":
            return '<path d="M20 11a8 8 0 1 1-2.34-5.66L20 7.5"/>'
                + '<polyline points="20 3.5 20 7.5 16 7.5"/>';
        case "keyboard":
            return '<rect x="2.5" y="5.5" width="19" height="13" rx="2.2"/>'
                + '<line x1="6" y1="9.5" x2="7.2" y2="9.5"/>'
                + '<line x1="10" y1="9.5" x2="11.2" y2="9.5"/>'
                + '<line x1="14" y1="9.5" x2="15.2" y2="9.5"/>'
                + '<line x1="17.5" y1="9.5" x2="18.5" y2="9.5"/>'
                + '<line x1="6" y1="12.5" x2="7.2" y2="12.5"/>'
                + '<line x1="10" y1="12.5" x2="14" y2="12.5"/>'
                + '<line x1="17" y1="12.5" x2="18.5" y2="12.5"/>'
                + '<line x1="8" y1="15.5" x2="16" y2="15.5"/>';
        case "vol_up":
            return '<polygon points="3.5 9.5 7.5 9.5 12 5.5 12 18.5 7.5 14.5 3.5 14.5"/>'
                + '<path d="M15.4 9.1a4 4 0 0 1 0 5.8"/>'
                + '<path d="M18.2 6.8a7.4 7.4 0 0 1 0 10.4"/>';
        case "vol_down":
            return '<polygon points="4.5 9.5 8.5 9.5 13 5.5 13 18.5 8.5 14.5 4.5 14.5"/>'
                + '<path d="M16.4 9.1a4 4 0 0 1 0 5.8"/>';
        case "fullscreen":
            return '<polyline points="4 9 4 4 9 4"/>'
                + '<polyline points="15 4 20 4 20 9"/>'
                + '<polyline points="20 15 20 20 15 20"/>'
                + '<polyline points="9 20 4 20 4 15"/>';
        case "record":
            return '<circle cx="12" cy="12" r="8"/>'
                + '<circle cx="12" cy="12" r="3.4" fill="' + c + '"/>';
        case "stop_rec":
            return '<circle cx="12" cy="12" r="8"/>'
                + '<rect x="8.8" y="8.8" width="6.4" height="6.4" rx="1.3" fill="' + c + '"/>';
        case "sync":
            return '<line x1="4" y1="9" x2="19" y2="9"/>'
                + '<polyline points="15.5 5.5 19 9 15.5 12.5"/>'
                + '<line x1="20" y1="15" x2="5" y2="15"/>'
                + '<polyline points="8.5 11.5 5 15 8.5 18.5"/>';
        case "package":
            return '<polygon points="12 3 20 7.3 20 16.7 12 21 4 16.7 4 7.3"/>'
                + '<polyline points="4 7.3 12 11.8 20 7.3"/>'
                + '<line x1="12" y1="11.8" x2="12" y2="21"/>';
        case "folder":
            return '<path d="M3.5 6.5h5.7l2.2 2.3H20.5v9.7h-17z"/>';
        case "camera":
            return '<rect x="3" y="6.5" width="18" height="12.5" rx="2.4"/>'
                + '<path d="M8 6.5l1.6-2.3h4.8L16 6.5"/>'
                + '<circle cx="12" cy="12.8" r="3.2"/>';
        case "pin":
            return '<path d="M12 20.5s-5.5-5.6-5.5-10.5a5.5 5.5 0 1 1 11 0c0 4.9-5.5 10.5-5.5 10.5z"/>'
                + '<circle cx="12" cy="10" r="2"/>';
        case "shake":
            return '<rect x="8" y="4.5" width="8" height="15" rx="1.8"/>'
                + '<polyline points="4.5 8.5 3.2 12 4.5 15.5"/>'
                + '<polyline points="19.5 8.5 20.8 12 19.5 15.5"/>';
        case "rotate":
            return '<rect x="5" y="8" width="9" height="12" rx="1.8"/>'
                + '<path d="M14 4.5a6 6 0 0 1 5.5 6"/>'
                + '<polyline points="16.5 8.4 19.5 10.6 20.6 7.4"/>';
        case "external":
            return '<polyline points="13 4.5 19.5 4.5 19.5 11"/>'
                + '<line x1="19.5" y1="4.5" x2="10.5" y2="13.5"/>'
                + '<path d="M17 13.5V19H5V7h5.5"/>';
        case "reboot":
            return '<path d="M17.5 6.8A6.8 6.8 0 1 1 6.5 6.8"/>'
                + '<line x1="12" y1="3.8" x2="12" y2="11"/>';
        case "back":
            return '<polyline points="15.5 6.2 8.5 12 15.5 17.8"/>';
        case "home":
            return '<circle cx="12" cy="12" r="6.2"/>';
        case "recents":
            return '<rect x="6.2" y="6.2" width="11.6" height="11.6" rx="2.2"/>';
        case "tools":
            return '<line x1="4" y1="7" x2="20" y2="7"/>'
                + '<line x1="4" y1="12" x2="20" y2="12"/>'
                + '<line x1="4" y1="17" x2="20" y2="17"/>'
                + '<circle cx="9" cy="7" r="2.1" fill="' + c + '"/>'
                + '<circle cx="15" cy="12" r="2.1" fill="' + c + '"/>'
                + '<circle cx="10.5" cy="17" r="2.1" fill="' + c + '"/>';
        case "plus":
            return '<line x1="12" y1="5.5" x2="12" y2="18.5"/>'
                + '<line x1="5.5" y1="12" x2="18.5" y2="12"/>';
        case "plug":
            return '<line x1="9" y1="4" x2="9" y2="8.5"/>'
                + '<line x1="15" y1="4" x2="15" y2="8.5"/>'
                + '<path d="M6.5 8.5h11l-1.3 5a4.2 4.2 0 0 1-8.4 0z"/>'
                + '<line x1="12" y1="16" x2="12" y2="20.5"/>';
        case "download":
            return '<line x1="12" y1="4.5" x2="12" y2="15"/>'
                + '<polyline points="8 11.2 12 15.4 16 11.2"/>'
                + '<line x1="5" y1="18.8" x2="19" y2="18.8"/>';
        case "play":
            return '<polygon points="7.5 5.5 18.5 12 7.5 18.5" fill="' + c + '"/>';
        case "stop":
            return '<rect x="6.5" y="6.5" width="11" height="11" rx="2" fill="' + c + '"/>';
        case "copy":
            return '<rect x="8.5" y="8.5" width="10.5" height="10.5" rx="2"/>'
                + '<path d="M15.5 8.5v-3h-10v10h3"/>';
        case "close":
            return '<line x1="6.5" y1="6.5" x2="17.5" y2="17.5"/>'
                + '<line x1="17.5" y1="6.5" x2="6.5" y2="17.5"/>';
        case "check":
            return '<polyline points="5.2 12.6 9.8 17.2 18.8 7.2"/>';
        case "send":
            return '<polygon points="4 12 19.5 5 14.8 19.5 11.4 13.4"/>';
        default:
            return '<rect x="6" y="3" width="12" height="18" rx="2.5"/>';
        }
    }

    readonly property string svgMarkup: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="'
        + iconRoot.hexColor + '" stroke-width="' + iconRoot.strokeWidth.toFixed(2)
        + '" stroke-linecap="round" stroke-linejoin="round">'
        + iconRoot.svgBodyFor(iconRoot.name, iconRoot.hexColor) + '</svg>'

    Image {
        anchors.fill: parent
        source: "data:image/svg+xml;utf8," + encodeURIComponent(iconRoot.svgMarkup)
        sourceSize: Qt.size(Math.max(Math.round(iconRoot.size * 2), 32), Math.max(Math.round(iconRoot.size * 2), 32))
        fillMode: Image.PreserveAspectFit
        smooth: true
        cache: true
    }
}
