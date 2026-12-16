.pragma library

function text(catalog, key, fallback) {
    if (catalog && catalog[key] !== undefined && String(catalog[key]).length > 0) return String(catalog[key]);
    var fb = fallback || key;
    return typeof qsTr === "function" ? qsTr(String(fb)) : String(fb);
}

function format(template) {
    var result = String(template || "");
    for (var index = 1; index < arguments.length; index++) {
        result = result.replace("%" + index, String(arguments[index]));
    }
    return result;
}

function localizeMessage(localeMgr, code, rawMessage) {
    var c = String(code || "");
    var m = String(rawMessage || "");
    if (localeMgr && typeof localeMgr.translateMessage === "function") {
        return String(localeMgr.translateMessage(c, m));
    }
    return m.length > 0 ? m : c;
}
