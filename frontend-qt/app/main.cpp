#include "appregistry.h"
#include "autostart.h"
#include "browserhelper.h"
#include "iconprovider.h"
#include "cadviewport.h"
#include "capabilityregistry.h"
#include "memorybridge.h"
#include "nativewebview.h"
#include "openidewindowmanager.h"
#include "terminalcanvas.h"
#include "graphview.h"
#include "standaloneapp.h"
#include "standaloneapp_platform.h"
#include "theme.h"
#include "localemanager.h"
#include "windowcontroller.h"

#include <QAbstractNativeEventFilter>
#include <QApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSysInfo>
#include <QFont>
#include <QGuiApplication>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QMessageBox>
#include <QMetaObject>
#include <QMutex>
#include <QMutexLocker>
#include <QPixmap>
#include <QPointer>
#include <QProcess>
#include <QQuickWindow>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlError>
#include <QThread>
#include <QTimer>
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

QMutex &desktopLogMutex()
{
    static QMutex m;
    return m;
}

QString &desktopLogFilePath()
{
    static QString p;
    return p;
}

void writeDesktopLogLine(const QString &level, const QString &message)
{
    QMutexLocker locker(&desktopLogMutex());
    const QString path = desktopLogFilePath();
    if (path.isEmpty()) return;
    constexpr qint64 kMaxLogBytes = 512 * 1024;
    const QFileInfo fi(path);
    if (fi.exists() && fi.size() > kMaxLogBytes) {
        const QString prevPath = path + QStringLiteral(".prev");
        QFile::remove(prevPath);
        QFile::rename(path, prevPath);
    }
    QFile f(path);
    if (f.open(QIODevice::WriteOnly | QIODevice::Append | QIODevice::Text)) {
        const QString line = QStringLiteral("[%1] [%2] %3\n")
                                 .arg(QDateTime::currentDateTimeUtc().toString(Qt::ISODate),
                                      level,
                                      message);
        f.write(line.toUtf8());
    }
}

void mipoDesktopMessageHandler(QtMsgType type, const QMessageLogContext &context, const QString &msg)
{
    QString level;
    switch (type) {
    case QtWarningMsg: level = QStringLiteral("WARN"); break;
    case QtCriticalMsg: level = QStringLiteral("ERROR"); break;
    case QtFatalMsg: level = QStringLiteral("FATAL"); break;
    default: break;
    }
    if (!level.isEmpty()) {
        QString detail = msg;
        if (context.file && *context.file) {
            detail = QStringLiteral("%1 (%2:%3)").arg(msg, QFileInfo(QString::fromUtf8(context.file)).fileName()).arg(context.line);
        }
        writeDesktopLogLine(level, detail);
    }
    fprintf(stderr, "%s\n", qUtf8Printable(msg));
    if (type == QtFatalMsg) {
        abort();
    }
}

QByteArray buildInstanceIpcPayload(const QString &standaloneAppId,
                                   bool forceMemoryHome,
                                   bool openNewWindow,
                                   const QString &initialProject,
                                   const QStringList &initialFiles)
{
    QJsonObject obj;
    if (!standaloneAppId.isEmpty()
        && (openNewWindow || !initialProject.isEmpty() || !initialFiles.isEmpty())) {
        obj.insert(QStringLiteral("cmd"), QStringLiteral("open_window"));
        obj.insert(QStringLiteral("newWindow"), true);
        obj.insert(QStringLiteral("blank"), initialProject.isEmpty() && initialFiles.isEmpty());
        if (!initialProject.isEmpty()) obj.insert(QStringLiteral("project"), initialProject);
        if (!initialFiles.isEmpty()) obj.insert(QStringLiteral("files"), QJsonArray::fromStringList(initialFiles));
    } else if (forceMemoryHome) {
        obj.insert(QStringLiteral("cmd"), QStringLiteral("activate_home"));
    } else {
        obj.insert(QStringLiteral("cmd"), QStringLiteral("activate"));
    }
    return QJsonDocument(obj).toJson(QJsonDocument::Compact) + '\n';
}

QVariantMap parseInstanceIpcCommand(const QByteArray &rawData)
{
    const QByteArray trimmed = rawData.trimmed();
    if (trimmed.startsWith('{')) {
        const QJsonDocument doc = QJsonDocument::fromJson(trimmed);
        if (doc.isObject()) {
            return doc.object().toVariantMap();
        }
    }
    if (trimmed.contains("ACTIVATE_HOME")) {
        return {{QStringLiteral("cmd"), QStringLiteral("activate_home")}};
    }
    return {{QStringLiteral("cmd"), QStringLiteral("activate")}};
}

QIcon buildMultiSizeAppIcon(const QString &appId,
                            const QString &iconName,
                            const QString &category,
                            const QString &displayName,
                            QByteArray *png512Out = nullptr)
{
    QIcon icon;
    static const int kSizes[] = {16, 24, 32, 48, 64, 128, 256, 512};
    for (int sz : kSizes) {
        const QByteArray png = StandaloneApp::renderAppIconPng(appId, iconName, category, displayName, sz);
        if (sz == 512 && png512Out) *png512Out = png;
        QPixmap pm;
        if (pm.loadFromData(png, "PNG")) {
            icon.addPixmap(pm);
        }
    }
    return icon;
}

#ifdef Q_OS_WIN
struct WinInstanceEnumCtx {
    QString propName;
    HWND hwnd = nullptr;
    DWORD pid = 0;
};

BOOL CALLBACK findMipoInstanceWindowProc(HWND hwnd, LPARAM lParam)
{
    auto *ctx = reinterpret_cast<WinInstanceEnumCtx *>(lParam);
    if (!ctx) return FALSE;
    if (GetPropW(hwnd, reinterpret_cast<LPCWSTR>(ctx->propName.utf16())) != nullptr) {
        ctx->hwnd = hwnd;
        GetWindowThreadProcessId(hwnd, &ctx->pid);
        return FALSE;
    }
    return TRUE;
}

WinInstanceEnumCtx findMipoInstanceWindow(const QString &instanceServerName)
{
    WinInstanceEnumCtx ctx;
    ctx.propName = QStringLiteral("MipoInstance-") + instanceServerName;
    EnumWindows(findMipoInstanceWindowProc, reinterpret_cast<LPARAM>(&ctx));
    return ctx;
}

void signalExistingWindowsInstance(const QString &instanceServerName,
                                   const QByteArray &payload,
                                   bool forceMemoryHome,
                                   UINT activateWinMsg)
{
    AllowSetForegroundWindow(ASFW_ANY);
    WinInstanceEnumCtx existing = findMipoInstanceWindow(instanceServerName);
    if (existing.pid != 0) {
        AllowSetForegroundWindow(existing.pid);
    }

    bool socketDelivered = false;
    for (int attempt = 0; attempt < 10; ++attempt) {
        QLocalSocket probe;
        probe.connectToServer(instanceServerName, QIODevice::ReadWrite);
        if (probe.waitForConnected(250)) {
            probe.write(payload);
            probe.flush();
            probe.waitForBytesWritten(400);
            probe.waitForDisconnected(150);
            probe.disconnectFromServer();
            socketDelivered = true;
            break;
        }
        QThread::msleep(120);
    }

    if (!socketDelivered && activateWinMsg != 0) {
        existing = findMipoInstanceWindow(instanceServerName);
        if (existing.hwnd != nullptr) {
            if (existing.pid != 0) {
                AllowSetForegroundWindow(existing.pid);
            }
            PostMessageW(existing.hwnd, activateWinMsg, forceMemoryHome ? 1 : 0, 0);
        }
    }
}

class WindowsActivationFilter final : public QAbstractNativeEventFilter {
public:
    WindowsActivationFilter(UINT activateMsg,
                            WindowController *controller,
                            OpenIdeWindowManager *openIdeMgr = nullptr)
        : m_activateMsg(activateMsg)
        , m_controller(controller)
        , m_openIdeMgr(openIdeMgr) {}

    bool nativeEventFilter(const QByteArray &eventType, void *message, qintptr *result) override
    {
        Q_UNUSED(result);
        if (!message || m_activateMsg == 0) return false;
        if (eventType != QByteArrayLiteral("windows_generic_MSG")
            && eventType != QByteArrayLiteral("windows_dispatcher_MSG")) {
            return false;
        }
        const auto *msg = static_cast<const MSG *>(message);
        if (msg->message == m_activateMsg) {
            const bool goHome = (msg->wParam != 0);
            if (m_openIdeMgr) {
                QPointer<OpenIdeWindowManager> mgr = m_openIdeMgr;
                QMetaObject::invokeMethod(mgr, [mgr] {
                    if (mgr) mgr->handleExternalCommand({{QStringLiteral("cmd"), QStringLiteral("activate")}});
                }, Qt::QueuedConnection);
                return true;
            }
            if (m_controller) {
                QPointer<WindowController> ctrl = m_controller;
                QMetaObject::invokeMethod(ctrl, [ctrl, goHome] {
                    if (ctrl) ctrl->requestActivation(goHome);
                }, Qt::QueuedConnection);
                return true;
            }
        }
        return false;
    }

private:
    UINT m_activateMsg = 0;
    QPointer<WindowController> m_controller;
    QPointer<OpenIdeWindowManager> m_openIdeMgr;
};
#endif

} // namespace

int main(int argc, char **argv) {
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
#ifdef Q_OS_MACOS
    qputenv("QT_WEBVIEW_PLUGIN", "native");
    uint32_t exeSize = 0;
    _NSGetExecutablePath(nullptr, &exeSize);
    if (exeSize > 0) {
        std::string exePath(exeSize, '\0');
        if (_NSGetExecutablePath(exePath.data(), &exeSize) == 0) {
            const QFileInfo exeInfo(QString::fromUtf8(exePath.c_str()));
            const QString canonicalExe = exeInfo.canonicalFilePath();
            if (!canonicalExe.isEmpty()) resolvedExecutablePath = canonicalExe;
            else if (!exeInfo.absoluteFilePath().isEmpty()) resolvedExecutablePath = exeInfo.absoluteFilePath();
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
#endif
    QString standaloneAppId;
    bool forceMemoryHome = false;
    bool headlessSmoke = false;
    bool openNewWindow = false;
    bool backgroundWake = false;
    bool startMinimized = false;
    bool startInTray = false;
    QString initialProject;
    QStringList initialFiles;
    QStringList positionalArgs;

    for (int i = 1; i < argc; ++i) {
        const QString arg = QString::fromLocal8Bit(argv[i]);
        if ((arg == QStringLiteral("--standalone-app") || arg == QStringLiteral("--app")) && i + 1 < argc) {
            standaloneAppId = QString::fromLocal8Bit(argv[++i]).trimmed();
        } else if (arg.startsWith(QStringLiteral("--standalone-app="))) {
            standaloneAppId = arg.mid(QStringLiteral("--standalone-app=").size()).trimmed();
        } else if (arg.startsWith(QStringLiteral("--app="))) {
            standaloneAppId = arg.mid(QStringLiteral("--app=").size()).trimmed();
        } else if (arg == QStringLiteral("--new-window")) {
            openNewWindow = true;
        } else if (arg == QStringLiteral("--project") && i + 1 < argc) {
            initialProject = QString::fromLocal8Bit(argv[++i]).trimmed();
        } else if (arg.startsWith(QStringLiteral("--project="))) {
            initialProject = arg.mid(QStringLiteral("--project=").size()).trimmed();
        } else if (arg == QStringLiteral("--open-file") && i + 1 < argc) {
            const QString f = QString::fromLocal8Bit(argv[++i]).trimmed();
            if (!f.isEmpty()) initialFiles.append(f);
        } else if (arg.startsWith(QStringLiteral("--open-file="))) {
            const QString f = arg.mid(QStringLiteral("--open-file=").size()).trimmed();
            if (!f.isEmpty()) initialFiles.append(f);
        } else if (arg == QStringLiteral("--memory-home")) {
            forceMemoryHome = true;
        } else if (arg == QStringLiteral("--headless-smoke")) {
            headlessSmoke = true;
        } else if (arg == QStringLiteral("--background-wake")) {
            backgroundWake = true;
        } else if (arg == QStringLiteral("--start-minimized")) {
            startMinimized = true;
        } else if (arg == QStringLiteral("--start-in-tray")) {
            startInTray = true;
        } else if (!arg.startsWith(QLatin1Char('-')) && !arg.trimmed().isEmpty()) {
            positionalArgs.append(arg.trimmed());
        }
    }
    if (standaloneAppId.isEmpty() && !forceMemoryHome && !headlessSmoke && !resolvedExecutablePath.isEmpty()) {
        const QVariantMap bundleMeta = StandaloneApp::readBundleMetadata(resolvedExecutablePath);
        const QString bundleAppId = bundleMeta.value(QStringLiteral("appId")).toString().trimmed();
        if (!bundleAppId.isEmpty()) {
            standaloneAppId = bundleAppId;
        }
    }
    if (!standaloneAppId.isEmpty()) {
        for (const QString &pos : positionalArgs) {
            const QFileInfo fi(pos);
            if (fi.exists() && fi.isDir() && initialProject.isEmpty()) {
                initialProject = fi.canonicalFilePath().isEmpty() ? fi.absoluteFilePath() : fi.canonicalFilePath();
            } else if (fi.exists()) {
                initialFiles.append(fi.canonicalFilePath().isEmpty() ? fi.absoluteFilePath() : fi.canonicalFilePath());
            }
        }
    }
    if (!standaloneAppId.isEmpty() || headlessSmoke) {
        qputenv("MIPO_DISABLE_MCP_RELAY", "1");
        qputenv("MIPO_DISABLE_DAEMON_MODE", "1");
        qputenv("MIPO_DISABLE_PLATFORM_SDK", "1");
    }

#if defined(MIPO_HAVE_QT_WEBVIEW)
    QtWebView::initialize();
#endif

    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);
    QCoreApplication::setOrganizationName(QStringLiteral("MIPO"));
    QCoreApplication::setApplicationName(QStringLiteral("MIPO AI Automation Platform"));
    QCoreApplication::setApplicationVersion(QStringLiteral(MIPO_PLATFORM_VERSION));

    // Defer macOS LaunchServices lsregister fork() until AFTER QApplication initializes locale/heap,
    // avoiding a macOS xzm_malloc vs libSystem_atfork_prepare startup deadlock.
    if (standaloneAppId.isEmpty() && !headlessSmoke) {
        const QString regExecPath = resolvedExecutablePath;
        QTimer::singleShot(1500, &app, [regExecPath]() {
            ensureCanonicalMacBundleRegistration(regExecPath);
        });
    }

    // Set OS-level process app identity BEFORE creating any native windows so Windows Taskbar AUMID,
    // Linux Wayland app_id / desktopFileName, and macOS display identity strictly separate each sub-app
    // from MIPO HUB main app.
    const QString initialDisplayTitle = standaloneAppId.isEmpty()
        ? QStringLiteral("MIPO HUB")
        : StandaloneApp::shortcutDisplayTitle(
            standaloneAppId,
            StandaloneApp::sanitizedBundleSlug(standaloneAppId));
    setProcessPlatformAppIdentity(standaloneAppId, initialDisplayTitle);

    // Entrypoint 3 (v4.0 Account-Bound Paid Sub-Apps): cryptographically verify offline/online
    // entitlement via `mipo-ai-host --check-subapp-entitlement` BEFORE opening ANY standalone
    // sub-app window (including `mipo.openide`). Free sub-apps exit 0 in <15ms without login.
    if (!standaloneAppId.isEmpty() && !headlessSmoke) {
        const QString hostPath = MemoryBridge::locateHostBinary();
        if (!hostPath.isEmpty() && QFileInfo::exists(hostPath)) {
            QProcess checkProc;
#ifdef Q_OS_WIN
            checkProc.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
                cpArgs->flags |= CREATE_NO_WINDOW;
            });
#endif
            checkProc.start(hostPath, {QStringLiteral("--check-subapp-entitlement"), standaloneAppId});
            if (checkProc.waitForFinished(3500) && checkProc.exitCode() != 0) {
                const QJsonObject decision = QJsonDocument::fromJson(checkProc.readAllStandardOutput()).object();
                if (!decision.isEmpty() && decision.value(QStringLiteral("allowed")).toBool(true) == false) {
                    const QString msg = decision.value(QStringLiteral("message")).toString().trimmed();
                    QMessageBox::warning(
                        nullptr,
                        initialDisplayTitle,
                        msg.isEmpty()
                            ? QCoreApplication::translate("Main", "当前账号未获得该付费子应用授权，请打开 MIPO HUB 登录或购买后再启动。")
                            : msg);
                    return 2;
                }
            }
        }
    }

    const QString instanceServerName = StandaloneApp::instanceServerNameForApp(standaloneAppId);
    const QByteArray ipcPayload = buildInstanceIpcPayload(
        standaloneAppId, forceMemoryHome, openNewWindow, initialProject, initialFiles);

#ifdef Q_OS_WIN
    const UINT activateWinMsg = headlessSmoke
        ? 0
        : RegisterWindowMessageW(
            reinterpret_cast<LPCWSTR>((QStringLiteral("MipoAiActivate-") + instanceServerName).utf16()));
    HANDLE instanceMutex = nullptr;
    if (!headlessSmoke) {
        const QString mutexName = QStringLiteral("Local\\MipoAiPlatform-") + instanceServerName;
        instanceMutex = CreateMutexW(nullptr, FALSE, reinterpret_cast<LPCWSTR>(mutexName.utf16()));
        const DWORD mutexErr = GetLastError();
        const bool alreadyRunning = (instanceMutex != nullptr && mutexErr == ERROR_ALREADY_EXISTS)
            || (instanceMutex == nullptr && mutexErr == ERROR_ACCESS_DENIED);
        if (alreadyRunning) {
            signalExistingWindowsInstance(instanceServerName, ipcPayload, forceMemoryHome, activateWinMsg);
            if (instanceMutex != nullptr) {
                CloseHandle(instanceMutex);
                instanceMutex = nullptr;
            }
            return 0;
        }
    }
    auto closeInstanceMutex = [&instanceMutex] {
        if (instanceMutex != nullptr) {
            CloseHandle(instanceMutex);
            instanceMutex = nullptr;
        }
    };
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &app, closeInstanceMutex);
#else
    std::unique_ptr<QLockFile> instanceLock;
    if (!headlessSmoke) {
        instanceLock = std::make_unique<QLockFile>(
            QDir::temp().filePath(instanceServerName + QStringLiteral(".lock")));
        instanceLock->setStaleLockTime(0);
        if (!instanceLock->tryLock(0)) {
            for (int attempt = 0; attempt < 6; ++attempt) {
                QLocalSocket probe;
                probe.connectToServer(instanceServerName, QIODevice::ReadWrite);
                if (probe.waitForConnected(250)) {
                    probe.write(ipcPayload);
                    probe.flush();
                    probe.waitForBytesWritten(300);
                    probe.waitForDisconnected(150);
                    probe.disconnectFromServer();
                    return 0;
                }
                QThread::msleep(100);
            }
            return 0;
        }
        QObject::connect(&app, &QCoreApplication::aboutToQuit, &app, [&instanceLock] {
            if (instanceLock) instanceLock->unlock();
        });
    }
#endif

    QLocalServer singleInstanceServer;
    if (!headlessSmoke) {
#ifdef Q_OS_WIN
        singleInstanceServer.setSocketOptions(QLocalServer::UserAccessOption);
#else
        QLocalServer::removeServer(instanceServerName);
#endif
        if (!singleInstanceServer.listen(instanceServerName)) {
#ifdef Q_OS_WIN
            QLocalServer::removeServer(instanceServerName);
            singleInstanceServer.listen(instanceServerName);
#endif
        }
        QObject::connect(&app, &QCoreApplication::aboutToQuit, &singleInstanceServer, &QLocalServer::close);
    }

    QFont defaultFont = app.font();
    defaultFont.setStyleStrategy(QFont::PreferAntialias);
    defaultFont.setHintingPreference(QFont::PreferNoHinting);
    app.setFont(defaultFont);

    // Context property objects MUST be constructed before QQmlApplicationEngine so
    // C++ stack teardown destroys the QML engine first while backends remain alive.
    LocaleManager locale;
    AppRegistry appRegistry;
    if (!headlessSmoke) {
        const QString logsDir = QDir(appRegistry.platformDataRootPath()).filePath(QStringLiteral("logs"));
        QDir().mkpath(logsDir);
        desktopLogFilePath() = QDir(logsDir).filePath(QStringLiteral("mipo-desktop.log"));
        writeDesktopLogLine(QStringLiteral("INFO"),
                            QStringLiteral("session started version=%1 os=%2 mode=%3")
                                .arg(QCoreApplication::applicationVersion(),
                                     QSysInfo::prettyProductName(),
                                     standaloneAppId.isEmpty() ? QStringLiteral("main") : standaloneAppId));
        qInstallMessageHandler(mipoDesktopMessageHandler);
        QObject::connect(&app, &QCoreApplication::aboutToQuit, []() {
            qInstallMessageHandler(nullptr);
        });
    }
    const bool isStandaloneMultiWindow = (!headlessSmoke && !standaloneAppId.isEmpty() && appRegistry.isMultiWindowApp(standaloneAppId));
    if (isStandaloneMultiWindow) {
        app.setQuitOnLastWindowClosed(false);
    }
    std::unique_ptr<MemoryBridge> bridge;
    if (!isStandaloneMultiWindow) {
        bridge = std::make_unique<MemoryBridge>();
    }
    BrowserHelper browserHelper;
    ThemeManager theme;
    WindowController windowController;
    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("mipoicon"), new MipoIconProvider());
    engine.rootContext()->setContextProperty(QStringLiteral("mipoIconProviderReady"), true);

    locale.syncAppTranslations(appRegistry.listInstalledApps());
    QObject::connect(&appRegistry, &AppRegistry::appsChanged, &locale, [&locale, &appRegistry, &engine] {
        locale.syncAppTranslations(appRegistry.listInstalledApps());
        engine.retranslate();
    });
    QObject::connect(&locale, &LocaleManager::languageChanged, &engine, &QQmlEngine::retranslate);
    QObject::connect(&locale, &LocaleManager::languageChanged, &appRegistry, &AppRegistry::refreshLocale);
    windowController.setDarkTheme(theme.dark());
    QObject::connect(&theme, &ThemeManager::themeChanged, &windowController, [&theme, &windowController] {
        windowController.setDarkTheme(theme.dark());
    });
    windowController.setInstanceKey(instanceServerName);

    OpenIdeWindowManager *openIdeMgr = appRegistry.openIdeWindows();
#ifdef Q_OS_WIN
    WindowsActivationFilter winActivationFilter(
        activateWinMsg,
        &windowController,
        isStandaloneMultiWindow ? openIdeMgr : nullptr);
    app.installNativeEventFilter(&winActivationFilter);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &app, [&app, &winActivationFilter] {
        app.removeNativeEventFilter(&winActivationFilter);
    });
#endif

    QObject::connect(&singleInstanceServer, &QLocalServer::newConnection, &windowController,
                     [&singleInstanceServer, &windowController, openIdeMgr, isStandaloneMultiWindow] {
        while (QLocalSocket *client = singleInstanceServer.nextPendingConnection()) {
            if (client->bytesAvailable() == 0) {
                client->waitForReadyRead(150);
            }
            const QByteArray data = client->readAll();
            const QVariantMap cmdMap = parseInstanceIpcCommand(data);
            if (isStandaloneMultiWindow && openIdeMgr) {
                openIdeMgr->handleExternalCommand(cmdMap);
            } else {
                const QString cmd = cmdMap.value(QStringLiteral("cmd")).toString().toLower();
                const bool goHome = (cmd == QLatin1String("activate_home"));
                windowController.requestActivation(goHome);
            }
            client->disconnectFromServer();
            client->deleteLater();
        }
    });

    QVariantMap standaloneIdentity;
    if (!standaloneAppId.isEmpty()) {
        const QVariantMap targetApp = appRegistry.appById(standaloneAppId);
        const QString rawName = targetApp.value(QStringLiteral("name")).toString().trimmed();
        const QString displayName = rawName.isEmpty() ? standaloneAppId : rawName;
        const QString bundleTitle = StandaloneApp::shortcutDisplayTitle(
            displayName, StandaloneApp::sanitizedBundleSlug(standaloneAppId));
        const QString iconName = targetApp.value(QStringLiteral("icon")).toString().trimmed();
        const QString category = targetApp.value(QStringLiteral("category")).toString().trimmed();

        setProcessPlatformAppIdentity(standaloneAppId, bundleTitle);
        if (!targetApp.isEmpty()) {
            StandaloneApp::ensureRuntimeDesktopIdentity(targetApp, resolvedExecutablePath);
        }
        standaloneIdentity = appRegistry.appPlatformIdentity(standaloneAppId);

        QByteArray iconPng512;
        const QIcon multiIcon = buildMultiSizeAppIcon(standaloneAppId, iconName, category, displayName, &iconPng512);
        if (!multiIcon.isNull()) {
            QApplication::setWindowIcon(multiIcon);
        }
        setMacPlatformAppIcon(iconPng512);

        if (isStandaloneMultiWindow && openIdeMgr) {
            configureMacStandaloneMultiWindowApp(
                bundleTitle,
                iconPng512,
                openIdeMgr,
                [openIdeMgr]() {
                    openIdeMgr->handleExternalCommand({
                        {QStringLiteral("cmd"), QStringLiteral("open_window")},
                        {QStringLiteral("blank"), true}
                    });
                },
                [openIdeMgr]() {
                    openIdeMgr->handleExternalCommand({
                        {QStringLiteral("cmd"), QStringLiteral("pick_project_new_window")}
                    });
                },
                [openIdeMgr]() {
                    openIdeMgr->handleExternalCommand({
                        {QStringLiteral("cmd"), QStringLiteral("bring_all_to_front")}
                    });
                },
                [openIdeMgr]() {
                    openIdeMgr->handleExternalCommand({
                        {QStringLiteral("cmd"), QStringLiteral("activate")}
                    });
                });
        }

        QTimer::singleShot(50, &app, [bundleTitle, iconPng512] {
            QGuiApplication::setApplicationDisplayName(bundleTitle);
            setMacPlatformAppIcon(iconPng512);
        });
#ifndef Q_OS_MACOS
    } else {
#ifdef Q_OS_WIN
        // Use the full-bleed multi-resolution Windows .ico / full-bleed PNG so taskbar and titlebar
        // icons match standard Windows app icon optical size (zero macOS transparent margin shrinkage).
        QIcon winIcon(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-ai.ico"));
        if (winIcon.isNull()) {
            const QPixmap src(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-win-icon.png"));
            if (!src.isNull()) {
                for (const int s : {16, 24, 32, 48, 64, 128, 256}) {
                    winIcon.addPixmap(src.scaled(s, s, Qt::KeepAspectRatio, Qt::SmoothTransformation));
                }
            }
        }
        QApplication::setWindowIcon(winIcon.isNull()
            ? QIcon(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-win-icon.png"))
            : winIcon);
#else
        QApplication::setWindowIcon(QIcon(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-ai.png")));
#endif
#endif
    }

    qmlRegisterType<GraphView>("Mipo.Ai", 1, 0, "GraphView");
    qmlRegisterType<CadViewport>("Mipo.Cad", 1, 0, "CadViewport");
    qmlRegisterType<NativeWebView>("MipoNativeWebView", 1, 0, "NativeWebView");
    qmlRegisterType<TerminalCanvas>("Mipo.Terminal", 1, 0, "TerminalCanvas");
    engine.rootContext()->setContextProperty(QStringLiteral("nativeWebViewAvailable"), NativeWebView::isSupportedOnCurrentPlatform());
#ifdef MIPO_OFFLINE_EDITION
    engine.rootContext()->setContextProperty(QStringLiteral("mipoOfflineEdition"), true);
#else
    engine.rootContext()->setContextProperty(QStringLiteral("mipoOfflineEdition"), false);
#endif
    engine.rootContext()->setContextProperty(QStringLiteral("mipoStandaloneAppId"), standaloneAppId);
    const QString standaloneTrayPath = standaloneIdentity.value(QStringLiteral("trayIconPath")).toString().trimmed().isEmpty()
        ? standaloneIdentity.value(QStringLiteral("iconPath")).toString()
        : standaloneIdentity.value(QStringLiteral("trayIconPath")).toString();
    engine.rootContext()->setContextProperty(QStringLiteral("mipoStandaloneIconPath"), standaloneTrayPath);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoForceMemoryHome"), forceMemoryHome);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoStartMinimized"),
                                             standaloneAppId.isEmpty() && startMinimized && !startInTray && !backgroundWake);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoStartInTray"),
                                             standaloneAppId.isEmpty() && (startInTray || backgroundWake));
    if (standaloneAppId.isEmpty()) {
        if (startInTray || backgroundWake) {
            windowController.setInitialLaunchMode(QStringLiteral("tray"));
        } else if (startMinimized) {
            windowController.setInitialLaunchMode(QStringLiteral("minimized"));
        }
    }
    engine.rootContext()->setContextProperty(QStringLiteral("mipoInitialOpenIdeProject"), initialProject);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoInitialOpenIdeFiles"), initialFiles);
    engine.rootContext()->setContextProperty(QStringLiteral("mipoOpenIdeIdentity"), standaloneIdentity);
    if (bridge) {
        engine.rootContext()->setContextProperty(QStringLiteral("memoryBridge"), bridge.get());
    }
    engine.rootContext()->setContextProperty(QStringLiteral("appRegistry"), &appRegistry);
    engine.rootContext()->setContextProperty(QStringLiteral("sidecarManager"), appRegistry.sidecarManager());
    engine.rootContext()->setContextProperty(QStringLiteral("multiWindowManager"), appRegistry.openIdeWindowManager());
    engine.rootContext()->setContextProperty(QStringLiteral("openIdeWindowManager"), appRegistry.openIdeWindowManager());
    engine.rootContext()->setContextProperty(QStringLiteral("browserHelper"), &browserHelper);
    CapabilityRegistry capabilities;
    engine.rootContext()->setContextProperty(QStringLiteral("mipoCapabilities"), &capabilities);
    engine.rootContext()->setContextProperty(QStringLiteral("themeManager"), &theme);
    engine.rootContext()->setContextProperty(QStringLiteral("localeManager"), &locale);
    engine.rootContext()->setContextProperty(QStringLiteral("windowController"), &windowController);

    QStringList smokeWarnings;
    if (headlessSmoke) {
        QObject::connect(&engine, &QQmlEngine::warnings, &app, [&smokeWarnings](const QList<QQmlError> &warnings) {
            for (const QQmlError &err : warnings) {
                const QString msg = err.toString();
                smokeWarnings.append(msg);
                std::fprintf(stderr, "[headless-smoke] QML warning: %s\n", msg.toUtf8().constData());
            }
        });
    }
    QObject::connect(&engine, &QQmlApplicationEngine::objectCreationFailed, &app, [] {
        QCoreApplication::exit(-1);
    }, Qt::QueuedConnection);

    if (isStandaloneMultiWindow) {
        engine.loadFromModule(QStringLiteral("MipoAi"), QStringLiteral("OpenIdeHost"));
        if (engine.rootObjects().isEmpty()) {
            return -1;
        }
        return app.exec();
    }

    engine.loadFromModule(QStringLiteral("MipoAi"), QStringLiteral("Main"));
    if (headlessSmoke) {
        app.setQuitOnLastWindowClosed(false);
        const auto rootObjects = engine.rootObjects();
        auto *rootWin = qobject_cast<QQuickWindow *>(rootObjects.value(0));
        if (rootObjects.isEmpty() || !rootWin) {
            std::fprintf(stderr, "[headless-smoke] FAIL: Main.qml failed to instantiate root QQuickWindow\n");
            return 1;
        }
        rootWin->setVisible(false);
        // Also verify dynamically instantiated top-level components compile cleanly.
        const QStringList extraComponents = {
            QStringLiteral("OpenIdeHost"),
            QStringLiteral("OpenIdeWindow"),
            QStringLiteral("MipoLegalDialog"),
            QStringLiteral("SettingsAboutCard"),
            QStringLiteral("UpdateAvatarToast"),
            QStringLiteral("BeginnerGuideOverlay"),
        };
        for (const QString &typeName : extraComponents) {
            QQmlComponent comp(&engine);
            comp.loadFromModule(QStringLiteral("MipoAi"), typeName);
            if (comp.isError()) {
                for (const QQmlError &err : comp.errors()) {
                    std::fprintf(stderr, "[headless-smoke] FAIL %s: %s\n",
                                 typeName.toUtf8().constData(), err.toString().toUtf8().constData());
                }
                return 1;
            }
        }
        QTimer::singleShot(150, &app, [&app, &smokeWarnings] {
            for (const QString &w : smokeWarnings) {
                if (w.contains(QStringLiteral("Cannot assign to non-existent property"))
                    || w.contains(QStringLiteral("is not a type"))
                    || w.contains(QStringLiteral("unavailable"))
                    || w.contains(QStringLiteral("ReferenceError"))
                    || w.contains(QStringLiteral("TypeError"))) {
                    std::fprintf(stderr, "[headless-smoke] FAIL due to fatal QML error: %s\n", w.toUtf8().constData());
                    app.exit(1);
                    return;
                }
            }
            std::fprintf(stderr, "[headless-smoke] PASS: Main.qml and all core components loaded cleanly.\n");
            app.exit(0);
        });
        return app.exec();
    }
    if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0))) {
        windowController.attach(window);
        if (standaloneAppId.isEmpty()) {
            AutoStart::syncDaemonPathIfEnabled(bridge ? bridge->resolvedHostPath() : QString());
            if (backgroundWake || startInTray) {
                window->setVisible(false);
            } else if (startMinimized) {
                windowController.startWindowMinimized(window);
            }
        } else {
            windowController.applyAppWindowIdentity(
                window,
                standaloneAppId,
                standaloneIdentity.value(QStringLiteral("displayTitle")).toString(),
                standaloneIdentity.value(QStringLiteral("iconPath")).toString(),
                standaloneIdentity.value(QStringLiteral("relaunchCommand")).toString());
        }
    }
    return app.exec();
}
