#include "RuntimeSdkBridge.h"
#include "appregistry.h"
#include "appregistry_internal.h"
#include "browserhelper.h"
#include "iconprovider.h"
#include "cadviewport.h"
#include "localemanager.h"
#include "mipo_i18n.h"
#include "mipo_sdk_client.h"
#include "nativewebview.h"
#include "openidewindowmanager.h"
#include "standaloneapp.h"
#include "standaloneapp_platform.h"
#include "terminalcanvas.h"
#include "theme.h"
#include "windowcontroller.h"

#include <QApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QGuiApplication>
#include <QIcon>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QMessageBox>
#include <QPixmap>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QThread>
#include <QTimer>
#include <QUrl>
#include <QtQml/qqml.h>

#include <cstdio>
#include <memory>

#if defined(MIPO_HAVE_QT_WEBVIEW)
#include <QtWebView/QtWebView>
#endif

#ifdef Q_OS_MACOS
#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <sys/resource.h>
#include <sys/types.h>
#include <string>
#ifndef PT_DENY_ATTACH
#define PT_DENY_ATTACH 31
#endif
#elif defined(Q_OS_LINUX)
#include <sys/prctl.h>
#include <sys/resource.h>
#elif defined(Q_OS_WIN)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace {

void configureMacBundlePaths(QString &resolvedExe)
{
#ifdef Q_OS_MACOS
    qputenv("QT_WEBVIEW_PLUGIN", "native");
    uint32_t exeSize = 0;
    _NSGetExecutablePath(nullptr, &exeSize);
    if (exeSize > 0) {
        std::string exePath(exeSize, '\0');
        if (_NSGetExecutablePath(exePath.data(), &exeSize) == 0) {
            const QFileInfo exeInfo(QString::fromUtf8(exePath.c_str()));
            const QString canonicalExe = exeInfo.canonicalFilePath();
            if (!canonicalExe.isEmpty()) resolvedExe = canonicalExe;
            else if (!exeInfo.absoluteFilePath().isEmpty()) resolvedExe = exeInfo.absoluteFilePath();
            const QDir macOsDir = canonicalExe.isEmpty() ? exeInfo.absoluteDir() : QFileInfo(canonicalExe).absoluteDir();
            const QString contentsDir = QDir(macOsDir.filePath(QStringLiteral(".."))).canonicalPath();
            const QString bundlePlugins = QDir(contentsDir).filePath(QStringLiteral("PlugIns"));
            if (QDir(bundlePlugins).exists() && qEnvironmentVariableIsEmpty("QT_PLUGIN_PATH")) {
                qputenv("QT_PLUGIN_PATH", QFile::encodeName(bundlePlugins));
            }
            const QString bundleQml = QDir(contentsDir).filePath(QStringLiteral("Resources/qml"));
            if (QDir(bundleQml).exists() && qEnvironmentVariableIsEmpty("QML2_IMPORT_PATH")) {
                qputenv("QML2_IMPORT_PATH", QFile::encodeName(bundleQml));
            }
        }
    }
#else
    Q_UNUSED(resolvedExe);
#endif
}

QVariantMap loadManifestFromDir(const QString &dirPath, QString *errorOut)
{
    QString manifestPath = QDir(dirPath).filePath(QStringLiteral("manifest.json"));
    if (!QFileInfo::exists(manifestPath)) {
        manifestPath = QDir(dirPath).filePath(QStringLiteral("mipo-app.json"));
    }
    QFile file(manifestPath);
    if (!file.open(QIODevice::ReadOnly)) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("找不到应用清单 manifest.json 或 mipo-app.json"));
        return {};
    }
    QJsonParseError parseErr{};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll(), &parseErr);
    if (parseErr.error != QJsonParseError::NoError || !doc.isObject()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("应用清单 JSON 解析失败"));
        return {};
    }
    const QJsonObject obj = doc.object();
    QString appId = obj.value(QStringLiteral("app_id")).toString().trimmed();
    if (appId.isEmpty()) appId = obj.value(QStringLiteral("id")).toString().trimmed();
    const QString name = AppRegistryInternal::localizedManifestText(obj.value(QStringLiteral("name")));
    const QString version = obj.value(QStringLiteral("version")).toString().trimmed();
    QString appType = obj.value(QStringLiteral("type")).toString().trimmed().toLower();
    const QJsonValue rtVal = obj.value(QStringLiteral("runtime"));
    bool singleInstance = true;
    bool standalone = true;
    bool requiresMipo = false;
    if (rtVal.isObject()) {
        const QJsonObject rtObj = rtVal.toObject();
        singleInstance = rtObj.value(QStringLiteral("single_instance")).toBool(true);
        standalone = rtObj.value(QStringLiteral("standalone")).toBool(true);
        requiresMipo = rtObj.value(QStringLiteral("requires_mipo")).toBool(false);
    } else if (rtVal.isString() && appType.isEmpty()) {
        appType = rtVal.toString().trimmed().toLower();
    }

    QString entry = obj.value(QStringLiteral("entry")).toString().trimmed();
    if (obj.value(QStringLiteral("platforms")).isObject()) {
        const QJsonObject platforms = obj.value(QStringLiteral("platforms")).toObject();
        const QString osArch = AppRegistryInternal::targetPlatformName() + QLatin1Char('-')
            + AppRegistryInternal::targetArchName();
        for (const QString &key : {osArch, AppRegistryInternal::targetPlatformName(), QStringLiteral("any")}) {
            if (platforms.value(key).isObject()) {
                const QString cand = platforms.value(key).toObject().value(QStringLiteral("entry")).toString().trimmed();
                if (!cand.isEmpty()) {
                    entry = cand;
                    break;
                }
            }
        }
    }

    QString entryPath;
    const bool hasLocalEntry = !entry.isEmpty() && AppRegistryInternal::validEntry(dirPath, entry, &entryPath);
    QString embedUrl;
    const QString webUrl = obj.value(QStringLiteral("web_url")).toString().trimmed();
    if (hasLocalEntry && (entryPath.endsWith(QStringLiteral(".html"), Qt::CaseInsensitive)
                          || entryPath.endsWith(QStringLiteral(".htm"), Qt::CaseInsensitive))) {
        embedUrl = QUrl::fromLocalFile(entryPath).toString();
    } else if (webUrl.startsWith(QStringLiteral("https://")) || webUrl.startsWith(QStringLiteral("http://"))) {
        embedUrl = webUrl;
    }

    if (appType.isEmpty()) {
        if (hasLocalEntry && entryPath.endsWith(QStringLiteral(".qml"), Qt::CaseInsensitive)) appType = QStringLiteral("qml");
        else if (!embedUrl.isEmpty()) appType = QStringLiteral("web");
        else appType = QStringLiteral("native");
    }

    const QJsonObject webServerObj = obj.value(QStringLiteral("web_server")).toObject();
    const bool hasLocalWebServer = !webServerObj.isEmpty()
        && (!webServerObj.value(QStringLiteral("entry")).toString().trimmed().isEmpty()
            || !webServerObj.value(QStringLiteral("static_root")).toString().trimmed().isEmpty());

    if (appId.isEmpty() || name.isEmpty() || (!hasLocalEntry && embedUrl.isEmpty() && !hasLocalWebServer)) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("应用清单缺少必要字段或入口文件不存在"));
        return {};
    }

    const QJsonObject i18nObj = obj.value(QStringLiteral("i18n")).toObject();
    QString i18nDir = i18nObj.value(QStringLiteral("dir")).toString().trimmed();
    if (i18nDir.isEmpty()) i18nDir = QStringLiteral("i18n");

    return {
        {QStringLiteral("id"), appId},
        {QStringLiteral("name"), name},
        {QStringLiteral("version"), version},
        {QStringLiteral("type"), appType},
        {QStringLiteral("category"), obj.value(QStringLiteral("category")).toString().trimmed()},
        {QStringLiteral("icon"), obj.value(QStringLiteral("icon")).toString(QStringLiteral("layers")).trimmed()},
        {QStringLiteral("entryPath"), entryPath},
        {QStringLiteral("entryUrl"), hasLocalEntry ? QUrl::fromLocalFile(entryPath).toString() : QString()},
        {QStringLiteral("embedUrl"), embedUrl},
        {QStringLiteral("hasLocalWebServer"), hasLocalWebServer},
        {QStringLiteral("singleInstance"), singleInstance},
        {QStringLiteral("standalone"), standalone},
        {QStringLiteral("requiresMipo"), requiresMipo},
        {QStringLiteral("i18nDir"), i18nDir},
        {QStringLiteral("appDir"), QFileInfo(dirPath).canonicalFilePath()}
    };
}

} // namespace

int main(int argc, char **argv)
{
#if defined(MIPO_HARDENED_BUILD)
#ifdef Q_OS_MACOS
    {
        const struct rlimit zeroCore{0, 0};
        setrlimit(RLIMIT_CORE, &zeroCore);
    }
    if (auto ptraceFn = reinterpret_cast<int (*)(int, pid_t, caddr_t, int)>(dlsym(RTLD_DEFAULT, "ptrace"))) {
        ptraceFn(PT_DENY_ATTACH, 0, nullptr, 0);
    }
#elif defined(Q_OS_LINUX)
    {
        const struct rlimit zeroCore{0, 0};
        setrlimit(RLIMIT_CORE, &zeroCore);
    }
    prctl(PR_SET_DUMPABLE, 0);
#elif defined(Q_OS_WIN)
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
#endif
#endif
    qputenv("QT_QUICK_CONTROLS_STYLE", "Basic");
    QString resolvedExecutablePath = (argc > 0 && argv[0])
        ? QFileInfo(QString::fromLocal8Bit(argv[0])).absoluteFilePath()
        : QString();
    configureMacBundlePaths(resolvedExecutablePath);

    QString appIdArg;
    QString appDirArg;
    QString dataDirArg;
    bool standaloneMode = qEnvironmentVariable("MIPO_STANDALONE") == QStringLiteral("1");
    bool checkManifestOnly = false;
    bool headlessSmoke = false;

    for (int i = 1; i < argc; ++i) {
        const QString arg = QString::fromLocal8Bit(argv[i]);
        if ((arg == QStringLiteral("--app") || arg == QStringLiteral("--standalone-app")) && i + 1 < argc) {
            appIdArg = QString::fromLocal8Bit(argv[++i]).trimmed();
        } else if (arg.startsWith(QStringLiteral("--app="))) {
            appIdArg = arg.mid(6).trimmed();
        } else if (arg.startsWith(QStringLiteral("--standalone-app="))) {
            appIdArg = arg.mid(17).trimmed();
        } else if (arg == QStringLiteral("--app-dir") && i + 1 < argc) {
            appDirArg = QString::fromLocal8Bit(argv[++i]).trimmed();
        } else if (arg.startsWith(QStringLiteral("--app-dir="))) {
            appDirArg = arg.mid(10).trimmed();
        } else if (arg == QStringLiteral("--data-dir") && i + 1 < argc) {
            dataDirArg = QString::fromLocal8Bit(argv[++i]).trimmed();
        } else if (arg.startsWith(QStringLiteral("--data-dir="))) {
            dataDirArg = arg.mid(11).trimmed();
        } else if (arg == QStringLiteral("--standalone")) {
            standaloneMode = true;
        } else if (arg == QStringLiteral("--check-manifest")) {
            checkManifestOnly = true;
        } else if (arg == QStringLiteral("--headless-smoke")) {
            headlessSmoke = true;
        }
    }

    if (appIdArg.isEmpty() && !resolvedExecutablePath.isEmpty()) {
        const QVariantMap bundleMeta = StandaloneApp::readBundleMetadata(resolvedExecutablePath);
        appIdArg = bundleMeta.value(QStringLiteral("appId")).toString().trimmed();
        if (!appIdArg.isEmpty()) standaloneMode = true;
    }
    if (appIdArg.isEmpty()) {
        appIdArg = qEnvironmentVariable("MIPO_APP_ID").trimmed();
    }
    if (appDirArg.isEmpty()) {
        appDirArg = qEnvironmentVariable("MIPO_APP_DIR").trimmed();
    }

#if defined(MIPO_HAVE_QT_WEBVIEW)
    QtWebView::initialize();
#endif
    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(headlessSmoke);
    QCoreApplication::setOrganizationName(QStringLiteral("MIPO"));
    QCoreApplication::setApplicationName(QStringLiteral("MIPO AI Automation Platform"));
    QCoreApplication::setApplicationVersion(QStringLiteral(MIPO_PLATFORM_VERSION));

    // Install MipoTranslator BEFORE AppRegistry and loadManifestFromDir so standalone
    // sub-apps immediately resolve localized manifest names, window titles, and labels.
    LocaleManager locale;
    AppRegistry appRegistry;
    if (appDirArg.isEmpty() && !appIdArg.isEmpty()) {
        const QVariantMap installed = appRegistry.appById(appIdArg);
        if (!installed.isEmpty()) {
            appDirArg = installed.value(QStringLiteral("installedPath")).toString();
        } else {
            // Allow standalone execution directly from bundled official-apps directory if present
            const QString appBinDir = QCoreApplication::applicationDirPath();
            for (const QString &base : {
                     qEnvironmentVariable("MIPO_OFFICIAL_APPS_DIR").trimmed(),
                     QDir(appBinDir).filePath(QStringLiteral("../Resources/official-apps")),
                     QDir(appBinDir).filePath(QStringLiteral("official-apps"))}) {
                if (base.isEmpty()) continue;
                const QString cand = QDir(base).filePath(appIdArg);
                if (QFileInfo(cand).isDir()) {
                    appDirArg = QFileInfo(cand).canonicalFilePath();
                    break;
                }
            }
        }
    }

    if (appDirArg.isEmpty()) {
        std::fprintf(stderr, "mipo-app-runtime: missing --app <appId> or --app-dir <dir>\n");
        return 2;
    }

    QString manifestErr;
    const QVariantMap manifest = loadManifestFromDir(appDirArg, &manifestErr);
    if (manifest.isEmpty()) {
        std::fprintf(stderr, "mipo-app-runtime: %s\n", qPrintable(manifestErr));
        return 3;
    }

    const QString appId = manifest.value(QStringLiteral("id")).toString();
    const QString appName = manifest.value(QStringLiteral("name")).toString();
    const QString appVersion = manifest.value(QStringLiteral("version")).toString();
    locale.syncAppTranslations(appRegistry.listInstalledApps());
    locale.registerAppTranslations(
        appId,
        manifest.value(QStringLiteral("appDir")).toString(),
        manifest.value(QStringLiteral("i18nDir"), QStringLiteral("i18n")).toString());

    // Entrypoint 3b (v4.0 Account-Bound Paid Sub-Apps): enforce offline/online signed entitlement
    // before launching external `mipo-app-runtime` sub-apps directly from CLI or shortcuts.
    if (!checkManifestOnly && !headlessSmoke && !appId.isEmpty()) {
        QString hostExe = qEnvironmentVariable("MIPO_AI_HOST").trimmed();
        if (hostExe.isEmpty()) hostExe = qEnvironmentVariable("MIPO_MEMORY_HOST").trimmed();
        if (hostExe.isEmpty() || !QFileInfo::exists(hostExe)) {
            const QString binDir = QCoreApplication::applicationDirPath();
#ifdef Q_OS_WIN
            const QString hostName = QStringLiteral("mipo-ai-host.exe");
#else
            const QString hostName = QStringLiteral("mipo-ai-host");
#endif
            for (const QString &cand : {
                     QDir(binDir).filePath(hostName),
                     QDir(binDir).filePath(QStringLiteral("../Resources/") + hostName),
                     QDir(binDir).filePath(QStringLiteral("../MacOS/") + hostName)}) {
                if (QFileInfo::exists(cand)) {
                    hostExe = QFileInfo(cand).canonicalFilePath();
                    break;
                }
            }
        }
        if (!hostExe.isEmpty() && QFileInfo::exists(hostExe)) {
            QProcess checkProc;
#ifdef Q_OS_WIN
            checkProc.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
                cpArgs->flags |= CREATE_NO_WINDOW;
            });
#endif
            checkProc.start(hostExe, {QStringLiteral("--check-subapp-entitlement"), appId});
            if (checkProc.waitForFinished(3500) && checkProc.exitCode() != 0) {
                const QJsonObject decision = QJsonDocument::fromJson(checkProc.readAllStandardOutput()).object();
                if (!decision.isEmpty() && decision.value(QStringLiteral("allowed")).toBool(true) == false) {
                    const QString msg = decision.value(QStringLiteral("message")).toString().trimmed();
                    QMessageBox::warning(
                        nullptr,
                        appName.isEmpty() ? appId : appName,
                        msg.isEmpty()
                            ? mipoTr(QStringLiteral("当前账号未获得该付费子应用授权，请打开 MIPO HUB 登录或购买后再启动。"))
                            : msg);
                    return 2;
                }
            }
        }
    }
    const QString appType = manifest.value(QStringLiteral("type")).toString();
    const QString entryUrl = manifest.value(QStringLiteral("entryUrl")).toString();
    const QString embedUrl = manifest.value(QStringLiteral("embedUrl")).toString();
    const bool hasLocalWebServer = manifest.value(QStringLiteral("hasLocalWebServer")).toBool();
    const bool singleInstance = manifest.value(QStringLiteral("singleInstance"), true).toBool();

    if (dataDirArg.isEmpty()) {
        dataDirArg = appRegistry.appDataPath(appId);
    }
    if (!dataDirArg.isEmpty()) {
        QDir().mkpath(QDir(dataDirArg).filePath(QStringLiteral("files")));
        qputenv("MIPO_APP_DATA_DIR", QFile::encodeName(dataDirArg));
    }
    qputenv("MIPO_APP_ID", appId.toUtf8());
    qputenv("MIPO_APP_DIR", QFile::encodeName(appDirArg));
    if (standaloneMode) qputenv("MIPO_STANDALONE", "1");

    if (checkManifestOnly) {
        const QByteArray out = QJsonDocument(QJsonObject::fromVariantMap(manifest)).toJson(QJsonDocument::Compact);
        std::fwrite(out.constData(), 1, static_cast<size_t>(out.size()), stdout);
        std::fputc('\n', stdout);
        return 0;
    }

    // Per-app single instance isolation (disabled during --headless-smoke)
    // Shares the canonical StandaloneApp instanceServerName so launching from MIPO, desktop shortcut,
    // or mipo-app-runtime always converges on ONE process and ONE app icon.
    const QString instanceServerName = StandaloneApp::instanceServerNameForApp(appId);

    std::unique_ptr<QLockFile> instanceLock;
    QLocalServer singleInstanceServer;
    if (singleInstance && !headlessSmoke) {
        instanceLock = std::make_unique<QLockFile>(
            QDir::temp().filePath(instanceServerName + QStringLiteral(".lock")));
        instanceLock->setStaleLockTime(0);
        if (!instanceLock->tryLock(0)) {
            const QByteArray payload = QJsonDocument(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("activate")}})
                .toJson(QJsonDocument::Compact) + '\n';
            for (int attempt = 0; attempt < 5; ++attempt) {
                QLocalSocket probe;
                probe.connectToServer(instanceServerName, QIODevice::ReadWrite);
                if (probe.waitForConnected(200)) {
                    probe.write(payload);
                    probe.flush();
                    probe.waitForBytesWritten(200);
                    probe.disconnectFromServer();
                    return 0;
                }
                QThread::msleep(80);
            }
            return 0;
        }
        QLocalServer::removeServer(instanceServerName);
        singleInstanceServer.listen(instanceServerName);
    }

    const QString bundleTitle = StandaloneApp::shortcutDisplayTitle(
        appName, StandaloneApp::sanitizedBundleSlug(appId));
    setProcessPlatformAppIdentity(appId, bundleTitle);
    const QVariantMap runtimeIdentity = appRegistry.appPlatformIdentity(appId);
    QIcon runtimeMultiIcon;
    QByteArray iconPng512;
    for (const int sz : {16, 24, 32, 48, 64, 128, 256, 512}) {
        const QByteArray png = StandaloneApp::renderAppIconPng(
            appId,
            manifest.value(QStringLiteral("icon")).toString(),
            manifest.value(QStringLiteral("category")).toString(),
            appName,
            sz);
        if (sz == 512) iconPng512 = png;
        QPixmap pm;
        if (pm.loadFromData(png, "PNG")) {
            runtimeMultiIcon.addPixmap(pm);
        }
    }
    if (!runtimeMultiIcon.isNull()) {
        QApplication::setWindowIcon(runtimeMultiIcon);
    }
    setMacPlatformAppIcon(iconPng512);

    // Connect optionally to MIPO Security Host SDK (requires_mipo: false -> works offline cleanly)
    MipoSdkClient sdkClient(appId);
    if (!headlessSmoke) {
        sdkClient.connectToHost(300);
    }
    RuntimeSdkBridge sdkBridge(&sdkClient);

    BrowserHelper browserHelper;
    ThemeManager theme;
    WindowController windowController;
    windowController.setDarkTheme(theme.dark());
    QObject::connect(&theme, &ThemeManager::themeChanged, &windowController, [&theme, &windowController] {
        windowController.setDarkTheme(theme.dark());
    });
    windowController.setInstanceKey(instanceServerName);
    OpenIdeWindowManager *openIdeMgr = appRegistry.openIdeWindows();
    const bool isMultiWindowRuntime = appRegistry.isMultiWindowApp(appId);
    QObject::connect(&singleInstanceServer, &QLocalServer::newConnection, &windowController,
                     [&singleInstanceServer, &windowController, openIdeMgr, isMultiWindowRuntime] {
        while (QLocalSocket *client = singleInstanceServer.nextPendingConnection()) {
            if (client->bytesAvailable() == 0) {
                client->waitForReadyRead(100);
            }
            const QByteArray raw = client->readAll().trimmed();
            if (isMultiWindowRuntime && openIdeMgr && raw.startsWith('{')) {
                const QJsonDocument doc = QJsonDocument::fromJson(raw);
                if (doc.isObject()) {
                    openIdeMgr->handleExternalCommand(doc.object().toVariantMap());
                    client->disconnectFromServer();
                    client->deleteLater();
                    continue;
                }
            }
            windowController.requestActivation(false);
            client->disconnectFromServer();
            client->deleteLater();
        }
    });

    qmlRegisterType<CadViewport>("Mipo.Cad", 1, 0, "CadViewport");
    qmlRegisterType<NativeWebView>("MipoNativeWebView", 1, 0, "NativeWebView");
    qmlRegisterType<TerminalCanvas>("Mipo.Terminal", 1, 0, "TerminalCanvas");

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("mipoicon"), new MipoIconProvider());
    engine.rootContext()->setContextProperty(QStringLiteral("mipoIconProviderReady"), true);
    QObject::connect(&appRegistry, &AppRegistry::appsChanged, &locale, [&locale, &appRegistry, &engine] {
        locale.syncAppTranslations(appRegistry.listInstalledApps());
        engine.retranslate();
    });
    QObject::connect(&locale, &LocaleManager::languageChanged, &engine, &QQmlEngine::retranslate);
    QObject::connect(&locale, &LocaleManager::languageChanged, &appRegistry, &AppRegistry::refreshLocale);
    engine.rootContext()->setContextProperty(QStringLiteral("nativeWebViewAvailable"), NativeWebView::isSupportedOnCurrentPlatform());
    engine.rootContext()->setContextProperty(QStringLiteral("mipoOpenIdeIdentity"), runtimeIdentity);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeAppId"), appId);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeAppName"), appName);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeAppVersion"), appVersion);
    const QString runtimeTrayPath = runtimeIdentity.value(QStringLiteral("trayIconPath")).toString().trimmed().isEmpty()
        ? runtimeIdentity.value(QStringLiteral("iconPath")).toString()
        : runtimeIdentity.value(QStringLiteral("trayIconPath")).toString();
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeIconPath"), runtimeTrayPath);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeAppType"), appType);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeEntryUrl"), entryUrl);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeEmbedUrl"), embedUrl);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeHasLocalWebServer"), hasLocalWebServer && !headlessSmoke);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeAppDataDir"), dataDirArg);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeStandalone"), standaloneMode);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoSdk"), &sdkClient);
    engine.rootContext()->setContextProperty(QStringLiteral("memoryBridge"), &sdkBridge);
    engine.rootContext()->setContextProperty(QStringLiteral("appRegistry"), &appRegistry);
    engine.rootContext()->setContextProperty(QStringLiteral("sidecarManager"), appRegistry.sidecarManager());
    engine.rootContext()->setContextProperty(QStringLiteral("multiWindowManager"), appRegistry.openIdeWindowManager());
    engine.rootContext()->setContextProperty(QStringLiteral("openIdeWindowManager"), appRegistry.openIdeWindowManager());
    engine.rootContext()->setContextProperty(QStringLiteral("mipoRuntimeMultiWindow"), isMultiWindowRuntime);
    engine.rootContext()->setContextProperty(QStringLiteral("browserHelper"), &browserHelper);
    engine.rootContext()->setContextProperty(QStringLiteral("themeManager"), &theme);
    engine.rootContext()->setContextProperty(QStringLiteral("localeManager"), &locale);
    engine.rootContext()->setContextProperty(QStringLiteral("windowController"), &windowController);

    QObject::connect(&engine, &QQmlApplicationEngine::objectCreationFailed, &app, [] {
        QCoreApplication::exit(4);
    }, Qt::QueuedConnection);

    engine.loadFromModule(QStringLiteral("MipoRuntime"), QStringLiteral("RuntimeWindow"));
    QObject *rootObj = engine.rootObjects().value(0);
    if (!rootObj) return 4;
    if (auto *window = qobject_cast<QQuickWindow *>(rootObj)) {
        windowController.attach(window);
        windowController.applyAppWindowIdentity(
            window,
            appId,
            runtimeIdentity.value(QStringLiteral("displayTitle")).toString(),
            runtimeIdentity.value(QStringLiteral("iconPath")).toString(),
            runtimeIdentity.value(QStringLiteral("relaunchCommand")).toString());
    }

    if (headlessSmoke) {
        const bool loaded = rootObj->property("appLoaded").toBool();
        const QString err = rootObj->property("loadError").toString();
        const QJsonObject summary{
            {QStringLiteral("ok"), loaded},
            {QStringLiteral("appId"), appId},
            {QStringLiteral("version"), appVersion},
            {QStringLiteral("type"), appType},
            {QStringLiteral("standalone"), standaloneMode},
            {QStringLiteral("sdkConnected"), sdkClient.connected()},
            {QStringLiteral("appDataDir"), dataDirArg},
            {QStringLiteral("error"), err}
        };
        const QByteArray out = QJsonDocument(summary).toJson(QJsonDocument::Compact);
        std::fwrite(out.constData(), 1, static_cast<size_t>(out.size()), stdout);
        std::fputc('\n', stdout);
        return loaded ? 0 : 5;
    }

    return app.exec();
}
