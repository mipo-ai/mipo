#include "sidecarmanager.h"
#include "appregistry.h"
#include "appregistry_internal.h"
#include "mipo_i18n.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointer>
#include <QProcess>
#include <QProcessEnvironment>
#include <QStandardPaths>
#include <QTimer>

#ifdef Q_OS_MACOS
#include <sys/sysctl.h>
#endif
#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace {

#ifdef Q_OS_MACOS
bool isRunningUnderRosetta()
{
    int translated = 0;
    size_t size = sizeof(translated);
    return sysctlbyname("sysctl.proc_translated", &translated, &size, nullptr, 0) == 0 && translated == 1;
}
#endif

QVariantMap makeSidecarError(const QString &code, const QString &message)
{
    return {
        {QStringLiteral("ok"), false},
        {QStringLiteral("errorCode"), code},
        {QStringLiteral("code"), code},
        {QStringLiteral("message"), message}
    };
}

QString resolveInterpreterForScript(const QString &entryPath, QStringList &argsOut)
{
    const QString lower = entryPath.toLower();
    if (lower.endsWith(QStringLiteral(".py"))) {
        QString py = QStandardPaths::findExecutable(QStringLiteral("python3"));
        if (py.isEmpty()) py = QStandardPaths::findExecutable(QStringLiteral("python"));
        if (!py.isEmpty()) {
            argsOut.prepend(entryPath);
            argsOut.prepend(QStringLiteral("-u"));
#ifdef Q_OS_MACOS
            // Under Rosetta 2 on Apple Silicon, macOS's universal /usr/bin/python3
            // xcrun shim inherits x86_64 and fails to dlopen arm64-only libxcrun.dylib.
            // Invoking it through /usr/bin/arch -arm64 runs the native arm64 slice cleanly.
            if (py == QStringLiteral("/usr/bin/python3") && isRunningUnderRosetta()) {
                const QString archBin = QStringLiteral("/usr/bin/arch");
                if (QFileInfo::exists(archBin)) {
                    argsOut.prepend(py);
                    argsOut.prepend(QStringLiteral("-arm64"));
                    return archBin;
                }
            }
#endif
            return py;
        }
    } else if (lower.endsWith(QStringLiteral(".mjs")) || lower.endsWith(QStringLiteral(".js"))) {
        const QString node = QStandardPaths::findExecutable(QStringLiteral("node"));
        if (!node.isEmpty()) {
            argsOut.prepend(entryPath);
            return node;
        }
    }
    return entryPath;
}

bool isPathInTrustedHostSidecarDir(const QString &entryPath)
{
    QStringList searchDirs;
    const QString envDir = qEnvironmentVariable("MIPO_SIDECARS_DIR").trimmed();
    if (!envDir.isEmpty()) searchDirs << envDir;
    const QString appBinDir = QCoreApplication::applicationDirPath();
    if (!appBinDir.isEmpty()) {
        searchDirs << QDir(appBinDir).filePath(QStringLiteral("sidecars"))
                   << QDir(appBinDir).filePath(QStringLiteral("../Resources/sidecars"));
    }
    const QString officialRootDir = qEnvironmentVariable("MIPO_OFFICIAL_APPS_DIR").trimmed();
    if (!officialRootDir.isEmpty()) {
        searchDirs << QDir(officialRootDir).filePath(QStringLiteral("../sidecars"));
    }
#ifdef MIPO_SIDECARS_BUILD_DIR
    searchDirs << QStringLiteral(MIPO_SIDECARS_BUILD_DIR);
#endif
    for (const QString &dir : searchDirs) {
        if (!dir.isEmpty() && AppRegistryInternal::isPathContainedInDir(dir, entryPath)) {
            return true;
        }
    }
    return false;
}

} // namespace

SidecarManager::SidecarManager(AppRegistry *registry, QObject *parent)
    : QObject(parent)
    , registry_(registry)
{
    idleReaperTimer_ = new QTimer(this);
    idleReaperTimer_->setInterval(60000);
    connect(idleReaperTimer_, &QTimer::timeout, this, &SidecarManager::reapIdleOnDemandSidecars);
    idleReaperTimer_->start();
}

void SidecarManager::reapIdleOnDemandSidecars()
{
    constexpr qint64 kIdleTimeoutMs = 180000; // 3 minutes idle auto-teardown for MCP-only sidecars
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    QStringList toStop;
    for (auto it = processes_.constBegin(); it != processes_.constEnd(); ++it) {
        if (!it.value().onDemandMcpOnly || it.value().stopping) continue;
        if (nowMs - it.value().lastActivityMs < kIdleTimeoutMs) continue;
        bool hasPending = false;
        for (auto pit = pending_.constBegin(); pit != pending_.constEnd(); ++pit) {
            if (pit.value().appId == it.key()) { hasPending = true; break; }
        }
        if (!hasPending) toStop.append(it.key());
    }
    for (const QString &id : toStop) {
        stop(id);
    }
}

SidecarManager::~SidecarManager()
{
    stopAll();
}

bool SidecarManager::hasSidecar(const QString &appId) const
{
    if (!registry_) return false;
    const QVariantMap sc = registry_->sidecarConfigForApp(appId.trimmed());
    return !sc.value(QStringLiteral("entryPath")).toString().trimmed().isEmpty();
}

bool SidecarManager::isRunning(const QString &appId) const
{
    const auto it = processes_.constFind(appId.trimmed());
    return it != processes_.constEnd()
        && it.value().process != nullptr
        && it.value().process->state() == QProcess::Running;
}

bool SidecarManager::ensureStarted(const QString &appId)
{
    const QString id = appId.trimmed();
    if (id.isEmpty() || !registry_) return false;
    if (isRunning(id)) return true;

    const QVariantMap app = registry_->appById(id);
    const QVariantMap sc = registry_->sidecarConfigForApp(id);
    const QString entryPath = sc.value(QStringLiteral("entryPath")).toString().trimmed();
    if (entryPath.isEmpty() || !QFileInfo::exists(entryPath)) return false;
    const QVariantMap access = registry_->checkSubAppAccess(id);
    if (!access.value(QStringLiteral("allowed"), true).toBool()) return false;

    const QString appDir = !app.value(QStringLiteral("installedPath")).toString().trimmed().isEmpty()
        ? app.value(QStringLiteral("installedPath")).toString().trimmed()
        : qEnvironmentVariable("MIPO_APP_DIR").trimmed();
    const QString tier = app.value(QStringLiteral("trustTier")).toString();
    const bool isOfficial = app.value(QStringLiteral("official")).toBool()
        || tier == QLatin1String("official_signed");
    const bool inAppDir = !appDir.isEmpty() && AppRegistryInternal::isPathContainedInDir(appDir, entryPath);
    if (!inAppDir && !(isOfficial && isPathInTrustedHostSidecarDir(entryPath))) {
        return false;
    }
    const QVariantMap approval = registry_->sidecarApprovalStatus(id);
    if (!approval.value(QStringLiteral("allowed"), true).toBool()) {
        return false;
    }

#ifndef Q_OS_WIN
    const QFileDevice::Permissions curPerms = QFile::permissions(entryPath);
    if (!(curPerms & QFileDevice::ExeOwner)) {
        QFile::setPermissions(entryPath, curPerms | QFileDevice::ExeOwner | QFileDevice::ReadOwner);
    }
#endif

    QStringList args = sc.value(QStringLiteral("args")).toStringList();
    const QString program = resolveInterpreterForScript(entryPath, args);
    if (program.isEmpty()) return false;

    const QString dataDir = registry_->appDataPath(id);
    const QString dataRoot = registry_->platformDataRootPath();

    QMap<QString, QString> overrides;
    overrides.insert(QStringLiteral("MIPO_APP_ID"), id);
    overrides.insert(QStringLiteral("MIPO_APP_VERSION"), app.value(QStringLiteral("version")).toString());
    if (!appDir.isEmpty()) overrides.insert(QStringLiteral("MIPO_APP_DIR"), appDir);
    if (!dataDir.isEmpty()) overrides.insert(QStringLiteral("MIPO_APP_DATA_DIR"), dataDir);
    if (!dataRoot.isEmpty()) overrides.insert(QStringLiteral("MIPO_DATA_ROOT"), dataRoot);
    if (QStandardPaths::isTestModeEnabled()) {
        overrides.insert(QStringLiteral("MIPO_TEST_MODE"), QStringLiteral("1"));
    }

    const QString platformDir = QDir(dataRoot).filePath(QStringLiteral("platform"));
    QFile epFile(QDir(platformDir).filePath(QStringLiteral("sdk-endpoint.json")));
    if (epFile.open(QIODevice::ReadOnly)) {
        const QString ep = QJsonDocument::fromJson(epFile.readAll()).object()
            .value(QStringLiteral("endpoint")).toString().trimmed();
        if (!ep.isEmpty()) overrides.insert(QStringLiteral("MIPO_SDK_ENDPOINT"), ep);
    }
    const QVariantMap extraEnv = sc.value(QStringLiteral("env")).toMap();
    const QProcessEnvironment env = AppRegistryInternal::buildSanitizedSubprocessEnv(overrides, extraEnv, tier);

    auto *proc = new QProcess(this);
    proc->setProgram(program);
    proc->setArguments(args);
    proc->setWorkingDirectory(appDir.isEmpty() ? QFileInfo(entryPath).absolutePath() : appDir);
    proc->setProcessEnvironment(env);
    proc->setProcessChannelMode(QProcess::SeparateChannels);
#ifdef Q_OS_WIN
    proc->setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
        cpArgs->flags |= CREATE_NO_WINDOW;
    });
#endif

    const QString logsDir = QDir(dataRoot).filePath(QStringLiteral("logs"));
    QDir().mkpath(logsDir);
    proc->setStandardErrorFile(QDir(logsDir).filePath(id + QStringLiteral(".sidecar.log")), QIODevice::Append);

    connect(proc, &QProcess::readyReadStandardOutput, this, [this, id]() {
        handleStdout(id);
    });
    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished),
            this, [this, id, proc](int exitCode, QProcess::ExitStatus) {
        handleFinished(id, proc, exitCode);
    });

    SidecarProcess entry;
    entry.process = proc;
    entry.restartPolicy = sc.value(QStringLiteral("restartPolicy"), QStringLiteral("on-failure")).toString();
    entry.lastActivityMs = QDateTime::currentMSecsSinceEpoch();
    processes_.insert(id, entry);

    proc->start();
    if (!proc->waitForStarted(4000)) {
        processes_.remove(id);
        proc->deleteLater();
        return false;
    }
    emit sidecarStateChanged(id, true);
    return true;
}

QString SidecarManager::callAsync(const QString &appId,
                                  const QString &method,
                                  const QVariantMap &params)
{
    const QString id = appId.trimmed();
    const QString reqId = QStringLiteral("sc-%1").arg(nextRequestId_++);
    if (id.isEmpty() || method.trimmed().isEmpty()) {
        QTimer::singleShot(0, this, [this, reqId, id, method]() {
            emit reply(reqId, id, method, false, QVariant(),
                       QStringLiteral("INVALID_INPUT"),
                       mipoTr(QStringLiteral("Sidecar 调用缺少 appId 或 method")));
        });
        return reqId;
    }
    if (!ensureStarted(id)) {
        const QVariantMap access = registry_ ? registry_->checkSubAppAccess(id) : QVariantMap{};
        const bool denied = !access.value(QStringLiteral("allowed"), true).toBool();
        const QString code = denied
            ? access.value(QStringLiteral("reasonCode"), QStringLiteral("APP_NOT_AUTHORIZED")).toString()
            : QStringLiteral("SIDECAR_UNAVAILABLE");
        const QString msg = denied
            ? access.value(QStringLiteral("message")).toString()
            : mipoTr(QStringLiteral("无法启动该子应用的后台 Sidecar 引擎"));
        QTimer::singleShot(0, this, [this, reqId, id, method, code, msg]() {
            emit reply(reqId, id, method, false, QVariant(), code, msg);
        });
        return reqId;
    }

    auto it = processes_.find(id);
    if (it == processes_.end() || !it->process || it->process->state() != QProcess::Running) {
        QTimer::singleShot(0, this, [this, reqId, id, method]() {
            emit reply(reqId, id, method, false, QVariant(),
                       QStringLiteral("SIDECAR_OFFLINE"),
                       mipoTr(QStringLiteral("Sidecar 进程未运行")));
        });
        return reqId;
    }
    it->lastActivityMs = QDateTime::currentMSecsSinceEpoch();
    if (method.trimmed() != QLatin1String("app.invoke")) {
        it->onDemandMcpOnly = false;
    }

    QJsonObject frame;
    frame.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    frame.insert(QStringLiteral("id"), reqId);
    frame.insert(QStringLiteral("method"), method.trimmed());
    frame.insert(QStringLiteral("params"), QJsonObject::fromVariantMap(params));
    const QByteArray payload = QJsonDocument(frame).toJson(QJsonDocument::Compact) + '\n';

    pending_.insert(reqId, PendingRequest{id, method.trimmed()});
    if (it->process->write(payload) != payload.size()) {
        pending_.remove(reqId);
        QTimer::singleShot(0, this, [this, reqId, id, method]() {
            emit reply(reqId, id, method, false, QVariant(),
                       QStringLiteral("SIDECAR_WRITE_FAILED"),
                       mipoTr(QStringLiteral("写入 Sidecar 管道失败")));
        });
    }
    return reqId;
}

QVariantMap SidecarManager::call(const QString &appId,
                                 const QString &method,
                                 const QVariantMap &params,
                                 int timeoutMs)
{
    const QString id = appId.trimmed();
    if (id.isEmpty() || method.trimmed().isEmpty()) {
        return makeSidecarError(QStringLiteral("INVALID_INPUT"),
                                mipoTr(QStringLiteral("Sidecar 调用缺少 appId 或 method")));
    }
    const bool wasRunning = isRunning(id);
    if (!ensureStarted(id)) {
        const QVariantMap access = registry_ ? registry_->checkSubAppAccess(id) : QVariantMap{};
        if (!access.value(QStringLiteral("allowed"), true).toBool()) {
            return makeSidecarError(
                access.value(QStringLiteral("reasonCode"), QStringLiteral("APP_NOT_AUTHORIZED")).toString(),
                access.value(QStringLiteral("message")).toString());
        }
        return makeSidecarError(QStringLiteral("SIDECAR_UNAVAILABLE"),
                                mipoTr(QStringLiteral("无法启动该子应用的后台 Sidecar 引擎")));
    }
    if (auto it = processes_.find(id); it != processes_.end()) {
        it->lastActivityMs = QDateTime::currentMSecsSinceEpoch();
        if (!wasRunning && method.trimmed() == QLatin1String("app.invoke")) {
            it->onDemandMcpOnly = true;
        } else if (method.trimmed() != QLatin1String("app.invoke")) {
            it->onDemandMcpOnly = false;
        }
    }

    QPointer<SidecarManager> self(this);
    struct SyncCallGuard {
        QPointer<SidecarManager> mgr;
        explicit SyncCallGuard(SidecarManager *m) : mgr(m) {
            if (mgr) {
                const bool wasIdle = (mgr->syncCallDepth_ == 0);
                ++mgr->syncCallDepth_;
                if (wasIdle) emit mgr->inSyncCallChanged();
            }
        }
        ~SyncCallGuard() {
            if (mgr) {
                mgr->syncCallDepth_ = qMax(0, mgr->syncCallDepth_ - 1);
                if (mgr->syncCallDepth_ == 0) emit mgr->inSyncCallChanged();
            }
        }
    } guard(this);

    QVariantMap outcome;
    bool resolved = false;
    QEventLoop loop;
    QTimer timer;
    timer.setSingleShot(true);
    const int boundedMs = qBound(500, timeoutMs, 120000);

    const QString reqId = callAsync(id, method, params);
    const QMetaObject::Connection conn = connect(
        this, &SidecarManager::reply, &loop,
        [&](const QString &gotId, const QString &, const QString &, bool ok,
            const QVariant &result, const QString &errCode, const QString &errMsg) {
            if (gotId != reqId) return;
            resolved = true;
            if (ok) {
                outcome = {{QStringLiteral("ok"), true}, {QStringLiteral("result"), result}};
            } else {
                outcome = makeSidecarError(errCode, errMsg);
            }
            loop.quit();
        });
    connect(&timer, &QTimer::timeout, &loop, &QEventLoop::quit);
    timer.start(boundedMs);
    // Exclude user input events so clicking another tab/sub-app cannot re-enter
    // QML Loader teardown while this synchronous call is still on the C++ stack.
    loop.exec(QEventLoop::ExcludeUserInputEvents);
    disconnect(conn);

    if (!self) {
        return makeSidecarError(QStringLiteral("SIDECAR_STOPPED"),
                                mipoTr(QStringLiteral("Sidecar 已停止")));
    }
    if (!resolved) {
        pending_.remove(reqId);
        return makeSidecarError(QStringLiteral("SIDECAR_TIMEOUT"),
                                mipoTr(QStringLiteral("Sidecar 响应超时")));
    }
    return outcome;
}

void SidecarManager::stop(const QString &appId)
{
    const QString id = appId.trimmed();
    if (!processes_.contains(id)) return;
    SidecarProcess entry = processes_.take(id);
    entry.stopping = true;
    QProcess *proc = entry.process;
    if (proc) {
        // Disconnect before waitForFinished() so draining stdout or process exit
        // cannot re-enter handleStdout()/handleFinished() and mutate processes_.
        proc->disconnect(this);
        if (proc->state() != QProcess::NotRunning) {
            const QByteArray shutdownFrame =
                QByteArrayLiteral("{\"jsonrpc\":\"2.0\",\"method\":\"sidecar.shutdown\",\"params\":{}}\n");
            proc->write(shutdownFrame);
            proc->closeWriteChannel();
            if (!proc->waitForFinished(500)) {
                proc->terminate();
                if (!proc->waitForFinished(500)) {
                    proc->kill();
                    proc->waitForFinished(400);
                }
            }
        }
        proc->deleteLater();
    }
    failAllPendingForApp(id, QStringLiteral("SIDECAR_STOPPED"), mipoTr(QStringLiteral("Sidecar 已停止")));
    emit sidecarStateChanged(id, false);
}

void SidecarManager::stopAll()
{
    const QStringList ids = processes_.keys();
    for (const QString &id : ids) {
        stop(id);
    }
}

void SidecarManager::handleStdout(const QString &appId)
{
    QList<QByteArray> completeLines;
    {
        auto it = processes_.find(appId);
        if (it == processes_.end() || it->stopping || !it->process) return;
        it->stdoutBuffer.append(it->process->readAllStandardOutput());
        while (true) {
            const qsizetype nl = it->stdoutBuffer.indexOf('\n');
            if (nl < 0) break;
            const QByteArray line = it->stdoutBuffer.left(nl).trimmed();
            it->stdoutBuffer.remove(0, nl + 1);
            if (!line.isEmpty()) completeLines.append(line);
        }
    }

    // Emit replies/events only AFTER releasing the QHash iterator so re-entrant
    // slots (e.g. calling stop(), ensureStarted(), or nested QEventLoop calls)
    // can never invalidate `processes_` iterators while looping over frames.
    for (const QByteArray &line : completeLines) {
        const QJsonDocument doc = QJsonDocument::fromJson(line);
        if (!doc.isObject()) continue;
        const QJsonObject obj = doc.object();

        if (obj.contains(QStringLiteral("id")) && !obj.value(QStringLiteral("id")).isNull()) {
            const QString reqId = obj.value(QStringLiteral("id")).isString()
                ? obj.value(QStringLiteral("id")).toString()
                : QString::number(obj.value(QStringLiteral("id")).toVariant().toLongLong());
            const PendingRequest req = pending_.take(reqId);
            if (req.appId.isEmpty()) continue;

            if (obj.contains(QStringLiteral("error")) && obj.value(QStringLiteral("error")).isObject()) {
                const QJsonObject errObj = obj.value(QStringLiteral("error")).toObject();
                const QJsonObject dataObj = errObj.value(QStringLiteral("data")).toObject();
                const QString code = dataObj.value(QStringLiteral("errorCode"))
                    .toString(QStringLiteral("SIDECAR_ERROR"));
                const QString msg = errObj.value(QStringLiteral("message"))
                    .toString(mipoTr(QStringLiteral("Sidecar 执行失败")));
                emit reply(reqId, req.appId, req.method, false, QVariant(), code, msg);
            } else {
                emit reply(reqId, req.appId, req.method, true,
                           obj.value(QStringLiteral("result")).toVariant(),
                           QString(), QString());
            }
        } else if (obj.contains(QStringLiteral("method"))) {
            const QString eventName = obj.value(QStringLiteral("method")).toString().trimmed();
            const QVariantMap payload = obj.value(QStringLiteral("params")).toObject().toVariantMap();
            if (!eventName.isEmpty()) {
                emit eventReceived(appId, eventName, payload);
            }
        }
    }
}

void SidecarManager::handleFinished(const QString &appId, QProcess *proc, int exitCode)
{
    auto it = processes_.find(appId);
    if (it != processes_.end() && it->process == proc) {
        const bool expected = it->stopping;
        processes_.remove(appId);
        if (!expected) {
            failAllPendingForApp(
                appId,
                QStringLiteral("SIDECAR_EXITED"),
                mipoTr(QStringLiteral("Sidecar 进程意外退出（退出码 %1）")).arg(exitCode));
        }
        emit sidecarStateChanged(appId, false);
    }
    if (proc) proc->deleteLater();
}

void SidecarManager::failAllPendingForApp(const QString &appId, const QString &code, const QString &message)
{
    QList<QString> toFail;
    for (auto it = pending_.constBegin(); it != pending_.constEnd(); ++it) {
        if (it.value().appId == appId) toFail.append(it.key());
    }
    for (const QString &reqId : toFail) {
        const PendingRequest req = pending_.take(reqId);
        emit reply(reqId, req.appId, req.method, false, QVariant(), code, message);
    }
}
