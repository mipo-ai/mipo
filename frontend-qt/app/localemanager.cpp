#include "localemanager.h"
#include "localemessages.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QReadLocker>
#include <QReadWriteLock>
#include <QSettings>
#include <QTranslator>
#include <QWriteLocker>
#include <cstring>

class MipoTranslator final : public QTranslator {
public:
    explicit MipoTranslator(QObject *parent = nullptr) : QTranslator(parent) {}

    void setLanguage(const QString &lang)
    {
        const QHash<QString, QString> *loaded = loadBundle(lang);
        QHash<QString, QString> overlay;
        QHash<QString, QString> dirsCopy;
        {
            QReadLocker locker(&m_lock);
            dirsCopy = m_appI18nDirs;
        }
        if (!lang.isEmpty() && lang != QLatin1String("zh-CN")) {
            for (auto it = dirsCopy.constBegin(); it != dirsCopy.constEnd(); ++it) {
                loadExternalBundleInto(QDir(it.value()).filePath(lang + QStringLiteral(".json")), overlay);
            }
        }
        QWriteLocker locker(&m_lock);
        m_language = lang;
        m_activeBundle = loaded;
        m_activeAppOverlay = std::move(overlay);
    }

    bool registerAppI18nDir(const QString &appId, const QString &i18nAbsDir)
    {
        const QString id = appId.trimmed();
        const QString cleanDir = QDir::cleanPath(i18nAbsDir.trimmed());
        if (id.isEmpty() || cleanDir.isEmpty() || !QDir(cleanDir).exists()) {
            return false;
        }
        QString activeLang;
        {
            QWriteLocker locker(&m_lock);
            if (m_appI18nDirs.value(id) == cleanDir) {
                return false;
            }
            m_appI18nDirs.insert(id, cleanDir);
            activeLang = m_language;
        }
        reloadAppOverlays(activeLang);
        return true;
    }

    bool unregisterAppI18nDir(const QString &appId)
    {
        const QString id = appId.trimmed();
        QString activeLang;
        {
            QWriteLocker locker(&m_lock);
            if (!m_appI18nDirs.remove(id)) return false;
            activeLang = m_language;
        }
        reloadAppOverlays(activeLang);
        return true;
    }

    bool replaceAppI18nDirs(const QHash<QString, QString> &nextDirs)
    {
        QString activeLang;
        {
            QWriteLocker locker(&m_lock);
            if (m_appI18nDirs == nextDirs) return false;
            m_appI18nDirs = nextDirs;
            activeLang = m_language;
        }
        reloadAppOverlays(activeLang);
        return true;
    }

    QString lookup(const QString &source) const
    {
        if (source.isEmpty()) return source;
        QReadLocker locker(&m_lock);
        if (m_language == QLatin1String("zh-CN")) {
            return source;
        }
        if (m_activeBundle) {
            const auto it = m_activeBundle->constFind(source);
            if (it != m_activeBundle->constEnd() && !it.value().isEmpty()) {
                return it.value();
            }
        }
        const auto appIt = m_activeAppOverlay.constFind(source);
        if (appIt != m_activeAppOverlay.constEnd() && !appIt.value().isEmpty()) {
            return appIt.value();
        }
        return source;
    }

    bool isEmpty() const override { return false; }

    QString translate(const char *context, const char *sourceText,
                      const char *disambiguation = nullptr, int n = -1) const override
    {
        Q_UNUSED(disambiguation);
        Q_UNUSED(n);
        if (!sourceText || !*sourceText) return {};
        QReadLocker locker(&m_lock);
        if (context && std::strcmp(context, "MipoMeta") == 0
            && std::strcmp(sourceText, "__lang__") == 0) {
            return m_language.isEmpty() ? QStringLiteral("zh-CN") : m_language;
        }
        if (m_language == QLatin1String("zh-CN")) {
            return {};
        }
        const QString key = QString::fromUtf8(sourceText);
        if (m_activeBundle) {
            const auto it = m_activeBundle->constFind(key);
            if (it != m_activeBundle->constEnd() && !it.value().isEmpty()) {
                return it.value();
            }
        }
        const auto appIt = m_activeAppOverlay.constFind(key);
        if (appIt != m_activeAppOverlay.constEnd() && !appIt.value().isEmpty()) {
            return appIt.value();
        }
        return {};
    }

private:
    static void loadExternalBundleInto(const QString &jsonFilePath, QHash<QString, QString> &out)
    {
        QFile f(jsonFilePath);
        if (!f.exists() || f.size() > 4 * 1024 * 1024 || !f.open(QIODevice::ReadOnly)) return;
        const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
        if (!doc.isObject()) return;
        const QJsonObject obj = doc.object();
        for (auto it = obj.constBegin(); it != obj.constEnd(); ++it) {
            if (it.value().isString() && !it.value().toString().isEmpty()) {
                out.insert(it.key(), it.value().toString());
            }
        }
    }

    void reloadAppOverlays(const QString &lang)
    {
        QHash<QString, QString> dirsCopy;
        {
            QReadLocker locker(&m_lock);
            dirsCopy = m_appI18nDirs;
        }
        QHash<QString, QString> overlay;
        if (!lang.isEmpty() && lang != QLatin1String("zh-CN")) {
            for (auto it = dirsCopy.constBegin(); it != dirsCopy.constEnd(); ++it) {
                loadExternalBundleInto(QDir(it.value()).filePath(lang + QStringLiteral(".json")), overlay);
            }
        }
        QWriteLocker locker(&m_lock);
        m_activeAppOverlay = std::move(overlay);
    }

    static const QHash<QString, QString> *loadBundle(const QString &lang)
    {
        if (lang.isEmpty() || lang == QLatin1String("zh-CN")) return nullptr;
        static QReadWriteLock cacheLock;
        static QHash<QString, QHash<QString, QString>> cache;
        {
            QReadLocker r(&cacheLock);
            auto it = cache.constFind(lang);
            if (it != cache.constEnd()) return &it.value();
        }
        QHash<QString, QString> parsed;
        QFile f(QStringLiteral(":/mipo/i18n/%1.json").arg(lang));
        if (f.open(QIODevice::ReadOnly)) {
            const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
            if (doc.isObject()) {
                const QJsonObject obj = doc.object();
                parsed.reserve(obj.size());
                for (auto it = obj.constBegin(); it != obj.constEnd(); ++it) {
                    if (it.value().isString()) {
                        parsed.insert(it.key(), it.value().toString());
                    }
                }
            }
        }
        QWriteLocker w(&cacheLock);
        auto &stored = cache[lang];
        if (stored.isEmpty() && !parsed.isEmpty()) {
            stored = std::move(parsed);
        }
        return &stored;
    }

    mutable QReadWriteLock m_lock;
    QString m_language = QStringLiteral("zh-CN");
    const QHash<QString, QString> *m_activeBundle = nullptr;
    QHash<QString, QString> m_appI18nDirs;
    QHash<QString, QString> m_activeAppOverlay;
};

namespace {
QString systemLanguageCode()
{
    const QString locale = QLocale::system().name();
    const QString language = locale.section(QLatin1Char('_'), 0, 0).toLower();
    const QString territory = locale.section(QLatin1Char('_'), 1, 1).toUpper();
    if (language == QStringLiteral("zh")) {
        return territory == QStringLiteral("TW") || territory == QStringLiteral("HK")
                || territory == QStringLiteral("MO")
            ? QStringLiteral("zh-TW") : QStringLiteral("zh-CN");
    }
    if (language == QStringLiteral("ja")) return QStringLiteral("ja");
    if (language == QStringLiteral("ko")) return QStringLiteral("ko");
    if (language == QStringLiteral("fr")) return QStringLiteral("fr");
    if (language == QStringLiteral("de")) return QStringLiteral("de");
    if (language == QStringLiteral("es")) return QStringLiteral("es");
    if (language == QStringLiteral("pt")) return QStringLiteral("pt-BR");
    if (language == QStringLiteral("ru")) return QStringLiteral("ru");
    return QStringLiteral("en-US");
}

QVariantMap chineseCatalog()
{
    return {
        {"app.title", "MIPO HUB"}, {"nav.memory", "AI 记忆"},
        {"nav.tasks", "自动化任务"}, {"nav.agents", "Agent 管理"},
        {"nav.market", "应用市场"}, {"nav.skillMarket", "技能市场"}, {"nav.settings", "设置"},
        {"nav.openApps", "切换应用"}, {"nav.account", "登录与个人资料"},
        {"nav.refreshCurrentPage", "刷新当前页面"},
        {"app.closeTitle", "关闭 MIPO？"},
        {"app.closeMessage", "你可以将 MIPO 最小化到系统托盘，稍后继续使用；也可以退出应用。"},
        {"app.minimizeToTray", "最小化到托盘"}, {"app.quit", "退出 MIPO"},
        {"app.rememberCloseChoice", "记住我的选择，下次不再提示"},
        {"app.minimizedToTrayToast", "MIPO HUB 已缩小到系统托盘，点击托盘图标可随时打开。"},
        {"app.cancel", "取消"}, {"tray.open", "打开 MIPO HUB"}, {"tray.quit", "退出 MIPO HUB"},
        {"update.restartNow", "立即重启并完成更新"}, {"update.restarting", "正在重启更新…"},
        {"loading.title", "正在加载…"},
        {"skills.installRequested", "已发起技能安装请求：%1"}, {"skills.search", "搜索技能..."},
        {"skills.practical", "实用任务"},
        {"skills.allCatalog", "全部目录"},
        {"skills.catalogTitle", "精选技能"},
        {"skills.sourceNote", "流程由 MIPO 整理并附参考来源；星标对应参考仓库。"},
        {"skills.mipoCurated", "MIPO 整理"},
        {"skills.category.all", "全部分类"},
        {"skills.category.engineering", "工程与架构"},
        {"skills.category.design", "UI 与视觉"},
        {"skills.category.productivity", "效率与协同"},
        {"skills.category.office", "办公与文档"},
        {"skills.category.architecture", "架构与文档"},
        {"skills.category.devops", "运维与部署"},
        {"skills.category.data_ai", "AI 与数据"},
        {"skills.category.security_qa", "安全与测试"},
        {"skills.loading", "正在加载精选技能…"},
        {"skills.loadingDetail", "正在整理实用任务与参考流程"},
        {"apps.queueTitle", "下载安装队列 · 最多 3 个同时进行"},
        {"apps.installSelected", "安装所选"},
        {"apps.clearSelection", "清空选择"},
        {"apps.inQueue", "已加入队列"},
        {"apps.retryInstall", "重试"},
        {"apps.resumeInstall", "继续下载"},
        {"apps.invalidInstallReply", "安装服务返回了不匹配的任务"},
        {"apps.install.queued", "排队等待"},
        {"apps.install.starting", "正在准备"},
        {"apps.install.running", "下载与安装中"},
        {"apps.install.cancelling", "正在取消"},
        {"apps.install.complete", "安装完成"},
        {"apps.install.failed", "安装失败"},
        {"apps.install.cancelled", "已取消"},
        {"apps.loadFailed", "无法加载应用界面"}, {"apps.createFailed", "应用组件创建失败，请查看应用日志。"},
        {"apps.reload", "重新加载"}, {"apps.backToMarket", "返回应用中心"},
        {"entry.platform", "记忆与应用平台"},
        {"entry.headline", "开启你的 MIPO HUB 工作空间"},
        {"entry.description", "沉淀任务、经验与知识，让每次工作都转化为可检索、可复用的 AI 记忆。"},
        {"entry.welcome", "欢迎使用 MIPO"},
        {"entry.choiceHint", "选择一种方式进入 MIPO。"},
        {"entry.language", "界面语言"}, {"entry.systemLanguage", "跟随系统"},
        {"entry.signIn", "邮箱登录"}, {"entry.register", "注册邮箱"},
        {"entry.createAccount", "注册邮箱"}, {"entry.back", "返回"},
        {"entry.username", "用户名（用于资料展示）"}, {"entry.usernameOrEmail", "邮箱"},
        {"entry.displayName", "用户名"}, {"entry.email", "邮箱"},
        {"entry.verificationCode", "邮箱验证码"},
        {"entry.sendVerificationCode", "发送验证码"},
        {"entry.passwordLogin", "密码登录"},
        {"entry.registerBind", "注册并绑定"},
        {"entry.verificationSent", "如果该邮箱可注册，验证码已发送，请查收邮件。"},
        {"entry.bindEmail", "绑定邮箱"},
        {"entry.bindHeadline", "将此设备关联到邮箱"},
        {"entry.bindDescription", "登录已有邮箱或注册新邮箱，即可将此设备关联到账户并连接云端记忆。"},
        {"entry.bindTitle", "绑定邮箱"},
        {"entry.bindHint", "使用已有邮箱密码登录，或注册新邮箱并绑定此设备。"},
        {"entry.bindExisting", "已有邮箱"}, {"entry.bindRegister", "注册邮箱"},
        {"entry.backToGuest", "返回访客模式"},
        {"entry.bindSubmit", "登录并绑定此设备"},
        {"entry.bindRegisterSubmit", "注册邮箱并绑定设备"},
        {"entry.bindRegistrationSuccess", "邮箱已注册，请登录以完成此设备绑定。"},
        {"entry.guestPreparing", "正在为此设备准备访客身份…"},
        {"entry.password", "密码"}, {"entry.confirmPassword", "确认密码"},
        {"entry.passwordLength", "密码至少需要 8 个字符。"},
        {"entry.passwordMismatch", "两次输入的密码不一致。"},
        {"entry.continueGuest", "以访客继续"},
        {"entry.submitSignIn", "登录并进入平台"}, {"entry.submitRegister", "注册并继续"},
        {"entry.working", "正在连接…"},
        {"entry.registrationSuccess", "邮箱已注册。使用邮箱登录后，会为此设备建立 Memory MCP 连接。"},
        {"entry.cloudNote", "访客模式仅支持浏览页面，绑定邮箱后即可解锁全部操作并同步云端记忆。"},
        {"entry.guestBanner", "访客模式：当前仅支持浏览查看，无法执行操作；点击任意操作将跳转至绑定邮箱。"},
        {"entry.guestActionRequired", "访客模式仅支持浏览查看，请先绑定邮箱后再执行操作。"},
        {"sidebar.memoryCenter", "记忆中心"}, {"sidebar.graph", "记忆图谱"},
        {"sidebar.tasksSubtitle", "任务总览、运行记录与执行历史"},
        {"sidebar.agentsSubtitle", "权限、MCP 令牌与连接状态"},
        {"notifications.title", "通知中心"},
        {"sidebar.today", "今日"}, {"sidebar.records", "记录"},
        {"sidebar.taskMemory", "任务记忆"}, {"sidebar.experience", "经验"},
        {"sidebar.skills", "技能"}, {"sidebar.knowledge", "知识"},
        {"sidebar.evidence", "证据"}, {"sidebar.review", "审查"},
        {"sidebar.translate", "待翻译"}, {"sidebar.transfer", "迁移"},
        {"graph.all", "全域记忆"}, {"graph.tasks", "任务"},
        {"graph.experience", "经验"}, {"graph.skills", "技能"},
        {"graph.evidence", "证据"}, {"graph.knowledge", "知识"},
        {"graph.workflow", "工作流"}, {"graph.records", "记忆记录"}, {"graph.unknown", "未知类型"}, {"graph.loading", "正在加载记忆"},
        {"graph.loadingCount", "已加载 %1 / %2 条"},
        {"graph.empty", "暂无可展示的真实记忆"},
        {"graph.failed", "图谱加载失败"}, {"graph.retry", "重试"},
        {"graph.selectHint", "选择真实节点查看记忆详情"},
        {"graph.detail", "记忆详情"}, {"graph.summary", "内容摘要"},
        {"graph.allTypes", "全部"}, {"graph.filter", "按类型查看"},
        {"settings.title", "设置"}, {"settings.subtitle", "外观、语言、内部应用、账号连接与 Agent 权限"},
        {"settings.appearance", "外观"}, {"settings.followSystem", "跟随系统"},
        {"settings.light", "浅色"}, {"settings.dark", "深色"},
        {"settings.reduceMotion", "减少动态效果"}, {"settings.reduceMotionSystem", "系统辅助功能已启用"},
        {"settings.language", "界面语言"},
        {"settings.languageHint", "记忆内容默认以英文保存；界面语言不会改写原始记忆。"},
        {"settings.autoStart", "开机自启"},
        {"settings.autoStartHint", "登录系统时自动启动 MIPO HUB（支持 macOS / Windows / Linux）。"},
        {"settings.appManagement", "应用管理"}, {"settings.defaultApp", "默认打开应用"},
        {"settings.account", "邮箱与共享连接"}, {"settings.connected", "已连接"},
        {"settings.disconnected", "未登录"}, {"settings.refresh", "刷新状态"},
        {"settings.deviceBound", "当前设备已连接"}, {"settings.devicePending", "MCP 连接待重试"},
        {"settings.deviceLoginHint", "邮箱登录后自动连接"},
        {"settings.memoryConfig", "记忆中心配置"}, {"settings.agentMcp", "Agent 与 MCP"},
        {"settings.reviewSync", "审查与同步"}, {"settings.marketHint", "从顶部 MIPO 图标打开应用市场。"},
        {"market.title", "应用市场"}, {"market.subtitle", "平台发布、按账号授权；应用独立运行，不嵌入网页。"},
        {"market.installed", "已授权应用"}, {"market.refresh", "刷新"},
        {"market.install", "安装平台应用包"}, {"market.empty", "当前还没有平台应用。"},
        {"market.launch", "打开"}, {"market.uninstall", "卸载"},
        {"market.adminOnly", "应用由管理员授权后才可使用。"},
        {"activity.title", "MCP 操作记录"}, {"activity.refresh", "刷新记录"},
        {"activity.empty", "暂时没有 MCP 操作记录"},
        {"activity.unavailable", "未找到共享的 MIPO MCP 操作日志"},
        {"activity.privacy", "仅显示操作类型与按键；不会显示输入的正文。"},
        {"activity.mouseClick", "鼠标 · 点击"}, {"activity.mouseScroll", "鼠标 · 滚动"},
        {"activity.mouse", "鼠标操作"}, {"activity.keyboardPress", "键盘 · 按键"},
        {"activity.keyboardType", "键盘 · 输入"}, {"activity.keyboardFill", "键盘 · 填写"},
        {"activity.keyboard", "键盘操作"}, {"activity.success", "成功"},
        {"activity.failed", "失败"}, {"activity.chars", "%1 个字符，内容已隐藏"},
        {"translate.title", "待翻译记忆"},
        {"translate.description", "非英文记忆可在此提交英文版本；记忆原文会保留。"},
        {"translate.open", "打开翻译"}, {"translate.submitEnglish", "提交英文翻译"}
    };
}

QVariantMap englishCatalog()
{
    return {
        {"app.title", "MIPO HUB"}, {"nav.memory", "AI Memory"},
        {"nav.tasks", "Automation"}, {"nav.agents", "Agents"},
        {"nav.market", "App Market"}, {"nav.skillMarket", "Skill Market"}, {"nav.settings", "Settings"},
        {"nav.openApps", "Switch App"}, {"nav.account", "Sign-in and profile"},
        {"nav.refreshCurrentPage", "Refresh current page"},
        {"app.closeTitle", "Close MIPO?"},
        {"app.closeMessage", "You can minimize MIPO to the system tray and keep it running, or exit the app."},
        {"app.minimizeToTray", "Minimize to tray"}, {"app.quit", "Exit MIPO"},
        {"app.rememberCloseChoice", "Remember my choice and don't ask again"},
        {"app.minimizedToTrayToast", "MIPO HUB has been minimized to the system tray. Click the tray icon to reopen it anytime."},
        {"app.cancel", "Cancel"}, {"tray.open", "Open MIPO HUB"}, {"tray.quit", "Exit MIPO HUB"},
        {"update.restartNow", "Restart and install update"}, {"update.restarting", "Restarting to install…"},
        {"loading.title", "Loading…"},
        {"skills.installRequested", "Skill installation requested: %1"}, {"skills.search", "Search skills..."},
        {"skills.practical", "Practical tasks"},
        {"skills.allCatalog", "Full catalog"},
        {"skills.catalogTitle", "Featured skills"},
        {"skills.sourceNote", "Procedures curated by MIPO with references. Stars belong to the reference repositories."},
        {"skills.mipoCurated", "MIPO curated"},
        {"skills.category.all", "All categories"},
        {"skills.category.engineering", "Engineering"},
        {"skills.category.design", "UI and visual design"},
        {"skills.category.productivity", "Productivity"},
        {"skills.category.office", "Office and documents"},
        {"skills.category.architecture", "Architecture and documentation"},
        {"skills.category.devops", "DevOps and Deployment"},
        {"skills.category.data_ai", "AI and Data"},
        {"skills.category.security_qa", "Security and QA"},
        {"skills.loading", "Loading featured skills…"},
        {"skills.loadingDetail", "Preparing practical tasks and reference procedures"},
        {"apps.queueTitle", "Install queue · up to 3 at a time"},
        {"apps.installSelected", "Install selected"},
        {"apps.clearSelection", "Clear selection"},
        {"apps.inQueue", "Queued"},
        {"apps.retryInstall", "Retry"},
        {"apps.resumeInstall", "Resume"},
        {"apps.invalidInstallReply", "The installer returned a mismatched job"},
        {"apps.install.queued", "Waiting in queue"},
        {"apps.install.starting", "Preparing"},
        {"apps.install.running", "Downloading and installing"},
        {"apps.install.cancelling", "Cancelling"},
        {"apps.install.complete", "Installed"},
        {"apps.install.failed", "Installation failed"},
        {"apps.install.cancelled", "Cancelled"},
        {"apps.loadFailed", "Could not load the app interface"}, {"apps.createFailed", "Could not create the app component. See the app log."},
        {"apps.reload", "Reload"}, {"apps.backToMarket", "Back to apps"},
        {"entry.platform", "Memory and apps platform"},
        {"entry.headline", "Set up your MIPO HUB workspace"},
        {"entry.description", "Capture tasks, experience, and knowledge as searchable AI memory you can reuse in future work."},
        {"entry.welcome", "Welcome to MIPO"},
        {"entry.choiceHint", "Choose how you would like to enter MIPO."},
        {"entry.language", "Language"}, {"entry.systemLanguage", "Follow system"},
        {"entry.signIn", "Sign in with email"}, {"entry.register", "Register email"},
        {"entry.createAccount", "Register email"}, {"entry.back", "Back"},
        {"entry.username", "Username (profile only)"}, {"entry.usernameOrEmail", "Email"},
        {"entry.displayName", "Username"}, {"entry.email", "Email"},
        {"entry.verificationCode", "Email verification code"},
        {"entry.sendVerificationCode", "Send code"},
        {"entry.passwordLogin", "Password"},
        {"entry.registerBind", "Register & bind"},
        {"entry.verificationSent", "If this email can register, a code has been sent. Check your inbox."},
        {"entry.bindEmail", "Bind email"},
        {"entry.bindHeadline", "Link this device to an email"},
        {"entry.bindDescription", "Sign in with an existing email or register a new one to link this device and connect cloud memory."},
        {"entry.bindTitle", "Bind email"},
        {"entry.bindHint", "Sign in with an existing email and password, or register a new email to link this device."},
        {"entry.bindExisting", "Existing email"}, {"entry.bindRegister", "Register email"},
        {"entry.backToGuest", "Back to guest mode"},
        {"entry.bindSubmit", "Sign in and link this device"},
        {"entry.bindRegisterSubmit", "Register email and link device"},
        {"entry.bindRegistrationSuccess", "Email registered. Sign in to finish linking this device."},
        {"entry.guestPreparing", "Preparing guest access for this device…"},
        {"entry.password", "Password"}, {"entry.confirmPassword", "Confirm password"},
        {"entry.passwordLength", "Password must be at least 8 characters."},
        {"entry.passwordMismatch", "The passwords do not match."},
        {"entry.continueGuest", "Continue as guest"},
        {"entry.submitSignIn", "Sign in and continue"}, {"entry.submitRegister", "Register and continue"},
        {"entry.working", "Connecting…"},
        {"entry.registrationSuccess", "Email registered. Sign in with it to connect this device to Memory MCP."},
        {"entry.cloudNote", "Guest mode is view-only. Bind an email anytime to unlock all actions and cloud memory sync."},
        {"entry.guestBanner", "Guest mode: read-only preview. Any action will redirect to bind an email."},
        {"entry.guestActionRequired", "Guest mode is view-only. Please bind an email before performing actions."},
        {"sidebar.memoryCenter", "Memory Center"}, {"sidebar.graph", "Memory Graph"},
        {"sidebar.tasksSubtitle", "Task overview, runs, and execution history"},
        {"sidebar.agentsSubtitle", "Permissions, MCP tokens, and connections"},
        {"notifications.title", "Notifications"},
        {"sidebar.today", "Today"}, {"sidebar.records", "Records"},
        {"sidebar.taskMemory", "Task Memory"}, {"sidebar.experience", "Experiences"},
        {"sidebar.skills", "Skills"}, {"sidebar.knowledge", "Knowledge"},
        {"sidebar.evidence", "Evidence"}, {"sidebar.review", "Review"},
        {"sidebar.translate", "Translation"}, {"sidebar.transfer", "Transfer"},
        {"graph.all", "All memories"}, {"graph.tasks", "Tasks"}, {"graph.unknown", "Unknown type"},
        {"graph.experience", "Experiences"}, {"graph.skills", "Skills"},
        {"graph.evidence", "Evidence"}, {"graph.knowledge", "Knowledge"},
        {"graph.workflow", "Workflows"}, {"graph.records", "Records"}, {"graph.loading", "Loading memories"},
        {"graph.loadingCount", "Loaded %1 / %2"}, {"graph.empty", "No real memories to display"},
        {"graph.failed", "Graph failed to load"}, {"graph.retry", "Retry"},
        {"graph.selectHint", "Select a real node to view its details"},
        {"graph.detail", "Memory details"}, {"graph.summary", "Summary"},
        {"graph.allTypes", "All"}, {"graph.filter", "Filter by type"},
        {"settings.title", "Settings"}, {"settings.subtitle", "Appearance, language, local apps, account and Agent access"},
        {"settings.appearance", "Appearance"}, {"settings.followSystem", "System"},
        {"settings.light", "Light"}, {"settings.dark", "Dark"},
        {"settings.reduceMotion", "Reduce motion"}, {"settings.reduceMotionSystem", "Enabled in system accessibility settings"},
        {"settings.language", "Interface language"},
        {"settings.languageHint", "Memories are stored in English by default; the UI language does not change source memories."},
        {"settings.autoStart", "Launch at startup"},
        {"settings.autoStartHint", "Automatically launch MIPO HUB when you sign in to your system."},
        {"settings.appManagement", "App management"}, {"settings.defaultApp", "Default app"},
        {"settings.account", "Account and shared connection"}, {"settings.connected", "Connected"},
        {"settings.disconnected", "Signed out"}, {"settings.refresh", "Refresh status"},
        {"settings.deviceBound", "Bound to account"}, {"settings.devicePending", "Device binding will retry"},
        {"settings.deviceLoginHint", "Sign in to bind this device"},
        {"settings.memoryConfig", "Memory settings"}, {"settings.agentMcp", "Agents and MCP"},
        {"settings.reviewSync", "Review and sync"}, {"settings.marketHint", "Open the app market from the MIPO menu."},
        {"market.title", "App Market"}, {"market.subtitle", "Platform-published apps with account-based access. Run independently without embedded web pages."},
        {"market.installed", "Authorized apps"}, {"market.refresh", "Refresh"},
        {"market.install", "Install platform app"}, {"market.empty", "No platform apps are installed."},
        {"market.launch", "Open"}, {"market.uninstall", "Uninstall"},
        {"market.adminOnly", "Apps are available only after administrator authorization."},
        {"activity.title", "MCP Activity"}, {"activity.refresh", "Refresh"},
        {"activity.empty", "No MCP activity yet"},
        {"activity.unavailable", "Shared MIPO MCP activity log was not found"},
        {"activity.privacy", "Only action types and keys are shown; typed content is hidden."},
        {"activity.mouseClick", "Mouse · Click"}, {"activity.mouseScroll", "Mouse · Scroll"},
        {"activity.mouse", "Mouse action"}, {"activity.keyboardPress", "Keyboard · Key press"},
        {"activity.keyboardType", "Keyboard · Type"}, {"activity.keyboardFill", "Keyboard · Fill"},
        {"activity.keyboard", "Keyboard action"}, {"activity.success", "Succeeded"},
        {"activity.failed", "Failed"}, {"activity.chars", "%1 characters, content hidden"},
        {"translate.title", "Memories to translate"},
        {"translate.description", "Submit an English version for non-English memories. The original is preserved."},
        {"translate.open", "Open translation"}, {"translate.submitEnglish", "Submit English translation"}
    };
}

QVariantMap japaneseCatalog()
{
    auto map = englishCatalog();
    map.insert("nav.memory", "AIメモリ");
    map.insert("nav.tasks", "自動化タスク");
    map.insert("nav.agents", "Agent管理");
    map.insert("nav.market", "アプリマーケット");
    map.insert("nav.skillMarket", "スキルマーケット");
    map.insert("nav.settings", "設定");
    map.insert("nav.openApps", "アプリを切り替え");
    map.insert("sidebar.memoryCenter", "メモリセンター");
    map.insert("sidebar.graph", "メモリグラフ");
    map.insert("sidebar.today", "今日");
    map.insert("sidebar.records", "記録");
    map.insert("sidebar.skills", "スキル");
    map.insert("sidebar.knowledge", "ナレッジ");
    map.insert("graph.all", "すべてのメモリ");
    map.insert("graph.loading", "メモリを読み込み中");
    map.insert("graph.failed", "グラフを読み込めません");
    map.insert("settings.title", "設定");
    map.insert("settings.appearance", "外観");
    map.insert("settings.language", "表示言語");
    map.insert("market.title", "ローカルアプリマーケット");
    map.insert("activity.title", "MCP 操作履歴");
    map.insert("translate.title", "翻訳が必要なメモリ");
    return map;
}

QVariantMap windowLocalePatch(const QString &language)
{
    if (language == QStringLiteral("zh-TW")) return {
        {"app.closeTitle", "要關閉 MIPO 嗎？"},
        {"app.closeMessage", "您可以將 MIPO 最小化至系統匣並保持執行，或結束應用程式。"},
        {"app.minimizeToTray", "最小化至系統匣"}, {"app.quit", "結束 MIPO"},
        {"app.cancel", "取消"}, {"tray.open", "開啟 MIPO HUB"}, {"tray.quit", "結束 MIPO HUB"}
    };
    if (language == QStringLiteral("ja")) return {
        {"app.closeTitle", "MIPO を終了しますか？"},
        {"app.closeMessage", "MIPO をシステムトレイに最小化して起動したままにするか、アプリを終了できます。"},
        {"app.minimizeToTray", "トレイに最小化"}, {"app.quit", "MIPO を終了"},
        {"app.cancel", "キャンセル"}, {"tray.open", "MIPO HUB を開く"}, {"tray.quit", "MIPO HUB を終了"}
    };
    if (language == QStringLiteral("ko")) return {
        {"app.closeTitle", "MIPO를 종료할까요?"},
        {"app.closeMessage", "MIPO를 시스템 트레이로 최소화해 계속 실행하거나 앱을 종료할 수 있습니다."},
        {"app.minimizeToTray", "트레이로 최소화"}, {"app.quit", "MIPO 종료"},
        {"app.cancel", "취소"}, {"tray.open", "MIPO HUB 열기"}, {"tray.quit", "MIPO HUB 종료"}
    };
    if (language == QStringLiteral("fr")) return {
        {"app.closeTitle", "Fermer MIPO ?"},
        {"app.closeMessage", "Réduisez MIPO dans la zone de notification pour le laisser actif, ou quittez l’application."},
        {"app.minimizeToTray", "Réduire dans la zone de notification"}, {"app.quit", "Quitter MIPO"},
        {"app.cancel", "Annuler"}, {"tray.open", "Ouvrir MIPO HUB"}, {"tray.quit", "Quitter MIPO HUB"}
    };
    if (language == QStringLiteral("de")) return {
        {"app.closeTitle", "MIPO schließen?"},
        {"app.closeMessage", "MIPO kann im Infobereich weiterlaufen oder vollständig beendet werden."},
        {"app.minimizeToTray", "Im Infobereich minimieren"}, {"app.quit", "MIPO beenden"},
        {"app.cancel", "Abbrechen"}, {"tray.open", "MIPO HUB öffnen"}, {"tray.quit", "MIPO HUB beenden"}
    };
    if (language == QStringLiteral("es")) return {
        {"app.closeTitle", "¿Cerrar MIPO?"},
        {"app.closeMessage", "Puedes minimizar MIPO a la bandeja del sistema para mantenerlo activo o salir de la aplicación."},
        {"app.minimizeToTray", "Minimizar a la bandeja"}, {"app.quit", "Salir de MIPO"},
        {"app.cancel", "Cancelar"}, {"tray.open", "Abrir MIPO HUB"}, {"tray.quit", "Salir de MIPO HUB"}
    };
    if (language == QStringLiteral("pt-BR")) return {
        {"app.closeTitle", "Fechar o MIPO?"},
        {"app.closeMessage", "Minimize o MIPO para a bandeja do sistema para mantê-lo ativo ou encerre o aplicativo."},
        {"app.minimizeToTray", "Minimizar para a bandeja"}, {"app.quit", "Sair do MIPO"},
        {"app.cancel", "Cancelar"}, {"tray.open", "Abrir o MIPO HUB"}, {"tray.quit", "Sair do MIPO HUB"}
    };
    if (language == QStringLiteral("ru")) return {
        {"app.closeTitle", "Закрыть MIPO?"},
        {"app.closeMessage", "Можно свернуть MIPO в системный трей, чтобы оно продолжало работать, или завершить приложение."},
        {"app.minimizeToTray", "Свернуть в трей"}, {"app.quit", "Выйти из MIPO"},
        {"app.cancel", "Отмена"}, {"tray.open", "Открыть MIPO HUB"}, {"tray.quit", "Выйти из MIPO HUB"}
    };
    return {};
}

QVariantMap localePatch(const QString &language)
{
    if (language == QStringLiteral("zh-TW")) return {
        {"nav.memory", "AI 記憶"}, {"nav.tasks", "自動化任務"}, {"nav.agents", "Agent 管理"},
        {"nav.market", "應用程式市集"}, {"nav.skillMarket", "技能市集"}, {"nav.settings", "設定"}, {"nav.openApps", "切換應用程式"}, {"sidebar.memoryCenter", "記憶中心"},
        {"sidebar.graph", "記憶圖譜"}, {"sidebar.today", "今日"}, {"sidebar.records", "記錄"},
        {"sidebar.taskMemory", "任務記憶"}, {"sidebar.experience", "經驗"}, {"sidebar.skills", "技能"},
        {"sidebar.knowledge", "知識"}, {"sidebar.evidence", "證據"}, {"sidebar.review", "審查"},
        {"sidebar.translate", "待翻譯"}, {"sidebar.transfer", "移轉"}, {"graph.all", "全域記憶"},
        {"graph.tasks", "任務"}, {"graph.experience", "經驗"}, {"graph.skills", "技能"},
        {"graph.evidence", "證據"}, {"graph.knowledge", "知識"}, {"graph.workflow", "工作流程"},
        {"settings.title", "設定"}, {"settings.language", "介面語言"}, {"market.title", "本機應用程式市集"},
        {"activity.title", "MCP 操作記錄"}, {"translate.title", "待翻譯記憶"}
    };
    if (language == QStringLiteral("ko")) return {
        {"nav.memory", "AI 메모리"}, {"nav.tasks", "자동화 작업"}, {"nav.agents", "Agent 관리"},
        {"nav.market", "앱 마켓"}, {"nav.skillMarket", "스킬 마켓"}, {"nav.settings", "설정"}, {"nav.openApps", "앱 전환"}, {"sidebar.memoryCenter", "메모리 센터"},
        {"sidebar.graph", "메모리 그래프"}, {"sidebar.today", "오늘"}, {"sidebar.records", "기록"},
        {"sidebar.taskMemory", "작업 메모리"}, {"sidebar.experience", "경험"}, {"sidebar.skills", "스킬"},
        {"sidebar.knowledge", "지식"}, {"sidebar.evidence", "근거"}, {"sidebar.review", "검토"},
        {"sidebar.translate", "번역 대기"}, {"sidebar.transfer", "가져오기/내보내기"}, {"graph.all", "전체 메모리"},
        {"graph.tasks", "작업"}, {"graph.experience", "경험"}, {"graph.skills", "스킬"},
        {"graph.evidence", "근거"}, {"graph.knowledge", "지식"}, {"graph.workflow", "워크플로"},
        {"settings.title", "설정"}, {"settings.language", "인터페이스 언어"}, {"market.title", "로컬 앱 마켓"},
        {"activity.title", "MCP 활동 기록"}, {"translate.title", "번역할 메모리"}
    };
    if (language == QStringLiteral("fr")) return {
        {"nav.memory", "Mémoire IA"}, {"nav.tasks", "Automatisation"}, {"nav.agents", "Agents"},
        {"nav.market", "Marché d’applications"}, {"nav.skillMarket", "Marché des compétences"}, {"nav.settings", "Paramètres"}, {"nav.openApps", "Changer d’app"}, {"sidebar.memoryCenter", "Centre mémoire"},
        {"sidebar.graph", "Graphe mémoire"}, {"sidebar.today", "Aujourd’hui"}, {"sidebar.records", "Enregistrements"},
        {"sidebar.taskMemory", "Mémoire des tâches"}, {"sidebar.experience", "Expériences"}, {"sidebar.skills", "Compétences"},
        {"sidebar.knowledge", "Connaissances"}, {"sidebar.evidence", "Preuves"}, {"sidebar.review", "Révision"},
        {"sidebar.translate", "À traduire"}, {"sidebar.transfer", "Transfert"}, {"graph.all", "Toutes les mémoires"},
        {"graph.tasks", "Tâches"}, {"graph.experience", "Expériences"}, {"graph.skills", "Compétences"},
        {"graph.evidence", "Preuves"}, {"graph.knowledge", "Connaissances"}, {"graph.workflow", "Flux de travail"},
        {"settings.title", "Paramètres"}, {"settings.language", "Langue de l’interface"}, {"market.title", "Marché local d’applications"},
        {"activity.title", "Activité MCP"}, {"translate.title", "Mémoires à traduire"}
    };
    if (language == QStringLiteral("de")) return {
        {"nav.memory", "KI-Gedächtnis"}, {"nav.tasks", "Automatisierung"}, {"nav.agents", "Agenten"},
        {"nav.market", "App-Markt"}, {"nav.skillMarket", "Skill-Markt"}, {"nav.settings", "Einstellungen"}, {"nav.openApps", "App wechseln"}, {"sidebar.memoryCenter", "Gedächtniszentrum"},
        {"sidebar.graph", "Gedächtnisgraph"}, {"sidebar.today", "Heute"}, {"sidebar.records", "Einträge"},
        {"sidebar.taskMemory", "Aufgabengedächtnis"}, {"sidebar.experience", "Erfahrungen"}, {"sidebar.skills", "Fähigkeiten"},
        {"sidebar.knowledge", "Wissen"}, {"sidebar.evidence", "Belege"}, {"sidebar.review", "Prüfung"},
        {"sidebar.translate", "Übersetzung"}, {"sidebar.transfer", "Übertragung"}, {"graph.all", "Alle Erinnerungen"},
        {"graph.tasks", "Aufgaben"}, {"graph.experience", "Erfahrungen"}, {"graph.skills", "Fähigkeiten"},
        {"graph.evidence", "Belege"}, {"graph.knowledge", "Wissen"}, {"graph.workflow", "Arbeitsabläufe"},
        {"settings.title", "Einstellungen"}, {"settings.language", "Oberflächensprache"}, {"market.title", "Lokaler App-Markt"},
        {"activity.title", "MCP-Aktivitäten"}, {"translate.title", "Zu übersetzende Erinnerungen"}
    };
    if (language == QStringLiteral("es")) return {
        {"nav.memory", "Memoria IA"}, {"nav.tasks", "Automatización"}, {"nav.agents", "Agentes"},
        {"nav.market", "Mercado de aplicaciones"}, {"nav.skillMarket", "Mercado de skills"}, {"nav.settings", "Configuración"}, {"nav.openApps", "Cambiar de app"}, {"sidebar.memoryCenter", "Centro de memoria"},
        {"sidebar.graph", "Grafo de memoria"}, {"sidebar.today", "Hoy"}, {"sidebar.records", "Registros"},
        {"sidebar.taskMemory", "Memoria de tareas"}, {"sidebar.experience", "Experiencias"}, {"sidebar.skills", "Habilidades"},
        {"sidebar.knowledge", "Conocimiento"}, {"sidebar.evidence", "Evidencias"}, {"sidebar.review", "Revisión"},
        {"sidebar.translate", "Por traducir"}, {"sidebar.transfer", "Transferencia"}, {"graph.all", "Todas las memorias"},
        {"graph.tasks", "Tareas"}, {"graph.experience", "Experiencias"}, {"graph.skills", "Habilidades"},
        {"graph.evidence", "Evidencias"}, {"graph.knowledge", "Conocimiento"}, {"graph.workflow", "Flujos de trabajo"},
        {"settings.title", "Configuración"}, {"settings.language", "Idioma de la interfaz"}, {"market.title", "Mercado local de aplicaciones"},
        {"activity.title", "Actividad MCP"}, {"translate.title", "Memorias por traducir"}
    };
    if (language == QStringLiteral("pt-BR")) return {
        {"nav.memory", "Memória IA"}, {"nav.tasks", "Automação"}, {"nav.agents", "Agentes"},
        {"nav.market", "Loja de aplicativos"}, {"nav.skillMarket", "Mercado de skills"}, {"nav.settings", "Configurações"}, {"nav.openApps", "Alternar app"}, {"sidebar.memoryCenter", "Central de memória"},
        {"sidebar.graph", "Grafo de memória"}, {"sidebar.today", "Hoje"}, {"sidebar.records", "Registros"},
        {"sidebar.taskMemory", "Memória de tarefas"}, {"sidebar.experience", "Experiências"}, {"sidebar.skills", "Habilidades"},
        {"sidebar.knowledge", "Conhecimento"}, {"sidebar.evidence", "Evidências"}, {"sidebar.review", "Revisão"},
        {"sidebar.translate", "Para traduzir"}, {"sidebar.transfer", "Transferência"}, {"graph.all", "Todas as memórias"},
        {"graph.tasks", "Tarefas"}, {"graph.experience", "Experiências"}, {"graph.skills", "Habilidades"},
        {"graph.evidence", "Evidências"}, {"graph.knowledge", "Conhecimento"}, {"graph.workflow", "Fluxos de trabalho"},
        {"settings.title", "Configurações"}, {"settings.language", "Idioma da interface"}, {"market.title", "Loja local de aplicativos"},
        {"activity.title", "Atividade MCP"}, {"translate.title", "Memórias para traduzir"}
    };
    if (language == QStringLiteral("ru")) return {
        {"nav.memory", "Память ИИ"}, {"nav.tasks", "Автоматизация"}, {"nav.agents", "Агенты"},
        {"nav.market", "Магазин приложений"}, {"nav.skillMarket", "Каталог навыков"}, {"nav.settings", "Настройки"}, {"nav.openApps", "Переключить приложение"}, {"sidebar.memoryCenter", "Центр памяти"},
        {"sidebar.graph", "Граф памяти"}, {"sidebar.today", "Сегодня"}, {"sidebar.records", "Записи"},
        {"sidebar.taskMemory", "Память задач"}, {"sidebar.experience", "Опыт"}, {"sidebar.skills", "Навыки"},
        {"sidebar.knowledge", "Знания"}, {"sidebar.evidence", "Доказательства"}, {"sidebar.review", "Проверка"},
        {"sidebar.translate", "Ожидают перевода"}, {"sidebar.transfer", "Перенос"}, {"graph.all", "Вся память"},
        {"graph.tasks", "Задачи"}, {"graph.experience", "Опыт"}, {"graph.skills", "Навыки"},
        {"graph.evidence", "Доказательства"}, {"graph.knowledge", "Знания"}, {"graph.workflow", "Рабочие процессы"},
        {"settings.title", "Настройки"}, {"settings.language", "Язык интерфейса"}, {"market.title", "Локальный магазин приложений"},
        {"activity.title", "Активность MCP"}, {"translate.title", "Память для перевода"}
    };
    return {};
}

QVariantMap loginLocalePatch(const QString &language)
{
    if (language == QStringLiteral("zh-TW")) return {
        {"entry.language", "介面語言"}, {"entry.systemLanguage", "跟隨系統"},
        {"entry.platform", "記憶與應用程式平台"}, {"entry.headline", "開始使用 MIPO HUB 工作空間"},
        {"entry.description", "整理任務、經驗與知識，讓工作成果成為可搜尋、可重複使用的 AI 記憶。"},
        {"entry.welcome", "歡迎使用 MIPO"}, {"entry.bindHeadline", "將此裝置連結至電子郵件"},
        {"entry.bindDescription", "登入現有電子郵件或註冊新電子郵件，將此裝置連結至帳戶。"},
        {"entry.bindHint", "使用現有電子郵件與密碼登入，或註冊新電子郵件並連結此裝置。"},
        {"entry.bindExisting", "已有電子郵件"}, {"entry.username", "使用者名稱（僅供個人資料顯示）"},
        {"entry.signIn", "電子郵件登入"}, {"entry.register", "註冊電子郵件"},
        {"entry.createAccount", "註冊電子郵件"}, {"entry.back", "返回"},
        {"entry.email", "電子郵件"}, {"entry.password", "密碼"},
        {"entry.confirmPassword", "確認密碼"}, {"entry.passwordLength", "密碼至少需要 8 個字元。"},
        {"entry.passwordMismatch", "兩次輸入的密碼不一致。"},
        {"entry.verificationCode", "電子郵件驗證碼"}, {"entry.sendVerificationCode", "發送驗證碼"},
        {"entry.passwordLogin", "密碼登入"}, {"entry.registerBind", "註冊並綁定"},
        {"entry.bindTitle", "綁定電子郵件"}, {"entry.backToGuest", "返回訪客模式"},
        {"entry.bindRegisterSubmit", "註冊電子郵件並連結裝置"},
        {"entry.submitSignIn", "登入並進入平台"}, {"entry.submitRegister", "註冊並繼續"},
        {"entry.bindSubmit", "登入並連結此裝置"}, {"entry.continueGuest", "以訪客繼續"},
        {"entry.working", "正在連線…"}, {"entry.registrationSuccess", "電子郵件已註冊，登入後即可連結此裝置。"},
        {"entry.bindRegistrationSuccess", "電子郵件已註冊，請登入以完成裝置連結。"},
        {"entry.cloudNote", "訪客模式僅支援瀏覽，連結電子郵件後即可操作並同步記憶。"},
        {"entry.guestBanner", "訪客模式：目前僅支援瀏覽查看，無法執行操作；點擊任意操作將跳轉至綁定電子郵件。"},
        {"entry.guestActionRequired", "訪客模式僅支援瀏覽查看，請先綁定電子郵件後再操作。"},
        {"entry.guestPreparing", "正在為此裝置準備訪客身分…"}
    };
    if (language == QStringLiteral("ja")) return {
        {"entry.language", "表示言語"}, {"entry.systemLanguage", "システムに合わせる"},
        {"entry.platform", "メモリとアプリのプラットフォーム"}, {"entry.headline", "MIPO HUB ワークスペースを始めましょう"},
        {"entry.description", "タスク、経験、知識を検索・再利用できる AI メモリとして蓄積します。"},
        {"entry.welcome", "MIPO へようこそ"}, {"entry.bindHeadline", "このデバイスをメールにリンク"},
        {"entry.bindDescription", "既存のメールでログインするか、新規登録してこのデバイスをアカウントにリンクします。"},
        {"entry.bindHint", "既存のメールとパスワードでログインするか、新規登録してこのデバイスをリンクしてください。"},
        {"entry.bindExisting", "登録済みメール"}, {"entry.username", "ユーザー名（プロフィール表示用）"},
        {"entry.signIn", "メールでログイン"}, {"entry.register", "メールで登録"},
        {"entry.createAccount", "メールで登録"}, {"entry.back", "戻る"},
        {"entry.email", "メールアドレス"}, {"entry.password", "パスワード"},
        {"entry.confirmPassword", "パスワードを確認"}, {"entry.passwordLength", "パスワードは8文字以上にしてください。"},
        {"entry.passwordMismatch", "パスワードが一致しません。"},
        {"entry.verificationCode", "メール認証コード"}, {"entry.sendVerificationCode", "認証コードを送信"},
        {"entry.passwordLogin", "パスワード"}, {"entry.registerBind", "登録して紐付け"},
        {"entry.bindTitle", "メールを紐付け"}, {"entry.backToGuest", "ゲストに戻る"},
        {"entry.bindRegisterSubmit", "登録してこの端末をリンク"},
        {"entry.submitSignIn", "ログインして続行"}, {"entry.submitRegister", "登録して続行"},
        {"entry.bindSubmit", "ログインしてこの端末をリンク"}, {"entry.continueGuest", "ゲストとして続行"},
        {"entry.working", "接続中…"}, {"entry.registrationSuccess", "登録しました。ログインしてこの端末をリンクしてください。"},
        {"entry.bindRegistrationSuccess", "登録しました。この端末をリンクするにはログインしてください。"},
        {"entry.cloudNote", "ゲストモードは閲覧専用です。メールをリンクすると操作と同期が利用できます。"},
        {"entry.guestBanner", "ゲストモード：閲覧専用です。操作するとメールの紐付け画面へ移動します。"},
        {"entry.guestActionRequired", "ゲストモードは閲覧専用です。操作前にメールを紐付けてください。"},
        {"entry.guestPreparing", "この端末のゲストアクセスを準備中…"}
    };
    if (language == QStringLiteral("ko")) return {
        {"entry.language", "인터페이스 언어"}, {"entry.systemLanguage", "시스템 설정 사용"},
        {"entry.platform", "메모리 및 앱 플랫폼"}, {"entry.headline", "MIPO HUB 작업 공간 시작하기"},
        {"entry.description", "작업, 경험, 지식을 검색하고 재사용할 수 있는 AI 메모리로 저장하세요."},
        {"entry.welcome", "MIPO에 오신 것을 환영합니다"}, {"entry.bindHeadline", "이 기기를 이메일에 연결"},
        {"entry.bindDescription", "기존 이메일로 로그인하거나 새 이메일을 등록해 이 기기를 계정에 연결하세요."},
        {"entry.bindHint", "기존 이메일과 비밀번호로 로그인하거나 새 이메일을 등록해 이 기기를 연결하세요."},
        {"entry.bindExisting", "기존 이메일"}, {"entry.username", "사용자 이름 (프로필 표시용)"},
        {"entry.signIn", "이메일 로그인"}, {"entry.register", "이메일 가입"},
        {"entry.createAccount", "이메일 가입"}, {"entry.back", "뒤로"},
        {"entry.email", "이메일"}, {"entry.password", "비밀번호"},
        {"entry.confirmPassword", "비밀번호 확인"}, {"entry.passwordLength", "비밀번호는 8자 이상이어야 합니다."},
        {"entry.passwordMismatch", "비밀번호가 일치하지 않습니다."},
        {"entry.verificationCode", "이메일 인증 코드"}, {"entry.sendVerificationCode", "인증 코드 보내기"},
        {"entry.passwordLogin", "비밀번호 로그인"}, {"entry.registerBind", "가입 후 연결"},
        {"entry.bindTitle", "이메일 연결"}, {"entry.backToGuest", "게스트로 돌아가기"},
        {"entry.bindRegisterSubmit", "가입하고 기기 연결"},
        {"entry.submitSignIn", "로그인하고 계속"}, {"entry.submitRegister", "가입하고 계속"},
        {"entry.bindSubmit", "로그인하고 이 기기 연결"}, {"entry.continueGuest", "게스트로 계속"},
        {"entry.working", "연결 중…"}, {"entry.registrationSuccess", "가입이 완료되었습니다. 로그인해 이 기기를 연결하세요."},
        {"entry.bindRegistrationSuccess", "가입이 완료되었습니다. 이 기기를 연결하려면 로그인하세요."},
        {"entry.cloudNote", "게스트 모드는 보기 전용입니다. 이메일을 연결하면 모든 작업과 동기화를 사용할 수 있습니다."},
        {"entry.guestBanner", "게스트 모드: 보기 전용입니다. 작업을 실행하면 이메일 연결 화면으로 이동합니다."},
        {"entry.guestActionRequired", "게스트 모드는 보기 전용입니다. 작업하려면 먼저 이메일을 연결해 주세요."},
        {"entry.guestPreparing", "이 기기의 게스트 액세스를 준비하는 중…"}
    };
    if (language == QStringLiteral("fr")) return {
        {"entry.language", "Langue"}, {"entry.systemLanguage", "Langue du système"},
        {"entry.platform", "Plateforme de mémoire et d’applications"}, {"entry.headline", "Configurez votre espace MIPO HUB"},
        {"entry.description", "Conservez tâches, expériences et connaissances dans une mémoire IA consultable et réutilisable."},
        {"entry.welcome", "Bienvenue sur MIPO"}, {"entry.bindHeadline", "Associer cet appareil à un e-mail"},
        {"entry.bindDescription", "Connectez-vous avec un e-mail existant ou inscrivez-en un pour associer cet appareil."},
        {"entry.bindHint", "Connectez-vous avec un e-mail et un mot de passe existants, ou inscrivez-en un pour associer cet appareil."},
        {"entry.bindExisting", "E-mail existant"}, {"entry.username", "Nom d’utilisateur (profil uniquement)"},
        {"entry.signIn", "Connexion par e-mail"}, {"entry.register", "Inscription par e-mail"},
        {"entry.createAccount", "Inscription par e-mail"}, {"entry.back", "Retour"},
        {"entry.email", "E-mail"}, {"entry.password", "Mot de passe"},
        {"entry.confirmPassword", "Confirmer le mot de passe"}, {"entry.passwordLength", "Le mot de passe doit contenir au moins 8 caractères."},
        {"entry.passwordMismatch", "Les mots de passe ne correspondent pas."},
        {"entry.verificationCode", "Code de vérification"}, {"entry.sendVerificationCode", "Envoyer le code"},
        {"entry.passwordLogin", "Mot de passe"}, {"entry.registerBind", "Inscrire et lier"},
        {"entry.bindTitle", "Lier un e-mail"}, {"entry.backToGuest", "Retour au mode invité"},
        {"entry.bindRegisterSubmit", "Inscrire et associer l’appareil"},
        {"entry.submitSignIn", "Se connecter et continuer"}, {"entry.submitRegister", "S’inscrire et continuer"},
        {"entry.bindSubmit", "Se connecter et associer cet appareil"}, {"entry.continueGuest", "Continuer en invité"},
        {"entry.working", "Connexion…"}, {"entry.registrationSuccess", "Adresse inscrite. Connectez-vous pour associer cet appareil."},
        {"entry.bindRegistrationSuccess", "Adresse inscrite. Connectez-vous pour terminer l’association."},
        {"entry.cloudNote", "Le mode invité est en lecture seule. Liez un e-mail pour agir et synchroniser la mémoire."},
        {"entry.guestBanner", "Mode invité : lecture seule. Toute action redirige vers la liaison d’e-mail."},
        {"entry.guestActionRequired", "Le mode invité est en lecture seule. Veuillez lier un e-mail avant d’agir."},
        {"entry.guestPreparing", "Préparation de l’accès invité pour cet appareil…"}
    };
    if (language == QStringLiteral("de")) return {
        {"entry.language", "Sprache"}, {"entry.systemLanguage", "Systemsprache"},
        {"entry.platform", "Plattform für Gedächtnis und Apps"}, {"entry.headline", "Richten Sie Ihren MIPO HUB Arbeitsbereich ein"},
        {"entry.description", "Sammeln Sie Aufgaben, Erfahrungen und Wissen als durchsuchbares, wiederverwendbares KI-Gedächtnis."},
        {"entry.welcome", "Willkommen bei MIPO"}, {"entry.bindHeadline", "Dieses Gerät mit einer E-Mail verknüpfen"},
        {"entry.bindDescription", "Melden Sie sich mit einer bestehenden E-Mail an oder registrieren Sie eine, um dieses Gerät zu verknüpfen."},
        {"entry.bindHint", "Melden Sie sich mit E-Mail und Passwort an oder registrieren Sie eine neue E-Mail für dieses Gerät."},
        {"entry.bindExisting", "Vorhandene E-Mail"}, {"entry.username", "Benutzername (nur fürs Profil)"},
        {"entry.signIn", "Mit E-Mail anmelden"}, {"entry.register", "E-Mail registrieren"},
        {"entry.createAccount", "E-Mail registrieren"}, {"entry.back", "Zurück"},
        {"entry.email", "E-Mail"}, {"entry.password", "Passwort"},
        {"entry.confirmPassword", "Passwort bestätigen"}, {"entry.passwordLength", "Das Passwort muss mindestens 8 Zeichen lang sein."},
        {"entry.passwordMismatch", "Die Passwörter stimmen nicht überein."},
        {"entry.verificationCode", "E-Mail-Code"}, {"entry.sendVerificationCode", "Code senden"},
        {"entry.passwordLogin", "Passwort"}, {"entry.registerBind", "Registrieren und verbinden"},
        {"entry.bindTitle", "E-Mail verbinden"}, {"entry.backToGuest", "Zurück zum Gastmodus"},
        {"entry.bindRegisterSubmit", "E-Mail registrieren und Gerät verknüpfen"},
        {"entry.submitSignIn", "Anmelden und fortfahren"}, {"entry.submitRegister", "Registrieren und fortfahren"},
        {"entry.bindSubmit", "Anmelden und Gerät verknüpfen"}, {"entry.continueGuest", "Als Gast fortfahren"},
        {"entry.working", "Verbindung wird hergestellt…"}, {"entry.registrationSuccess", "E-Mail registriert. Melden Sie sich an, um dieses Gerät zu verknüpfen."},
        {"entry.bindRegistrationSuccess", "E-Mail registriert. Melden Sie sich an, um die Geräteverknüpfung abzuschließen."},
        {"entry.cloudNote", "Der Gastmodus ist schreibgeschützt. Verknüpfen Sie eine E-Mail für Aktionen und Synchronisierung."},
        {"entry.guestBanner", "Gastmodus: Nur Lesezugriff. Jede Aktion leitet zur E-Mail-Verknüpfung weiter."},
        {"entry.guestActionRequired", "Der Gastmodus ist schreibgeschützt. Bitte verknüpfen Sie zuerst eine E-Mail."},
        {"entry.guestPreparing", "Gastzugriff für dieses Gerät wird vorbereitet…"}
    };
    if (language == QStringLiteral("es")) return {
        {"entry.language", "Idioma"}, {"entry.systemLanguage", "Idioma del sistema"},
        {"entry.platform", "Plataforma de memoria y aplicaciones"}, {"entry.headline", "Configura tu espacio de trabajo MIPO HUB"},
        {"entry.description", "Guarda tareas, experiencias y conocimientos como memoria de IA que puedes buscar y reutilizar."},
        {"entry.welcome", "Te damos la bienvenida a MIPO"}, {"entry.bindHeadline", "Vincula este dispositivo a un correo"},
        {"entry.bindDescription", "Inicia sesión con un correo existente o registra uno para vincular este dispositivo."},
        {"entry.bindHint", "Inicia sesión con correo y contraseña o registra un correo nuevo para vincular este dispositivo."},
        {"entry.bindExisting", "Correo existente"}, {"entry.username", "Nombre de usuario (solo perfil)"},
        {"entry.signIn", "Iniciar sesión con correo"}, {"entry.register", "Registrar correo"},
        {"entry.createAccount", "Registrar correo"}, {"entry.back", "Volver"},
        {"entry.email", "Correo electrónico"}, {"entry.password", "Contraseña"},
        {"entry.confirmPassword", "Confirmar contraseña"}, {"entry.passwordLength", "La contraseña debe tener al menos 8 caracteres."},
        {"entry.passwordMismatch", "Las contraseñas no coinciden."},
        {"entry.verificationCode", "Código de verificación"}, {"entry.sendVerificationCode", "Enviar código"},
        {"entry.passwordLogin", "Contraseña"}, {"entry.registerBind", "Registrar y vincular"},
        {"entry.bindTitle", "Vincular correo"}, {"entry.backToGuest", "Volver al modo invitado"},
        {"entry.bindRegisterSubmit", "Registrar correo y vincular dispositivo"},
        {"entry.submitSignIn", "Iniciar sesión y continuar"}, {"entry.submitRegister", "Registrarse y continuar"},
        {"entry.bindSubmit", "Iniciar sesión y vincular este dispositivo"}, {"entry.continueGuest", "Continuar como invitado"},
        {"entry.working", "Conectando…"}, {"entry.registrationSuccess", "Correo registrado. Inicia sesión para vincular este dispositivo."},
        {"entry.bindRegistrationSuccess", "Correo registrado. Inicia sesión para completar la vinculación."},
        {"entry.cloudNote", "El modo invitado es solo lectura. Vincula un correo para operar y sincronizar."},
        {"entry.guestBanner", "Modo invitado: solo lectura. Cualquier acción redirigirá para vincular correo."},
        {"entry.guestActionRequired", "El modo invitado es solo lectura. Vincula un correo antes de continuar."},
        {"entry.guestPreparing", "Preparando el acceso de invitado para este dispositivo…"}
    };
    if (language == QStringLiteral("pt-BR")) return {
        {"entry.language", "Idioma"}, {"entry.systemLanguage", "Idioma do sistema"},
        {"entry.platform", "Plataforma de memória e aplicativos"}, {"entry.headline", "Configure seu espaço de trabalho MIPO HUB"},
        {"entry.description", "Guarde tarefas, experiências e conhecimentos como memória de IA pesquisável e reutilizável."},
        {"entry.welcome", "Boas-vindas ao MIPO"}, {"entry.bindHeadline", "Vincule este dispositivo a um e-mail"},
        {"entry.bindDescription", "Entre com um e-mail existente ou cadastre um para vincular este dispositivo."},
        {"entry.bindHint", "Entre com e-mail e senha ou cadastre um novo e-mail para vincular este dispositivo."},
        {"entry.bindExisting", "E-mail existente"}, {"entry.username", "Nome de usuário (somente no perfil)"},
        {"entry.signIn", "Entrar com e-mail"}, {"entry.register", "Cadastrar e-mail"},
        {"entry.createAccount", "Cadastrar e-mail"}, {"entry.back", "Voltar"},
        {"entry.email", "E-mail"}, {"entry.password", "Senha"},
        {"entry.confirmPassword", "Confirmar senha"}, {"entry.passwordLength", "A senha deve ter pelo menos 8 caracteres."},
        {"entry.passwordMismatch", "As senhas não coincidem."},
        {"entry.verificationCode", "Código de verificação"}, {"entry.sendVerificationCode", "Enviar código"},
        {"entry.passwordLogin", "Senha"}, {"entry.registerBind", "Cadastrar e vincular"},
        {"entry.bindTitle", "Vincular e-mail"}, {"entry.backToGuest", "Voltar ao modo visitante"},
        {"entry.bindRegisterSubmit", "Cadastrar e-mail e vincular dispositivo"},
        {"entry.submitSignIn", "Entrar e continuar"}, {"entry.submitRegister", "Cadastrar e continuar"},
        {"entry.bindSubmit", "Entrar e vincular este dispositivo"}, {"entry.continueGuest", "Continuar como visitante"},
        {"entry.working", "Conectando…"}, {"entry.registrationSuccess", "E-mail cadastrado. Entre para vincular este dispositivo."},
        {"entry.bindRegistrationSuccess", "E-mail cadastrado. Entre para concluir o vínculo."},
        {"entry.cloudNote", "O modo visitante é somente leitura. Vincule um e-mail para agir e sincronizar."},
        {"entry.guestBanner", "Modo visitante: somente leitura. Qualquer ação redireciona para vincular e-mail."},
        {"entry.guestActionRequired", "O modo visitante é somente leitura. Vincule um e-mail antes de operar."},
        {"entry.guestPreparing", "Preparando o acesso de visitante para este dispositivo…"}
    };
    if (language == QStringLiteral("ru")) return {
        {"entry.language", "Язык"}, {"entry.systemLanguage", "Язык системы"},
        {"entry.platform", "Платформа памяти и приложений"}, {"entry.headline", "Настройте рабочее пространство MIPO HUB"},
        {"entry.description", "Сохраняйте задачи, опыт и знания как доступную для поиска и повторного использования память ИИ."},
        {"entry.welcome", "Добро пожаловать в MIPO"}, {"entry.bindHeadline", "Привязать это устройство к почте"},
        {"entry.bindDescription", "Войдите с существующей почтой или зарегистрируйте новую, чтобы привязать устройство."},
        {"entry.bindHint", "Войдите по почте и паролю или зарегистрируйте новую почту для этого устройства."},
        {"entry.bindExisting", "Существующая почта"}, {"entry.username", "Имя пользователя (только для профиля)"},
        {"entry.signIn", "Вход по электронной почте"}, {"entry.register", "Регистрация почты"},
        {"entry.createAccount", "Регистрация почты"}, {"entry.back", "Назад"},
        {"entry.email", "Электронная почта"}, {"entry.password", "Пароль"},
        {"entry.confirmPassword", "Подтвердите пароль"}, {"entry.passwordLength", "Пароль должен содержать не менее 8 символов."},
        {"entry.passwordMismatch", "Пароли не совпадают."},
        {"entry.verificationCode", "Код подтверждения"}, {"entry.sendVerificationCode", "Отправить код"},
        {"entry.passwordLogin", "По паролю"}, {"entry.registerBind", "Зарегистрировать и привязать"},
        {"entry.bindTitle", "Привязать почту"}, {"entry.backToGuest", "Вернуться в гостевой режим"},
        {"entry.bindRegisterSubmit", "Зарегистрировать почту и привязать устройство"},
        {"entry.submitSignIn", "Войти и продолжить"}, {"entry.submitRegister", "Зарегистрироваться и продолжить"},
        {"entry.bindSubmit", "Войти и привязать устройство"}, {"entry.continueGuest", "Продолжить как гость"},
        {"entry.working", "Подключение…"}, {"entry.registrationSuccess", "Почта зарегистрирована. Войдите, чтобы привязать устройство."},
        {"entry.bindRegistrationSuccess", "Почта зарегистрирована. Войдите, чтобы завершить привязку устройства."},
        {"entry.cloudNote", "Гостевой режим только для просмотра. Привяжите почту для действий и синхронизации."},
        {"entry.guestBanner", "Гостевой режим: только просмотр. Любое действие перенаправит к привязке почты."},
        {"entry.guestActionRequired", "Гостевой режим только для просмотра. Сначала привяжите почту."},
        {"entry.guestPreparing", "Подготовка гостевого доступа для этого устройства…"}
    };
    return {};
}
}

LocaleManager::LocaleManager(QObject *parent) : QObject(parent)
{
    QSettings settings;
    const QStringList available{QStringLiteral("en-US"), QStringLiteral("zh-CN"), QStringLiteral("zh-TW"), QStringLiteral("ja"), QStringLiteral("ko"), QStringLiteral("fr"), QStringLiteral("de"), QStringLiteral("es"), QStringLiteral("pt-BR"), QStringLiteral("ru")};
    m_followsSystemLanguage = settings.value(QStringLiteral("ui/followSystemLanguage"),
        !settings.contains(QStringLiteral("ui/language"))).toBool();
    const QString saved = settings.value(QStringLiteral("ui/language")).toString();
    m_language = m_followsSystemLanguage
        ? systemLanguageCode()
        : (available.contains(saved) ? saved : systemLanguageCode());
    m_translator = new MipoTranslator(this);
    if (QCoreApplication *app = QCoreApplication::instance()) {
        app->installTranslator(m_translator);
    }
    syncTranslator();
}

LocaleManager::~LocaleManager()
{
    if (m_translator) {
        if (QCoreApplication *app = QCoreApplication::instance()) {
            app->removeTranslator(m_translator);
        }
    }
}

void LocaleManager::syncTranslator()
{
    if (m_translator) {
        m_translator->setLanguage(m_language);
    }
}

QString LocaleManager::t(const QString &source) const
{
    if (!m_translator || m_language == QLatin1String("zh-CN")) return source;
    return m_translator->lookup(source);
}

QVariantMap LocaleManager::catalog() const
{
    QVariantMap map;
    if (m_language == QStringLiteral("zh-CN")) {
        map = chineseCatalog();
    } else {
        // Start from every zh-CN catalog entry translated via the full 10-language bundle,
        // then overlay curated per-locale entries so zero keys fall back to English in non-English locales.
        const QVariantMap zhBase = chineseCatalog();
        const QVariantMap enBase = englishCatalog();
        for (auto it = zhBase.cbegin(); it != zhBase.cend(); ++it) {
            const QString zhVal = it.value().toString();
            const QString translated = t(zhVal);
            if (!translated.isEmpty() && (translated != zhVal || m_language == QLatin1String("zh-TW"))) {
                map.insert(it.key(), translated);
            } else if (enBase.contains(it.key())) {
                map.insert(it.key(), enBase.value(it.key()));
            } else {
                map.insert(it.key(), zhVal);
            }
        }
        if (m_language == QStringLiteral("en-US")) {
            for (auto it = enBase.cbegin(); it != enBase.cend(); ++it) map.insert(it.key(), it.value());
        } else if (m_language == QStringLiteral("ja")) {
            // Preserve curated Japanese navigation overrides while keeping translated entries for everything else.
            const QVariantMap jaMap = japaneseCatalog();
            for (auto it = jaMap.cbegin(); it != jaMap.cend(); ++it) {
                if (!enBase.contains(it.key()) || it.value() != enBase.value(it.key())) {
                    map.insert(it.key(), it.value());
                }
            }
        }
        const QVariantMap overrides = localePatch(m_language);
        for (auto it = overrides.cbegin(); it != overrides.cend(); ++it) map.insert(it.key(), it.value());
        const QVariantMap loginOverrides = loginLocalePatch(m_language);
        for (auto it = loginOverrides.cbegin(); it != loginOverrides.cend(); ++it) map.insert(it.key(), it.value());
        const QVariantMap windowOverrides = windowLocalePatch(m_language);
        for (auto it = windowOverrides.cbegin(); it != windowOverrides.cend(); ++it) map.insert(it.key(), it.value());
    }
    const QVariantMap settingsOverrides = LocaleMessages::settingsCatalogPatch(m_language);
    for (auto it = settingsOverrides.cbegin(); it != settingsOverrides.cend(); ++it) map.insert(it.key(), it.value());
    return map;
}

QString LocaleManager::translateMessage(const QString &code, const QString &rawMessage) const
{
    const QString mapped = LocaleMessages::translateMessage(m_language, code, rawMessage);
    if (m_language != QLatin1String("zh-CN") && !rawMessage.isEmpty() && mapped == rawMessage) {
        const QString bundleHit = t(rawMessage);
        if (!bundleHit.isEmpty() && bundleHit != rawMessage) return bundleHit;
    }
    return mapped;
}

QString LocaleManager::translateText(const QString &rawMessage) const
{
    return translateMessage(QString(), rawMessage);
}

bool LocaleManager::registerAppTranslations(const QString &appId,
                                            const QString &appDir,
                                            const QString &i18nRelDir)
{
    if (!m_translator || appId.trimmed().isEmpty() || appDir.trimmed().isEmpty()) return false;
    const QString rel = i18nRelDir.trimmed().isEmpty() ? QStringLiteral("i18n") : i18nRelDir.trimmed();
    if (rel.contains(QStringLiteral("..")) || QDir::isAbsolutePath(rel)) return false;
    const QString absDir = QDir(appDir).filePath(rel);
    if (!QDir(absDir).exists()) return false;
    if (m_translator->registerAppI18nDir(appId, absDir)) {
        emit languageChanged();
        return true;
    }
    return false;
}

void LocaleManager::unregisterAppTranslations(const QString &appId)
{
    if (!m_translator) return;
    if (m_translator->unregisterAppI18nDir(appId)) {
        emit languageChanged();
    }
}

void LocaleManager::syncAppTranslations(const QVariantList &installedApps)
{
    if (!m_translator) return;
    QHash<QString, QString> nextDirs;
    for (const QVariant &item : installedApps) {
        const QVariantMap app = item.toMap();
        const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
        const QString installedPath = app.value(QStringLiteral("installedPath")).toString().trimmed();
        if (appId.isEmpty() || installedPath.isEmpty()) continue;
        const QVariantMap i18nCfg = app.value(QStringLiteral("i18n")).toMap();
        const QString rel = i18nCfg.value(QStringLiteral("dir")).toString().trimmed().isEmpty()
            ? QStringLiteral("i18n")
            : i18nCfg.value(QStringLiteral("dir")).toString().trimmed();
        if (rel.contains(QStringLiteral("..")) || QDir::isAbsolutePath(rel)) continue;
        const QString absDir = QDir(installedPath).filePath(rel);
        if (QDir(absDir).exists()) {
            nextDirs.insert(appId, QDir::cleanPath(absDir));
        }
    }
    if (m_translator->replaceAppI18nDirs(nextDirs)) {
        emit languageChanged();
    }
}

void LocaleManager::setLanguage(const QString &language)
{
    const QStringList available{QStringLiteral("en-US"), QStringLiteral("zh-CN"), QStringLiteral("zh-TW"), QStringLiteral("ja"), QStringLiteral("ko"), QStringLiteral("fr"), QStringLiteral("de"), QStringLiteral("es"), QStringLiteral("pt-BR"), QStringLiteral("ru")};
    QSettings settings;
    if (language == QStringLiteral("system")) {
        if (m_followsSystemLanguage) return;
        m_followsSystemLanguage = true;
        m_language = systemLanguageCode();
        settings.setValue(QStringLiteral("ui/followSystemLanguage"), true);
        syncTranslator();
        emit languageChanged();
        return;
    }
    if (!available.contains(language)) return;
    if (!m_followsSystemLanguage && m_language == language) return;
    m_followsSystemLanguage = false;
    m_language = language;
    settings.setValue(QStringLiteral("ui/followSystemLanguage"), false);
    settings.setValue(QStringLiteral("ui/language"), m_language);
    syncTranslator();
    emit languageChanged();
}

QVariantList LocaleManager::supportedLanguages() const
{
    return {
        QVariantMap{{"code", "system"}, {"name", catalog().value(QStringLiteral("entry.systemLanguage")).toString()}},
        QVariantMap{{"code", "zh-CN"}, {"name", "简体中文"}},
        QVariantMap{{"code", "en-US"}, {"name", "English"}},
        QVariantMap{{"code", "zh-TW"}, {"name", "繁體中文"}},
        QVariantMap{{"code", "ja"}, {"name", "日本語"}},
        QVariantMap{{"code", "ko"}, {"name", "한국어"}},
        QVariantMap{{"code", "fr"}, {"name", "Français"}},
        QVariantMap{{"code", "de"}, {"name", "Deutsch"}},
        QVariantMap{{"code", "es"}, {"name", "Español"}},
        QVariantMap{{"code", "pt-BR"}, {"name", "Português (Brasil)"}},
        QVariantMap{{"code", "ru"}, {"name", "Русский"}}
    };
}
