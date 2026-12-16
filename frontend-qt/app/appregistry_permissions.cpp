#include "appregistry.h"
#include "standaloneapp.h"

#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpSocket>
#include <QThread>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#include <limits>

#include "appregistry_internal.h"
#include "mipo_i18n.h"
#include "sidecarmanager.h"

namespace {
using namespace AppRegistryInternal;

QVariantList normalizeAiActions(const QVariantList &rawActions)
{
    QVariantList normalized;
    normalized.reserve(rawActions.size());
    for (const QVariant &item : rawActions) {
        const QVariantMap map = item.toMap();
        const QString id = map.value(QStringLiteral("id")).toString().trimmed();
        const QString title = map.value(QStringLiteral("title")).toString().trimmed();
        if (id.isEmpty() || title.isEmpty()) continue;
        normalized.append(makeAiAction(
            id,
            title,
            map.value(QStringLiteral("description")).toString().trimmed(),
            normalizeActionAccess(map)));
    }
    return normalized;
}

int countReadActions(const QVariantList &actions)
{
    int readCount = 0;
    for (const QVariant &item : actions) {
        if (normalizeActionAccess(item.toMap()) == QStringLiteral("read")) ++readCount;
    }
    return readCount;
}

QVariantList builtinMemoryAiActions()
{
    return {
        makeAiAction(QStringLiteral("task.begin"), mipoTr(QStringLiteral("开始或恢复当前任务")), mipoTr(QStringLiteral("加载项目偏好、关联经验与历史任务上下文")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("task.finish"), mipoTr(QStringLiteral("归档任务结论与经验")), mipoTr(QStringLiteral("总结本次任务产出并沉淀可复用工程经验")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("memory.recall"), mipoTr(QStringLiteral("按项目/主题召回记忆")), mipoTr(QStringLiteral("跨设备检索长期记忆、决策与偏好")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("memory.search"), mipoTr(QStringLiteral("关键词/向量混合检索")), mipoTr(QStringLiteral("按查询文本匹配最相关的历史记忆与经验")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("memory.save"), mipoTr(QStringLiteral("写入长期 AI 记忆")), mipoTr(QStringLiteral("记录持久化偏好、架构约束与关键决策（支持去重纠偏）")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("memory.delete"), mipoTr(QStringLiteral("删除或失效旧记忆")), mipoTr(QStringLiteral("清理过时、冗余或错误的记忆条目")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("skill.search"), mipoTr(QStringLiteral("搜索已装配技能")), mipoTr(QStringLiteral("检索个人及团队技能库中的可复用工作流")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("skill.read"), mipoTr(QStringLiteral("读取 SKILL 详情")), mipoTr(QStringLiteral("获取技能脚本、说明文档与使用规范")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("knowledge.save"), mipoTr(QStringLiteral("写入团队知识库")), mipoTr(QStringLiteral("沉淀可跨成员共享的技术规范与文档卡片")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("feedback.report"), mipoTr(QStringLiteral("提交缺陷或优化反馈")), mipoTr(QStringLiteral("自动附带上下文向 MIPO AI 反馈问题或建议")), QStringLiteral("write"))
    };
}

QVariantList builtinBrowserAiActions()
{
    return {
        makeAiAction(QStringLiteral("browser.list_tabs"), mipoTr(QStringLiteral("列出 AI 标签页")), mipoTr(QStringLiteral("查看内置浏览器 AI 操作区当前打开的所有标签页")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.get_active_tab"), mipoTr(QStringLiteral("读取当前标签元信息")), mipoTr(QStringLiteral("获取当前活跃标签的 URL、标题与加载状态")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.get_page_snapshot"), mipoTr(QStringLiteral("获取可交互 DOM 快照")), mipoTr(QStringLiteral("提取页面带 ref 编号的可点击元素、文本与视口坐标")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.read_page"), mipoTr(QStringLiteral("读取页面纯文本内容")), mipoTr(QStringLiteral("获取当前网页渲染后的可见正文文本")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.find_elements"), mipoTr(QStringLiteral("按文本/选择器查找元素")), mipoTr(QStringLiteral("使用文本关键字或 CSS 选择器定位页面元素")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.capture_screenshot"), mipoTr(QStringLiteral("截取 AI 操作区画面")), mipoTr(QStringLiteral("获取当前标签页视口 PNG 截图以校验视觉状态")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.read_console"), mipoTr(QStringLiteral("读取浏览器 Console 日志")), mipoTr(QStringLiteral("检查网页输出的 log/warn/error 与运行异常")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.read_network"), mipoTr(QStringLiteral("读取网络请求流水")), mipoTr(QStringLiteral("获取 fetch/XHR 请求地址、方法、状态码与耗时")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.get_response_body"), mipoTr(QStringLiteral("查看接口响应正文")), mipoTr(QStringLiteral("按 request_id 获取网络请求的完整返回数据")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.open_tab"), mipoTr(QStringLiteral("在 AI 操作区新建标签页")), mipoTr(QStringLiteral("打开新标签并导航至目标 HTTP/HTTPS 页面")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.open_private_window"), mipoTr(QStringLiteral("打开独立隐私测试会话")), mipoTr(QStringLiteral("创建隔离 Cookie/会话的新隐私窗格用于并发验证")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.navigate"), mipoTr(QStringLiteral("跳转到指定网址")), mipoTr(QStringLiteral("在指定或当前 AI 标签页加载新的网页地址")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.activate_tab"), mipoTr(QStringLiteral("切换聚焦标签页")), mipoTr(QStringLiteral("切换 AI 操作区当前激活的标签页")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.close_tab"), mipoTr(QStringLiteral("关闭指定标签页")), mipoTr(QStringLiteral("关闭指定的 AI 标签页并释放页面资源")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.reload_tab"), mipoTr(QStringLiteral("刷新页面")), mipoTr(QStringLiteral("重新加载指定或当前 AI 标签页")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.go_back"), mipoTr(QStringLiteral("后退 / 前进历史记录")), mipoTr(QStringLiteral("通过 go_back / go_forward 在浏览历史中导航")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.element_click"), mipoTr(QStringLiteral("点击网页元素")), mipoTr(QStringLiteral("按快照 ref、CSS 选择器或坐标点击按钮与链接")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.element_fill"), mipoTr(QStringLiteral("填写表单与输入文本")), mipoTr(QStringLiteral("通过 element_fill / type / element_select 完成输入与选择")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.press_key"), mipoTr(QStringLiteral("触发键盘按键或滚动")), mipoTr(QStringLiteral("通过 press_key / scroll 模拟快捷键或滚动页面")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.wait_for"), mipoTr(QStringLiteral("等待元素或文本出现")), mipoTr(QStringLiteral("等待异步加载完成，支持超时阈值设置")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.execute_script"), mipoTr(QStringLiteral("在页面上下文执行脚本")), mipoTr(QStringLiteral("运行测试断言或读取页面动态状态脚本")), QStringLiteral("write"))
    };
}

bool isBrowserReadOnlyTool(const QString &name)
{
    static const QSet<QString> kReadOnly{
        QStringLiteral("browser.list_tabs"),
        QStringLiteral("browser.get_active_tab"),
        QStringLiteral("browser.get_page_snapshot"),
        QStringLiteral("browser.snapshot_dom"),
        QStringLiteral("browser.read_page"),
        QStringLiteral("browser.find_elements"),
        QStringLiteral("browser.capture_screenshot"),
        QStringLiteral("browser.screenshot"),
        QStringLiteral("browser.read_console"),
        QStringLiteral("browser.read_network"),
        QStringLiteral("browser.get_response_body")
    };
    return kReadOnly.contains(name.trimmed());
}

QString normalizeAiPermissionLevel(const QString &level)
{
    const QString cleaned = level.trimmed().toLower();
    if (cleaned == QStringLiteral("deny")) return QStringLiteral("deny");
    if (cleaned == QStringLiteral("read_only")) return QStringLiteral("read_only");
    return QStringLiteral("allow");
}

QString aiPermissionsFilePath()
{
    return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("ai-permissions.ini"));
}

QString normalizeAgentKey(const QString &raw)
{
    QString s = raw.trimmed().toLower();
    if (s.isEmpty() || s == QStringLiteral("__default__") || s == QStringLiteral("default")
        || s == QStringLiteral("all")) {
        return {};
    }
    QString out;
    out.reserve(s.size());
    for (const QChar ch : s) {
        if ((ch >= QLatin1Char('a') && ch <= QLatin1Char('z'))
            || (ch >= QLatin1Char('0') && ch <= QLatin1Char('9'))
            || ch == QLatin1Char('.') || ch == QLatin1Char('-') || ch == QLatin1Char('_')) {
            out.append(ch);
        } else if (ch.isSpace()) {
            out.append(QLatin1Char('-'));
        }
    }
    return out;
}

QVariantMap makeBrowserTool(const QString &name,
                            const QString &description,
                            const QVariantMap &properties,
                            const QStringList &required = {})
{
    QVariantMap schema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), properties},
        {QStringLiteral("additionalProperties"), true}};
    if (!required.isEmpty()) schema.insert(QStringLiteral("required"), required);
    return {{QStringLiteral("name"), name},
            {QStringLiteral("description"), description},
            {QStringLiteral("inputSchema"), schema}};
}

QVariantMap strProp(const QString &desc)
{
    return {{QStringLiteral("type"), QStringLiteral("string")},
            {QStringLiteral("description"), desc}};
}

QVariantMap intProp(const QString &desc)
{
    return {{QStringLiteral("type"), QStringLiteral("integer")},
            {QStringLiteral("description"), desc}};
}

QVariantMap numProp(const QString &desc)
{
    return {{QStringLiteral("type"), QStringLiteral("number")},
            {QStringLiteral("description"), desc}};
}

QVariantMap boolProp(const QString &desc)
{
    return {{QStringLiteral("type"), QStringLiteral("boolean")},
            {QStringLiteral("description"), desc}};
}

QString appSocketName(const QString &appId)
{
    const auto digest = QCryptographicHash::hash(appId.toUtf8(), QCryptographicHash::Sha256).toHex().left(20);
    return QStringLiteral("mipo-app-") + QString::fromLatin1(digest);
}

bool matchesSchema(const QJsonValue &value, const QJsonObject &schema, int depth = 0)
{
    if (depth > 8) return false;
    const QString type = schema.value(QStringLiteral("type")).toString();
    bool typeMatches = false;
    if (type == QStringLiteral("object")) typeMatches = value.isObject();
    else if (type == QStringLiteral("array")) typeMatches = value.isArray();
    else if (type == QStringLiteral("string")) typeMatches = value.isString();
    else if (type == QStringLiteral("number")) typeMatches = value.isDouble();
    else if (type == QStringLiteral("integer"))
        typeMatches = value.isDouble() && std::floor(value.toDouble()) == value.toDouble();
    else if (type == QStringLiteral("boolean")) typeMatches = value.isBool();
    else if (type == QStringLiteral("null")) typeMatches = value.isNull();
    if (!typeMatches) return false;

    const QJsonValue enumValue = schema.value(QStringLiteral("enum"));
    if (enumValue.isArray()) {
        bool found = false;
        for (const QJsonValue &candidate : enumValue.toArray()) found = found || candidate == value;
        if (!found) return false;
    }

    if (type == QStringLiteral("object")) {
        const QJsonObject object = value.toObject();
        const QJsonObject properties = schema.value(QStringLiteral("properties")).toObject();
        for (const QJsonValue &required : schema.value(QStringLiteral("required")).toArray())
            if (!object.contains(required.toString())) return false;
        if (!schema.value(QStringLiteral("additionalProperties")).toBool(false)) {
            for (auto it = object.constBegin(); it != object.constEnd(); ++it)
                if (!properties.contains(it.key())) return false;
        }
        for (auto it = object.constBegin(); it != object.constEnd(); ++it) {
            if (properties.contains(it.key()) &&
                !matchesSchema(it.value(), properties.value(it.key()).toObject(), depth + 1)) return false;
        }
    } else if (type == QStringLiteral("array")) {
        const QJsonArray array = value.toArray();
        if (array.size() < schema.value(QStringLiteral("minItems")).toInt(0) ||
            array.size() > schema.value(QStringLiteral("maxItems")).toInt(10000)) return false;
        const QJsonObject itemSchema = schema.value(QStringLiteral("items")).toObject();
        for (const QJsonValue &item : array)
            if (!matchesSchema(item, itemSchema, depth + 1)) return false;
    } else if (type == QStringLiteral("string")) {
        const int length = value.toString().size();
        if (length < schema.value(QStringLiteral("minLength")).toInt(0) ||
            length > schema.value(QStringLiteral("maxLength")).toInt(65536)) return false;
    } else if (type == QStringLiteral("number") || type == QStringLiteral("integer")) {
        const double number = value.toDouble();
        if (number < schema.value(QStringLiteral("minimum")).toDouble(-std::numeric_limits<double>::infinity()) ||
            number > schema.value(QStringLiteral("maximum")).toDouble(std::numeric_limits<double>::infinity())) return false;
    }
    return true;
}

QJsonObject defaultArgumentsSchema()
{
    return {{QStringLiteral("type"), QStringLiteral("object")},
            {QStringLiteral("properties"), QJsonObject{}},
            {QStringLiteral("additionalProperties"), false}};
}

} // namespace

QString AppRegistry::appAiPermission(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return QStringLiteral("deny");
    QSettings settings(aiPermissionsFilePath(), QSettings::IniFormat);
    return normalizeAiPermissionLevel(settings.value(QStringLiteral("permissions/") + trimmed).toString());
}

QString AppRegistry::appAiPermissionForAgent(const QString &agentName, const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return QStringLiteral("deny");
    const QString agentKey = normalizeAgentKey(agentName);
    if (!agentKey.isEmpty()) {
        QSettings settings(aiPermissionsFilePath(), QSettings::IniFormat);
        const QString raw = settings.value(
            QStringLiteral("agent_permissions/") + agentKey + QLatin1Char('/') + trimmed).toString().trimmed().toLower();
        if (raw == QStringLiteral("allow") || raw == QStringLiteral("read_only") || raw == QStringLiteral("deny")) {
            return raw;
        }
    }
    return appAiPermission(trimmed);
}

bool AppRegistry::hasAgentAppAiPermissionOverride(const QString &agentName, const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    const QString agentKey = normalizeAgentKey(agentName);
    if (trimmed.isEmpty() || agentKey.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return false;
    QSettings settings(aiPermissionsFilePath(), QSettings::IniFormat);
    const QString raw = settings.value(
        QStringLiteral("agent_permissions/") + agentKey + QLatin1Char('/') + trimmed).toString().trimmed().toLower();
    return raw == QStringLiteral("allow") || raw == QStringLiteral("read_only") || raw == QStringLiteral("deny");
}

bool AppRegistry::setAppAiPermission(const QString &appId, const QString &level)
{
    const QString trimmedId = appId.trimmed();
    const QString cleanedLevel = level.trimmed().toLower();
    if (trimmedId.isEmpty() || !kAppIdPattern.match(trimmedId).hasMatch() || trimmedId == kBuiltInMemoryId)
        return false;
    if (cleanedLevel != QStringLiteral("allow") &&
        cleanedLevel != QStringLiteral("read_only") &&
        cleanedLevel != QStringLiteral("deny")) {
        return false;
    }
    const QString path = aiPermissionsFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    settings.setValue(QStringLiteral("permissions/") + trimmedId, cleanedLevel);
    settings.sync();
    emit appsChanged();
    return true;
}

bool AppRegistry::setAppAiPermissionForAgent(const QString &agentName, const QString &appId, const QString &level)
{
    const QString agentKey = normalizeAgentKey(agentName);
    if (agentKey.isEmpty()) {
        return setAppAiPermission(appId, level);
    }
    const QString trimmedId = appId.trimmed();
    const QString cleanedLevel = level.trimmed().toLower();
    if (trimmedId.isEmpty() || !kAppIdPattern.match(trimmedId).hasMatch() || trimmedId == kBuiltInMemoryId)
        return false;
    const QString path = aiPermissionsFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    const QString settingKey = QStringLiteral("agent_permissions/") + agentKey + QLatin1Char('/') + trimmedId;
    if (cleanedLevel == QStringLiteral("inherit") || cleanedLevel == QStringLiteral("default")) {
        settings.remove(settingKey);
    } else if (cleanedLevel == QStringLiteral("allow") ||
               cleanedLevel == QStringLiteral("read_only") ||
               cleanedLevel == QStringLiteral("deny")) {
        settings.setValue(settingKey, cleanedLevel);
    } else {
        return false;
    }
    settings.sync();
    emit appsChanged();
    return true;
}

bool AppRegistry::clearAgentAppAiPermissions(const QString &agentName)
{
    const QString agentKey = normalizeAgentKey(agentName);
    if (agentKey.isEmpty()) return false;
    QSettings settings(aiPermissionsFilePath(), QSettings::IniFormat);
    settings.beginGroup(QStringLiteral("agent_permissions"));
    settings.remove(agentKey);
    settings.endGroup();
    settings.sync();
    emit appsChanged();
    return true;
}

bool AppRegistry::isBrowserToolAllowed(const QString &toolName) const
{
    return isBrowserToolAllowedForAgent(QString(), toolName);
}

bool AppRegistry::isBrowserToolAllowedForAgent(const QString &agentName, const QString &toolName) const
{
    if (!isAppEnabled(kBuiltInBrowserId)) return false;
    const QString perm = appAiPermissionForAgent(agentName, kBuiltInBrowserId);
    if (perm == QStringLiteral("deny")) return false;
    if (perm == QStringLiteral("read_only")) return isBrowserReadOnlyTool(toolName);
    return true;
}

bool AppRegistry::isAppActionAllowedForAgent(const QString &agentName, const QString &appId, const QString &action) const
{
    const QString trimmedId = appId.trimmed();
    if (!isAppEnabled(trimmedId)) return false;
    const QString perm = appAiPermissionForAgent(agentName, trimmedId);
    if (perm == QStringLiteral("deny")) return false;
    if (perm == QStringLiteral("allow")) return true;
    // read_only: verify action access == "read" in app manifest/builtin automation
    const QString cleanedAction = action.trimmed();
    const QVariantMap targetApp = appById(appId.trimmed());
    const QVariantMap automation = resolvedAppAutomation(targetApp);
    const QVariantList actions = normalizeAiActions(automation.value(QStringLiteral("actions")).toList());
    for (const QVariant &item : actions) {
        const QVariantMap map = item.toMap();
        if (map.value(QStringLiteral("id")).toString() == cleanedAction) {
            return map.value(QStringLiteral("access")).toString() == QStringLiteral("read");
        }
    }
    const QString lower = cleanedAction.toLower();
    return lower.startsWith(QStringLiteral("read_"))
        || lower.startsWith(QStringLiteral("list_"))
        || lower.startsWith(QStringLiteral("get_"))
        || lower.startsWith(QStringLiteral("query_"))
        || lower.startsWith(QStringLiteral("inspect_"))
        || lower == QStringLiteral("status")
        || lower.endsWith(QStringLiteral("_status"));
}

QVariantList AppRegistry::listAppAiCapabilities() const
{
    return listAppAiCapabilitiesForAgent(QString());
}

QVariantList AppRegistry::listAppAiCapabilitiesForAgent(const QString &agentName) const
{
    QVariantList capabilities;
    const bool hasAgentScope = !normalizeAgentKey(agentName).isEmpty();

    auto appendCapability = [&capabilities, &agentName, hasAgentScope, this](const QString &id,
                                            const QString &name,
                                            const QString &description,
                                            const QString &icon,
                                            const QString &scope,
                                            bool builtin,
                                            bool installed,
                                            const QString &permissionMode,
                                            const QString &permission,
                                            const QVariantList &actions) {
        const int readCount = countReadActions(actions);
        const int totalCount = actions.size();
        const bool inherited = hasAgentScope && (id != kBuiltInMemoryId)
            ? !hasAgentAppAiPermissionOverride(agentName, id)
            : false;
        capabilities.append(QVariantMap{
            {QStringLiteral("id"), id},
            {QStringLiteral("name"), name},
            {QStringLiteral("description"), description},
            {QStringLiteral("icon"), icon},
            {QStringLiteral("scope"), scope},
            {QStringLiteral("builtin"), builtin},
            {QStringLiteral("installed"), installed},
            {QStringLiteral("permissionMode"), permissionMode},
            {QStringLiteral("permission"), permission},
            {QStringLiteral("inherited"), inherited},
            {QStringLiteral("actions"), actions},
            {QStringLiteral("actionCount"), totalCount},
            {QStringLiteral("readCount"), readCount},
            {QStringLiteral("writeCount"), totalCount - readCount}
        });
    };

    appendCapability(
        kBuiltInMemoryId,
        mipoTr(QStringLiteral("AI 记忆与工作空间")),
        mipoTr(QStringLiteral("跨设备长期记忆、任务生命周期、技能检索与知识沉淀（Memory MCP）")),
        QStringLiteral("database"),
        QStringLiteral("memory"),
        true,
        true,
        QStringLiteral("agent_managed"),
        QStringLiteral("agent_managed"),
        builtinMemoryAiActions());

    QSet<QString> seenIds{kBuiltInMemoryId, kBuiltInBrowserId};
    for (const QVariant &item : listInstalledApps()) {
        const QVariantMap app = item.toMap();
        const QString id = app.value(QStringLiteral("id")).toString();
        if (id.isEmpty() || seenIds.contains(id)) continue;
        seenIds.insert(id);
        const QVariantMap automation = resolvedAppAutomation(app);
        const QVariantList actions = normalizeAiActions(automation.value(QStringLiteral("actions")).toList());
        appendCapability(
            id,
            app.value(QStringLiteral("name")).toString(),
            app.value(QStringLiteral("description")).toString(),
            app.value(QStringLiteral("icon"), QStringLiteral("layers")).toString(),
            QStringLiteral("apps"),
            false,
            true,
            QStringLiteral("app_toggle"),
            appAiPermissionForAgent(agentName, id),
            actions);
    }

    for (const QVariant &item : builtinOfficialCatalogApps()) {
        const QVariantMap app = item.toMap();
        const QString id = app.value(QStringLiteral("id")).toString();
        if (id.isEmpty() || seenIds.contains(id)) continue;
        seenIds.insert(id);
        const QVariantMap automation = resolvedAppAutomation(app);
        const QVariantList actions = normalizeAiActions(automation.value(QStringLiteral("actions")).toList());
        appendCapability(
            id,
            app.value(QStringLiteral("name")).toString(),
            app.value(QStringLiteral("description")).toString(),
            app.value(QStringLiteral("icon"), QStringLiteral("layers")).toString(),
            QStringLiteral("apps"),
            false,
            false,
            QStringLiteral("app_toggle"),
            appAiPermissionForAgent(agentName, id),
            actions);
    }

    return capabilities;
}

QVariantList AppRegistry::mcpTools() const
{
    QVariantList appIds;
    QStringList actionDescriptions;
    for (const QVariant &item : listInstalledApps()) {
        const QVariantMap app = item.toMap();
        const QString appId = app.value(QStringLiteral("id")).toString();
        const QVariantMap automation = resolvedAppAutomation(app);
        const QVariantList actions = automation.value(QStringLiteral("actions")).toList();
        const QString autoProto = automation.value(QStringLiteral("protocol")).toString();
        if ((autoProto != QStringLiteral("mipo-app-control-v1") && autoProto != QStringLiteral("jsonrpc-stdio-v1")) ||
            actions.isEmpty()) continue;
        if (!isAppEnabled(appId)) continue;
        const QString perm = appAiPermission(appId);
        if (perm == QStringLiteral("deny")) continue;
        if (perm == QStringLiteral("read_only") && countReadActions(actions) == 0) continue;
        appIds.append(appId);
        for (const QVariant &entry : actions) {
            const QVariantMap action = entry.toMap();
            if (perm == QStringLiteral("read_only") && normalizeActionAccess(action) != QStringLiteral("read")) continue;
            const QString actionId = action.value(QStringLiteral("id")).toString();
            const QJsonObject schema = QJsonObject::fromVariantMap(action.value(QStringLiteral("input_schema")).toMap());
            const QJsonObject properties = schema.value(QStringLiteral("properties")).toObject();
            QJsonObject safeProperties;
            static const QRegularExpression safeName(QStringLiteral("^[A-Za-z][A-Za-z0-9_]{0,63}$"));
            static const QSet<QString> safeTypes{QStringLiteral("string"), QStringLiteral("integer"), QStringLiteral("number"), QStringLiteral("boolean"), QStringLiteral("array"), QStringLiteral("object")};
            for (auto property = properties.begin(); property != properties.end(); ++property) {
                const QString type = property.value().toObject().value(QStringLiteral("type")).toString();
                if (safeName.match(property.key()).hasMatch() && safeTypes.contains(type))
                    safeProperties.insert(property.key(), QJsonObject{{QStringLiteral("type"), type}});
            }
            QJsonArray required;
            for (const QJsonValue &value : schema.value(QStringLiteral("required")).toArray()) {
                if (safeProperties.contains(value.toString())) required.append(value);
            }
            const QJsonObject safeSchema{{QStringLiteral("type"), QStringLiteral("object")},
                                         {QStringLiteral("properties"), safeProperties},
                                         {QStringLiteral("required"), required}};
            const QString line = appId + QLatin1Char('/') + actionId + QStringLiteral(" ") +
                QString::fromUtf8(QJsonDocument(safeSchema).toJson(QJsonDocument::Compact));
            if (line.size() <= 2000 && actionDescriptions.join(QLatin1Char('\n')).size() + line.size() < 12000)
                actionDescriptions.append(line);
        }
    }
    if (appIds.isEmpty()) return {};

    const QVariantMap appIdSchema{{QStringLiteral("type"), QStringLiteral("string")},
                                  {QStringLiteral("enum"), appIds}};
    const QVariantMap actionSchema{{QStringLiteral("type"), QStringLiteral("string")},
                                   {QStringLiteral("minLength"), 1},
                                   {QStringLiteral("maxLength"), 64}};
    const QVariantMap argumentsSchema{{QStringLiteral("type"), QStringLiteral("object")},
                                      {QStringLiteral("additionalProperties"), true}};
    const QVariantMap inputSchema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), QVariantMap{
            {QStringLiteral("app_id"), appIdSchema},
            {QStringLiteral("action"), actionSchema},
            {QStringLiteral("arguments"), argumentsSchema}}},
        {QStringLiteral("required"), QStringList{QStringLiteral("app_id"), QStringLiteral("action")}},
        {QStringLiteral("additionalProperties"), false}};
    const QVariantMap metadata{{QStringLiteral("mipo/scope"), QStringLiteral("apps")}};
    return {QVariantMap{
        {QStringLiteral("name"), QStringLiteral("apps.invoke")},
        {QStringLiteral("description"), mipoTr(QStringLiteral("调用已安装应用清单中声明的本地操作；操作名与参数必须符合应用清单，并受 Agent 管理中的应用权限限制。可用操作及参数：\n")) + actionDescriptions.join(QLatin1Char('\n'))},
        {QStringLiteral("inputSchema"), inputSchema},
        {QStringLiteral("_meta"), metadata}}};
}

QVariantList AppRegistry::browserMcpTools() const
{
    QString browserDir;
    if (!locateInstalledApp(QStringLiteral("mipo.chromium"), &browserDir)) return {};
    if (!isAppEnabled(QStringLiteral("mipo.chromium")) || !isAppEnabled(kBuiltInBrowserId)) return {};
    if (appAiPermission(QStringLiteral("mipo.chromium")) == QStringLiteral("deny")) return {};
    const QString perm = appAiPermission(kBuiltInBrowserId);
    if (perm == QStringLiteral("deny")) return {};

    const QVariantMap tabId{strProp(QStringLiteral("Optional tab ID; defaults to the active tab"))};
    const QVariantMap refProp{strProp(QStringLiteral("Element reference from browser.get_page_snapshot (e.g. e1)"))};
    const QVariantMap selProp{strProp(QStringLiteral("CSS selector fallback when ref is not specified"))};

    const QVariantList allTools{
        makeBrowserTool(QStringLiteral("browser.list_tabs"),
                        QStringLiteral("List open tabs in the built-in MIPO browser."),
                        {{QStringLiteral("window_id"), strProp(QStringLiteral("Optional window filter"))}}),
        makeBrowserTool(QStringLiteral("browser.get_active_tab"),
                        QStringLiteral("Get metadata for the active tab in the built-in browser."),
                        {{QStringLiteral("window_id"), strProp(QStringLiteral("Optional window filter"))}}),
        makeBrowserTool(QStringLiteral("browser.open_tab"),
                        QStringLiteral("Open a new browser tab and optionally navigate to a URL."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("Target HTTP/HTTPS URL to load"))},
                         {QStringLiteral("window_id"), strProp(QStringLiteral("Optional logical window ID"))},
                         {QStringLiteral("active"), boolProp(QStringLiteral("Activate tab immediately (default true)"))}}),
        makeBrowserTool(QStringLiteral("browser.open_private_window"),
                        QStringLiteral("Open an isolated private test tab session with a fresh window ID."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("Initial URL to open"))}}),
        makeBrowserTool(QStringLiteral("browser.navigate"),
                        QStringLiteral("Navigate a tab in the built-in browser to a URL."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("URL to load"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("url")}),
        makeBrowserTool(QStringLiteral("browser.activate_tab"),
                        QStringLiteral("Switch focus to a specific browser tab."),
                        {{QStringLiteral("tab_id"), strProp(QStringLiteral("Tab ID to focus"))}},
                        {QStringLiteral("tab_id")}),
        makeBrowserTool(QStringLiteral("browser.close_tab"),
                        QStringLiteral("Close a browser tab."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.reload_tab"),
                        QStringLiteral("Reload the specified or active browser tab."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.go_back"),
                        QStringLiteral("Navigate back in tab history."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.go_forward"),
                        QStringLiteral("Navigate forward in tab history."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.get_page_snapshot"),
                        QStringLiteral("Inspect interactive elements (with data-mipo-ref IDs), text, and viewport bounds of the active web page."),
                        {{QStringLiteral("tab_id"), tabId},
                         {QStringLiteral("max_elements"), intProp(QStringLiteral("Maximum elements to include (default 120)"))}}),
        makeBrowserTool(QStringLiteral("browser.snapshot_dom"),
                        QStringLiteral("Alias of browser.get_page_snapshot for structured DOM inspection."),
                        {{QStringLiteral("tab_id"), tabId},
                         {QStringLiteral("max_elements"), intProp(QStringLiteral("Maximum elements to include"))}}),
        makeBrowserTool(QStringLiteral("browser.read_page"),
                        QStringLiteral("Read visible plain text from the current web page."),
                        {{QStringLiteral("tab_id"), tabId},
                         {QStringLiteral("max_chars"), intProp(QStringLiteral("Max text characters (default 12000)"))}}),
        makeBrowserTool(QStringLiteral("browser.find_elements"),
                        QStringLiteral("Find elements matching a text query or CSS selector."),
                        {{QStringLiteral("query"), strProp(QStringLiteral("Case-insensitive text filter"))},
                         {QStringLiteral("selector"), strProp(QStringLiteral("CSS selector"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.element_click"),
                        QStringLiteral("Click an element identified by snapshot ref, CSS selector, or viewport coordinates."),
                        {{QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("x"), numProp(QStringLiteral("Optional viewport X coordinate"))},
                         {QStringLiteral("y"), numProp(QStringLiteral("Optional viewport Y coordinate"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.click"),
                        QStringLiteral("Alias of browser.element_click."),
                        {{QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("x"), numProp(QStringLiteral("Viewport X coordinate"))},
                         {QStringLiteral("y"), numProp(QStringLiteral("Viewport Y coordinate"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.element_fill"),
                        QStringLiteral("Fill an input, textarea, or contenteditable field (triggers React/Vue input/change events)."),
                        {{QStringLiteral("value"), strProp(QStringLiteral("Value to fill into the field"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("value")}),
        makeBrowserTool(QStringLiteral("browser.type"),
                        QStringLiteral("Type text into the target or focused element and optionally submit."),
                        {{QStringLiteral("text"), strProp(QStringLiteral("Text to type"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("submit"), boolProp(QStringLiteral("Press Enter / submit form after typing"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("text")}),
        makeBrowserTool(QStringLiteral("browser.element_select"),
                        QStringLiteral("Choose an option in a <select> dropdown by value or visible label."),
                        {{QStringLiteral("value"), strProp(QStringLiteral("Option value"))},
                         {QStringLiteral("label"), strProp(QStringLiteral("Option display label"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.press_key"),
                        QStringLiteral("Dispatch a keyboard key event (e.g. Enter, Escape, Tab)."),
                        {{QStringLiteral("key"), strProp(QStringLiteral("Key name"))},
                         {QStringLiteral("modifiers"), QVariantMap{{QStringLiteral("type"), QStringLiteral("array")},
                                                                  {QStringLiteral("items"), strProp(QStringLiteral("Modifier name"))}}},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("key")}),
        makeBrowserTool(QStringLiteral("browser.scroll"),
                        QStringLiteral("Scroll the page window or a scrollable element."),
                        {{QStringLiteral("direction"), strProp(QStringLiteral("up, down, left, right, top, or bottom"))},
                         {QStringLiteral("amount"), numProp(QStringLiteral("Scroll distance in pixels"))},
                         {QStringLiteral("x"), numProp(QStringLiteral("Target X position"))},
                         {QStringLiteral("y"), numProp(QStringLiteral("Target Y position"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.wait_for"),
                        QStringLiteral("Wait until a CSS selector exists or visible text appears on the page."),
                        {{QStringLiteral("selector"), selProp},
                         {QStringLiteral("text"), strProp(QStringLiteral("Text substring to wait for"))},
                         {QStringLiteral("timeout_ms"), intProp(QStringLiteral("Timeout in milliseconds (default 8000)"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.execute_script"),
                        QStringLiteral("Execute custom JavaScript in the page context for testing and assertions."),
                        {{QStringLiteral("script"), strProp(QStringLiteral("JavaScript code body returning a JSON-serializable value"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("script")}),
        makeBrowserTool(QStringLiteral("browser.capture_screenshot"),
                        QStringLiteral("Capture a PNG screenshot image of the active built-in browser viewport."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.screenshot"),
                        QStringLiteral("Alias of browser.capture_screenshot."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.read_console"),
                        QStringLiteral("Read captured console.log/warn/error and page error entries from the tab."),
                        {{QStringLiteral("level"), strProp(QStringLiteral("Optional filter: log, info, warn, error, debug"))},
                         {QStringLiteral("limit"), intProp(QStringLiteral("Max entries (default 50)"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.read_network"),
                        QStringLiteral("Read captured fetch/XHR network requests from the tab."),
                        {{QStringLiteral("url_filter"), strProp(QStringLiteral("Optional URL substring filter"))},
                         {QStringLiteral("limit"), intProp(QStringLiteral("Max entries (default 50)"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.get_response_body"),
                        QStringLiteral("Get the captured response body text for a request_id from browser.read_network."),
                        {{QStringLiteral("request_id"), strProp(QStringLiteral("Network request ID"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("request_id")})
    };
    const QVariantMap browserApp = readManifest(browserDir);
    const QVariantMap browserAuto = resolvedAppAutomation(browserApp);
    const QVariantList declaredBrowserActions = browserAuto.value(QStringLiteral("actions")).toList();
    QSet<QString> declaredBrowserIds;
    for (const QVariant &a : declaredBrowserActions) {
        const QString aid = a.toMap().value(QStringLiteral("id")).toString().trimmed();
        if (!aid.isEmpty()) declaredBrowserIds.insert(aid);
    }
    auto browserToolSupportedByManifest = [&](const QString &toolName) -> bool {
        if (declaredBrowserIds.isEmpty() || declaredBrowserIds.contains(toolName)) return true;
        if (toolName == QStringLiteral("browser.get_page_snapshot") || toolName == QStringLiteral("browser.snapshot_dom"))
            return declaredBrowserIds.contains(QStringLiteral("browser.snapshot"));
        if (toolName == QStringLiteral("browser.element_click"))
            return declaredBrowserIds.contains(QStringLiteral("browser.click"));
        if (toolName == QStringLiteral("browser.element_fill"))
            return declaredBrowserIds.contains(QStringLiteral("browser.type"));
        if (toolName == QStringLiteral("browser.screenshot"))
            return declaredBrowserIds.contains(QStringLiteral("browser.capture_screenshot"));
        if (toolName == QStringLiteral("browser.reload_tab"))
            return declaredBrowserIds.contains(QStringLiteral("browser.reload"));
        return false;
    };

    QVariantList filtered;
    for (const QVariant &item : allTools) {
        const QString name = item.toMap().value(QStringLiteral("name")).toString();
        if (!browserToolSupportedByManifest(name)) continue;
        if (perm == QStringLiteral("read_only") && !isBrowserReadOnlyTool(name)) continue;
        filtered.append(item);
    }
    return filtered;
}

void AppRegistry::registerQmlActionApp(const QString &appId)
{
    const QString id = appId.trimmed();
    if (!id.isEmpty()) qmlActionApps_.insert(id);
}

void AppRegistry::unregisterQmlActionApp(const QString &appId)
{
    qmlActionApps_.remove(appId.trimmed());
}

bool AppRegistry::isQmlActionAppReady(const QString &appId) const
{
    const QString id = appId.trimmed();
    if (id.isEmpty()) return false;
    if (qmlActionApps_.contains(id)) return true;
    if (id == QStringLiteral("mipo.chromium")) {
        return qmlActionApps_.contains(QStringLiteral("mipo.browser"));
    }
    return false;
}

void AppRegistry::replyQmlAppAction(const QString &requestId,
                                    bool ok,
                                    const QVariant &result,
                                    const QString &errorMessage)
{
    emit qmlAppActionReplied(requestId, ok, result, errorMessage);
}

QVariantMap AppRegistry::invokeAppAction(const QString &appId, const QString &action,
                                         const QVariantMap &arguments)
{
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")))
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    if (!kActionPattern.match(action).hasMatch()) return failure(QStringLiteral("INVALID_ACTION"), mipoTr(QStringLiteral("应用操作名无效")));
    QString directory;
    if (!locateInstalledApp(appId, &directory))
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    const QVariantMap app = readManifest(directory);
    if (app.isEmpty() || app.value(QStringLiteral("id")).toString() != appId)
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    if (!canAccessApp(app))
        return failure(QStringLiteral("APP_NOT_AUTHORIZED"), mipoTr(QStringLiteral("当前账号尚未获得这个应用的使用权限")));
    if (!isAppEnabled(appId))
        return failure(QStringLiteral("APP_DISABLED"), mipoTr(QStringLiteral("该应用已在「设置 → 应用管理」中停用")));
    const QString perm = appAiPermission(appId);
    if (perm == QStringLiteral("deny"))
        return failure(QStringLiteral("APP_AI_DENIED"), mipoTr(QStringLiteral("用户已在 Agent 管理中禁止 AI 操控该应用")));
    const QVariantMap automation = resolvedAppAutomation(app);
    const QVariantList actions = automation.value(QStringLiteral("actions")).toList();
    QJsonObject argumentSchema;
    bool hasExplicitSchema = false;
    QString actionAccess;
    QString effectiveAction = action;
    bool declared = false;
    auto findActionDecl = [&](const QString &candidate) -> bool {
        for (const QVariant &item : actions) {
            const QVariantMap definition = item.toMap();
            if (definition.value(QStringLiteral("id")).toString() != candidate) continue;
            declared = true;
            effectiveAction = candidate;
            actionAccess = normalizeActionAccess(definition);
            const QVariantMap rawSchema = definition.value(QStringLiteral("input_schema")).toMap();
            hasExplicitSchema = !rawSchema.isEmpty();
            if (hasExplicitSchema) {
                argumentSchema = QJsonObject::fromVariantMap(rawSchema);
            } else if (appId == QStringLiteral("mipo.chromium")
                       || appId == QStringLiteral("mipo.browser")
                       || automation.value(QStringLiteral("protocol")).toString() == QStringLiteral("mipo-app-control-v1")) {
                argumentSchema = QJsonObject{
                    {QStringLiteral("type"), QStringLiteral("object")},
                    {QStringLiteral("properties"), QJsonObject{}},
                    {QStringLiteral("additionalProperties"), true}
                };
            } else {
                argumentSchema = defaultArgumentsSchema();
            }
            return true;
        }
        return false;
    };
    if (!findActionDecl(action) && (appId == QStringLiteral("mipo.chromium") || appId == QStringLiteral("mipo.browser"))) {
        static const QMap<QString, QStringList> kBrowserAliases{
            {QStringLiteral("browser.get_page_snapshot"), {QStringLiteral("browser.snapshot"), QStringLiteral("browser.snapshot_dom")}},
            {QStringLiteral("browser.snapshot_dom"), {QStringLiteral("browser.get_page_snapshot"), QStringLiteral("browser.snapshot")}},
            {QStringLiteral("browser.snapshot"), {QStringLiteral("browser.get_page_snapshot")}},
            {QStringLiteral("browser.element_click"), {QStringLiteral("browser.click")}},
            {QStringLiteral("browser.click"), {QStringLiteral("browser.element_click")}},
            {QStringLiteral("browser.element_fill"), {QStringLiteral("browser.type")}},
            {QStringLiteral("browser.screenshot"), {QStringLiteral("browser.capture_screenshot")}},
            {QStringLiteral("browser.capture_screenshot"), {QStringLiteral("browser.screenshot")}},
            {QStringLiteral("browser.reload_tab"), {QStringLiteral("browser.reload")}},
            {QStringLiteral("browser.reload"), {QStringLiteral("browser.reload_tab")}}
        };
        const QStringList candidates = kBrowserAliases.value(action);
        for (const QString &cand : candidates) {
            if (findActionDecl(cand)) break;
        }
    }
    const QString autoProto = automation.value(QStringLiteral("protocol")).toString();
    if ((autoProto != QStringLiteral("mipo-app-control-v1") && autoProto != QStringLiteral("jsonrpc-stdio-v1")) || !declared)
        return failure(QStringLiteral("ACTION_NOT_DECLARED"), mipoTr(QStringLiteral("该应用没有声明这个本地自动化操作")));
    if (perm == QStringLiteral("read_only") && actionAccess != QStringLiteral("read"))
        return failure(QStringLiteral("APP_AI_READ_ONLY"), mipoTr(QStringLiteral("该应用当前仅允许 AI 只读查询，禁止执行写入/修改操作")));

    QVariantMap effectiveArgs = arguments;
    if (appId == QStringLiteral("mipo.chromium") || appId == QStringLiteral("mipo.browser")) {
        if (effectiveAction == QStringLiteral("browser.type") && !effectiveArgs.contains(QStringLiteral("text"))
            && effectiveArgs.contains(QStringLiteral("value"))) {
            effectiveArgs.insert(QStringLiteral("text"), effectiveArgs.value(QStringLiteral("value")));
        }
        if (effectiveAction == QStringLiteral("browser.scroll") && !effectiveArgs.contains(QStringLiteral("delta_y"))
            && argumentSchema.value(QStringLiteral("properties")).toObject().contains(QStringLiteral("delta_y"))) {
            const double amount = effectiveArgs.value(QStringLiteral("amount"), 360.0).toDouble();
            const QString dir = effectiveArgs.value(QStringLiteral("direction"), QStringLiteral("down")).toString().trimmed().toLower();
            effectiveArgs.insert(QStringLiteral("delta_y"), dir == QStringLiteral("up") ? -std::abs(amount) : std::abs(amount));
        }
        if (hasExplicitSchema && !argumentSchema.value(QStringLiteral("additionalProperties")).toBool(true)) {
            const QJsonObject allowedProps = argumentSchema.value(QStringLiteral("properties")).toObject();
            QVariantMap pruned;
            for (auto it = effectiveArgs.constBegin(); it != effectiveArgs.constEnd(); ++it) {
                if (allowedProps.contains(it.key())) pruned.insert(it.key(), it.value());
            }
            effectiveArgs = pruned;
        }
    }

    const QJsonObject argumentObject = QJsonObject::fromVariantMap(effectiveArgs);
    if (QJsonDocument(argumentObject).toJson(QJsonDocument::Compact).size() > 65536 ||
        !matchesSchema(argumentObject, argumentSchema))
        return failure(QStringLiteral("INVALID_ACTION_ARGUMENTS"), mipoTr(QStringLiteral("操作参数不符合应用清单声明")));

    // Priority 1: Live registered QML sub-app action handler (fixes broken QML appSocketName!)
    QString qmlTargetAppId;
    if (qmlActionApps_.contains(appId)) {
        qmlTargetAppId = appId;
    } else if (appId == QStringLiteral("mipo.chromium") && qmlActionApps_.contains(QStringLiteral("mipo.browser"))) {
        qmlTargetAppId = QStringLiteral("mipo.browser");
    }
    if (!qmlTargetAppId.isEmpty()) {
        const QString reqId = QUuid::createUuid().toString(QUuid::WithoutBraces);
        bool resolved = false;
        QVariantMap outcome;
        QEventLoop loop;
        QTimer timer;
        timer.setSingleShot(true);
        const QMetaObject::Connection conn = connect(
            this, &AppRegistry::qmlAppActionReplied, &loop,
            [&](const QString &gotId, bool ok, const QVariant &res, const QString &errMsg) {
                if (gotId != reqId) return;
                resolved = true;
                if (ok) {
                    outcome = {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
                } else {
                    outcome = failure(QStringLiteral("APP_ACTION_FAILED"),
                                      errMsg.isEmpty() ? mipoTr(QStringLiteral("子应用操作失败")) : errMsg);
                }
                loop.quit();
            });
        connect(&timer, &QTimer::timeout, &loop, &QEventLoop::quit);
        timer.start(12000);
        emit qmlAppActionRequested(reqId, qmlTargetAppId, effectiveAction, effectiveArgs);
        if (!resolved) loop.exec(QEventLoop::ExcludeUserInputEvents);
        disconnect(conn);
        if (resolved) return outcome;
        return failure(QStringLiteral("APP_CONTROL_TIMEOUT"), mipoTr(QStringLiteral("子应用操作响应超时")));
    }

    // Priority 2: MAPS v4 packaged Sidecar (`jsonrpc-stdio-v1`)
    if (sidecarManager_ && sidecarManager_->hasSidecar(appId)) {
        return sidecarManager_->call(
            appId,
            QStringLiteral("app.invoke"),
            QVariantMap{
                {QStringLiteral("action"), effectiveAction},
                {QStringLiteral("arguments"), effectiveArgs}
            },
            15000);
    }

    const QString appType = app.value(QStringLiteral("type")).toString();
    const bool expectStdioPipe = stdioControlApps_.contains(appId)
        || appType == QStringLiteral("native")
        || appType == QStringLiteral("background");
    if (expectStdioPipe) {
        QProcess *proc = runningProcesses_.value(appId, nullptr);
        if (!proc || proc->state() != QProcess::Running)
            return failure(QStringLiteral("APP_CONTROL_OFFLINE"), mipoTr(QStringLiteral("请先启动目标独立子应用")));
        const QString requestId = QUuid::createUuid().toString(QUuid::WithoutBraces);
        const QJsonObject request{{QStringLiteral("id"), requestId}, {QStringLiteral("method"), QStringLiteral("app.invoke")},
                                  {QStringLiteral("params"), QJsonObject{{QStringLiteral("action"), effectiveAction}, {QStringLiteral("arguments"), argumentObject}}}};
        const QByteArray data = QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n';
        if (proc->write(data) != data.size() || !proc->waitForBytesWritten(1200))
            return failure(QStringLiteral("APP_CONTROL_WRITE_FAILED"), mipoTr(QStringLiteral("发送子应用操作失败")));
        QElapsedTimer timer;
        timer.start();
        while (timer.elapsed() < 15000) {
            if (!proc->canReadLine()) {
                if (proc->bytesAvailable() > 65536 || !proc->waitForReadyRead(int(15000 - timer.elapsed()))) break;
                continue;
            }
            const QByteArray line = proc->readLine(65538);
            if (!line.endsWith('\n') || line.size() > 65536)
                return failure(QStringLiteral("APP_CONTROL_INVALID_REPLY"), mipoTr(QStringLiteral("子应用返回了过大的操作响应")));
            const QJsonDocument reply = QJsonDocument::fromJson(line.trimmed());
            if (!reply.isObject() || !reply.object().value(QStringLiteral("id")).isString())
                return failure(QStringLiteral("APP_CONTROL_INVALID_REPLY"), mipoTr(QStringLiteral("子应用返回了无效的操作响应")));
            if (reply.object().value(QStringLiteral("id")).toString() != requestId) continue;
            if (!reply.object().value(QStringLiteral("ok")).toBool())
                return failure(QStringLiteral("APP_ACTION_FAILED"), reply.object().value(QStringLiteral("error")).toString(mipoTr(QStringLiteral("子应用操作失败"))));
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), reply.object().value(QStringLiteral("result")).toVariant()}};
        }
        if (proc->state() == QProcess::NotRunning)
            return failure(QStringLiteral("APP_CONTROL_OFFLINE"), mipoTr(QStringLiteral("子应用已退出，请重新打开后重试")));
        return failure(QStringLiteral("APP_CONTROL_INVALID_REPLY"), mipoTr(QStringLiteral("子应用没有及时返回有效响应")));
    }

    QLocalSocket socket;
    socket.connectToServer(appSocketName(appId));
    if (!socket.waitForConnected(1200)) return failure(QStringLiteral("APP_CONTROL_OFFLINE"), mipoTr(QStringLiteral("应用的本地自动化接口未连接")));
    const QString requestId = QUuid::createUuid().toString(QUuid::WithoutBraces);
    const QJsonObject request{{QStringLiteral("id"), requestId}, {QStringLiteral("method"), QStringLiteral("app.invoke")},
                              {QStringLiteral("params"), QJsonObject{{QStringLiteral("action"), action},
                                  {QStringLiteral("arguments"), QJsonObject::fromVariantMap(arguments)}}}};
    socket.write(QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n');
    if (!socket.waitForBytesWritten(1200)) return failure(QStringLiteral("APP_CONTROL_WRITE_FAILED"), mipoTr(QStringLiteral("发送应用操作失败")));
    QByteArray response;
    while (!response.contains('\n') && response.size() <= 65536) {
        if (!socket.waitForReadyRead(1600)) break;
        response += socket.readAll();
    }
    const QJsonDocument result = QJsonDocument::fromJson(response.trimmed());
    if (!result.isObject() || result.object().value(QStringLiteral("id")).toString() != requestId)
        return failure(QStringLiteral("APP_CONTROL_INVALID_REPLY"), mipoTr(QStringLiteral("应用返回了无效的自动化响应")));
    return {{QStringLiteral("ok"), result.object().value(QStringLiteral("ok")).toBool()},
            {QStringLiteral("result"), result.object().value(QStringLiteral("result")).toVariant()},
            {QStringLiteral("error"), result.object().value(QStringLiteral("error")).toVariant()}};
}

QString AppRegistry::pluginTrustTier(const QString &appId) const
{
    const QVariantMap app = appById(appId.trimmed());
    return classifyPluginTrustTier(app);
}

QVariantMap AppRegistry::sidecarApprovalStatus(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty()) return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    const QVariantMap app = appById(trimmed);
    const QString tier = classifyPluginTrustTier(app);
    const bool needsExplicitApproval = tier == QLatin1String("third_party_native_sidecar")
        || tier == QLatin1String("untrusted_unknown");

    const QVariantMap sc = sidecarConfigForApp(trimmed);
    QString binaryPath = sc.value(QStringLiteral("entryPath")).toString().trimmed();
    if (binaryPath.isEmpty()) binaryPath = app.value(QStringLiteral("entryPath")).toString().trimmed();
    const QString appDir = app.value(QStringLiteral("installedPath")).toString().trimmed();

    QString containedPath;
    const bool pathInsideApp = !binaryPath.isEmpty() && !appDir.isEmpty()
        && isPathContainedInDir(appDir, binaryPath, &containedPath);
    const QString sha256 = pathInsideApp ? computeFileSha256(containedPath) : QString();

    if (!needsExplicitApproval) {
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("allowed"), true},
            {QStringLiteral("requiresApproval"), false},
            {QStringLiteral("approved"), true},
            {QStringLiteral("trustTier"), tier},
            {QStringLiteral("binaryPath"), containedPath.isEmpty() ? binaryPath : containedPath},
            {QStringLiteral("binarySha256"), sha256},
        };
    }

    if (!pathInsideApp || sha256.isEmpty()) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("allowed"), false},
            {QStringLiteral("requiresApproval"), true},
            {QStringLiteral("approved"), false},
            {QStringLiteral("trustTier"), tier},
            {QStringLiteral("errorCode"), QStringLiteral("PLUGIN_BINARY_OUTSIDE_SANDBOX")},
            {QStringLiteral("binaryPath"), binaryPath},
            {QStringLiteral("binarySha256"), sha256},
        };
    }

    QSettings settings;
    const QString approvedHash = settings.value(QStringLiteral("security/sidecarApprovals/") + trimmed + QStringLiteral("/sha256")).toString().trimmed();
    const bool approved = !approvedHash.isEmpty() && approvedHash == sha256;
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("allowed"), approved},
        {QStringLiteral("requiresApproval"), true},
        {QStringLiteral("approved"), approved},
        {QStringLiteral("trustTier"), tier},
        {QStringLiteral("binaryPath"), containedPath},
        {QStringLiteral("binarySha256"), sha256},
        {QStringLiteral("approvedSha256"), approvedHash},
    };
}

QVariantMap AppRegistry::approveSidecarBinary(const QString &appId, const QString &expectedSha256)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch()) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    const QVariantMap st = sidecarApprovalStatus(trimmed);
    const QString actualSha = st.value(QStringLiteral("binarySha256")).toString().trimmed();
    if (actualSha.isEmpty()) {
        return failure(QStringLiteral("SIDECAR_BINARY_INVALID"), mipoTr(QStringLiteral("无法校验插件可执行文件摘要或路径超出应用目录边界")));
    }
    const QString expected = expectedSha256.trimmed().toLower();
    if (!expected.isEmpty() && expected != actualSha) {
        return failure(QStringLiteral("SIDECAR_HASH_MISMATCH"), mipoTr(QStringLiteral("插件可执行文件 SHA-256 已变化，请重新确认授权")));
    }
    QSettings settings;
    settings.setValue(QStringLiteral("security/sidecarApprovals/") + trimmed + QStringLiteral("/sha256"), actualSha);
    settings.setValue(QStringLiteral("security/sidecarApprovals/") + trimmed + QStringLiteral("/approvedAt"), QDateTime::currentMSecsSinceEpoch());
    settings.sync();
    emit appsChanged();
    return sidecarApprovalStatus(trimmed);
}

void AppRegistry::revokeSidecarApproval(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty()) return;
    QSettings settings;
    settings.remove(QStringLiteral("security/sidecarApprovals/") + trimmed);
    settings.sync();
    emit appsChanged();
}

bool AppRegistry::isAppDataSubpathSafe(const QString &appId, const QString &relativeOrAbsolutePath) const
{
    const QString baseDir = appDataPath(appId);
    if (baseDir.isEmpty()) return false;
    return isPathContainedInDir(baseDir, relativeOrAbsolutePath);
}
