.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function formatTime(value) {
    if (!value) return "";
    var d = new Date(Number(value));
    if (isNaN(d.getTime())) return "";
    return Qt.formatTime(d, "HH:mm:ss");
}

function appCategoryLabel(appData) {
    if (!appData) return _tr("应用");
    if (appData.categoryLabel && String(appData.categoryLabel).length > 0) return String(appData.categoryLabel);
    var cat = String(appData.category || "").toLowerCase();
    if (cat === "browser" || (Array.isArray(appData.aliases) && appData.aliases.indexOf("mipo.browser") >= 0)) return _tr("浏览器");
    var mode = String(appData.displayMode || "native");
    if (mode === "qml") return _tr("MIPO 原生工作区");
    if (mode === "webview") return _tr("内嵌 Web 应用");
    return _tr("外部/自动化应用");
}

function entryTitle(entry) {
    if (!entry) return "";
    var tool = String(entry.toolName || "");
    var detail = entry.detail || ({});
    switch (tool) {
    case "browser.list_tabs": return _tr("浏览器 · 查看标签页");
    case "browser.get_active_tab": return _tr("浏览器 · 读取当前标签页");
    case "browser.read_page": return _tr("浏览器 · 读取页面文字");
    case "browser.get_page_snapshot":
    case "browser.snapshot_dom": return _tr("浏览器 · 读取页面 DOM 结构快照");
    case "browser.capture_screenshot":
    case "browser.screenshot": return _tr("浏览器 · 截取页面画面");
    case "browser.find_elements": return _tr("浏览器 · 查找元素") + (detail.query ? " · " + detail.query : "");
    case "browser.open_tab": return _tr("浏览器 · 打开标签页") + (detail.url ? " · " + detail.url : "");
    case "browser.open_private_window": return _tr("浏览器 · 打开隐私测试页") + (detail.url ? " · " + detail.url : "");
    case "browser.navigate": return _tr("浏览器 · 打开网址") + (detail.url ? " · " + detail.url : "");
    case "browser.reload_tab": return _tr("浏览器 · 刷新标签页");
    case "browser.go_back": return _tr("浏览器 · 后退一页");
    case "browser.go_forward": return _tr("浏览器 · 前进一页");
    case "browser.activate_tab": return _tr("浏览器 · 切换标签页");
    case "browser.close_tab": return _tr("浏览器 · 关闭标签页");
    case "browser.click":
    case "browser.element_click": return _tr("浏览器 · 点击") + (detail.target ? " · " + detail.target : "");
    case "browser.scroll": return _tr("浏览器 · 滚动") + (detail.direction ? " · " + detail.direction : "");
    case "browser.press_key": return _tr("浏览器 · 按键") + (detail.key ? " · " + detail.key : "");
    case "browser.type": return _tr("浏览器 · 输入 (") + Number(detail.characters || 0) + _tr(" 字符)");
    case "browser.element_fill": return _tr("浏览器 · 填写") + (detail.target ? " · " + detail.target : "");
    case "browser.element_select": return _tr("浏览器 · 选择") + (detail.target ? " · " + detail.target : "");
    case "browser.wait_for": return _tr("浏览器 · 等待元素") + (detail.query ? " · " + detail.query : "");
    case "browser.detect_gate": return _tr("浏览器 · 检测登录/风控拦截");
    case "browser.attach_file": return _tr("浏览器 · 拟人注入本地文件") + (detail.target ? " · " + detail.target : "");
    case "browser.set_profile_container": return _tr("浏览器 · 切换账号容器") + (detail.target ? " · " + detail.target : "");
    case "browser.extract_structured": return _tr("浏览器 · 提取页面结构数据");
    case "browser.record_clip": return _tr("浏览器 · 录制浏览器演示片段");
    case "apps.invoke": return _tr("应用控制 · ") + (detail.target || [detail.app_id, detail.action].filter(Boolean).join(" · ") || _tr("执行应用操作"));
    case "memory.save": return _tr("AI 记忆 · 保存一条新记忆");
    case "memory.search": return _tr("AI 记忆 · 检索记忆") + (detail.query ? " · " + detail.query : "");
    case "memory.recall": return _tr("AI 记忆 · 召回相关上下文");
    case "memory.update": return _tr("AI 记忆 · 更新已有记忆");
    case "memory.delete": return _tr("AI 记忆 · 删除记忆");
    case "task.begin": return _tr("任务 · 开始任务跟踪");
    case "task.finish": return _tr("任务 · 完成并沉淀经验");
    case "task.create": return _tr("任务 · 创建待办任务");
    case "task.update": return _tr("任务 · 更新任务状态");
    case "skill.search": return _tr("技能 · 搜索复用技能");
    case "skill.save": return _tr("技能 · 保存工作流技能");
    default: return tool;
    }
}
