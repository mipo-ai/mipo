.pragma library
.import "RecordQueries.js" as RecordQueries
.import "PagedRequests.js" as PagedRequests

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function rebuildGraph(owner) {
    owner.rebuildGraph();
}

function replaceRecord(owner, record) {
    if (!record) return;
    var next = owner.records.slice(0);
    for (var i = 0; i < next.length; i++) if (next[i].id === record.id) next[i] = record;
    owner.records = next;
    var graphNext = owner.graphRecords.slice(0);
    for (var g = 0; g < graphNext.length; g++) if (graphNext[g].id === record.id) graphNext[g] = record;
    owner.graphRecords = graphNext;
    owner.selectedRecord = record;
    owner.graphSelectionId = "record:" + record.id;
    rebuildGraph(owner);
}

function putTask(owner, task, select) {
    if (!task || !task.task_id) return;
    var next = owner.tasks.slice(0);
    var found = false;
    for (var i = 0; i < next.length; i++) {
        if (next[i].task_id === task.task_id) {
            next[i] = task;
            found = true;
            break;
        }
    }
    if (!found) next.unshift(task);
    owner.tasks = next;
    if (select === true || (owner.selectedTask && owner.selectedTask.task_id === task.task_id)) owner.selectedTask = task;
    if (owner.taskEditor && owner.taskEditor.task && owner.taskEditor.task.task_id === task.task_id) owner.taskEditor.task = task;
    rebuildGraph(owner);
}

function removeTask(owner, taskId) {
    if (!taskId) return;
    var next = [];
    var removed = false;
    for (var i = 0; i < owner.tasks.length; i++) {
        if (owner.tasks[i] && owner.tasks[i].task_id === taskId) {
            removed = true;
        } else {
            next.push(owner.tasks[i]);
        }
    }
    if (removed) {
        owner.tasks = next;
        owner.tasksTotal = Math.max(0, Number(owner.tasksTotal || 0) - 1);
        if (owner.selectedTask && owner.selectedTask.task_id === taskId) owner.selectedTask = null;
        if (owner.taskEditor && owner.taskEditor.task && owner.taskEditor.task.task_id === taskId) owner.taskEditor.task = null;
        rebuildGraph(owner);
    }
}

function putSkill(owner, skill) {
    if (!skill || !skill.name) return;
    var next = owner.skills.slice(0);
    var found = false;
    for (var i = 0; i < next.length; i++) {
        if (next[i].name === skill.name || (skill.id && next[i].id === skill.id)) {
            next[i] = skill;
            found = true;
            break;
        }
    }
    if (!found) next.unshift(skill);
    owner.skills = next;
    owner.skillDetail = skill;
    rebuildGraph(owner);
}

function friendlyError(code, message, localeMgr) {
    if (localeMgr && typeof localeMgr.translateMessage === "function") {
        var translated = String(localeMgr.translateMessage(String(code || ""), String(message || "")) || "");
        if (translated.length > 0) return translated;
    }
    var messages = {
        "INVALID_CREDENTIALS": _tr("邮箱或密码不正确，请检查后重试。"),
        "EMAIL_CODE_INVALID": _tr("验证码无效或已过期，请重新获取。"),
        "EMAIL_CODE_RATE_LIMITED": _tr("验证码请求过于频繁，请稍后重试。"),
        "EMAIL_SENDER_UNAVAILABLE": _tr("邮箱验证码服务尚未配置，请稍后再试。"),
        "EMAIL_SEND_FAILED": _tr("验证码邮件发送失败，请稍后重试。"),
        "ACCOUNT_DISABLED": _tr("账号已停用，请联系管理员。"),
        "TOO_MANY_ATTEMPTS": _tr("登录尝试过多，请稍后再试。"),
        "REGISTRATION_CLOSED": _tr("当前暂未开放注册。你仍可先以访客身份浏览界面。"),
        "INVALID_USERNAME": _tr("账号名格式不正确，请检查后重试。"),
        "INVALID_PASSWORD": _tr("密码不符合要求，请检查后重试。"),
        "USERNAME_TAKEN": _tr("这个账号名已被使用。"),
        "USERNAME_RESERVED": _tr("这个账号名暂不可用。"),
        "EMAIL_REQUIRED": _tr("请输入邮箱地址。"),
        "EMAIL_INVALID": _tr("邮箱地址格式不正确。"),
        "EMAIL_TAKEN": _tr("这个邮箱已绑定其他账号。"),
        "EMAIL_RESERVED": _tr("该邮箱用于超级管理员，请使用现有管理员密码登录。"),
        "DISPLAY_NAME_REQUIRED": _tr("请输入显示名称。"),
        "ACCOUNT_SERVER_UNREACHABLE": _tr("暂时无法连接账号服务，请检查网络后重试。"),
        "SESSION_EXPIRED": _tr("登录已超过 30 天有效期，请重新登录。"),
        "AUTH_REQUIRED": _tr("登录状态已失效，请重新登录。"),
        "MEMORY_SIGN_IN_REQUIRED": _tr("云端记忆会话已失效，请重新登录。"),
        "MEMORY_DEVICE_NOT_READY": _tr("设备加密握手未完成，请重新登录。"),
        "AGENT_CONFIG_INVALID": _tr("Agent 配置文件格式无法识别，未覆盖原文件。"),
        "AGENT_CONFIG_WRITE_FAILED": _tr("Agent 配置写入失败，请检查文件权限。"),
        "MARKETPLACE_UNAVAILABLE": _tr("官方应用目录服务暂时不可用，请检查网络连接或稍后重试。")
    };
    return messages[code] || (message ? String(message) : String(code || ""));
}

function handleFailure(owner, requestId, method, code, message, localeMgr) {
    owner.busy = false;
    owner.lastHostMethod = method;
    PagedRequests.failed(owner, requestId);
    if (owner.recordsRequestId === requestId) owner.recordsLoading = false;
    RecordQueries.failed(owner, requestId);
    RecordQueries.exactIdFailed(owner, requestId);
    if (owner.selectedRecordRequestId === requestId) owner.selectedRecordRequestId = "";
    // Do not overwrite global errorText for page-scoped background calls
    // that already render their own inline error states (marketplace catalog, admin console).
    var resolvedError = friendlyError(code, message, localeMgr);
    if (method !== "apps.marketplace.catalog" && method !== "admin.console" && method !== "admin.releases") {
        owner.errorText = resolvedError;
        owner.notice = "";
    }
    if (owner.graphRequests[requestId] !== undefined) {
        var next = Object.assign({}, owner.graphRequests);
        delete next[requestId];
        owner.graphRequests = next;
        owner.graphLoading = false;
        owner.graphError = resolvedError;
    }
    if (method === "account.status" || method === "account.restore" || method === "account.sign_in") {
        owner.signedIn = false;
        if (code === "SESSION_EXPIRED" && typeof owner.forceReLogin === "function") {
            owner.forceReLogin(resolvedError);
        }
    } else if (code === "SESSION_EXPIRED" || code === "AUTH_REQUIRED" || code === "MEMORY_SIGN_IN_REQUIRED") {
        if (typeof owner.forceReLogin === "function") {
            owner.forceReLogin(resolvedError);
        } else {
            owner.signedIn = false;
        }
    }
}
