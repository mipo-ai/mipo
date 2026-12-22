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
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPainter>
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
#include <QTransform>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#include <functional>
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
        makeAiAction(QStringLiteral("feedback.report"), mipoTr(QStringLiteral("提交缺陷或优化反馈")), mipoTr(QStringLiteral("自动附带上下文向 MIPO HUB 反馈问题或建议")), QStringLiteral("write"))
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
        makeAiAction(QStringLiteral("browser.execute_script"), mipoTr(QStringLiteral("在页面上下文执行脚本")), mipoTr(QStringLiteral("运行测试断言或读取页面动态状态脚本")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.detect_gate"), mipoTr(QStringLiteral("检测登录态或验证码门禁")), mipoTr(QStringLiteral("检测页面是否存在登录墙、扫码弹窗或滑块验证以触发人工接管")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.extract_structured"), mipoTr(QStringLiteral("提取结构化页面数据")), mipoTr(QStringLiteral("提取新闻配图、GitHub 元信息、商品报价或自定义选择器结构化数据")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.record_clip"), mipoTr(QStringLiteral("拟人滚动并录制连续视口帧")), mipoTr(QStringLiteral("平滑滚动浏览页面并连续截取多帧高清画面用于视频制作")), QStringLiteral("read")),
        makeAiAction(QStringLiteral("browser.attach_file"), mipoTr(QStringLiteral("安全上传白名单媒体文件")), mipoTr(QStringLiteral("从白名单输出目录分块读取视频或图片并注入目标文件上传控件")), QStringLiteral("write")),
        makeAiAction(QStringLiteral("browser.set_profile_container"), mipoTr(QStringLiteral("绑定账号隔离容器配置")), mipoTr(QStringLiteral("为多账号/跨境多店铺操作绑定逻辑隔离容器与代理标识")), QStringLiteral("write"))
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
        QStringLiteral("browser.get_response_body"),
        QStringLiteral("browser.detect_gate"),
        QStringLiteral("browser.extract_structured"),
        QStringLiteral("browser.record_clip")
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

QJsonObject readJsonStateFile(const QString &path, const QJsonObject &fallback)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) return fallback;
    const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
    return doc.isObject() ? doc.object() : fallback;
}

bool writeJsonStateFile(const QString &path, const QJsonObject &obj)
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) return false;
    f.write(QJsonDocument(obj).toJson(QJsonDocument::Indented));
    return true;
}

QString mindmapNodeToMarkdown(const QJsonObject &node, int depth)
{
    QString out;
    const QString text = node.value(QStringLiteral("text")).toString(QStringLiteral("Untitled"));
    if (depth == 0) {
        out += QStringLiteral("# ") + text + QLatin1Char('\n');
    } else {
        out += QString(depth - 1, QLatin1Char(' ')) + QString(depth - 1, QLatin1Char(' ')) + QStringLiteral("- ") + text + QLatin1Char('\n');
    }
    const QString note = node.value(QStringLiteral("note")).toString().trimmed();
    if (!note.isEmpty()) {
        out += QString(depth * 2, QLatin1Char(' ')) + QStringLiteral("> ") + note + QLatin1Char('\n');
    }
    const QJsonArray children = node.value(QStringLiteral("children")).toArray();
    for (const QJsonValue &child : children) {
        if (child.isObject()) out += mindmapNodeToMarkdown(child.toObject(), depth + 1);
    }
    return out;
}

QJsonObject parseMarkdownToMindmap(const QString &md)
{
    QJsonObject root{
        {QStringLiteral("id"), QStringLiteral("root")},
        {QStringLiteral("text"), QStringLiteral("Mind Map")},
        {QStringLiteral("note"), QString()},
        {QStringLiteral("collapsed"), false},
        {QStringLiteral("children"), QJsonArray{}}
    };
    QList<QJsonObject> nodes;
    QList<int> depths;
    QList<int> parentIdx;
    nodes.append(root);
    depths.append(-1);
    parentIdx.append(-1);

    int seq = 1;
    const QStringList lines = md.split(QLatin1Char('\n'));
    for (const QString &rawLine : lines) {
        const QString trimmed = rawLine.trimmed();
        if (trimmed.isEmpty()) continue;
        if (trimmed.startsWith(QStringLiteral("# ")) && nodes.size() == 1) {
            nodes[0].insert(QStringLiteral("text"), trimmed.mid(2).trimmed());
            continue;
        }
        int indent = 0;
        while (indent < rawLine.size() && rawLine.at(indent) == QLatin1Char(' ')) indent++;
        QString label = trimmed;
        int depth = indent / 2 + 1;
        if (trimmed.startsWith(QStringLiteral("- ")) || trimmed.startsWith(QStringLiteral("* "))) {
            label = trimmed.mid(2).trimmed();
        } else if (trimmed.startsWith(QStringLiteral("## "))) {
            label = trimmed.mid(3).trimmed();
            depth = 1;
        } else if (trimmed.startsWith(QStringLiteral("### "))) {
            label = trimmed.mid(4).trimmed();
            depth = 2;
        }
        int p = 0;
        for (int i = nodes.size() - 1; i >= 0; --i) {
            if (depths[i] < depth) { p = i; break; }
        }
        QJsonObject node{
            {QStringLiteral("id"), QStringLiteral("node_") + QString::number(seq++)},
            {QStringLiteral("text"), label},
            {QStringLiteral("note"), QString()},
            {QStringLiteral("collapsed"), false},
            {QStringLiteral("children"), QJsonArray{}}
        };
        nodes.append(node);
        depths.append(depth);
        parentIdx.append(p);
    }
    for (int i = nodes.size() - 1; i >= 1; --i) {
        const int p = parentIdx[i];
        QJsonArray kids = nodes[p].value(QStringLiteral("children")).toArray();
        kids.prepend(nodes[i]);
        nodes[p].insert(QStringLiteral("children"), kids);
    }
    return nodes[0];
}

bool mutateMindmapTree(QJsonObject &node,
                       const QString &targetId,
                       const std::function<bool(QJsonObject &)> &fn)
{
    if (node.value(QStringLiteral("id")).toString() == targetId) {
        return fn(node);
    }
    QJsonArray kids = node.value(QStringLiteral("children")).toArray();
    for (int i = 0; i < kids.size(); ++i) {
        QJsonObject child = kids[i].toObject();
        if (mutateMindmapTree(child, targetId, fn)) {
            kids[i] = child;
            node.insert(QStringLiteral("children"), kids);
            return true;
        }
    }
    return false;
}

QVariantMap invokeCreativeSubAppHeadless(const QString &appId,
                                         const QString &action,
                                         const QVariantMap &args,
                                         const QString &dataDir)
{
    if (appId == QStringLiteral("mipo.design")) {
        const QString stateFile = QDir(dataDir).filePath(QStringLiteral("mcp-design-state.json"));
        QJsonObject st = readJsonStateFile(stateFile, QJsonObject{
            {QStringLiteral("artboardW"), 960},
            {QStringLiteral("artboardH"), 600},
            {QStringLiteral("artboardBg"), QStringLiteral("#ffffff")},
            {QStringLiteral("showGrid"), true},
            {QStringLiteral("snapGrid"), true},
            {QStringLiteral("selectedId"), QString()},
            {QStringLiteral("nextId"), 100},
            {QStringLiteral("layers"), QJsonArray{}}
        });
        if (action == QStringLiteral("design.get_canvas_state")) {
            QVariantMap res = st.toVariantMap();
            res.insert(QStringLiteral("ok"), true);
            res.insert(QStringLiteral("layerCount"), st.value(QStringLiteral("layers")).toArray().size());
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
        }
        if (action == QStringLiteral("design.create_artboard")) {
            const QString preset = args.value(QStringLiteral("preset")).toString().trimmed().toLower();
            if (preset == QStringLiteral("mobile")) { st.insert(QStringLiteral("artboardW"), 390); st.insert(QStringLiteral("artboardH"), 844); }
            else if (preset == QStringLiteral("tablet")) { st.insert(QStringLiteral("artboardW"), 834); st.insert(QStringLiteral("artboardH"), 1194); }
            else if (preset == QStringLiteral("desktop")) { st.insert(QStringLiteral("artboardW"), 1440); st.insert(QStringLiteral("artboardH"), 900); }
            else if (preset == QStringLiteral("slide")) { st.insert(QStringLiteral("artboardW"), 1280); st.insert(QStringLiteral("artboardH"), 720); }
            if (args.contains(QStringLiteral("width"))) st.insert(QStringLiteral("artboardW"), qBound(120, args.value(QStringLiteral("width")).toInt(), 4096));
            if (args.contains(QStringLiteral("height"))) st.insert(QStringLiteral("artboardH"), qBound(120, args.value(QStringLiteral("height")).toInt(), 4096));
            const QString bg = args.value(QStringLiteral("background"), args.value(QStringLiteral("artboardBg"))).toString().trimmed();
            if (!bg.isEmpty()) st.insert(QStringLiteral("artboardBg"), bg);
            if (args.value(QStringLiteral("clear")).toBool()) {
                st.insert(QStringLiteral("layers"), QJsonArray{});
                st.insert(QStringLiteral("selectedId"), QString());
            }
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true},
                {QStringLiteral("artboardW"), st.value(QStringLiteral("artboardW")).toInt()},
                {QStringLiteral("artboardH"), st.value(QStringLiteral("artboardH")).toInt()},
                {QStringLiteral("artboardBg"), st.value(QStringLiteral("artboardBg")).toString()}
            }}};
        }
        if (action == QStringLiteral("design.add_layer")) {
            const int nextId = st.value(QStringLiteral("nextId")).toInt(100) + 1;
            const QString lid = QStringLiteral("layer_") + QString::number(nextId);
            const QString kind = args.value(QStringLiteral("type"), args.value(QStringLiteral("kind"), QStringLiteral("rect"))).toString();
            QJsonObject layer{
                {QStringLiteral("id"), lid},
                {QStringLiteral("type"), kind},
                {QStringLiteral("name"), args.value(QStringLiteral("name"), kind + QLatin1Char('_') + QString::number(nextId)).toString()},
                {QStringLiteral("x"), args.value(QStringLiteral("x"), 80).toInt()},
                {QStringLiteral("y"), args.value(QStringLiteral("y"), 80).toInt()},
                {QStringLiteral("w"), args.value(QStringLiteral("w"), args.value(QStringLiteral("width"), 200)).toInt()},
                {QStringLiteral("h"), args.value(QStringLiteral("h"), args.value(QStringLiteral("height"), 96)).toInt()},
                {QStringLiteral("radius"), args.value(QStringLiteral("radius"), 10).toInt()},
                {QStringLiteral("fill"), args.value(QStringLiteral("fill"), QStringLiteral("#3D5AF1")).toString()},
                {QStringLiteral("text"), args.value(QStringLiteral("text")).toString()},
                {QStringLiteral("textColor"), args.value(QStringLiteral("textColor"), QStringLiteral("#FFFFFF")).toString()},
                {QStringLiteral("fontSize"), args.value(QStringLiteral("fontSize"), 16).toInt()},
                {QStringLiteral("visible"), true}
            };
            QJsonArray layers = st.value(QStringLiteral("layers")).toArray();
            layers.append(layer);
            st.insert(QStringLiteral("nextId"), nextId);
            st.insert(QStringLiteral("selectedId"), lid);
            st.insert(QStringLiteral("layers"), layers);
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true}, {QStringLiteral("layer"), layer.toVariantMap()}, {QStringLiteral("layerCount"), layers.size()}
            }}};
        }
        if (action == QStringLiteral("design.update_layer")) {
            const QString tid = args.value(QStringLiteral("id"), args.value(QStringLiteral("layerId"), st.value(QStringLiteral("selectedId")).toString())).toString();
            QJsonArray layers = st.value(QStringLiteral("layers")).toArray();
            for (int i = 0; i < layers.size(); ++i) {
                QJsonObject layer = layers[i].toObject();
                if (layer.value(QStringLiteral("id")).toString() != tid) continue;
                for (auto it = args.constBegin(); it != args.constEnd(); ++it) {
                    if (it.key() == QStringLiteral("id") || it.key() == QStringLiteral("layerId")) continue;
                    const QString k = it.key() == QStringLiteral("width") ? QStringLiteral("w")
                        : (it.key() == QStringLiteral("height") ? QStringLiteral("h") : it.key());
                    layer.insert(k, QJsonValue::fromVariant(it.value()));
                }
                layers[i] = layer;
                st.insert(QStringLiteral("layers"), layers);
                st.insert(QStringLiteral("selectedId"), tid);
                writeJsonStateFile(stateFile, st);
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                    {QStringLiteral("ok"), true}, {QStringLiteral("layer"), layer.toVariantMap()}
                }}};
            }
            return failure(QStringLiteral("LAYER_NOT_FOUND"), QStringLiteral("Target design layer not found"));
        }
        if (action == QStringLiteral("design.export_asset")) {
            const QString fmt = args.value(QStringLiteral("format"), QStringLiteral("svg")).toString().trimmed().toLower();
            const QString outPath = args.value(QStringLiteral("path")).toString().trimmed();
            const int aw = st.value(QStringLiteral("artboardW")).toInt(960);
            const int ah = st.value(QStringLiteral("artboardH")).toInt(600);
            const QString bg = st.value(QStringLiteral("artboardBg")).toString(QStringLiteral("#ffffff"));
            const QJsonArray layers = st.value(QStringLiteral("layers")).toArray();
            if (fmt == QStringLiteral("json")) {
                const QByteArray bytes = QJsonDocument(st).toJson(QJsonDocument::Indented);
                if (!outPath.isEmpty()) {
                    QDir().mkpath(QFileInfo(outPath).absolutePath());
                    QFile f(outPath);
                    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) return failure(QStringLiteral("EXPORT_FAILED"), QStringLiteral("Failed to write JSON"));
                    f.write(bytes);
                    return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("format"), QStringLiteral("json")}, {QStringLiteral("path"), outPath}}}};
                }
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("format"), QStringLiteral("json")}, {QStringLiteral("content"), QString::fromUtf8(bytes)}}}};
            }
            if (fmt == QStringLiteral("png")) {
                if (outPath.isEmpty()) return failure(QStringLiteral("INVALID_ARGS"), QStringLiteral("PNG export requires path"));
                QImage img(aw, ah, QImage::Format_ARGB32_Premultiplied);
                img.fill(QColor(bg));
                QPainter painter(&img);
                painter.setRenderHint(QPainter::Antialiasing, true);
                for (const QJsonValue &lv : layers) {
                    const QJsonObject l = lv.toObject();
                    if (!l.value(QStringLiteral("visible")).toBool(true)) continue;
                    const QRectF rect(l.value(QStringLiteral("x")).toDouble(), l.value(QStringLiteral("y")).toDouble(),
                                      l.value(QStringLiteral("w")).toDouble(120), l.value(QStringLiteral("h")).toDouble(48));
                    const QString kind = l.value(QStringLiteral("type")).toString();
                    if (kind != QStringLiteral("text")) {
                        painter.setBrush(QColor(l.value(QStringLiteral("fill")).toString(QStringLiteral("#3D5AF1"))));
                        painter.setPen(Qt::NoPen);
                        if (kind == QStringLiteral("ellipse")) painter.drawEllipse(rect);
                        else painter.drawRoundedRect(rect, l.value(QStringLiteral("radius")).toDouble(8), l.value(QStringLiteral("radius")).toDouble(8));
                    }
                    const QString txt = l.value(QStringLiteral("text")).toString();
                    if (!txt.isEmpty()) {
                        painter.setPen(QColor(l.value(QStringLiteral("textColor")).toString(QStringLiteral("#FFFFFF"))));
                        QFont font;
                        font.setPixelSize(qBound(8, l.value(QStringLiteral("fontSize")).toInt(16), 96));
                        painter.setFont(font);
                        painter.drawText(rect, Qt::AlignCenter, txt);
                    }
                }
                painter.end();
                QDir().mkpath(QFileInfo(outPath).absolutePath());
                const bool ok = img.save(outPath, "PNG");
                if (!ok) return failure(QStringLiteral("EXPORT_FAILED"), QStringLiteral("Failed to write PNG"));
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("format"), QStringLiteral("png")}, {QStringLiteral("path"), outPath}}}};
            }
            QString svg = QStringLiteral("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"%1\" height=\"%2\" viewBox=\"0 0 %1 %2\"><rect width=\"100%\" height=\"100%\" fill=\"%3\"/>")
                .arg(aw).arg(ah).arg(bg.toHtmlEscaped());
            for (const QJsonValue &lv : layers) {
                const QJsonObject l = lv.toObject();
                if (!l.value(QStringLiteral("visible")).toBool(true)) continue;
                const int x = l.value(QStringLiteral("x")).toInt();
                const int y = l.value(QStringLiteral("y")).toInt();
                const int w = l.value(QStringLiteral("w")).toInt(120);
                const int h = l.value(QStringLiteral("h")).toInt(48);
                const int r = l.value(QStringLiteral("radius")).toInt(8);
                const QString fill = l.value(QStringLiteral("fill")).toString(QStringLiteral("#3D5AF1")).toHtmlEscaped();
                if (l.value(QStringLiteral("type")).toString() != QStringLiteral("text")) {
                    svg += QStringLiteral("<rect x=\"%1\" y=\"%2\" width=\"%3\" height=\"%4\" rx=\"%5\" fill=\"%6\"/>")
                        .arg(x).arg(y).arg(w).arg(h).arg(r).arg(fill);
                }
                const QString txt = l.value(QStringLiteral("text")).toString();
                if (!txt.isEmpty()) {
                    svg += QStringLiteral("<text x=\"%1\" y=\"%2\" fill=\"%3\" font-size=\"%4\">%5</text>")
                        .arg(x + 12).arg(y + h / 2 + 5)
                        .arg(l.value(QStringLiteral("textColor")).toString(QStringLiteral("#FFFFFF")).toHtmlEscaped())
                        .arg(l.value(QStringLiteral("fontSize")).toInt(16))
                        .arg(txt.toHtmlEscaped());
                }
            }
            svg += QStringLiteral("</svg>");
            if (!outPath.isEmpty()) {
                QDir().mkpath(QFileInfo(outPath).absolutePath());
                QFile f(outPath);
                if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) return failure(QStringLiteral("EXPORT_FAILED"), QStringLiteral("Failed to write SVG"));
                f.write(svg.toUtf8());
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("format"), QStringLiteral("svg")}, {QStringLiteral("path"), outPath}}}};
            }
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("format"), QStringLiteral("svg")}, {QStringLiteral("content"), svg}}}};
        }
        return failure(QStringLiteral("ACTION_NOT_FOUND"), QStringLiteral("Unknown mipo.design action"));
    }

    if (appId == QStringLiteral("mipo.mindmap")) {
        const QString stateFile = QDir(dataDir).filePath(QStringLiteral("mcp-mindmap-state.json"));
        QJsonObject defaultTree{
            {QStringLiteral("id"), QStringLiteral("root")},
            {QStringLiteral("text"), QStringLiteral("MIPO Mind Map")},
            {QStringLiteral("note"), QString()},
            {QStringLiteral("collapsed"), false},
            {QStringLiteral("children"), QJsonArray{}}
        };
        QJsonObject st = readJsonStateFile(stateFile, QJsonObject{
            {QStringLiteral("layoutMode"), QStringLiteral("mindmap")},
            {QStringLiteral("themeKey"), QStringLiteral("amber")},
            {QStringLiteral("selectedNodeId"), QStringLiteral("root")},
            {QStringLiteral("nextNodeNum"), 50},
            {QStringLiteral("tree"), defaultTree}
        });
        QJsonObject tree = st.value(QStringLiteral("tree")).toObject(defaultTree);
        if (action == QStringLiteral("mindmap.get_outline")) {
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true},
                {QStringLiteral("layoutMode"), st.value(QStringLiteral("layoutMode")).toString()},
                {QStringLiteral("themeKey"), st.value(QStringLiteral("themeKey")).toString()},
                {QStringLiteral("selectedNodeId"), st.value(QStringLiteral("selectedNodeId")).toString()},
                {QStringLiteral("tree"), tree.toVariantMap()},
                {QStringLiteral("markdown"), mindmapNodeToMarkdown(tree, 0)}
            }}};
        }
        if (action == QStringLiteral("mindmap.add_node")) {
            const QString parentId = args.value(QStringLiteral("parentId"), st.value(QStringLiteral("selectedNodeId")).toString(QStringLiteral("root"))).toString();
            const int nextNum = st.value(QStringLiteral("nextNodeNum")).toInt(50) + 1;
            const QString nid = QStringLiteral("node_") + QString::number(nextNum);
            QJsonObject newNode{
                {QStringLiteral("id"), nid},
                {QStringLiteral("text"), args.value(QStringLiteral("text"), args.value(QStringLiteral("title"), QStringLiteral("Node ") + QString::number(nextNum))).toString()},
                {QStringLiteral("tag"), args.value(QStringLiteral("tag")).toString()},
                {QStringLiteral("note"), args.value(QStringLiteral("note")).toString()},
                {QStringLiteral("collapsed"), false},
                {QStringLiteral("children"), QJsonArray{}}
            };
            const bool inserted = mutateMindmapTree(tree, parentId, [&](QJsonObject &parent) {
                QJsonArray kids = parent.value(QStringLiteral("children")).toArray();
                kids.append(newNode);
                parent.insert(QStringLiteral("children"), kids);
                return true;
            });
            if (!inserted) return failure(QStringLiteral("NODE_NOT_FOUND"), QStringLiteral("Parent node not found"));
            st.insert(QStringLiteral("nextNodeNum"), nextNum);
            st.insert(QStringLiteral("selectedNodeId"), nid);
            st.insert(QStringLiteral("tree"), tree);
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true}, {QStringLiteral("node"), newNode.toVariantMap()}, {QStringLiteral("markdown"), mindmapNodeToMarkdown(tree, 0)}
            }}};
        }
        if (action == QStringLiteral("mindmap.update_node")) {
            const QString nid = args.value(QStringLiteral("nodeId"), args.value(QStringLiteral("id"), st.value(QStringLiteral("selectedNodeId")).toString(QStringLiteral("root")))).toString();
            QJsonObject updatedNode;
            const bool found = mutateMindmapTree(tree, nid, [&](QJsonObject &target) {
                if (args.contains(QStringLiteral("text")) || args.contains(QStringLiteral("title")))
                    target.insert(QStringLiteral("text"), args.value(QStringLiteral("text"), args.value(QStringLiteral("title"))).toString());
                if (args.contains(QStringLiteral("note"))) target.insert(QStringLiteral("note"), args.value(QStringLiteral("note")).toString());
                if (args.contains(QStringLiteral("tag"))) target.insert(QStringLiteral("tag"), args.value(QStringLiteral("tag")).toString());
                if (args.contains(QStringLiteral("collapsed"))) target.insert(QStringLiteral("collapsed"), args.value(QStringLiteral("collapsed")).toBool());
                updatedNode = target;
                return true;
            });
            if (!found) return failure(QStringLiteral("NODE_NOT_FOUND"), QStringLiteral("Mindmap node not found"));
            st.insert(QStringLiteral("tree"), tree);
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true}, {QStringLiteral("node"), updatedNode.toVariantMap()}, {QStringLiteral("markdown"), mindmapNodeToMarkdown(tree, 0)}
            }}};
        }
        if (action == QStringLiteral("mindmap.set_layout_theme")) {
            const QString lm = args.value(QStringLiteral("layoutMode"), args.value(QStringLiteral("layout"))).toString().trimmed().toLower();
            const QString tk = args.value(QStringLiteral("themeKey"), args.value(QStringLiteral("theme"))).toString().trimmed().toLower();
            if (lm == QStringLiteral("mindmap") || lm == QStringLiteral("logic") || lm == QStringLiteral("org") || lm == QStringLiteral("timeline"))
                st.insert(QStringLiteral("layoutMode"), lm);
            if (tk == QStringLiteral("amber") || tk == QStringLiteral("ocean") || tk == QStringLiteral("forest") || tk == QStringLiteral("violet"))
                st.insert(QStringLiteral("themeKey"), tk);
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true},
                {QStringLiteral("layoutMode"), st.value(QStringLiteral("layoutMode")).toString()},
                {QStringLiteral("themeKey"), st.value(QStringLiteral("themeKey")).toString()}
            }}};
        }
        if (action == QStringLiteral("mindmap.import_export_markdown")) {
            const QString mdIn = args.value(QStringLiteral("markdown")).toString();
            if (!mdIn.trimmed().isEmpty()) {
                tree = parseMarkdownToMindmap(mdIn);
                st.insert(QStringLiteral("tree"), tree);
                st.insert(QStringLiteral("selectedNodeId"), QStringLiteral("root"));
                writeJsonStateFile(stateFile, st);
            }
            const QString mdOut = mindmapNodeToMarkdown(tree, 0);
            const QString outPath = args.value(QStringLiteral("path")).toString().trimmed();
            if (!outPath.isEmpty()) {
                QDir().mkpath(QFileInfo(outPath).absolutePath());
                QFile f(outPath);
                if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) return failure(QStringLiteral("EXPORT_FAILED"), QStringLiteral("Failed to export markdown"));
                f.write(mdOut.toUtf8());
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("path"), outPath}, {QStringLiteral("markdown"), mdOut}}}};
            }
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("markdown"), mdOut}}}};
        }
        return failure(QStringLiteral("ACTION_NOT_FOUND"), QStringLiteral("Unknown mipo.mindmap action"));
    }

    if (appId == QStringLiteral("mipo.photo")) {
        const QString stateFile = QDir(dataDir).filePath(QStringLiteral("mcp-photo-state.json"));
        QJsonObject st = readJsonStateFile(stateFile, QJsonObject{
            {QStringLiteral("imagePath"), QString()},
            {QStringLiteral("width"), 0},
            {QStringLiteral("height"), 0},
            {QStringLiteral("cropX"), 0.0},
            {QStringLiteral("cropY"), 0.0},
            {QStringLiteral("cropW"), 1.0},
            {QStringLiteral("cropH"), 1.0},
            {QStringLiteral("rotSteps"), 0},
            {QStringLiteral("flipH"), false},
            {QStringLiteral("flipV"), false},
            {QStringLiteral("brightness"), 0},
            {QStringLiteral("contrast"), 0},
            {QStringLiteral("filter"), QStringLiteral("none")},
            {QStringLiteral("watermarkText"), QString()},
            {QStringLiteral("watermarkEnabled"), false}
        });
        if (action == QStringLiteral("photo.get_image_info")) {
            QVariantMap res = st.toVariantMap();
            res.insert(QStringLiteral("ok"), true);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
        }
        if (action == QStringLiteral("photo.open_image")) {
            const QString p = args.value(QStringLiteral("path"), args.value(QStringLiteral("file"))).toString().trimmed();
            QImage img(p);
            if (img.isNull()) return failure(QStringLiteral("IMAGE_LOAD_FAILED"), QStringLiteral("Failed to load image file"));
            st.insert(QStringLiteral("imagePath"), QFileInfo(p).canonicalFilePath());
            st.insert(QStringLiteral("width"), img.width());
            st.insert(QStringLiteral("height"), img.height());
            st.insert(QStringLiteral("cropX"), 0.0); st.insert(QStringLiteral("cropY"), 0.0);
            st.insert(QStringLiteral("cropW"), 1.0); st.insert(QStringLiteral("cropH"), 1.0);
            st.insert(QStringLiteral("rotSteps"), 0); st.insert(QStringLiteral("flipH"), false); st.insert(QStringLiteral("flipV"), false);
            writeJsonStateFile(stateFile, st);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true}, {QStringLiteral("imagePath"), st.value(QStringLiteral("imagePath")).toString()},
                {QStringLiteral("width"), img.width()}, {QStringLiteral("height"), img.height()}
            }}};
        }
        if (action == QStringLiteral("photo.crop_transform")) {
            if (args.contains(QStringLiteral("cropX"))) st.insert(QStringLiteral("cropX"), qBound(0.0, args.value(QStringLiteral("cropX")).toDouble(), 0.95));
            if (args.contains(QStringLiteral("cropY"))) st.insert(QStringLiteral("cropY"), qBound(0.0, args.value(QStringLiteral("cropY")).toDouble(), 0.95));
            if (args.contains(QStringLiteral("cropW"))) st.insert(QStringLiteral("cropW"), qBound(0.05, args.value(QStringLiteral("cropW")).toDouble(), 1.0));
            if (args.contains(QStringLiteral("cropH"))) st.insert(QStringLiteral("cropH"), qBound(0.05, args.value(QStringLiteral("cropH")).toDouble(), 1.0));
            if (args.contains(QStringLiteral("rotSteps"))) st.insert(QStringLiteral("rotSteps"), ((args.value(QStringLiteral("rotSteps")).toInt() % 4) + 4) % 4);
            else if (args.contains(QStringLiteral("rotate"))) st.insert(QStringLiteral("rotSteps"), ((st.value(QStringLiteral("rotSteps")).toInt() + args.value(QStringLiteral("rotate")).toInt() / 90) % 4 + 4) % 4);
            if (args.contains(QStringLiteral("flipH"))) st.insert(QStringLiteral("flipH"), args.value(QStringLiteral("flipH")).toBool());
            if (args.contains(QStringLiteral("flipV"))) st.insert(QStringLiteral("flipV"), args.value(QStringLiteral("flipV")).toBool());
            writeJsonStateFile(stateFile, st);
            QVariantMap res = st.toVariantMap();
            res.insert(QStringLiteral("ok"), true);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
        }
        if (action == QStringLiteral("photo.adjust_tone_filter")) {
            if (args.contains(QStringLiteral("brightness"))) st.insert(QStringLiteral("brightness"), qBound(-100, args.value(QStringLiteral("brightness")).toInt(), 100));
            if (args.contains(QStringLiteral("contrast"))) st.insert(QStringLiteral("contrast"), qBound(-100, args.value(QStringLiteral("contrast")).toInt(), 100));
            if (args.contains(QStringLiteral("filter")) || args.contains(QStringLiteral("filterPreset")))
                st.insert(QStringLiteral("filter"), args.value(QStringLiteral("filter"), args.value(QStringLiteral("filterPreset"))).toString());
            writeJsonStateFile(stateFile, st);
            QVariantMap res = st.toVariantMap();
            res.insert(QStringLiteral("ok"), true);
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
        }
        if (action == QStringLiteral("photo.add_overlay_export")) {
            if (args.contains(QStringLiteral("watermarkText"))) {
                const QString wt = args.value(QStringLiteral("watermarkText")).toString();
                st.insert(QStringLiteral("watermarkText"), wt);
                st.insert(QStringLiteral("watermarkEnabled"), !wt.isEmpty());
            }
            writeJsonStateFile(stateFile, st);
            const QString outPath = args.value(QStringLiteral("path")).toString().trimmed();
            if (outPath.isEmpty()) {
                QVariantMap res = st.toVariantMap();
                res.insert(QStringLiteral("ok"), true);
                return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), res}};
            }
            const QString srcPath = args.value(QStringLiteral("sourcePath"), st.value(QStringLiteral("imagePath")).toString()).toString();
            QImage img(srcPath);
            if (img.isNull()) {
                img = QImage(640, 360, QImage::Format_ARGB32_Premultiplied);
                img.fill(QColor(QStringLiteral("#1E293B")));
            } else {
                img = img.convertToFormat(QImage::Format_ARGB32_Premultiplied);
            }
            const int cx = int(img.width() * st.value(QStringLiteral("cropX")).toDouble(0.0));
            const int cy = int(img.height() * st.value(QStringLiteral("cropY")).toDouble(0.0));
            const int cw = qMax(1, int(img.width() * st.value(QStringLiteral("cropW")).toDouble(1.0)));
            const int ch = qMax(1, int(img.height() * st.value(QStringLiteral("cropH")).toDouble(1.0)));
            img = img.copy(cx, cy, qMin(cw, img.width() - cx), qMin(ch, img.height() - cy));
            const int rot = st.value(QStringLiteral("rotSteps")).toInt(0);
            if (rot > 0) img = img.transformed(QTransform().rotate(rot * 90));
            if (st.value(QStringLiteral("flipH")).toBool() || st.value(QStringLiteral("flipV")).toBool()) {
                img = img.mirrored(st.value(QStringLiteral("flipH")).toBool(),
                                   st.value(QStringLiteral("flipV")).toBool());
            }
            const QString flt = st.value(QStringLiteral("filter")).toString().toLower();
            if (flt == QStringLiteral("grayscale") || flt == QStringLiteral("noir")) {
                img = img.convertToFormat(QImage::Format_Grayscale8).convertToFormat(QImage::Format_ARGB32_Premultiplied);
            }
            if (st.value(QStringLiteral("watermarkEnabled")).toBool() && !st.value(QStringLiteral("watermarkText")).toString().isEmpty()) {
                QPainter p(&img);
                p.setPen(QColor(255, 255, 255, 220));
                QFont f;
                f.setPixelSize(qBound(14, img.height() / 16, 48));
                f.setBold(true);
                p.setFont(f);
                p.drawText(QRect(16, img.height() - f.pixelSize() - 20, img.width() - 32, f.pixelSize() + 12),
                           Qt::AlignLeft | Qt::AlignVCenter,
                           st.value(QStringLiteral("watermarkText")).toString());
                p.end();
            }
            QDir().mkpath(QFileInfo(outPath).absolutePath());
            if (!img.save(outPath)) return failure(QStringLiteral("EXPORT_FAILED"), QStringLiteral("Failed to save exported image"));
            return {{QStringLiteral("ok"), true}, {QStringLiteral("result"), QVariantMap{
                {QStringLiteral("ok"), true}, {QStringLiteral("path"), outPath}, {QStringLiteral("width"), img.width()}, {QStringLiteral("height"), img.height()}
            }}};
        }
        return failure(QStringLiteral("ACTION_NOT_FOUND"), QStringLiteral("Unknown mipo.photo action"));
    }
    return {};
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
    QStringList appIdStrings;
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
        appIdStrings.append(appId);
    }
    if (appIds.isEmpty()) return {};

    const QVariantMap appIdSchema{{QStringLiteral("type"), QStringLiteral("string")},
                                  {QStringLiteral("enum"), appIds}};
    const QVariantMap actionSchema{{QStringLiteral("type"), QStringLiteral("string")},
                                   {QStringLiteral("minLength"), 1},
                                   {QStringLiteral("maxLength"), 64}};
    const QVariantMap argumentsSchema{{QStringLiteral("type"), QStringLiteral("object")},
                                      {QStringLiteral("additionalProperties"), true}};
    const QVariantMap invokeSchema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), QVariantMap{
            {QStringLiteral("app_id"), appIdSchema},
            {QStringLiteral("action"), actionSchema},
            {QStringLiteral("arguments"), argumentsSchema}}},
        {QStringLiteral("required"), QStringList{QStringLiteral("app_id"), QStringLiteral("action")}},
        {QStringLiteral("additionalProperties"), false}};
    const QVariantMap capSchema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), QVariantMap{
            {QStringLiteral("app_id"), appIdSchema}}},
        {QStringLiteral("additionalProperties"), false}};
    const QVariantMap metadata{{QStringLiteral("mipo/scope"), QStringLiteral("apps")}};
    return {
        QVariantMap{
            {QStringLiteral("name"), QStringLiteral("apps.invoke")},
            {QStringLiteral("description"),
             QStringLiteral("Invoke user-requested MIPO sub-app action. Call apps.capabilities(app_id) to inspect action names/params. Apps: ")
                 + appIdStrings.join(QStringLiteral(", "))},
            {QStringLiteral("inputSchema"), invokeSchema},
            {QStringLiteral("_meta"), metadata}},
        QVariantMap{
            {QStringLiteral("name"), QStringLiteral("apps.capabilities")},
            {QStringLiteral("description"),
             QStringLiteral("List allowed actions and parameter schemas for an installed MIPO sub-app (on-demand).")},
            {QStringLiteral("inputSchema"), capSchema},
            {QStringLiteral("_meta"), metadata}}
    };
}

QVariantList AppRegistry::browserMcpTools() const
{
    QString browserDir;
    if (!locateInstalledApp(QStringLiteral("mipo.chromium"), &browserDir)) return {};
    if (!isAppEnabled(QStringLiteral("mipo.chromium")) || !isAppEnabled(kBuiltInBrowserId)) return {};
    if (appAiPermission(QStringLiteral("mipo.chromium")) == QStringLiteral("deny")) return {};
    const QString perm = appAiPermission(kBuiltInBrowserId);
    if (perm == QStringLiteral("deny")) return {};

    const QVariantMap tabId{strProp(QStringLiteral("Tab ID"))};
    const QVariantMap refProp{strProp(QStringLiteral("Snapshot ref"))};
    const QVariantMap selProp{strProp(QStringLiteral("CSS selector"))};

    const QVariantList allTools{
        makeBrowserTool(QStringLiteral("browser.list_tabs"),
                        QStringLiteral("List open browser tabs."),
                        {{QStringLiteral("window_id"), strProp(QStringLiteral("Window ID"))}}),
        makeBrowserTool(QStringLiteral("browser.get_active_tab"),
                        QStringLiteral("Get active tab metadata."),
                        {{QStringLiteral("window_id"), strProp(QStringLiteral("Window ID"))}}),
        makeBrowserTool(QStringLiteral("browser.open_tab"),
                        QStringLiteral("Open browser tab (reuses existing AI tab on same URL by default)."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("Target URL"))},
                         {QStringLiteral("window_id"), strProp(QStringLiteral("Window ID"))},
                         {QStringLiteral("active"), boolProp(QStringLiteral("Focus tab"))},
                         {QStringLiteral("reuse_existing"), boolProp(QStringLiteral("Reuse existing tab on exact URL (default true)"))}}),
        makeBrowserTool(QStringLiteral("browser.open_private_window"),
                        QStringLiteral("Open isolated private tab window."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("Initial URL"))}}),
        makeBrowserTool(QStringLiteral("browser.navigate"),
                        QStringLiteral("Navigate tab to URL."),
                        {{QStringLiteral("url"), strProp(QStringLiteral("Target URL"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("url")}),
        makeBrowserTool(QStringLiteral("browser.activate_tab"),
                        QStringLiteral("Focus browser tab."),
                        {{QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("tab_id")}),
        makeBrowserTool(QStringLiteral("browser.close_tab"),
                        QStringLiteral("Close browser tab."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.reload_tab"),
                        QStringLiteral("Reload browser tab."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.go_back"),
                        QStringLiteral("Navigate back."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.go_forward"),
                        QStringLiteral("Navigate forward."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.get_page_snapshot"),
                        QStringLiteral("Get compact interactive DOM refs and text preview (returns unchanged summary when DOM hasn't changed unless force:true)."),
                        {{QStringLiteral("tab_id"), tabId},
                         {QStringLiteral("max_elements"), intProp(QStringLiteral("Max elements (default 60)"))},
                         {QStringLiteral("max_text_chars"), intProp(QStringLiteral("Max text preview chars (default 1500, 0 disables text)"))},
                         {QStringLiteral("include_rect"), boolProp(QStringLiteral("Include x/y/w/h bounding rects (default false)"))},
                         {QStringLiteral("force"), boolProp(QStringLiteral("Bypass unchanged-page deduplication (default false)"))}}),
        makeBrowserTool(QStringLiteral("browser.read_page"),
                        QStringLiteral("Read visible page or selector-scoped text cleanly."),
                        {{QStringLiteral("tab_id"), tabId},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("max_chars"), intProp(QStringLiteral("Max chars (default 4000)"))}}),
        makeBrowserTool(QStringLiteral("browser.find_elements"),
                        QStringLiteral("Find elements by text or CSS selector."),
                        {{QStringLiteral("query"), strProp(QStringLiteral("Text filter"))},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.element_click"),
                        QStringLiteral("Click element by ref, selector, or x/y."),
                        {{QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("x"), numProp(QStringLiteral("X"))},
                         {QStringLiteral("y"), numProp(QStringLiteral("Y"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.element_fill"),
                        QStringLiteral("Fill input/textarea value."),
                        {{QStringLiteral("value"), strProp(QStringLiteral("Input value"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("value")}),
        makeBrowserTool(QStringLiteral("browser.type"),
                        QStringLiteral("Type text and optionally submit."),
                        {{QStringLiteral("text"), strProp(QStringLiteral("Text"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("submit"), boolProp(QStringLiteral("Press Enter"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("text")}),
        makeBrowserTool(QStringLiteral("browser.element_select"),
                        QStringLiteral("Select dropdown option."),
                        {{QStringLiteral("value"), strProp(QStringLiteral("Value"))},
                         {QStringLiteral("label"), strProp(QStringLiteral("Label"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.press_key"),
                        QStringLiteral("Send keyboard key event."),
                        {{QStringLiteral("key"), strProp(QStringLiteral("Key name"))},
                         {QStringLiteral("modifiers"), QVariantMap{{QStringLiteral("type"), QStringLiteral("array")},
                                                                  {QStringLiteral("items"), strProp(QStringLiteral("Modifier"))}}},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("key")}),
        makeBrowserTool(QStringLiteral("browser.scroll"),
                        QStringLiteral("Scroll page or element."),
                        {{QStringLiteral("direction"), strProp(QStringLiteral("up|down|left|right|top|bottom"))},
                         {QStringLiteral("amount"), numProp(QStringLiteral("Pixels"))},
                         {QStringLiteral("x"), numProp(QStringLiteral("X"))},
                         {QStringLiteral("y"), numProp(QStringLiteral("Y"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.wait_for"),
                        QStringLiteral("Wait for selector or text."),
                        {{QStringLiteral("selector"), selProp},
                         {QStringLiteral("text"), strProp(QStringLiteral("Text"))},
                         {QStringLiteral("timeout_ms"), intProp(QStringLiteral("Timeout ms"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.execute_script"),
                        QStringLiteral("Run JS in page context."),
                        {{QStringLiteral("script"), strProp(QStringLiteral("JS body"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("script")}),
        makeBrowserTool(QStringLiteral("browser.capture_screenshot"),
                        QStringLiteral("Capture viewport PNG screenshot."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.read_console"),
                        QStringLiteral("Read console/page error logs."),
                        {{QStringLiteral("level"), strProp(QStringLiteral("Level filter"))},
                         {QStringLiteral("limit"), intProp(QStringLiteral("Max entries"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.read_network"),
                        QStringLiteral("Read captured XHR/fetch requests."),
                        {{QStringLiteral("url_filter"), strProp(QStringLiteral("URL filter"))},
                         {QStringLiteral("limit"), intProp(QStringLiteral("Max entries"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.get_response_body"),
                        QStringLiteral("Read captured response body."),
                        {{QStringLiteral("request_id"), strProp(QStringLiteral("Request ID"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("request_id")}),
        makeBrowserTool(QStringLiteral("browser.detect_gate"),
                        QStringLiteral("Detect login wall, QR modal, SMS or CAPTCHA gate."),
                        {{QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.extract_structured"),
                        QStringLiteral("Extract structured metadata, images, links, or selector fields."),
                        {{QStringLiteral("selectors"), QVariantMap{{QStringLiteral("type"), QStringLiteral("object")}}},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.record_clip"),
                        QStringLiteral("Human-like smooth scroll and multi-frame viewport capture."),
                        {{QStringLiteral("steps"), intProp(QStringLiteral("Scroll steps (2-12)"))},
                         {QStringLiteral("scroll_px"), intProp(QStringLiteral("Pixels per step"))},
                         {QStringLiteral("interval_ms"), intProp(QStringLiteral("Delay per step ms"))},
                         {QStringLiteral("tab_id"), tabId}}),
        makeBrowserTool(QStringLiteral("browser.attach_file"),
                        QStringLiteral("Attach approved local media file(s) to a file input element."),
                        {{QStringLiteral("file_path"), strProp(QStringLiteral("Approved local media file path"))},
                         {QStringLiteral("ref"), refProp},
                         {QStringLiteral("selector"), selProp},
                         {QStringLiteral("append"), boolProp(QStringLiteral("Append to existing files"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("file_path")}),
        makeBrowserTool(QStringLiteral("browser.set_profile_container"),
                        QStringLiteral("Bind active account/store container metadata and proxy profile."),
                        {{QStringLiteral("container_id"), strProp(QStringLiteral("Account/Store container ID"))},
                         {QStringLiteral("platform"), strProp(QStringLiteral("Platform name"))},
                         {QStringLiteral("proxy_profile"), strProp(QStringLiteral("Optional mipo.devproxy profile"))},
                         {QStringLiteral("tab_id"), tabId}},
                        {QStringLiteral("container_id")})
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

    QVariantList allowedShortActions;
    for (const QVariant &item : allTools) {
        const QString name = item.toMap().value(QStringLiteral("name")).toString();
        if (!browserToolSupportedByManifest(name)) continue;
        if (perm == QStringLiteral("read_only") && !isBrowserReadOnlyTool(name)) continue;
        const QString shortName = name.startsWith(QStringLiteral("browser.")) ? name.mid(8) : name;
        if (!shortName.isEmpty() && !allowedShortActions.contains(shortName)) {
            allowedShortActions.append(shortName);
        }
    }
    if (allowedShortActions.isEmpty()) return {};

    const QVariantMap actionInputSchema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), QVariantMap{
            {QStringLiteral("action"), QVariantMap{
                {QStringLiteral("type"), QStringLiteral("string")},
                {QStringLiteral("enum"), allowedShortActions}}},
            {QStringLiteral("args"), QVariantMap{
                {QStringLiteral("type"), QStringLiteral("object")},
                {QStringLiteral("additionalProperties"), true}}}}},
        {QStringLiteral("required"), QStringList{QStringLiteral("action")}},
        {QStringLiteral("additionalProperties"), false}};
    return {QVariantMap{
        {QStringLiteral("name"), QStringLiteral("browser.action")},
        {QStringLiteral("description"),
         QStringLiteral("Control MIPO Browser (user-requested only; reuse 1 tab; prefer find_elements/read_page/execute_script). Pass action + args.")},
        {QStringLiteral("inputSchema"), actionInputSchema},
        {QStringLiteral("_meta"), QVariantMap{{QStringLiteral("mipo/scope"), QStringLiteral("browser")}}}}};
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
    const QVariantMap access = checkSubAppAccess(appId);
    if (!access.value(QStringLiteral("allowed"), true).toBool())
        return failure(
            access.value(QStringLiteral("reasonCode"), QStringLiteral("APP_NOT_AUTHORIZED")).toString(),
            access.value(QStringLiteral("message"), mipoTr(QStringLiteral("当前账号尚未获得这个应用的使用权限"))).toString());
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
        timer.start(30000);
        emit qmlAppActionRequested(reqId, qmlTargetAppId, effectiveAction, effectiveArgs);
        if (!resolved) loop.exec();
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

    // Priority 2.5: Built-in headless engine fallback for pure-QML/Web creative apps (mipo.design, mipo.mindmap, mipo.photo)
    if (appId == QStringLiteral("mipo.design")
        || appId == QStringLiteral("mipo.mindmap")
        || appId == QStringLiteral("mipo.photo")) {
        const QString dataDir = QDir(appDataPath(appId)).absolutePath();
        const QVariantMap headless = invokeCreativeSubAppHeadless(appId, effectiveAction, effectiveArgs, dataDir);
        if (!headless.isEmpty()) return headless;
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
