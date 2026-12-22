#include "appregistry.h"
#include "openidewindowmanager.h"
#include "sidecarmanager.h"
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
#include <QMutex>
#include <QMutexLocker>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkProxyFactory>
#include <QNetworkProxyQuery>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRegularExpression>
#include <QSaveFile>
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

namespace AppRegistryInternal {

QVariantMap makeAiAction(const QString &id,
                         const QString &title,
                         const QString &description,
                         const QString &access)
{
    return {
        {QStringLiteral("id"), id},
        {QStringLiteral("title"), title},
        {QStringLiteral("description"), description},
        {QStringLiteral("access"), access}
    };
}

QVariantMap makeAiActionWithSchema(const QString &id,
                                   const QString &title,
                                   const QString &description,
                                   const QString &access,
                                   const QVariantMap &inputSchema)
{
    QVariantMap out = makeAiAction(id, title, description, access);
    if (!inputSchema.isEmpty()) {
        out.insert(QStringLiteral("input_schema"), inputSchema);
    }
    return out;
}

QVariantMap jsonSchemaObj(const QVariantMap &properties,
                          const QStringList &required = {},
                          bool additionalProperties = false)
{
    QVariantMap schema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), properties},
        {QStringLiteral("additionalProperties"), additionalProperties}
    };
    if (!required.isEmpty()) {
        schema.insert(QStringLiteral("required"), required);
    }
    return schema;
}

QVariantMap schemaProp(const QString &type, const QString &description = QString())
{
    QVariantMap p{{QStringLiteral("type"), type}};
    if (!description.isEmpty()) p.insert(QStringLiteral("description"), description);
    return p;
}

QVariantMap schemaEnumProp(const QStringList &values, const QString &description = QString())
{
    QVariantMap p{{QStringLiteral("type"), QStringLiteral("string")}, {QStringLiteral("enum"), values}};
    if (!description.isEmpty()) p.insert(QStringLiteral("description"), description);
    return p;
}

QString normalizeActionAccess(const QVariantMap &action)
{
    const QString access = action.value(QStringLiteral("access")).toString().trimmed().toLower();
    if (access == QStringLiteral("read")) return QStringLiteral("read");
    return QStringLiteral("write");
}

QVariantMap builtinAutomationForApp(const QString &appId)
{
    QVariantList actions;
    if (appId == QStringLiteral("mipo.design")) {
        actions = {
            makeAiAction(QStringLiteral("design.get_canvas_state"), mipoTr(QStringLiteral("读取画布与图层状态")), mipoTr(QStringLiteral("获取当前画板尺寸、图层树、选中图元属性及网格吸附配置")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("design.create_artboard"), mipoTr(QStringLiteral("创建或切换画板预设")), mipoTr(QStringLiteral("新建或调整移动端、桌面端或自定义尺寸设计画板")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("design.add_layer"), mipoTr(QStringLiteral("添加矢量界面图层")), mipoTr(QStringLiteral("向当前画板插入矩形、卡片、椭圆、按钮或文本图层")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("design.update_layer"), mipoTr(QStringLiteral("修改图层样式与布局")), mipoTr(QStringLiteral("调整选中图层的坐标、尺寸、填充色、圆角、字号或文案内容")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("design.export_asset"), mipoTr(QStringLiteral("导出 PNG / SVG / JSON 设计稿")), mipoTr(QStringLiteral("将当前画板导出为光栅图像、矢量 SVG 或设计工程 JSON")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.mindmap")) {
        actions = {
            makeAiAction(QStringLiteral("mindmap.get_outline"), mipoTr(QStringLiteral("读取思维导图节点树")), mipoTr(QStringLiteral("获取完整分支大纲、选中节点文本、备注及当前布局主题")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("mindmap.add_node"), mipoTr(QStringLiteral("新增分支与子节点")), mipoTr(QStringLiteral("在指定父节点下插入子节点或同级分支主题")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("mindmap.update_node"), mipoTr(QStringLiteral("编辑节点文本与备注")), mipoTr(QStringLiteral("修改节点标题、展开折叠状态或补充详细节点备注")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("mindmap.set_layout_theme"), mipoTr(QStringLiteral("切换布局结构与配色主题")), mipoTr(QStringLiteral("切换发散图、逻辑图、组织图或时间轴布局并设置主题配色")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("mindmap.import_export_markdown"), mipoTr(QStringLiteral("Markdown 互转与导出 PNG")), mipoTr(QStringLiteral("导入导出 Markdown 大纲或生成高清导图 PNG 图片")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.photo")) {
        actions = {
            makeAiAction(QStringLiteral("photo.get_image_info"), mipoTr(QStringLiteral("读取图像尺寸与编辑参数")), mipoTr(QStringLiteral("查询当前画布宽高、调色数值、滤镜预设及文字/画笔叠加层")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("photo.open_image"), mipoTr(QStringLiteral("打开本地图片文件")), mipoTr(QStringLiteral("将指定本地图片载入图片编辑器画布")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("photo.crop_transform"), mipoTr(QStringLiteral("裁剪、旋转与翻转画面")), mipoTr(QStringLiteral("执行选区裁剪、90 度旋转及水平/垂直镜像翻转")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("photo.adjust_tone_filter"), mipoTr(QStringLiteral("色彩调整、滤镜与去背景")), mipoTr(QStringLiteral("调节亮度对比度饱和度、应用滤镜预设或执行一键抠图去背景")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("photo.add_overlay_export"), mipoTr(QStringLiteral("添加水印标注并导出图像")), mipoTr(QStringLiteral("绘制文字水印或画笔标注，并将结果导出为 PNG 或 JPG")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.solidcraft")) {
        actions = {
            makeAiAction(QStringLiteral("solidcraft.get_model_tree"), mipoTr(QStringLiteral("读取三维特征时间轴与测量信息")), mipoTr(QStringLiteral("获取 2D 草图、特征参数树、当前视口剖切与几何尺寸测量数据")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("solidcraft.create_sketch_feature"), mipoTr(QStringLiteral("创建参数草图与拉伸/旋转实体")), mipoTr(QStringLiteral("创建二维参数草图并生成拉伸凸台、旋转或放样三维实体")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("solidcraft.modify_feature"), mipoTr(QStringLiteral("打孔、倒角、圆角与抽壳阵列")), mipoTr(QStringLiteral("对三维实体执行打孔、抽壳、倒角、圆角、布尔运算或阵列复制")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("solidcraft.run_json_command"), mipoTr(QStringLiteral("执行 AI JSON 参数化建模指令")), mipoTr(QStringLiteral("通过结构化 JSON 指令批量创建特征或回滚特征时间轴")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("solidcraft.export_cad"), mipoTr(QStringLiteral("导出 STL / OBJ / STEP 模型")), mipoTr(QStringLiteral("将当前三维零件或装配体导出为 STL、OBJ 或 STEP 标准格式")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.devproxy")) {
        actions = {
            makeAiAction(QStringLiteral("devproxy.get_status"), mipoTr(QStringLiteral("读取本地调试代理连通状态")), mipoTr(QStringLiteral("检查当前配置的本地调试代理端口连通性与可用代理端口列表")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devproxy.list_apps"), mipoTr(QStringLiteral("扫描可注入代理的本机开发应用")), mipoTr(QStringLiteral("识别本机已安装的 IDE、浏览器与调试客户端列表")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devproxy.launch_apps"), mipoTr(QStringLiteral("为选定应用注入开发代理并启动")), mipoTr(QStringLiteral("为选定本机应用注入进程级 HTTP/SOCKS5 代理变量与 --proxy-server 参数并启动")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.remote")) {
        actions = {
            makeAiAction(QStringLiteral("remote.list_devices"), mipoTr(QStringLiteral("获取同账号在线设备列表")), mipoTr(QStringLiteral("查询当前 MIPO 账号下在线的远程电脑与工作台连接状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("remote.probe_agents"), mipoTr(QStringLiteral("探测目标电脑 AI Agent 工具与项目目录")), mipoTr(QStringLiteral("自动识别远程主机上已安装的 AI 编程工具、CLI 环境及近期工作区目录")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("remote.send_input"), mipoTr(QStringLiteral("低带宽同步或提交指令到远程 Agent")), mipoTr(QStringLiteral("以极低纯文本带宽将指令实时映射到目标电脑选定 Agent 输入框并触发执行")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("remote.capture_snapshot"), mipoTr(QStringLiteral("按需获取压缩静态画面快照")), mipoTr(QStringLiteral("仅在人工查看时抓取一帧高压缩 JPEG 画面或读取结构化文本回复")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.loadtest")) {
        actions = {
            makeAiAction(QStringLiteral("loadtest.start"), mipoTr(QStringLiteral("启动 HTTP 并发压测任务")), mipoTr(QStringLiteral("配置目标 URL、请求方法、并发数、持续时间或总请求数并开始执行压测")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("loadtest.stop"), mipoTr(QStringLiteral("停止当前压测任务")), mipoTr(QStringLiteral("立即中止正在运行的压测工作线程并汇总最终指标")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("loadtest.status"), mipoTr(QStringLiteral("读取压测实时指标与延迟分位")), mipoTr(QStringLiteral("获取已完成请求数、当前/平均 QPS、成功率及 P50/P95/P99 延迟数据")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.sniffer")) {
        actions = {
            makeAiAction(QStringLiteral("sniffer.start"), mipoTr(QStringLiteral("启动本地抓包代理监听")), mipoTr(QStringLiteral("在指定端口开启 HTTP/HTTPS 抓包代理监听器并开始记录网络请求流")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("sniffer.stop"), mipoTr(QStringLiteral("停止抓包代理监听")), mipoTr(QStringLiteral("关闭抓包监听端口，保留已捕获的请求记录供检视或导出")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("sniffer.list_flows"), mipoTr(QStringLiteral("查询已捕获的网络请求流")), mipoTr(QStringLiteral("按关键词、HTTP 方法与状态码筛选并读取已抓包的请求与响应摘要")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("sniffer.export_har"), mipoTr(QStringLiteral("导出抓包结果为 HAR 文件")), mipoTr(QStringLiteral("将已捕获的网络请求与响应记录导出为标准 HAR 1.2 JSON 文件")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.concat")) {
        actions = {
            makeAiAction(QStringLiteral("concat.get_project"), mipoTr(QStringLiteral("读取视频工程与时间轴轨道")), mipoTr(QStringLiteral("获取当前媒体池、视频/字幕/音频轨道片段配置、播放头位置及导出设置")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("concat.probe_media"), mipoTr(QStringLiteral("探测本地视频与音频素材")), mipoTr(QStringLiteral("使用 FFprobe 分析本地媒体文件的分辨率、帧率、时长与音视频编码信息")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("concat.add_clip"), mipoTr(QStringLiteral("向时间轴添加或剪辑片段")), mipoTr(QStringLiteral("将素材加入时间轴或调整入出点、倍速、滤镜与叠加标题文字")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("concat.export_video"), mipoTr(QStringLiteral("调用 FFmpeg 渲染导出成片")), mipoTr(QStringLiteral("按当前工程参数执行多片段合并渲染并导出 MP4/MOV/WebM 成片")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.gcompute")) {
        actions = {
            makeAiAction(QStringLiteral("gcompute.get_config"), mipoTr(QStringLiteral("读取云端算力与模型配置")), mipoTr(QStringLiteral("获取当前云端算力运行时、API 凭据、本地代理与可用模型配置")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("gcompute.list_jobs"), mipoTr(QStringLiteral("读取视频与算力任务队列")), mipoTr(QStringLiteral("获取当前云端 GPU 产物、异步视频生成任务状态及本地文件路径")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("gcompute.generate_video"), mipoTr(QStringLiteral("提交视频生成任务")), mipoTr(QStringLiteral("调用云端 GPU 开源视频模型或云端视频 API 生成视频并自动下载到本地")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("gcompute.run_model"), mipoTr(QStringLiteral("调用云端大模型推理")), mipoTr(QStringLiteral("使用云端 GPU 开源大模型或云端 API 运行文本推理")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.appguard")) {
        actions = {
            makeAiAction(QStringLiteral("appguard.status"), mipoTr(QStringLiteral("读取应用守护监测状态")), mipoTr(QStringLiteral("获取当前实时守护开关、受保护规则数量与待处理异常访问告警数")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("appguard.list_rules"), mipoTr(QStringLiteral("列出受保护软件与目录规则")), mipoTr(QStringLiteral("读取已配置的受保护软件、目录权限状态与信任进程白名单")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("appguard.scan_now"), mipoTr(QStringLiteral("触发一次受保护路径即时扫描")), mipoTr(QStringLiteral("扫描当前系统中访问受保护目录的外部进程并更新审计记录")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("appguard.list_alerts"), mipoTr(QStringLiteral("查询未授权读取告警记录")), mipoTr(QStringLiteral("读取检测到的可疑进程访问告警、PID、进程路径与处置状态")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.chromium") || appId == QStringLiteral("mipo.browser")) {
        actions = {
            makeAiAction(QStringLiteral("browser.list_tabs"), mipoTr(QStringLiteral("列出标签页")), mipoTr(QStringLiteral("查看浏览器当前打开的所有标签页")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.get_active_tab"), mipoTr(QStringLiteral("读取当前标签页")), mipoTr(QStringLiteral("获取当前活跃标签页的标题、地址与加载状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.open_tab"), mipoTr(QStringLiteral("打开标签页")), mipoTr(QStringLiteral("新建标签页并可选导航至目标网址")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.open_private_window"), mipoTr(QStringLiteral("打开隐私测试窗口")), mipoTr(QStringLiteral("创建隔离会话的隐私测试标签页")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.navigate"), mipoTr(QStringLiteral("访问网页")), mipoTr(QStringLiteral("在指定或当前标签页导航至 HTTP/HTTPS 网址")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.activate_tab"), mipoTr(QStringLiteral("切换标签页")), mipoTr(QStringLiteral("切换到指定标签页")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.close_tab"), mipoTr(QStringLiteral("关闭标签页")), mipoTr(QStringLiteral("关闭指定或当前标签页")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.reload_tab"), mipoTr(QStringLiteral("刷新标签页")), mipoTr(QStringLiteral("重新加载指定或当前标签页")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.reload"), mipoTr(QStringLiteral("刷新页面")), mipoTr(QStringLiteral("重新加载指定或当前标签页")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.go_back"), mipoTr(QStringLiteral("后退")), mipoTr(QStringLiteral("返回上一历史记录")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.go_forward"), mipoTr(QStringLiteral("前进")), mipoTr(QStringLiteral("前进到下一历史记录")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.get_page_snapshot"), mipoTr(QStringLiteral("读取页面交互快照")), mipoTr(QStringLiteral("提取页面可交互元素引用、文本与视口坐标")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.snapshot_dom"), mipoTr(QStringLiteral("读取 DOM 快照")), mipoTr(QStringLiteral("提取页面结构化 DOM 快照")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.snapshot"), mipoTr(QStringLiteral("读取页面元素")), mipoTr(QStringLiteral("读取可交互元素与坐标")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.read_page"), mipoTr(QStringLiteral("读取网页正文")), mipoTr(QStringLiteral("获取当前网页可见纯文本内容")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.find_elements"), mipoTr(QStringLiteral("查找页面元素")), mipoTr(QStringLiteral("按文本或 CSS 选择器查找页面元素")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.element_click"), mipoTr(QStringLiteral("点击页面元素")), mipoTr(QStringLiteral("按 ref、选择器或坐标点击网页元素")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.click"), mipoTr(QStringLiteral("点击网页")), mipoTr(QStringLiteral("点击网页元素或视口坐标")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.element_fill"), mipoTr(QStringLiteral("填写表单输入")), mipoTr(QStringLiteral("向输入框或文本域填入内容并触发事件")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.type"), mipoTr(QStringLiteral("输入文字")), mipoTr(QStringLiteral("向目标或当前焦点元素输入文本")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.element_select"), mipoTr(QStringLiteral("选择下拉选项")), mipoTr(QStringLiteral("按值或文本选择下拉框选项")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.press_key"), mipoTr(QStringLiteral("发送按键")), mipoTr(QStringLiteral("向网页派发键盘按键事件")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.scroll"), mipoTr(QStringLiteral("滚动页面")), mipoTr(QStringLiteral("滚动网页窗口或可滚动容器")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.wait_for"), mipoTr(QStringLiteral("等待页面条件")), mipoTr(QStringLiteral("等待选择器或文本出现在页面中")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.execute_script"), mipoTr(QStringLiteral("执行页面脚本")), mipoTr(QStringLiteral("在页面上下文中执行测试或诊断脚本")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.capture_screenshot"), mipoTr(QStringLiteral("截取网页截图")), mipoTr(QStringLiteral("获取当前标签页视口 PNG 截图")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.screenshot"), mipoTr(QStringLiteral("截取页面画面")), mipoTr(QStringLiteral("获取当前标签页视口截图")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.read_console"), mipoTr(QStringLiteral("读取控制台日志")), mipoTr(QStringLiteral("读取网页 console 输出与异常日志")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.read_network"), mipoTr(QStringLiteral("读取网络请求")), mipoTr(QStringLiteral("读取网页捕获的 fetch/XHR 请求列表")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.get_response_body"), mipoTr(QStringLiteral("读取响应正文")), mipoTr(QStringLiteral("按 request_id 获取网络请求响应正文")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.detect_gate"), mipoTr(QStringLiteral("检测登录态或验证码门禁")), mipoTr(QStringLiteral("检测页面是否存在登录墙、扫码弹窗或滑块验证以触发人工接管")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.extract_structured"), mipoTr(QStringLiteral("按字段提取结构化网页数据")), mipoTr(QStringLiteral("按多组 CSS 选择器提取结构化字段用于商品/资讯采集")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.record_clip"), mipoTr(QStringLiteral("录制网页平滑滚动片段")), mipoTr(QStringLiteral("按拟人滚动与步进抓取多帧视口画面用于视频素材合成")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("browser.attach_file"), mipoTr(QStringLiteral("安全上传白名单媒体文件")), mipoTr(QStringLiteral("从白名单输出目录分块读取视频或图片并注入目标文件上传控件")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("browser.set_profile_container"), mipoTr(QStringLiteral("绑定账号隔离容器配置")), mipoTr(QStringLiteral("为多账号/跨境多店铺操作绑定逻辑隔离容器与代理标识")), QStringLiteral("write"))
        };
    } else if (appId == QStringLiteral("mipo.emulator")) {
        actions = {
            makeAiAction(QStringLiteral("emulator.list_devices"), mipoTr(QStringLiteral("列出三端模拟器与真机设备")), mipoTr(QStringLiteral("返回 Android、HarmonyOS 与 iOS 的所有模拟器实例及在线 ADB/hdc 设备")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("emulator.start_device"), mipoTr(QStringLiteral("启动指定模拟器")), mipoTr(QStringLiteral("以内嵌画布或原生窗口模式启动指定平台的模拟器实例")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.stop_device"), mipoTr(QStringLiteral("停止指定模拟器")), mipoTr(QStringLiteral("安全关闭运行中的模拟器或断开远程 ADB 连接")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.screenshot"), mipoTr(QStringLiteral("截取模拟器屏幕")), mipoTr(QStringLiteral("抓取当前模拟器高清截图并保存到本地截图目录")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("emulator.ui_tree"), mipoTr(QStringLiteral("导出设备 UI 控件树")), mipoTr(QStringLiteral("读取 Android uiautomator、鸿蒙 uitest 或 iOS idb 控件层级用于 AI 自动化定位")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("emulator.tap"), mipoTr(QStringLiteral("点击设备屏幕坐标")), mipoTr(QStringLiteral("按归一化坐标 (0~1) 向目标设备发送点击触控事件")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.swipe"), mipoTr(QStringLiteral("滑动设备屏幕")), mipoTr(QStringLiteral("按归一化起止坐标在目标设备上执行平滑滑动手势")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.input_text"), mipoTr(QStringLiteral("向设备输入文本")), mipoTr(QStringLiteral("向当前焦点输入框注入英文或中文 UTF-8 文本")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.install_app"), mipoTr(QStringLiteral("安装应用包")), mipoTr(QStringLiteral("安装 .apk / .xapk / .hap / .app 应用包到指定模拟器")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("emulator.logs"), mipoTr(QStringLiteral("读取设备运行日志")), mipoTr(QStringLiteral("按关键字过滤读取 logcat、hilog 或 iOS Simulator 日志")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.devstack")) {
        actions = {
            makeAiAction(QStringLiteral("devstack.status"), mipoTr(QStringLiteral("读取全栈开发环境总览")), mipoTr(QStringLiteral("返回运行中服务、已安装语言运行时、站点、栈及端口摘要")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.list_services"), mipoTr(QStringLiteral("列出本地服务状态")), mipoTr(QStringLiteral("查询所有 Web、数据库、缓存与本地 AI 服务的版本、PID 与端口状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.service_control"), mipoTr(QStringLiteral("控制本地服务启停或重载")), mipoTr(QStringLiteral("启动、停止、重启或校验配置后热重载指定原生服务")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("devstack.list_sites"), mipoTr(QStringLiteral("列出本地站点配置")), mipoTr(QStringLiteral("返回全部本地域名、根目录、PHP 版本、反代目标与 HTTPS 状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.create_site"), mipoTr(QStringLiteral("创建或更新本地站点")), mipoTr(QStringLiteral("生成 Nginx/Caddy/Apache 虚拟主机配置并可选签发本地 HTTPS 证书")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("devstack.stack_control"), mipoTr(QStringLiteral("一键启停项目启动栈")), mipoTr(QStringLiteral("按依赖拓扑顺序批量启动或停止项目所需的全套服务与域名配置")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("devstack.list_runtimes"), mipoTr(QStringLiteral("查看多语言运行时与目录版本")), mipoTr(QStringLiteral("扫描已安装语言版本及指定项目目录生效的隔离版本")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.set_project_runtime"), mipoTr(QStringLiteral("绑定项目目录语言版本")), mipoTr(QStringLiteral("向项目目录写入 .mipo-env.json 锁定语言版本")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("devstack.port_check"), mipoTr(QStringLiteral("检查常用开发端口占用")), mipoTr(QStringLiteral("列出当前监听的常用开发端口及对应进程 PID 与名称")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.tail_logs"), mipoTr(QStringLiteral("读取服务或站点实时日志")), mipoTr(QStringLiteral("按关键字过滤读取指定服务或站点的近期运行与报错日志")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.dns_status"), mipoTr(QStringLiteral("查询本地 UDP DNS 服务状态")), mipoTr(QStringLiteral("查看本地 DNS 解析地址、后缀规则与请求计数")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("devstack.ollama_models"), mipoTr(QStringLiteral("查询本机 Ollama 模型列表")), mipoTr(QStringLiteral("探测本地 Ollama 服务状态并返回已拉取的模型目录")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.openstore")) {
        actions = {
            makeAiAction(QStringLiteral("openstore.status"), mipoTr(QStringLiteral("读取开源商店总览与本机平台")), mipoTr(QStringLiteral("返回当前识别的操作系统架构、已追踪应用与精选开源目录")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openstore.search"), mipoTr(QStringLiteral("检索多代码托管平台开源软件")), mipoTr(QStringLiteral("按分类、平台或关键词检索精选及多源在线开源发行版")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openstore.get_releases"), mipoTr(QStringLiteral("拉取仓库发行版与推荐安装包")), mipoTr(QStringLiteral("自动过滤纯源码发布并按当前系统架构推荐最佳安装资产")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openstore.list_tracked"), mipoTr(QStringLiteral("列出已追踪安装的开源应用")), mipoTr(QStringLiteral("返回本地记录的版本号、安装路径与 SHA-256 指纹")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openstore.check_updates"), mipoTr(QStringLiteral("批量检测已追踪软件更新")), mipoTr(QStringLiteral("对比上游最新发布版本并标记可用更新")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openstore.track_repo"), mipoTr(QStringLiteral("将开源仓库加入更新追踪")), mipoTr(QStringLiteral("登记 owner/repo 到本地追踪清单以便持续更新提醒")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("openstore.install_release"), mipoTr(QStringLiteral("校验 SHA-256 并下载安装发行包")), mipoTr(QStringLiteral("按镜像策略下载目标资产，完成完整性校验并交由系统安装或解压")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("openstore.export_tracked"), mipoTr(QStringLiteral("导出兼容追踪清单")), mipoTr(QStringLiteral("生成标准 JSON 追踪列表便于跨设备迁移")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.streamtv")) {
        actions = {
            makeAiAction(QStringLiteral("streamtv.status"), mipoTr(QStringLiteral("读取影院状态与已加载源")), mipoTr(QStringLiteral("返回当前播放地址、来源列表、收藏数量、弹幕参数与投屏状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("streamtv.list_sources"), mipoTr(QStringLiteral("列出用户已添加的视频源")), mipoTr(QStringLiteral("返回已导入的播单链接、多线路配置与本地目录")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("streamtv.add_source"), mipoTr(QStringLiteral("添加并解析视频源或本地目录")), mipoTr(QStringLiteral("导入用户指定的 M3U/M3U8 播单、JSON 多线路配置或本地媒体目录")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("streamtv.list_channels"), mipoTr(QStringLiteral("检索频道与本地影视列表")), mipoTr(QStringLiteral("按关键词、分组或来源筛选可播放节目")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("streamtv.play_item"), mipoTr(QStringLiteral("播放指定频道或流地址")), mipoTr(QStringLiteral("切换当前播放内容并记录最近观看历史")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("streamtv.danmu_settings"), mipoTr(QStringLiteral("更新实时弹幕显示配置")), mipoTr(QStringLiteral("调整弹幕开关、色彩模式、字号、透明度与展示区域")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("streamtv.history_favorites"), mipoTr(QStringLiteral("获取观看历史与收藏列表")), mipoTr(QStringLiteral("读取本地保存的观看进度与常用收藏节目")), QStringLiteral("read"))
        };
    } else if (appId == QStringLiteral("mipo.openide")) {
        actions = {
            makeAiAction(QStringLiteral("openide.get_status"), mipoTr(QStringLiteral("读取 openIDE 工作区与状态")), mipoTr(QStringLiteral("查询当前激活的项目目录、最近打开文件及 openIDE 运行状态")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openide.open_workspace"), mipoTr(QStringLiteral("打开指定项目工作区")), mipoTr(QStringLiteral("在 openIDE 中切换或登记目标项目目录并返回分支与项目类型")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("openide.open_file"), mipoTr(QStringLiteral("打开并读取工作区文件")), mipoTr(QStringLiteral("定位工作区内的文件并按行号范围读取内容片段")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("openide.list_files"), mipoTr(QStringLiteral("列出工作区目录文件")), mipoTr(QStringLiteral("按相对路径浏览项目目录树（自动跳过 .git、node_modules、target 等构建目录）")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openide.search_code"), mipoTr(QStringLiteral("全局代码文本检索")), mipoTr(QStringLiteral("在工作区源码中快速检索关键字并返回匹配文件与行号")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openide.git_status"), mipoTr(QStringLiteral("查看工作区 Git 状态与最近提交")), mipoTr(QStringLiteral("返回当前分支、未提交改动列表及最近提交摘要")), QStringLiteral("read")),
            makeAiAction(QStringLiteral("openide.run_task"), mipoTr(QStringLiteral("在工作区执行开发命令")), mipoTr(QStringLiteral("在目标工作区目录执行受限超时的构建、测试或脚本命令并返回截断输出")), QStringLiteral("write")),
            makeAiAction(QStringLiteral("openide.import_idea"), mipoTr(QStringLiteral("导入 .idea 项目配置")), mipoTr(QStringLiteral("只读解析项目中的 .idea 运行配置、数据源与代码风格并同步至 openIDE")), QStringLiteral("write"))
        };
    }
    if (actions.isEmpty()) return {};
    return {
        {QStringLiteral("protocol"), QStringLiteral("mipo-app-control-v1")},
        {QStringLiteral("actions"), actions}
    };
}

bool validSchemaDefinition(const QJsonObject &schema, int depth = 0)
{
    if (depth > 8) return false;
    static const QSet<QString> supportedKeywords{
        QStringLiteral("type"), QStringLiteral("enum"), QStringLiteral("properties"),
        QStringLiteral("required"), QStringLiteral("additionalProperties"),
        QStringLiteral("items"), QStringLiteral("minItems"), QStringLiteral("maxItems"),
        QStringLiteral("minLength"), QStringLiteral("maxLength"),
        QStringLiteral("minimum"), QStringLiteral("maximum"),
        QStringLiteral("description"), QStringLiteral("title"), QStringLiteral("default")};
    for (auto it = schema.constBegin(); it != schema.constEnd(); ++it)
        if (!supportedKeywords.contains(it.key())) return false;
    const QString type = schema.value(QStringLiteral("type")).toString();
    static const QStringList types{QStringLiteral("object"), QStringLiteral("array"),
                                   QStringLiteral("string"), QStringLiteral("number"),
                                   QStringLiteral("integer"), QStringLiteral("boolean"),
                                   QStringLiteral("null")};
    if (!types.contains(type)) return false;

    const QJsonValue enumValue = schema.value(QStringLiteral("enum"));
    if (!enumValue.isUndefined() && (!enumValue.isArray() || enumValue.toArray().isEmpty() ||
                                     enumValue.toArray().size() > 128)) return false;

    if (type == QStringLiteral("object")) {
        if (schema.contains(QStringLiteral("items")) || schema.contains(QStringLiteral("minItems")) ||
            schema.contains(QStringLiteral("maxItems")) || schema.contains(QStringLiteral("minLength")) ||
            schema.contains(QStringLiteral("maxLength")) || schema.contains(QStringLiteral("minimum")) ||
            schema.contains(QStringLiteral("maximum"))) return false;
        const QJsonValue propertiesValue = schema.value(QStringLiteral("properties"));
        if (!propertiesValue.isUndefined() && !propertiesValue.isObject()) return false;
        const QJsonObject properties = propertiesValue.toObject();
        if (properties.size() > 64) return false;
        for (auto it = properties.constBegin(); it != properties.constEnd(); ++it) {
            if (it.key().isEmpty() || it.key().size() > 128 || !it.value().isObject() ||
                !validSchemaDefinition(it.value().toObject(), depth + 1)) return false;
        }
        const QJsonValue requiredValue = schema.value(QStringLiteral("required"));
        if (!requiredValue.isUndefined()) {
            if (!requiredValue.isArray() || requiredValue.toArray().size() > 64) return false;
            for (const QJsonValue &required : requiredValue.toArray()) {
                if (!required.isString() || !properties.contains(required.toString())) return false;
            }
        }
        const QJsonValue additional = schema.value(QStringLiteral("additionalProperties"));
        if (!additional.isUndefined() && !additional.isBool()) return false;
    } else if (type == QStringLiteral("array")) {
        if (schema.contains(QStringLiteral("properties")) || schema.contains(QStringLiteral("required")) ||
            schema.contains(QStringLiteral("additionalProperties")) || schema.contains(QStringLiteral("minLength")) ||
            schema.contains(QStringLiteral("maxLength")) || schema.contains(QStringLiteral("minimum")) ||
            schema.contains(QStringLiteral("maximum"))) return false;
        const QJsonValue items = schema.value(QStringLiteral("items"));
        if (!items.isObject() || !validSchemaDefinition(items.toObject(), depth + 1)) return false;
        for (const QString &key : {QStringLiteral("minItems"), QStringLiteral("maxItems")}) {
            const QJsonValue value = schema.value(key);
            if (!value.isUndefined() && (!value.isDouble() || value.toDouble() < 0 ||
                                         value.toDouble() > 10000 || std::floor(value.toDouble()) != value.toDouble())) return false;
        }
        if (schema.contains(QStringLiteral("minItems")) && schema.contains(QStringLiteral("maxItems")) &&
            schema.value(QStringLiteral("minItems")).toInt() > schema.value(QStringLiteral("maxItems")).toInt()) return false;
    } else if (type == QStringLiteral("string")) {
        if (schema.contains(QStringLiteral("properties")) || schema.contains(QStringLiteral("required")) ||
            schema.contains(QStringLiteral("additionalProperties")) || schema.contains(QStringLiteral("items")) ||
            schema.contains(QStringLiteral("minItems")) || schema.contains(QStringLiteral("maxItems")) ||
            schema.contains(QStringLiteral("minimum")) || schema.contains(QStringLiteral("maximum"))) return false;
        for (const QString &key : {QStringLiteral("minLength"), QStringLiteral("maxLength")}) {
            const QJsonValue value = schema.value(key);
            if (!value.isUndefined() && (!value.isDouble() || value.toDouble() < 0 ||
                                         value.toDouble() > 65536 || std::floor(value.toDouble()) != value.toDouble())) return false;
        }
        if (schema.contains(QStringLiteral("minLength")) && schema.contains(QStringLiteral("maxLength")) &&
            schema.value(QStringLiteral("minLength")).toInt() > schema.value(QStringLiteral("maxLength")).toInt()) return false;
    } else if (type == QStringLiteral("number") || type == QStringLiteral("integer")) {
        if (schema.contains(QStringLiteral("properties")) || schema.contains(QStringLiteral("required")) ||
            schema.contains(QStringLiteral("additionalProperties")) || schema.contains(QStringLiteral("items")) ||
            schema.contains(QStringLiteral("minItems")) || schema.contains(QStringLiteral("maxItems")) ||
            schema.contains(QStringLiteral("minLength")) || schema.contains(QStringLiteral("maxLength"))) return false;
        for (const QString &key : {QStringLiteral("minimum"), QStringLiteral("maximum")}) {
            const QJsonValue value = schema.value(key);
            if (!value.isUndefined() && !value.isDouble()) return false;
        }
        if (schema.contains(QStringLiteral("minimum")) && schema.contains(QStringLiteral("maximum")) &&
            schema.value(QStringLiteral("minimum")).toDouble() > schema.value(QStringLiteral("maximum")).toDouble()) return false;
    } else if (schema.size() > 2 || schema.contains(QStringLiteral("properties")) ||
               schema.contains(QStringLiteral("required")) || schema.contains(QStringLiteral("additionalProperties")) ||
               schema.contains(QStringLiteral("items")) || schema.contains(QStringLiteral("minItems")) ||
               schema.contains(QStringLiteral("maxItems")) || schema.contains(QStringLiteral("minLength")) ||
               schema.contains(QStringLiteral("maxLength")) || schema.contains(QStringLiteral("minimum")) ||
               schema.contains(QStringLiteral("maximum"))) {
        return false;
    }
    return true;
}


QString localizedManifestText(const QJsonValue &value)
{
    if (value.isString()) {
        const QString s = value.toString().trimmed();
        return s.isEmpty() ? s : mipoTr(s);
    }
    if (!value.isObject()) return {};
    const QJsonObject obj = value.toObject();
    const QString lang = mipoCurrentLanguage();
    const QString langPrefix = lang.section(QLatin1Char('-'), 0, 0);
    for (const QString &key : {lang, langPrefix}) {
        if (key.isEmpty()) continue;
        const QString candidate = obj.value(key).toString().trimmed();
        if (!candidate.isEmpty()) return candidate;
    }
    const QString zh = obj.value(QStringLiteral("zh-CN")).toString().trimmed();
    if (!zh.isEmpty()) {
        const QString translated = mipoTr(zh);
        if (!translated.isEmpty() && (translated != zh || lang == QLatin1String("zh-CN"))) {
            return translated;
        }
    }
    for (const QString &key : {QStringLiteral("en-US"), QStringLiteral("en"),
                               QStringLiteral("zh-CN"), QStringLiteral("zh")}) {
        const QString candidate = obj.value(key).toString().trimmed();
        if (!candidate.isEmpty()) return candidate;
    }
    for (auto it = obj.constBegin(); it != obj.constEnd(); ++it) {
        if (it.value().isString()) {
            const QString candidate = it.value().toString().trimmed();
            if (!candidate.isEmpty()) return candidate;
        }
    }
    return {};
}

QStringList allowedAppPermissions()
{
    return {
        QStringLiteral("files"),
        QStringLiteral("clipboard"),
        QStringLiteral("network"),
        QStringLiteral("cloud"),
        QStringLiteral("memory"),
        QStringLiteral("automation"),
        QStringLiteral("memory.read"),
        QStringLiteral("memory.write"),
        QStringLiteral("memory.delete"),
        QStringLiteral("agent.invoke"),
        QStringLiteral("skills.read"),
        QStringLiteral("mcp.invoke"),
        QStringLiteral("storage.local"),
        QStringLiteral("sync.app_data"),
        QStringLiteral("files.app_data"),
        QStringLiteral("files.user_selected"),
        QStringLiteral("network.access"),
        QStringLiteral("events.subscribe"),
        QStringLiteral("events.publish"),
        QStringLiteral("notifications.send"),
        QStringLiteral("secrets.app"),
        QStringLiteral("process.spawn"),
        QStringLiteral("mcp.register_tools")
    };
}

QStringList allowedSdkPermissions()
{
    return {
        QStringLiteral("memory.read"),
        QStringLiteral("memory.write"),
        QStringLiteral("memory.delete"),
        QStringLiteral("agent.invoke"),
        QStringLiteral("skills.read"),
        QStringLiteral("mcp.invoke"),
        QStringLiteral("storage.local"),
        QStringLiteral("sync.app_data"),
        QStringLiteral("files.app_data"),
        QStringLiteral("files.user_selected"),
        QStringLiteral("network.access"),
        QStringLiteral("events.subscribe"),
        QStringLiteral("events.publish"),
        QStringLiteral("notifications.send"),
        QStringLiteral("secrets.app"),
        QStringLiteral("process.spawn"),
        QStringLiteral("mcp.register_tools")
    };
}

QString platformDataRoot()
{
    const QString envRoot = qEnvironmentVariable("MIPO_DATA_ROOT").trimmed();
    if (!envRoot.isEmpty()) return QDir::cleanPath(envRoot);
    return QDir::cleanPath(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation));
}

QString sanitizeAccountKey(const QString &raw)
{
    const QString trimmed = raw.trimmed().toLower();
    if (trimmed.isEmpty()) return QStringLiteral("local");
    QString out;
    out.reserve(qMin(trimmed.size(), 64));
    for (const QChar ch : trimmed) {
        if ((ch >= QLatin1Char('a') && ch <= QLatin1Char('z'))
            || (ch >= QLatin1Char('0') && ch <= QLatin1Char('9'))
            || ch == QLatin1Char('.') || ch == QLatin1Char('_') || ch == QLatin1Char('-')) {
            out.append(ch);
        } else {
            out.append(QLatin1Char('_'));
        }
        if (out.size() >= 64) break;
    }
    if (out.isEmpty() || out.contains(QStringLiteral(".."))) return QStringLiteral("local");
    return out;
}

bool validVersionSegment(const QString &version)
{
    static const QRegularExpression kVerSeg(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"));
    return !version.isEmpty() && !version.contains(QStringLiteral(".."))
        && !version.contains(QLatin1Char('/')) && !version.contains(QLatin1Char('\\'))
        && kVerSeg.match(version).hasMatch();
}

QVariantMap resolvedAppAutomation(const QVariantMap &app)
{
    const QVariantMap mcp = app.value(QStringLiteral("mcp")).toMap();
    if (!mcp.isEmpty() && !mcp.value(QStringLiteral("actions")).toList().isEmpty()) {
        QString proto = mcp.value(QStringLiteral("protocol")).toString().trimmed();
        if (proto.isEmpty()) proto = QStringLiteral("mipo-app-control-v1");
        return {
            {QStringLiteral("protocol"), proto},
            {QStringLiteral("namespace"), mcp.value(QStringLiteral("namespace")).toString().trimmed()},
            {QStringLiteral("actions"), mcp.value(QStringLiteral("actions")).toList()},
            {QStringLiteral("tools"), mcp.value(QStringLiteral("tools")).toList()}
        };
    }
    QVariantMap automation = app.value(QStringLiteral("automation")).toMap();
    const QString appId = app.value(QStringLiteral("id")).toString();
    if (automation.isEmpty()
        && (app.value(QStringLiteral("official")).toBool()
            || appId == QStringLiteral("mipo.chromium")
            || appId == QStringLiteral("mipo.browser"))) {
        automation = builtinAutomationForApp(appId);
    }
    return automation;
}

QString bundledOfficialAppVersion(const QString &appId)
{
    if (appId == QStringLiteral("mipo.design")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.mindmap")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.photo")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.solidcraft")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.devproxy")) return QStringLiteral("2.1.7");
    if (appId == QStringLiteral("mipo.remote")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.loadtest")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.sniffer")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.concat")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.browser")) return QStringLiteral("2.1.5");
    if (appId == QStringLiteral("mipo.chromium")) return QStringLiteral("2.1.5");
    if (appId == QStringLiteral("mipo.gcompute")) return QStringLiteral("2.1.2");
    if (appId == QStringLiteral("mipo.appguard")) return QStringLiteral("2.1.0");
    if (appId == QStringLiteral("mipo.netcatty")) return QStringLiteral("2.1.2");
    if (appId == QStringLiteral("mipo.openide")) return QStringLiteral("2.1.2");
    if (appId == QStringLiteral("mipo.emulator")) return QStringLiteral("1.0.1");
    if (appId == QStringLiteral("mipo.devstack")) return QStringLiteral("1.0.0");
    if (appId == QStringLiteral("mipo.openstore")) return QStringLiteral("1.0.0");
    if (appId == QStringLiteral("mipo.streamtv")) return QStringLiteral("1.0.0");
    return {};
}

int compareSemVer(const QString &a, const QString &b)
{
    const QStringList pa = a.trimmed().split(QLatin1Char('.'));
    const QStringList pb = b.trimmed().split(QLatin1Char('.'));
    for (int i = 0; i < 3; ++i) {
        const long long la = i < pa.size() ? pa.at(i).toLongLong() : 0;
        const long long lb = i < pb.size() ? pb.at(i).toLongLong() : 0;
        if (la != lb) return la > lb ? 1 : -1;
    }
    return 0;
}

QVariantList builtinOfficialCatalogApps()
{
    struct BuiltinDef {
        const char *id;
        const char *nameZh;
        const char *nameEn;
        const char *descZh;
        const char *descEn;
        const char *category;
        const char *icon;
        const char *entry;
        const char *version;
    };
    static const BuiltinDef kDefs[] = {
        {
            "mipo.design",
            "设计",
            "MIPO Design",
            "MIPO 自研矢量界面与原型画布：画板预设、矩形/卡片/椭圆/按钮/文本图层、属性检查器、网格吸附与 PNG/SVG/JSON 导出",
            "MIPO native vector UI and prototype canvas studio with artboards, layers, inspector, undo/redo, and PNG/SVG/JSON export.",
            "design",
            "layers",
            "qrc:/qt/qml/MipoAi/OfficialDesignApp.qml",
            "2.1.4"
        },
        {
            "mipo.mindmap",
            "思维导图",
            "MIPO Mind Map",
            "MIPO 自研思维导图工作台：多级分支、多种布局结构（发散图/逻辑图/组织图/时间轴）、主题配色、节点备注、Markdown 大纲双向导入导出与 PNG 导出",
            "MIPO native mind map studio with multi-level branches, multiple layout modes, color themes, bidirectional Markdown outline sync, and PNG/JSON export.",
            "productivity",
            "target",
            "qrc:/qt/qml/MipoAi/OfficialMindmapApp.qml",
            "2.1.4"
        },
        {
            "mipo.photo",
            "图片编辑",
            "MIPO Photo",
            "MIPO 自研图片编辑器：打开图片、框选裁剪、旋转垂直/水平翻转、亮度对比度饱和度调色（支持原图对比）、创意滤镜、一键去背景、文字水印与画笔标注及 PNG/JPG 导出",
            "MIPO native image editor with crop, rotate/flip, tone adjustments with original compare, filter presets, background removal, brush & text overlays, and PNG/JPG export.",
            "media",
            "window",
            "qrc:/qt/qml/MipoAi/OfficialPhotoApp.qml",
            "2.1.4"
        },
        {
            "mipo.solidcraft",
            "三维建模",
            "MIPO SolidCraft",
            "MIPO 自研参数化 3D CAD 建模工作台：2D 参数草图、拉伸/旋转/打孔/抽壳/倒角/圆角/布尔/阵列、可回滚历史时间轴、剖切与测量、AI JSON 指令、快捷键与 STL/OBJ/STEP 导出",
            "MIPO native parametric 3D CAD studio with 2D sketching, extrude/revolve/hole/shell/chamfer/fillet/boolean/pattern features, rollback history timeline, section & measurement, JSON command automation, and STL/OBJ/STEP export.",
            "design",
            "cube",
            "qrc:/qt/qml/MipoAi/OfficialSolidCraftApp.qml",
            "2.1.4"
        },
        {
            "mipo.devproxy",
            "开发代理启动器",
            "Dev Proxy Launcher",
            "通用本地开发代理启动器（不内置代理服务）：自动探测系统代理与本机代理进程端口（本地 HTTP/SOCKS5 代理、MIPO 抓包等），为指定浏览器、IDE 与桌面应用注入进程级代理环境变量与 --proxy-server 参数",
            "Local dev proxy launcher: auto-detects OS proxy and running local HTTP/SOCKS5 proxy ports (including MIPO Sniffer), injecting isolated proxy env vars and --proxy-server flags per app.",
            "developer",
            "shield",
            "qrc:/qt/qml/MipoAi/OfficialDevProxyApp.qml",
            "2.1.7"
        },
        {
            "mipo.remote",
            "远程 Agent",
            "MIPO Remote Agent",
            "超低带宽同账号远程 Agent 控制台：单窗口智能刷新直控（静止 0 流量）、Windows WSL 环境与目录切换、自动识别远程电脑已安装的 AI 编程工具与项目目录",
            "Ultra-low-bandwidth remote Agent console bound to your MIPO account: single-window smart-refresh direct control, Windows WSL workspace support, and live remote AI tool & window control.",
            "developer",
            "agent",
            "qrc:/qt/qml/MipoAi/OfficialRemoteAgentApp.qml",
            "2.1.4"
        },
        {
            "mipo.loadtest",
            "压测工具",
            "MIPO LoadTest",
            "MIPO 原生 HTTP/HTTPS 并发压测工作台：支持配置持久化、自定义方法、并发数、持续时间或总请求数、请求头与 JSON 负载、实时 QPS 与 P50/P95/P99 延迟趋势图及报告导出",
            "Native MIPO HTTP/HTTPS load testing studio with persisted presets, concurrency, live RPS & P50/P95/P99 latency charts, status breakdown, and JSON/CSV export.",
            "developer",
            "bolt",
            "qrc:/qt/qml/MipoAi/OfficialLoadTestApp.qml",
            "2.1.4"
        },
        {
            "mipo.sniffer",
            "抓包工具",
            "MIPO Sniffer",
            "MIPO 原生轻量级 HTTP/HTTPS 代理抓包工作台：内置本地零特权代理监听（HTTP 明文与 HTTPS CONNECT）、请求/响应体与 JSON 美化检查、一键重放、复制 cURL/响应体与导出 HAR 1.2",
            "Native lightweight HTTP/HTTPS capture proxy studio: zero-root local capture listener, JSON pretty-print, replay, cURL/body copy, and HAR 1.2 export.",
            "developer",
            "search",
            "qrc:/qt/qml/MipoAi/OfficialSnifferApp.qml",
            "2.1.3"
        },
        {
            "mipo.concat",
            "Concat",
            "Concat",
            "MIPO HUB 自研非线编视频剪辑工作台：支持多轨道时间轴（视频/字幕/音频）、实时帧预览、分割裁剪、变速、滤镜调色、转场特效与高清视频导出",
            "MIPO HUB non-linear video editor with multi-track timeline, real-time preview, trimming/splitting, transitions, filters, and HD video export.",
            "media",
            "window",
            "qrc:/qt/qml/MipoAi/OfficialConcatApp.qml",
            "2.1.3"
        },
        {
            "mipo.gcompute",
            "云端算力工坊",
            "Cloud Compute Studio",
            "云端 GPU/TPU 本地直连算力工作台（免 API Key）：一键申请云端 GPU 算力、直接运行开源视频生成与开源大模型推理、云端脚本执行、文件同步与对外 API 共享网关，同时支持兼容 API 凭据接入",
            "Cloud GPU/TPU local compute workbench (zero API key required): provision cloud GPU runtimes, run open-source video generation and open-weight LLMs with automatic local download, remote script execution, file sync, and shareable API gateway.",
            "ai",
            "bolt",
            "qrc:/qt/qml/MipoAi/OfficialGComputeApp.qml",
            "2.1.5"
        },
        {
            "mipo.appguard",
            "应用守护",
            "MIPO App Guard",
            "跨平台软件信息防窥与实时访问监测工作台：实时检测读取受保护软件目录/配置的其他进程与可疑调试工具、支持进程白名单与一键终止拦截、一键收紧目录 NTFS ACL / POSIX 0700 权限及审计报告导出",
            "Cross-platform software data protection & unauthorized access monitor: detects external processes reading protected app folders, flags suspicious debuggers, hardens NTFS ACL / POSIX 0700 permissions, supports allowlists, one-click process termination, and audit export.",
            "developer",
            "shield",
            "",
            "2.1.3"
        },
        {
            "mipo.emulator",
            "设备模拟器",
            "MIPO Device Studio",
            "全平台三端移动模拟器工作台：统一管理 Android、鸿蒙与 iOS 模拟器，内嵌桌面级键鼠操控（滚轮滑动、双指缩放、可视键鼠映射、操作录制、多开同步与拖拽安装）并支持 MCP AI 自动化调试",
            "Cross-platform mobile emulator studio unifying Android, HarmonyOS, and iOS simulators with desktop-grade mouse & keyboard controls (wheel scroll, pinch zoom, visual keymap, macro recorder, multi-instance sync, drag-drop install) and MCP AI automation.",
            "developer",
            "cube",
            "",
            "1.0.1"
        },
        {
            "mipo.devstack",
            "全栈环境工坊",
            "MIPO DevStack",
            "原生轻量全栈本地开发环境：一键管理多版本语言（PHP/Node/Python/Go/Java/Rust/Ruby/Bun/Deno）、14 类原生服务（含本机 Ollama 大模型同步）、项目级版本隔离、本地域名、自签名 HTTPS 证书、Hosts 与 UDP DNS",
            "Native lightweight local dev stack manager: multi-version runtimes (PHP, Node, Python, Go, Java, Rust, Ruby, Bun, Deno), 14 native services including Ollama provider sync, per-project isolation, local sites & HTTPS, hosts, and UDP DNS.",
            "developer",
            "layers",
            "",
            "1.0.0"
        },
        {
            "mipo.openstore",
            "开源软件商店",
            "MIPO OpenStore",
            "跨平台多代码托管发行版开源软件商店：聚合主流代码托管平台真实安装包，自动匹配系统与芯片架构、支持加速镜像与校验安装、一键检查更新及列表导入导出",
            "Cross-platform multi-forge open-source release store: aggregates installable releases from major code forges, matches OS & CPU architecture, verifies downloads, and checks updates in one click.",
            "developer",
            "toolbox",
            "",
            "1.0.0"
        },
        {
            "mipo.streamtv",
            "星幕影院",
            "MIPO StreamTV",
            "私享跨平台影音与直播剧场：导入自备播单、多线路配置与本地视频目录，支持高帧率实时彩色弹幕、历史进度与收藏管理、系统播放器直连及手机局域网推屏",
            "Personal cross-platform theater & live stream player: import your own playlists, multi-route configs, and local video folders with live danmu, history, favorites, external player launch, and optional phone push.",
            "media",
            "window",
            "",
            "1.0.0"
        }
    };

    QVariantList list;
    const QStringList perms{QStringLiteral("files"), QStringLiteral("clipboard")};
    for (const BuiltinDef &def : kDefs) {
        const QString id = QString::fromUtf8(def.id);
        const QString version = QString::fromUtf8(def.version);
        const QString category = QString::fromUtf8(def.category);
        const auto palette = StandaloneApp::appBrandPalette(id, category);
        const QString digest = QString::fromLatin1(
            QCryptographicHash::hash((id + QLatin1Char('@') + version + QStringLiteral(":compiled")).toUtf8(), QCryptographicHash::Sha256).toHex());
        const QVariantMap automation = builtinAutomationForApp(id);
        list.append(QVariantMap{
            {QStringLiteral("id"), id},
            {QStringLiteral("name"), mipoTr(QString::fromUtf8(def.nameZh))},
            {QStringLiteral("nameZh"), QString::fromUtf8(def.nameZh)},
            {QStringLiteral("nameEn"), QString::fromUtf8(def.nameEn)},
            {QStringLiteral("description"), mipoTr(QString::fromUtf8(def.descZh))},
            {QStringLiteral("descZh"), QString::fromUtf8(def.descZh)},
            {QStringLiteral("descEn"), QString::fromUtf8(def.descEn)},
            {QStringLiteral("version"), version},
            {QStringLiteral("author"), QStringLiteral("MIPO Official")},
            {QStringLiteral("category"), category},
            {QStringLiteral("brandColor"), palette.primary},
            {QStringLiteral("brandColorDark"), palette.darkPrimary},
            {QStringLiteral("icon"), QString::fromUtf8(def.icon)},
            {QStringLiteral("runtime"), QStringLiteral("qml")},
            {QStringLiteral("displayMode"), QStringLiteral("qml")},
            {QStringLiteral("entry"), QString::fromUtf8(def.entry)},
            {QStringLiteral("permissions"), perms},
            {QStringLiteral("specVersion"), 2},
            {QStringLiteral("platform"), targetPlatformName()},
            {QStringLiteral("architecture"), targetArchName()},
            {QStringLiteral("available"), true},
            {QStringLiteral("official"), true},
            {QStringLiteral("storeVisible"), true},
            {QStringLiteral("source"), QStringLiteral("official-bundled")},
            {QStringLiteral("size"), 0},
            {QStringLiteral("fileCount"), 1},
            {QStringLiteral("sha256"), digest},
            {QStringLiteral("automation"), automation},
            {QStringLiteral("automatable"), !automation.isEmpty()},
        });
    }
    return list;
}

bool computePackageStats(const QString &directory, QString *sha256Out, int *fileCountOut,
                         qint64 *totalBytesOut, bool *hasSymlinkOut, QString *errorOut)
{
    const QString canonicalRoot = QFileInfo(directory).canonicalFilePath();
    if (canonicalRoot.isEmpty()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法解析应用目录路径"));
        return false;
    }
    QStringList relativeFiles;
    int count = 0;
    qint64 totalBytes = 0;
    bool foundSymlink = false;
    QDirIterator it(canonicalRoot, QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
                    QDirIterator::Subdirectories);
    while (it.hasNext()) {
        const QString path = it.next();
        const QFileInfo info(path);
        const QString rel = QDir::fromNativeSeparators(QDir(canonicalRoot).relativeFilePath(path));
        if (rel == QStringLiteral(".DS_Store") || rel.endsWith(QStringLiteral("/.DS_Store")) ||
            rel == QStringLiteral(".git") || rel.startsWith(QStringLiteral(".git/")) ||
            rel == QStringLiteral(".mipo-marketplace.json")) {
            continue;
        }
        if (info.isSymLink()) {
            foundSymlink = true;
            continue;
        }
        if (info.isFile()) {
            ++count;
            totalBytes += info.size();
            relativeFiles.append(rel);
        }
    }
    relativeFiles.sort(Qt::CaseSensitive);
    QCryptographicHash hash(QCryptographicHash::Sha256);
    for (const QString &rel : relativeFiles) {
        hash.addData(rel.toUtf8());
        hash.addData(QByteArrayView("\0", 1));
        QFile file(QDir(canonicalRoot).filePath(rel));
        if (!file.open(QIODevice::ReadOnly)) {
            if (errorOut) *errorOut = mipoTr(QStringLiteral("无法读取应用包文件：")) + rel;
            return false;
        }
        while (!file.atEnd()) {
            hash.addData(file.read(65536));
        }
    }
    if (sha256Out) *sha256Out = QString::fromLatin1(hash.result().toHex());
    if (fileCountOut) *fileCountOut = count;
    if (totalBytesOut) *totalBytesOut = totalBytes;
    if (hasSymlinkOut) *hasSymlinkOut = foundSymlink;
    return true;
}

QVariantMap failure(const QString &code, const QString &message)
{
    return {{QStringLiteral("ok"), false}, {QStringLiteral("errorCode"), code},
            {QStringLiteral("message"), message}};
}

bool validAutomation(const QVariantMap &automation)
{
    const QString proto = automation.value(QStringLiteral("protocol")).toString();
    if (proto != QStringLiteral("mipo-app-control-v1") && proto != QStringLiteral("jsonrpc-stdio-v1")) return false;
    const QVariantList actions = automation.value(QStringLiteral("actions")).toList();
    if (actions.isEmpty() || actions.size() > 128) return false;
    QSet<QString> seen;
    for (const QVariant &item : actions) {
        const QVariantMap action = item.toMap();
        const QString id = action.value(QStringLiteral("id")).toString();
        const QVariant titleVal = action.value(QStringLiteral("title"));
        QString title = titleVal.toString().trimmed();
        if (title.isEmpty() && titleVal.metaType().id() == QMetaType::QVariantMap) {
            title = localizedManifestText(QJsonValue::fromVariant(titleVal)).trimmed();
        }
        if (!kActionPattern.match(id).hasMatch() || seen.contains(id) || title.isEmpty() || title.size() > 80) return false;
        seen.insert(id);
        const QVariant inputSchema = action.value(QStringLiteral("input_schema"));
        if (!inputSchema.isValid()) continue;
        if (inputSchema.metaType().id() != QMetaType::QVariantMap) return false;
        const QJsonObject schema = QJsonObject::fromVariantMap(inputSchema.toMap());
        if (schema.value(QStringLiteral("type")).toString() != QStringLiteral("object") ||
            !validSchemaDefinition(schema)) return false;
    }
    return true;
}

bool validEntry(const QString &root, const QString &entry, QString *absolutePath)
{
    const QString normalized = QDir::cleanPath(QDir::fromNativeSeparators(entry));
    if (entry.isEmpty() || QDir::isAbsolutePath(entry) || normalized == QStringLiteral("..") ||
        normalized.startsWith(QStringLiteral("../")) || normalized.contains(QLatin1Char(':')))
        return false;

    const QString candidate = QFileInfo(QDir(root).filePath(normalized)).canonicalFilePath();
    const QString canonicalRoot = QFileInfo(root).canonicalFilePath();
    if (candidate.isEmpty() || canonicalRoot.isEmpty()) return false;
    const QString relative = QDir(canonicalRoot).relativeFilePath(candidate);
    if (relative == QStringLiteral("..") || relative.startsWith(QStringLiteral("../")) ||
        QDir::isAbsolutePath(relative)) return false;
    if (absolutePath) *absolutePath = candidate;
    return true;
}

bool verifyPackageChecksums(const QString &directory, QString *errorOut)
{
    const QString checksumsPath = QDir(directory).filePath(QStringLiteral("checksums.json"));
    QFile file(checksumsPath);
    if (!file.exists()) return true;
    if (!file.open(QIODevice::ReadOnly) || file.size() > 2 * 1024 * 1024) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法读取 checksums.json"));
        return false;
    }
    QJsonParseError parseError{};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("checksums.json 不是有效的 JSON"));
        return false;
    }
    const QJsonObject filesObj = doc.object().value(QStringLiteral("files")).toObject();
    if (filesObj.isEmpty()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("checksums.json 缺少 files 校验表"));
        return false;
    }
    for (auto it = filesObj.constBegin(); it != filesObj.constEnd(); ++it) {
        const QString rel = it.key();
        const QString expected = it.value().toString().trimmed().toLower();
        QString resolvedPath;
        if (!validEntry(directory, rel, &resolvedPath)) {
            if (errorOut) *errorOut = mipoTr(QStringLiteral("checksums.json 包含非法路径：")) + rel;
            return false;
        }
        QFile target(resolvedPath);
        if (!target.open(QIODevice::ReadOnly)) {
            if (errorOut) *errorOut = mipoTr(QStringLiteral("checksums.json 声明的文件缺失：")) + rel;
            return false;
        }
        QCryptographicHash hash(QCryptographicHash::Sha256);
        while (!target.atEnd()) hash.addData(target.read(65536));
        const QString actual = QString::fromLatin1(hash.result().toHex());
        if (actual != expected) {
            if (errorOut) *errorOut = mipoTr(QStringLiteral("应用包文件校验不匹配：")) + rel;
            return false;
        }
    }
    return true;
}

QVariantMap readAppCurrentState(const QString &containerDir)
{
    QFile file(QDir(containerDir).filePath(QStringLiteral("current.json")));
    if (!file.open(QIODevice::ReadOnly) || file.size() > 65536) return {};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    if (!doc.isObject()) return {};
    return doc.object().toVariantMap();
}

bool writeAppCurrentState(const QString &containerDir,
                          const QString &activeVersion,
                          const QString &previousVersion,
                          const QStringList &versions,
                          QString *errorOut)
{
    if (!validVersionSegment(activeVersion)) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无效的激活版本号"));
        return false;
    }
    QDir().mkpath(containerDir);
    QJsonObject obj{
        {QStringLiteral("schema"), 1},
        {QStringLiteral("activeVersion"), activeVersion},
        {QStringLiteral("versions"), QJsonArray::fromStringList(versions)},
        {QStringLiteral("updatedAt"), QDateTime::currentMSecsSinceEpoch()}
    };
    if (!previousVersion.isEmpty() && validVersionSegment(previousVersion) && previousVersion != activeVersion) {
        obj.insert(QStringLiteral("previousVersion"), previousVersion);
    } else {
        obj.insert(QStringLiteral("previousVersion"), QJsonValue::Null);
    }
    QSaveFile save(QDir(containerDir).filePath(QStringLiteral("current.json")));
    const QByteArray bytes = QJsonDocument(obj).toJson(QJsonDocument::Indented);
    if (!save.open(QIODevice::WriteOnly) || save.write(bytes) != bytes.size() || !save.commit()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法写入应用版本索引 current.json"));
        return false;
    }
    return true;
}

bool managedAppContainerDirectory(const QString &root, const QString &appId, QString *canonicalPath)
{
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral(".."))) return false;
    const QString canonicalRoot = QFileInfo(root).canonicalFilePath();
    if (canonicalRoot.isEmpty()) return false;

    const QFileInfo appInfo(QDir(root).filePath(appId));
    if (appInfo.isSymLink() || !appInfo.isDir()) return false;
    const QString canonicalApp = appInfo.canonicalFilePath();
    if (canonicalApp.isEmpty() ||
        QDir::cleanPath(canonicalApp) != QDir::cleanPath(QDir(canonicalRoot).filePath(appId)))
        return false;
    if (canonicalPath) *canonicalPath = canonicalApp;
    return true;
}

bool managedAppDirectory(const QString &root, const QString &appId, QString *canonicalPath, QString *activeVersionOut)
{
    QString container;
    if (!managedAppContainerDirectory(root, appId, &container)) return false;

    const QVariantMap state = readAppCurrentState(container);
    const QString activeVer = state.value(QStringLiteral("activeVersion")).toString().trimmed();
    if (!activeVer.isEmpty() && validVersionSegment(activeVer)) {
        const QFileInfo verInfo(QDir(container).filePath(activeVer));
        if (!verInfo.isSymLink() && verInfo.isDir()) {
            const QString canonicalVer = verInfo.canonicalFilePath();
            if (!canonicalVer.isEmpty() &&
                QDir::cleanPath(canonicalVer) == QDir::cleanPath(QDir(container).filePath(activeVer))) {
                if (canonicalPath) *canonicalPath = canonicalVer;
                if (activeVersionOut) *activeVersionOut = activeVer;
                return true;
            }
        }
    }

    // Legacy single-version flat layout fallback (container itself holds manifest.json or mipo-app.json)
    if (QFileInfo::exists(QDir(container).filePath(QStringLiteral("manifest.json"))) ||
        QFileInfo::exists(QDir(container).filePath(QStringLiteral("mipo-app.json")))) {
        if (canonicalPath) *canonicalPath = container;
        if (activeVersionOut) activeVersionOut->clear();
        return true;
    }
    return false;
}
}

AppRegistry::AppRegistry(QObject *parent) : QObject(parent)
{
    openIdeWindowManager_ = new OpenIdeWindowManager(this);
    sidecarManager_ = new SidecarManager(this, this);
    connect(this, &AppRegistry::appsChanged, this, [this]() {
        invalidateAppCaches();
    }, Qt::DirectConnection);
    QDir().mkpath(appsRoot());
    QDir().mkpath(platformDir());
    QDir().mkpath(stagingRoot());
    QDir().mkpath(downloadsRoot());
    QDir().mkpath(logsRoot());
    recoverInterruptedMarketplaceOperations();
    migrateLegacyAppsDirectory();
    if (!QStandardPaths::isTestModeEnabled()) {
        syncInstalledOfficialApps();
        const QString runtimeExe = runtimeExecutablePath();
        const QString shortcutHost = runtimeExe.isEmpty() ? QCoreApplication::applicationFilePath() : runtimeExe;
        if (!shortcutHost.isEmpty()) {
            const QString cleanShortcutHost = QDir::cleanPath(shortcutHost);
            const QVariantList installed = listInstalledApps();
            for (const QVariant &item : installed) {
                const QVariantMap app = item.toMap();
                if (app.value(QStringLiteral("standaloneShortcutCreated")).toBool()) {
                    const QString appId = app.value(QStringLiteral("id")).toString();
                    const QVariantMap st = StandaloneApp::shortcutStatus(appId);
                    const QString storedHost = QDir::cleanPath(st.value(QStringLiteral("hostExecutable")).toString());
                    // Only refresh an existing bundle when the MIPO executable path actually changed
                    // (e.g. moved/reinstalled), and never silently write into ~/Desktop on startup
                    // so macOS TCC does not prompt for Desktop/App Management permissions on launch.
                    if (storedHost != cleanShortcutHost) {
                        StandaloneApp::createShortcut(app, shortcutHost, false);
                    }
                }
            }
        }
    }
}

QObject *AppRegistry::openIdeWindowManager() const { return openIdeWindowManager_; }
QObject *AppRegistry::sidecarManager() const { return sidecarManager_; }

namespace {
QVariantMap callRemoteSidecar(const AppRegistry *reg,
                              SidecarManager *sidecarManager,
                              const QString &method,
                              const QVariantMap &params,
                              int timeoutMs)
{
    static const QString kRemoteAppId = QStringLiteral("mipo.remote");
    const QVariantMap access = reg->checkSubAppAccess(kRemoteAppId);
    if (!access.value(QStringLiteral("allowed"), true).toBool()) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("errorCode"), access.value(QStringLiteral("code"), QStringLiteral("SUBAPP_PURCHASE_REQUIRED")).toString()},
            {QStringLiteral("message"), access.value(QStringLiteral("message")).toString()}
        };
    }
    if (!sidecarManager || !sidecarManager->hasSidecar(kRemoteAppId)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("errorCode"), QStringLiteral("REMOTE_APP_NOT_INSTALLED")},
            {QStringLiteral("message"), mipoTr(QStringLiteral("目标电脑尚未安装「远程 Agent」子应用，请先在应用市场安装"))}
        };
    }
    const QVariantMap reply = sidecarManager->call(kRemoteAppId, method, params, timeoutMs);
    if (!reply.value(QStringLiteral("ok")).toBool()) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("errorCode"), reply.value(QStringLiteral("errorCode"), QStringLiteral("SIDECAR_CALL_FAILED")).toString()},
            {QStringLiteral("message"), reply.value(QStringLiteral("message")).toString()}
        };
    }
    return reply.value(QStringLiteral("result")).toMap();
}
} // namespace

QVariantMap AppRegistry::remoteAgentProbe() const
{
    return callRemoteSidecar(this, sidecarManager_, QStringLiteral("probe"), {}, 20000);
}

QVariantMap AppRegistry::remoteAgentListDirs(const QString &basePath, const QString &envId) const
{
    return callRemoteSidecar(this, sidecarManager_, QStringLiteral("listDirs"), {
        {QStringLiteral("basePath"), basePath},
        {QStringLiteral("envId"), envId}
    }, 20000);
}

QVariantMap AppRegistry::remoteAgentDispatch(const QString &action, const QVariantMap &payload) const
{
    const QString act = action.trimmed().toLower();
    const int timeoutMs = (act == QLatin1String("send_input")) ? 55000 : 20000;
    return callRemoteSidecar(this, sidecarManager_, QStringLiteral("dispatch"), {
        {QStringLiteral("action"), action},
        {QStringLiteral("payload"), payload}
    }, timeoutMs);
}

namespace AppRegistryInternal {

namespace {

bool isLoopbackHost(const QString &host)
{
    const QString low = host.trimmed().toLower();
    return low == QStringLiteral("localhost")
        || low == QStringLiteral("127.0.0.1")
        || low == QStringLiteral("::1")
        || low == QStringLiteral("[::1]")
        || low.endsWith(QStringLiteral(".localhost"))
        || low.endsWith(QStringLiteral(".local"));
}

bool hostMatchesNoProxy(const QString &host, const QString &noProxyCsv)
{
    const QString h = host.trimmed().toLower();
    if (h.isEmpty() || noProxyCsv.trimmed().isEmpty()) return false;
    const QStringList parts = noProxyCsv.split(QLatin1Char(','), Qt::SkipEmptyParts);
    for (const QString &raw : parts) {
        QString rule = raw.trimmed().toLower();
        if (rule.isEmpty()) continue;
        if (rule == QStringLiteral("*")) return true;
        if (rule.startsWith(QLatin1Char('.'))) rule = rule.mid(1);
        const int colon = rule.indexOf(QLatin1Char(':'));
        if (colon > 0) rule = rule.left(colon);
        if (h == rule || h.endsWith(QLatin1Char('.') + rule)) return true;
    }
    return false;
}

QNetworkProxy parseProxyUrlString(const QString &rawProxy)
{
    QString s = rawProxy.trimmed();
    if (s.isEmpty()) return QNetworkProxy(QNetworkProxy::NoProxy);
    if (!s.contains(QStringLiteral("://"))) s.prepend(QStringLiteral("http://"));
    const QUrl pu(s);
    if (!pu.isValid() || pu.host().trimmed().isEmpty() || pu.port() <= 0) {
        return QNetworkProxy(QNetworkProxy::NoProxy);
    }
    const QString scheme = pu.scheme().toLower();
    const QNetworkProxy::ProxyType ptype = scheme.startsWith(QStringLiteral("socks"))
        ? QNetworkProxy::Socks5Proxy
        : QNetworkProxy::HttpProxy;
    return QNetworkProxy(ptype, pu.host().trimmed(), static_cast<quint16>(pu.port()), pu.userName(), pu.password());
}

#ifdef Q_OS_MACOS
QNetworkProxy resolveMacOsSystemProxy(const QUrl &parsedUrl)
{
    static QMutex cacheMutex;
    static qint64 cachedAtMs = 0;
    static QString cachedHttpHost;
    static quint16 cachedHttpPort = 0;
    static QString cachedHttpsHost;
    static quint16 cachedHttpsPort = 0;
    static QString cachedSocksHost;
    static quint16 cachedSocksPort = 0;
    static QStringList cachedExceptions;

    QMutexLocker locker(&cacheMutex);
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    if (cachedAtMs == 0 || (nowMs - cachedAtMs) > 30000) {
        cachedAtMs = nowMs;
        cachedHttpHost.clear();
        cachedHttpPort = 0;
        cachedHttpsHost.clear();
        cachedHttpsPort = 0;
        cachedSocksHost.clear();
        cachedSocksPort = 0;
        cachedExceptions.clear();

        QProcess proc;
        proc.start(QStringLiteral("/usr/sbin/scutil"), {QStringLiteral("--proxy")});
        if (proc.waitForFinished(1500)) {
            const QString out = QString::fromUtf8(proc.readAllStandardOutput());
            auto readVal = [&out](const QString &key) -> QString {
                const QRegularExpression re(QStringLiteral("^\\s*%1\\s*:\\s*(.+)$").arg(key),
                                            QRegularExpression::MultilineOption);
                const QRegularExpressionMatch m = re.match(out);
                return m.hasMatch() ? m.captured(1).trimmed() : QString();
            };
            if (readVal(QStringLiteral("HTTPEnable")) == QStringLiteral("1")) {
                cachedHttpHost = readVal(QStringLiteral("HTTPProxy"));
                cachedHttpPort = static_cast<quint16>(readVal(QStringLiteral("HTTPPort")).toUInt());
            }
            if (readVal(QStringLiteral("HTTPSEnable")) == QStringLiteral("1")) {
                cachedHttpsHost = readVal(QStringLiteral("HTTPSProxy"));
                cachedHttpsPort = static_cast<quint16>(readVal(QStringLiteral("HTTPSPort")).toUInt());
            }
            if (readVal(QStringLiteral("SOCKSEnable")) == QStringLiteral("1")) {
                cachedSocksHost = readVal(QStringLiteral("SOCKSProxy"));
                cachedSocksPort = static_cast<quint16>(readVal(QStringLiteral("SOCKSPort")).toUInt());
            }
            const QRegularExpression excRe(QStringLiteral("^\\s*\\d+\\s*:\\s*(.+)$"),
                                           QRegularExpression::MultilineOption);
            auto it = excRe.globalMatch(out);
            while (it.hasNext()) {
                const QString ex = it.next().captured(1).trimmed();
                if (!ex.isEmpty()) cachedExceptions.append(ex);
            }
        }
    }

    const QString host = parsedUrl.host().trimmed().toLower();
    for (const QString &ruleRaw : cachedExceptions) {
        QString rule = ruleRaw.trimmed().toLower();
        if (rule.isEmpty() || rule == QStringLiteral("<local>")) continue;
        if (rule.startsWith(QStringLiteral("*."))) rule = rule.mid(2);
        if (host == rule || host.endsWith(QLatin1Char('.') + rule)) {
            return QNetworkProxy(QNetworkProxy::NoProxy);
        }
    }

    const bool isHttps = parsedUrl.scheme().compare(QStringLiteral("https"), Qt::CaseInsensitive) == 0;
    if (isHttps && !cachedHttpsHost.isEmpty() && cachedHttpsPort > 0) {
        return QNetworkProxy(QNetworkProxy::HttpProxy, cachedHttpsHost, cachedHttpsPort);
    }
    if (!cachedHttpHost.isEmpty() && cachedHttpPort > 0) {
        return QNetworkProxy(QNetworkProxy::HttpProxy, cachedHttpHost, cachedHttpPort);
    }
    if (!cachedSocksHost.isEmpty() && cachedSocksPort > 0) {
        return QNetworkProxy(QNetworkProxy::Socks5Proxy, cachedSocksHost, cachedSocksPort);
    }
    return QNetworkProxy(QNetworkProxy::NoProxy);
}
#endif

QNetworkProxy resolveOutboundNetworkProxy(const QUrl &parsedUrl, const QString &proxyHost, int proxyPort)
{
    if (!proxyHost.trimmed().isEmpty() && proxyPort > 0 && proxyPort <= 65535) {
        return QNetworkProxy(QNetworkProxy::HttpProxy, proxyHost.trimmed(), static_cast<quint16>(proxyPort));
    }
    const QString host = parsedUrl.host().trimmed();
    if (isLoopbackHost(host)) {
        return QNetworkProxy(QNetworkProxy::NoProxy);
    }
    const QString noProxy = qEnvironmentVariable("NO_PROXY") + QLatin1Char(',') + qEnvironmentVariable("no_proxy");
    if (!hostMatchesNoProxy(host, noProxy)) {
        const bool isHttps = parsedUrl.scheme().compare(QStringLiteral("https"), Qt::CaseInsensitive) == 0;
        const QStringList envKeys = isHttps
            ? QStringList{QStringLiteral("HTTPS_PROXY"), QStringLiteral("https_proxy"), QStringLiteral("ALL_PROXY"), QStringLiteral("all_proxy"), QStringLiteral("HTTP_PROXY"), QStringLiteral("http_proxy")}
            : QStringList{QStringLiteral("HTTP_PROXY"), QStringLiteral("http_proxy"), QStringLiteral("ALL_PROXY"), QStringLiteral("all_proxy")};
        for (const QString &k : envKeys) {
            const QString val = qEnvironmentVariable(k.toUtf8().constData()).trimmed();
            if (!val.isEmpty()) {
                const QNetworkProxy p = parseProxyUrlString(val);
                if (p.type() != QNetworkProxy::NoProxy) return p;
            }
        }
    }
#ifdef Q_OS_MACOS
    // Query macOS scutil --proxy directly first because Qt's systemProxyForQuery chokes on stale WPAD PAC URLs
    const QNetworkProxy macProxy = resolveMacOsSystemProxy(parsedUrl);
    if (macProxy.type() != QNetworkProxy::NoProxy) {
        return macProxy;
    }
#endif
#ifdef Q_OS_WIN
    // Fallback to Windows Internet Settings registry in addition to WinINET
    QSettings inet(QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings"),
                   QSettings::NativeFormat);
    if (inet.value(QStringLiteral("ProxyEnable"), 0).toInt() == 1) {
        const QString server = inet.value(QStringLiteral("ProxyServer")).toString().trimmed();
        if (!server.isEmpty()) {
            QString picked = server;
            if (server.contains(QLatin1Char('='))) {
                const bool isHttps = parsedUrl.scheme().compare(QStringLiteral("https"), Qt::CaseInsensitive) == 0;
                const QStringList pairs = server.split(QLatin1Char(';'), Qt::SkipEmptyParts);
                picked.clear();
                for (const QString &pair : pairs) {
                    const QString p = pair.trimmed();
                    if (isHttps && p.startsWith(QStringLiteral("https="), Qt::CaseInsensitive)) {
                        picked = p.mid(6).trimmed();
                        break;
                    }
                    if (picked.isEmpty() && p.startsWith(QStringLiteral("http="), Qt::CaseInsensitive)) {
                        picked = p.mid(5).trimmed();
                    }
                }
            }
            const QNetworkProxy winProxy = parseProxyUrlString(picked);
            if (winProxy.type() != QNetworkProxy::NoProxy) return winProxy;
        }
    }
#endif
    // Fall back to OS system proxy configuration (macOS SystemConfiguration / Windows WinINET / local HTTP or SOCKS proxy)
    const QList<QNetworkProxy> sysProxies = QNetworkProxyFactory::systemProxyForQuery(QNetworkProxyQuery(parsedUrl));
    QNetworkProxy socksFallback(QNetworkProxy::NoProxy);
    for (const QNetworkProxy &cand : sysProxies) {
        if (cand.type() == QNetworkProxy::HttpProxy && !cand.hostName().trimmed().isEmpty() && cand.port() > 0) {
            return cand;
        }
        if (cand.type() == QNetworkProxy::Socks5Proxy && !cand.hostName().trimmed().isEmpty() && cand.port() > 0
            && socksFallback.type() == QNetworkProxy::NoProxy) {
            socksFallback = cand;
        }
    }
    return socksFallback;
}

} // namespace

HttpResponseData performHttpRequest(const QString &method,
                                    const QUrl &parsedUrl,
                                    const QVariantMap &customHeaders,
                                    const QByteArray &payload,
                                    int timeoutMs,
                                    const QString &userAgent,
                                    const QString &proxyHost,
                                    int proxyPort)
{
    HttpResponseData out;
    QString verb = method.trimmed().toUpper();
    if (verb.isEmpty()) verb = QStringLiteral("GET");

    QNetworkRequest req(parsedUrl);
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::NoLessSafeRedirectPolicy);
    req.setHeader(QNetworkRequest::UserAgentHeader,
                  userAgent.trimmed().isEmpty() ? QStringLiteral("MIPO-Client/1.5") : userAgent.trimmed());

    for (auto it = customHeaders.constBegin(); it != customHeaders.constEnd(); ++it) {
        if (it.key().trimmed().isEmpty()) continue;
        req.setRawHeader(it.key().toUtf8(), it.value().toString().toUtf8());
    }

    const int clampedTimeout = std::clamp(timeoutMs, 1000, 120000);
    QNetworkAccessManager nam;
    const QNetworkProxy resolvedProxy = resolveOutboundNetworkProxy(parsedUrl, proxyHost, proxyPort);
    nam.setProxy(resolvedProxy);

    QEventLoop loop;
    QTimer timer;
    timer.setSingleShot(true);
    bool timedOut = false;

    const QByteArray bodyBytes = (verb == QStringLiteral("GET") || verb == QStringLiteral("HEAD"))
        ? QByteArray()
        : payload;

    QElapsedTimer elapsed;
    elapsed.start();
    QNetworkReply *reply = nam.sendCustomRequest(req, verb.toLatin1(), bodyBytes);
    QObject::connect(reply, &QNetworkReply::finished, &loop, &QEventLoop::quit);
    QObject::connect(&timer, &QTimer::timeout, &loop, [&] {
        timedOut = true;
        reply->abort();
        loop.quit();
    });
    timer.start(clampedTimeout);
    loop.exec(QEventLoop::ExcludeUserInputEvents);
    timer.stop();

    out.durationMs = elapsed.elapsed();
    out.statusCode = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    out.reasonPhrase = reply->attribute(QNetworkRequest::HttpReasonPhraseAttribute).toString();
    const auto rawPairs = reply->rawHeaderPairs();
    for (const auto &pair : rawPairs) {
        out.headers.insert(QString::fromUtf8(pair.first).toLower(), QString::fromUtf8(pair.second));
    }
    out.bodyBytes = reply->readAll();
    out.error = timedOut
        ? mipoTr(QStringLiteral("请求超时 (%1 ms)")).arg(clampedTimeout)
        : (reply->error() != QNetworkReply::NoError ? reply->errorString() : QString());
    out.ok = !timedOut && reply->error() == QNetworkReply::NoError && out.statusCode > 0 && out.statusCode < 400;
    reply->deleteLater();
    return out;
}

namespace {

bool isForbiddenSecretEnvKey(const QString &upperKey)
{
    static const QStringList kForbiddenPrefixes = {
        QStringLiteral("AWS_"),
        QStringLiteral("AZURE_"),
        QStringLiteral("GCP_"),
        QStringLiteral("GOOGLE_APPLICATION_"),
        QStringLiteral("MIPO_SESSION"),
        QStringLiteral("MIPO_LICENSE"),
        QStringLiteral("MIPO_SIGNING"),
        QStringLiteral("MIPO_ADMIN"),
        QStringLiteral("MIPO_VAULT"),
        QStringLiteral("SSH_"),
        QStringLiteral("GPG_"),
    };
    static const QStringList kForbiddenExact = {
        QStringLiteral("GITHUB_TOKEN"),
        QStringLiteral("GH_TOKEN"),
        QStringLiteral("GITLAB_TOKEN"),
        QStringLiteral("NPM_TOKEN"),
        QStringLiteral("PYPI_TOKEN"),
        QStringLiteral("OPENAI_API_KEY"),
        QStringLiteral("ANTHROPIC_API_KEY"),
        QStringLiteral("GEMINI_API_KEY"),
        QStringLiteral("DATABASE_URL"),
        QStringLiteral("COOKIE"),
        QStringLiteral("AUTHORIZATION"),
    };
    for (const QString &prefix : kForbiddenPrefixes) {
        if (upperKey.startsWith(prefix)) return true;
    }
    return kForbiddenExact.contains(upperKey)
        || upperKey.endsWith(QStringLiteral("_SECRET"))
        || upperKey.endsWith(QStringLiteral("_TOKEN"))
        || upperKey.endsWith(QStringLiteral("_PASSWORD"))
        || upperKey.endsWith(QStringLiteral("_PRIVATE_KEY"));
}

bool isSafeSystemEnvKey(const QString &key)
{
    const QString upper = key.toUpper();
    if (isForbiddenSecretEnvKey(upper)) return false;
    static const QSet<QString> kExactAllowlist = {
        QStringLiteral("PATH"),
        QStringLiteral("HOME"),
        QStringLiteral("USERPROFILE"),
        QStringLiteral("APPDATA"),
        QStringLiteral("LOCALAPPDATA"),
        QStringLiteral("TMPDIR"),
        QStringLiteral("TEMP"),
        QStringLiteral("TMP"),
        QStringLiteral("USER"),
        QStringLiteral("LOGNAME"),
        QStringLiteral("SHELL"),
        QStringLiteral("__CF_USER_TEXT_ENCODING"),
        QStringLiteral("XPC_FLAGS"),
        QStringLiteral("XPC_SERVICE_NAME"),
        QStringLiteral("LANG"),
        QStringLiteral("DISPLAY"),
        QStringLiteral("WAYLAND_DISPLAY"),
        QStringLiteral("XDG_RUNTIME_DIR"),
        QStringLiteral("XDG_CONFIG_HOME"),
        QStringLiteral("XDG_DATA_HOME"),
        QStringLiteral("XDG_CACHE_HOME"),
        QStringLiteral("SYSTEMROOT"),
        QStringLiteral("SYSTEMDRIVE"),
        QStringLiteral("WINDIR"),
        QStringLiteral("COMSPEC"),
        QStringLiteral("PATHEXT"),
        QStringLiteral("HOMEDRIVE"),
        QStringLiteral("HOMEPATH"),
        QStringLiteral("USERNAME"),
        QStringLiteral("USERDOMAIN"),
        QStringLiteral("COMPUTERNAME"),
        QStringLiteral("PROGRAMFILES"),
        QStringLiteral("PROGRAMFILES(X86)"),
        QStringLiteral("PROGRAMW6432"),
        QStringLiteral("COMMONPROGRAMFILES"),
        QStringLiteral("COMMONPROGRAMFILES(X86)"),
        QStringLiteral("PROGRAMDATA"),
        QStringLiteral("ALLUSERSPROFILE"),
        QStringLiteral("PUBLIC"),
        QStringLiteral("OS"),
        QStringLiteral("PROCESSOR_ARCHITECTURE"),
        QStringLiteral("NUMBER_OF_PROCESSORS"),
        QStringLiteral("SESSIONNAME"),
        QStringLiteral("ONEDRIVE"),
        QStringLiteral("TERM"),
    };
    if (kExactAllowlist.contains(upper)) return true;
    return upper.startsWith(QStringLiteral("LC_")) || upper.startsWith(QStringLiteral("QT_"));
}

bool isDangerousLoaderOverrideKey(const QString &upperKey)
{
    static const QSet<QString> kDangerousKeys = {
        QStringLiteral("LD_PRELOAD"),
        QStringLiteral("LD_LIBRARY_PATH"),
        QStringLiteral("DYLD_INSERT_LIBRARIES"),
        QStringLiteral("DYLD_LIBRARY_PATH"),
        QStringLiteral("DYLD_FRAMEWORK_PATH"),
        QStringLiteral("NODE_OPTIONS"),
        QStringLiteral("PYTHONSTARTUP"),
        QStringLiteral("PYTHONPATH"),
        QStringLiteral("RUBYOPT"),
        QStringLiteral("PERL5OPT"),
    };
    return kDangerousKeys.contains(upperKey);
}

QString resolveNearestExistingCanonicalPath(const QString &rawPath)
{
    QString clean = QDir::cleanPath(rawPath);
    if (clean.isEmpty()) return {};
    QFileInfo directInfo(clean);
    if (directInfo.exists() || directInfo.isSymLink()) {
        const QString canon = directInfo.canonicalFilePath();
        return canon.isEmpty() ? QString() : canon;
    }
    QStringList missingSuffix;
    QDir cursor(clean);
    while (true) {
        const QString leaf = cursor.dirName();
        if (leaf.isEmpty() || leaf == QStringLiteral(".")) break;
        missingSuffix.prepend(leaf);
        if (!cursor.cdUp()) break;
        QFileInfo parentInfo(cursor.absolutePath());
        if (parentInfo.exists() || parentInfo.isSymLink()) {
            const QString parentCanon = parentInfo.canonicalFilePath();
            if (parentCanon.isEmpty()) return {};
            QString joined = parentCanon;
            for (const QString &part : missingSuffix) {
                joined = QDir(joined).filePath(part);
            }
            return QDir::cleanPath(joined);
        }
    }
    return {};
}

} // namespace

QProcessEnvironment buildSanitizedSubprocessEnv(const QMap<QString, QString> &overrides,
                                                  const QVariantMap &extraEnv,
                                                  const QString &trustTier)
{
    QProcessEnvironment sanitized;
    const QProcessEnvironment sys = QProcessEnvironment::systemEnvironment();
    const QStringList keys = sys.keys();
    for (const QString &key : keys) {
        if (isSafeSystemEnvKey(key)) {
            sanitized.insert(key, sys.value(key));
        }
    }

    const bool restrictOverrides = trustTier.isEmpty()
        || trustTier == QLatin1String("third_party_native_sidecar")
        || trustTier == QLatin1String("third_party_declarative_only")
        || trustTier == QLatin1String("untrusted_unknown");

    for (auto it = extraEnv.constBegin(); it != extraEnv.constEnd(); ++it) {
        const QString key = it.key().trimmed();
        if (key.isEmpty()) continue;
        const QString upper = key.toUpper();
        if (isForbiddenSecretEnvKey(upper)) continue;
        if (restrictOverrides && (isDangerousLoaderOverrideKey(upper) || upper.startsWith(QStringLiteral("MIPO_")))) {
            continue;
        }
        sanitized.insert(key, it.value().toString());
    }

    for (auto it = overrides.constBegin(); it != overrides.constEnd(); ++it) {
        sanitized.insert(it.key(), it.value());
    }
    return sanitized;
}

QString classifyPluginTrustTier(const QVariantMap &manifest)
{
    if (manifest.isEmpty()) {
        return QStringLiteral("untrusted_unknown");
    }
    const QString source = manifest.value(QStringLiteral("packageSource")).toString().trimmed().toLower();
    const bool isOfficial = manifest.value(QStringLiteral("official"), false).toBool()
        || source == QLatin1String("official-bundled")
        || source == QLatin1String("official-signed");
    if (isOfficial) {
        return QStringLiteral("official_signed");
    }

    const bool isVerifiedPublisher = manifest.value(QStringLiteral("verifiedPublisher"), false).toBool()
        || manifest.value(QStringLiteral("signatureStatus")).toString().trimmed().toLower() == QLatin1String("verified")
        || source == QLatin1String("verified-publisher");
    if (isVerifiedPublisher) {
        return QStringLiteral("verified_publisher");
    }

    const QVariantMap sc = manifest.value(QStringLiteral("sidecar")).toMap();
    const QString type = manifest.value(QStringLiteral("type")).toString().trimmed().toLower();
    const QString runtime = manifest.value(QStringLiteral("runtime")).toString().trimmed().toLower();
    const bool hasNativeSidecar = !sc.value(QStringLiteral("entryPath")).toString().trimmed().isEmpty()
        || !sc.value(QStringLiteral("entry")).toString().trimmed().isEmpty()
        || type == QLatin1String("native")
        || type == QLatin1String("background")
        || runtime == QLatin1String("native")
        || !manifest.value(QStringLiteral("webServerCommand")).toString().trimmed().isEmpty();
    if (hasNativeSidecar) {
        return QStringLiteral("third_party_native_sidecar");
    }
    if (type == QLatin1String("qml") || type == QLatin1String("web")
        || runtime == QLatin1String("qml") || runtime == QLatin1String("web")) {
        return QStringLiteral("third_party_declarative_only");
    }
    return QStringLiteral("untrusted_unknown");
}

QString computeFileSha256(const QString &filePath)
{
    QFile file(filePath);
    if (!file.open(QIODevice::ReadOnly)) return {};
    QCryptographicHash hash(QCryptographicHash::Sha256);
    if (!hash.addData(&file)) return {};
    return QString::fromLatin1(hash.result().toHex());
}

bool isPathContainedInDir(const QString &baseDir, const QString &candidatePath, QString *canonicalOut)
{
    const QString cleanBase = QDir::cleanPath(QFileInfo(baseDir).canonicalFilePath());
    if (cleanBase.isEmpty() || candidatePath.trimmed().isEmpty()) return false;
    const QString trimmedCandidate = candidatePath.trimmed();
    if (trimmedCandidate.contains(QStringLiteral("/../"))
        || trimmedCandidate.contains(QStringLiteral("\\..\\"))
        || trimmedCandidate.startsWith(QStringLiteral(".."))
        || trimmedCandidate.endsWith(QStringLiteral("/.."))
        || trimmedCandidate.endsWith(QStringLiteral("\\.."))) {
        return false;
    }

    const QString joined = QDir::isAbsolutePath(trimmedCandidate)
        ? trimmedCandidate
        : QDir(cleanBase).filePath(trimmedCandidate);
    const QString resolved = resolveNearestExistingCanonicalPath(joined);
    if (resolved.isEmpty()) return false;

#ifdef Q_OS_WIN
    const Qt::CaseSensitivity cs = Qt::CaseInsensitive;
#else
    const Qt::CaseSensitivity cs = Qt::CaseSensitive;
#endif
    const bool inside = resolved.compare(cleanBase, cs) == 0
        || resolved.startsWith(cleanBase + QLatin1Char('/'), cs)
        || resolved.startsWith(cleanBase + QLatin1Char('\\'), cs);
    if (!inside) return false;
    if (canonicalOut) *canonicalOut = resolved;
    return true;
}

} // namespace AppRegistryInternal
