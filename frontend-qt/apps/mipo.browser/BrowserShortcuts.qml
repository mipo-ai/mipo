import QtQuick 6.8

Item {
    required property var browser
    required property var navBarRef

    Shortcut { sequence: "Ctrl+T"; onActivated: browser.createTab("", { activate: true }) }
    Shortcut { sequence: "Ctrl+W"; onActivated: { var t = browser.activeTabObj(); if (t && t.pinned !== true) browser.closeTab(t.tab_id); } }
    Shortcut { sequence: "Ctrl+Shift+T"; onActivated: browser.reopenClosedTab() }
    Shortcut { sequence: "Ctrl+Shift+A"; onActivated: browser.tabSearchOpen = true }
    Shortcut { sequence: "Ctrl+D"; onActivated: browser.toggleBookmarkCurrent() }
    Shortcut { sequence: "Ctrl+Shift+B"; onActivated: browser.toggleBookmarksBar() }
    Shortcut { sequence: "Ctrl+L"; onActivated: navBarRef.focusOmnibox() }
    Shortcut { sequence: "Ctrl+R"; onActivated: browser.reloadActiveTab() }
    Shortcut { sequence: "F5"; onActivated: browser.reloadActiveTab() }
    Shortcut { sequence: "Ctrl+F"; onActivated: browser.toggleFindBar() }
    Shortcut { sequence: "Ctrl+Y"; onActivated: browser.historyPanelOpen = !browser.historyPanelOpen }
    Shortcut { sequence: "Ctrl+H"; onActivated: browser.historyPanelOpen = !browser.historyPanelOpen }
    Shortcut { sequence: "Ctrl+Tab"; onActivated: browser.switchTabByOffset(1) }
    Shortcut { sequence: "Ctrl+Shift+Tab"; onActivated: browser.switchTabByOffset(-1) }
    Shortcut { sequence: "Alt+Left"; onActivated: browser.goBackTab(browser.activeTabId) }
    Shortcut { sequence: "Alt+Right"; onActivated: browser.goForwardTab(browser.activeTabId) }
    Shortcut { sequence: "Ctrl+1"; onActivated: browser.switchTabByIndex(0) }
    Shortcut { sequence: "Ctrl+2"; onActivated: browser.switchTabByIndex(1) }
    Shortcut { sequence: "Ctrl+3"; onActivated: browser.switchTabByIndex(2) }
    Shortcut { sequence: "Ctrl+4"; onActivated: browser.switchTabByIndex(3) }
    Shortcut { sequence: "Ctrl+5"; onActivated: browser.switchTabByIndex(4) }
    Shortcut { sequence: "Ctrl+6"; onActivated: browser.switchTabByIndex(5) }
    Shortcut { sequence: "Ctrl+7"; onActivated: browser.switchTabByIndex(6) }
    Shortcut { sequence: "Ctrl+8"; onActivated: browser.switchTabByIndex(7) }
    Shortcut { sequence: "Ctrl+9"; onActivated: browser.switchTabByIndex(-1) }
    Shortcut { sequence: "Ctrl++"; onActivated: browser.applyTabZoom(browser.activeTabId, browser.tabZoomFor(browser.activeTabId) + 10) }
    Shortcut { sequence: "Ctrl+="; onActivated: browser.applyTabZoom(browser.activeTabId, browser.tabZoomFor(browser.activeTabId) + 10) }
    Shortcut { sequence: "Ctrl+-"; onActivated: browser.applyTabZoom(browser.activeTabId, browser.tabZoomFor(browser.activeTabId) - 10) }
    Shortcut { sequence: "Ctrl+0"; onActivated: browser.applyTabZoom(browser.activeTabId, 100) }
    Shortcut { sequence: "Ctrl+P"; onActivated: browser.printActivePage() }
    Shortcut { sequence: "Ctrl+U"; onActivated: browser.viewActivePageSource() }
    Shortcut { sequence: "F12"; onActivated: browser.openDevTools(true) }
    Shortcut { sequence: "Ctrl+Shift+I"; onActivated: browser.openDevTools(true) }
    Shortcut { sequence: "Ctrl+Alt+I"; onActivated: browser.openDevTools(true) }
    Shortcut { sequence: "Ctrl+Shift+J"; onActivated: browser.toggleConsoleDrawer() }
    Shortcut { sequence: "Ctrl+Alt+J"; onActivated: browser.toggleConsoleDrawer() }
    Shortcut { sequence: "Escape"; onActivated: { if (browser.findBarOpen) browser.closeFindBar(); else browser.stopActiveTab(); } }
}
