import QtQuick 6.8

Item {
    id: host
    property bool active: true
    property url sourceUrl
    property string appId: ""
    property int status: Loader.Null
    property string errorText: ""
    readonly property alias item: viewLoader.item
    property int generation: 0
    property var pendingComponent: null
    property bool reloadScheduled: false
    property bool deferredReloadPending: false
    signal loaded()

    function isSyncSidecarBusy() {
        return typeof sidecarManager !== "undefined" && sidecarManager && sidecarManager.inSyncCall === true;
    }

    function markItemUnloading() {
        if (viewLoader.item && viewLoader.item.hasOwnProperty("_unloading")) {
            try { viewLoader.item._unloading = true; } catch (e) {}
        }
    }

    function teardownCurrentItem() {
        markItemUnloading();
        if (viewLoader.item && typeof viewLoader.item.cleanupBeforeUnload === "function") {
            try { viewLoader.item.cleanupBeforeUnload(); } catch (e) {}
        }
        viewLoader.active = false;
        viewLoader.sourceComponent = null;
    }

    Timer {
        id: reloadTimer
        interval: 24
        repeat: false
        onTriggered: {
            if (host && host.reloadScheduled) host.reload();
        }
    }

    function reload() {
        reloadTimer.stop();
        reloadScheduled = false;
        if (isSyncSidecarBusy()) {
            markItemUnloading();
            deferredReloadPending = true;
            status = active && String(sourceUrl) ? Loader.Loading : Loader.Null;
            return;
        }
        deferredReloadPending = false;
        var currentGeneration = ++generation;
        var prevComp = pendingComponent;
        pendingComponent = null;
        teardownCurrentItem();
        if (prevComp) {
            Qt.callLater(function() {
                try { prevComp.destroy(); } catch (e) {}
            });
        }
        errorText = "";
        status = Loader.Null;
        if (!active || !String(sourceUrl)) return;

        status = Loader.Loading;
        var component = Qt.createComponent(sourceUrl, Component.Asynchronous, host);
        pendingComponent = component;
        function finish() {
            if (!host || currentGeneration !== host.generation || component !== host.pendingComponent) return;
            if (component.status === Component.Error) {
                host.errorText = component.errorString();
                host.status = Loader.Error;
            } else if (component.status === Component.Ready) {
                if (host.isSyncSidecarBusy()) {
                    host.deferredReloadPending = true;
                    return;
                }
                viewLoader.sourceComponent = component;
                viewLoader.active = true;
            }
        }
        component.statusChanged.connect(finish);
        finish();
    }

    function scheduleReload() {
        generation++;
        reloadTimer.stop();
        markItemUnloading();
        if (isSyncSidecarBusy()) {
            deferredReloadPending = true;
            errorText = "";
            status = active && String(sourceUrl) ? Loader.Loading : Loader.Null;
            return;
        }
        deferredReloadPending = false;
        teardownCurrentItem();
        errorText = "";
        if (!active || !String(sourceUrl)) {
            reloadScheduled = false;
            status = Loader.Null;
            return;
        }
        status = Loader.Loading;
        reloadScheduled = true;
        // Yield one animation frame so MipoLoadingOverlay paints immediately and
        // rapid switcher clicks coalesce onto the latest selected app without stutter.
        reloadTimer.restart();
    }
    onSourceUrlChanged: scheduleReload()
    onAppIdChanged: scheduleReload()
    onActiveChanged: scheduleReload()
    Component.onCompleted: scheduleReload()
    Component.onDestruction: {
        generation++;
        reloadTimer.stop();
        deferredReloadPending = false;
        reloadScheduled = false;
        teardownCurrentItem();
    }

    Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onInSyncCallChanged() {
            if (host && !host.isSyncSidecarBusy() && host.deferredReloadPending) {
                host.deferredReloadPending = false;
                // Defer past ~SyncCallGuard() so the QML caller finishes unwinding
                // its JS frame before viewLoader tears down the previous item.
                Qt.callLater(function() {
                    if (host && !host.isSyncSidecarBusy()) host.scheduleReload();
                });
            }
        }
    }

    Loader {
        id: viewLoader
        anchors.fill: parent
        active: false
        asynchronous: true
        onLoaded: {
            if (viewLoader.sourceComponent !== host.pendingComponent) return;
            host.status = Loader.Ready;
            host.loaded();
        }
        onStatusChanged: {
            if (status === Loader.Error) {
                host.errorText = host.pendingComponent ? host.pendingComponent.errorString() : "";
                host.status = Loader.Error;
            }
        }
    }
}
