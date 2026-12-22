import QtQuick 6.8

QtObject {
    id: bridge

    readonly property string appId: "mipo.solidcraft"
    property var _materialCache: []
    property var _exprCache: ({})

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, message: "SidecarManager unavailable" };
        }
        var reply = sidecarManager.call(appId, method, params || ({}), timeoutMs || 20000);
        if (!reply || !reply.ok) {
            return { ok: false, message: (reply && reply.message) ? reply.message : "Sidecar call failed" };
        }
        return reply.result || ({ ok: true });
    }

    function materialLibrary() {
        if (_materialCache && _materialCache.length > 0) return _materialCache;
        var res = _call("materialLibrary", {}, 8000);
        if (res && res.materials && res.materials.length > 0) {
            _materialCache = res.materials;
            return _materialCache;
        }
        return [
            { id: "aluminum", nameZh: "Aluminum 6061", nameEn: "Aluminum 6061", defaultHex: "#b8c4d0", densityGcm3: 2.70 },
            { id: "steel", nameZh: "Stainless 304", nameEn: "Stainless 304", defaultHex: "#8e9aa8", densityGcm3: 7.93 }
        ];
    }

    function loadPresetDocument(presetName) {
        _exprCache = ({});
        return _call("presetDocument", { name: String(presetName || "flange"), includeScene: true }, 20000);
    }

    function evaluateDocument(doc) {
        _exprCache = ({});
        return _call("evaluateDocument", { document: doc || ({}), includeGeometry: true }, 20000);
    }

    function executeCommand(doc, jsonText) {
        _exprCache = ({});
        return _call("executeCommand", {
            document: doc || ({}),
            jsonText: String(jsonText || ""),
            includeScene: true
        }, 25000);
    }

    function evaluateExpression(expr, params) {
        var s = String(expr !== undefined && expr !== null ? expr : "").trim();
        if (!s) return { ok: false, value: 0 };
        var n = Number(s);
        if (!isNaN(n) && isFinite(n) && /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(s)) {
            return { ok: true, value: n };
        }
        var pObj = params || ({});
        var cacheKey = s + "::" + JSON.stringify(pObj);
        if (_exprCache[cacheKey] !== undefined) return _exprCache[cacheKey];
        var res = _call("evaluateExpression", { expr: s, parameters: pObj }, 5000);
        var out = { ok: Boolean(res && res.ok), value: Number(res && res.value !== undefined ? res.value : 0) };
        _exprCache[cacheKey] = out;
        return out;
    }

    function exportStl(doc) {
        var res = _call("exportStl", {
            document: doc || ({}),
            solidName: (doc && doc.name) ? String(doc.name) : "MIPO_SolidCraft"
        }, 20000);
        return (res && res.content) ? String(res.content) : "";
    }

    function exportObj(doc) {
        var res = _call("exportObj", { document: doc || ({}) }, 20000);
        return (res && res.content) ? String(res.content) : "";
    }

    function exportStep(doc) {
        var res = _call("exportStep", {
            document: doc || ({}),
            modelName: (doc && doc.name) ? String(doc.name) : "MIPO_SolidCraft"
        }, 25000);
        return (res && res.content) ? String(res.content) : "";
    }

    function importMeshText(filename, content) {
        return _call("parseImportedMesh", {
            filename: String(filename || "mesh.stl"),
            content: String(content || "")
        }, 20000);
    }
}
