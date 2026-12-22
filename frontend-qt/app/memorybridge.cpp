#include "memorybridge.h"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDebug>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QHostAddress>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QMessageAuthenticationCode>
#include <QRandomGenerator>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpSocket>
#include <QThread>
#include <QTimer>

#include <cmath>
#include "mipo_i18n.h"
#include "mipo_ipc_key.h"
#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

#ifndef MIPO_HOST_BINARY_PATH
#define MIPO_HOST_BINARY_PATH "mipo-ai-host"
#endif

namespace {

bool constantTimeEqual(const QByteArray &a, const QByteArray &b) {
    if (a.size() != b.size()) return false;
    unsigned char diff = 0;
    for (qsizetype i = 0; i < a.size(); ++i) {
        diff |= static_cast<unsigned char>(a[i]) ^ static_cast<unsigned char>(b[i]);
    }
    return diff == 0;
}

void scrubBytes(void *ptr, size_t len) {
    volatile unsigned char *p = static_cast<volatile unsigned char *>(ptr);
    for (size_t i = 0; i < len; ++i) {
        p[i] = 0;
    }
}

bool envFlagEnabled(const char *name) {
    const QByteArray val = qgetenv(name).trimmed().toLower();
    return val == "1" || val == "true";
}

QJsonObject readJsonFile(const QString &path) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) return {};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    return doc.isObject() ? doc.object() : QJsonObject{};
}

QString readTrimmedTextFile(const QString &path) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) return {};
    return QString::fromUtf8(file.readAll()).trimmed();
}

} // namespace

MemoryBridge::MemoryBridge(QObject *parent) : QObject(parent) {
    connect(&m_host, &QProcess::readyReadStandardOutput, this, &MemoryBridge::readOutput);
    connect(&m_host, &QProcess::readyReadStandardError, this, &MemoryBridge::readErrorOutput);
    connect(&m_host, &QProcess::errorOccurred, this, &MemoryBridge::processError);
    connect(&m_host, &QProcess::finished, this, &MemoryBridge::processFinished);
    startHost();
}

MemoryBridge::~MemoryBridge() {
    stop();
}

QString MemoryBridge::browserDataHome() {
    const QString overrideDir = QString::fromUtf8(qgetenv("MIPO_BROWSER_USER_DATA")).trimmed();
    if (!overrideDir.isEmpty()) return overrideDir;
#if defined(Q_OS_MACOS)
    return QDir::home().filePath(QStringLiteral("Library/Application Support/MIPO"));
#elif defined(Q_OS_WIN)
    const QString appData = QString::fromUtf8(qgetenv("APPDATA")).trimmed();
    if (!appData.isEmpty()) return QDir(appData).filePath(QStringLiteral("MIPO"));
    return QDir::home().filePath(QStringLiteral("AppData/Roaming/MIPO"));
#else
    const QString xdg = QString::fromUtf8(qgetenv("XDG_CONFIG_HOME")).trimmed();
    if (!xdg.isEmpty()) return QDir(xdg).filePath(QStringLiteral("MIPO"));
    return QDir::home().filePath(QStringLiteral(".config/MIPO"));
#endif
}

QString MemoryBridge::runtimeDir() {
    return QDir(browserDataHome()).filePath(QStringLiteral("runtime"));
}

QString MemoryBridge::locateHostBinary() {
#ifndef MIPO_HARDENED_BUILD
    QByteArray overridePath = qgetenv("MIPO_AI_HOST");
    if (overridePath.isEmpty()) overridePath = qgetenv("MIPO_MEMORY_HOST");
    if (!overridePath.isEmpty()) return QString::fromUtf8(overridePath);
#endif
    QStringList candidates;
    candidates << QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("mipo-ai-host"))
               << QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("../Resources/mipo-ai-host"));
    candidates << QStringLiteral(MIPO_HOST_BINARY_PATH);
#ifdef Q_OS_WIN
    for (QString &candidate : candidates) {
        if (!candidate.endsWith(QStringLiteral(".exe"))) candidate += QStringLiteral(".exe");
    }
#endif
    for (const QString &candidate : candidates) {
        if (QFileInfo::exists(candidate)) return candidate;
    }
    return candidates.last();
}

QString MemoryBridge::hostPath() const {
    return locateHostBinary();
}

void MemoryBridge::closeDaemonChannel() {
    if (m_localSocket) {
        m_localSocket->disconnect(this);
        m_localSocket->abort();
        m_localSocket->deleteLater();
        m_localSocket = nullptr;
    }
    if (m_tcpSocket) {
        m_tcpSocket->disconnect(this);
        m_tcpSocket->abort();
        m_tcpSocket->deleteLater();
        m_tcpSocket = nullptr;
    }
    m_daemonChannel = nullptr;
}

bool MemoryBridge::connectDaemonSocket(const QString &transport, const QString &endpoint) {
    closeDaemonChannel();
    if (transport == QLatin1String("unix")) {
        auto *sock = new QLocalSocket(this);
        sock->connectToServer(endpoint);
        if (!sock->waitForConnected(800)) {
            sock->deleteLater();
            return false;
        }
        m_localSocket = sock;
        m_daemonChannel = sock;
        connect(sock, &QLocalSocket::readyRead, this, &MemoryBridge::readOutput);
        connect(sock, &QLocalSocket::disconnected, this, &MemoryBridge::daemonDisconnected);
        return true;
    }
    if (transport == QLatin1String("tcp")) {
        const qsizetype colon = endpoint.lastIndexOf(QLatin1Char(':'));
        if (colon <= 0) return false;
        bool ok = false;
        const quint16 port = endpoint.mid(colon + 1).toUShort(&ok);
        if (!ok || port == 0) return false;
        auto *sock = new QTcpSocket(this);
        sock->connectToHost(QHostAddress::LocalHost, port);
        if (!sock->waitForConnected(800)) {
            sock->deleteLater();
            return false;
        }
        sock->setSocketOption(QAbstractSocket::LowDelayOption, 1);
        m_tcpSocket = sock;
        m_daemonChannel = sock;
        connect(sock, &QTcpSocket::readyRead, this, &MemoryBridge::readOutput);
        connect(sock, &QTcpSocket::disconnected, this, &MemoryBridge::daemonDisconnected);
        return true;
    }
    return false;
}

bool MemoryBridge::sendDaemonUpgradeShutdown(const QString &transport, const QString &endpoint) {
    const QString controlToken = readTrimmedTextFile(QDir(runtimeDir()).filePath(QStringLiteral("daemon-control.token")));
    if (controlToken.isEmpty()) return false;
    if (!connectDaemonSocket(transport, endpoint)) return false;

    QJsonObject req;
    req.insert(QStringLiteral("id"), QStringLiteral("__mipo_upgrade_stop__"));
    req.insert(QStringLiteral("method"), QStringLiteral("daemon.shutdown_for_upgrade"));
    req.insert(QStringLiteral("params"), QJsonObject{{QStringLiteral("controlToken"), controlToken}});
    const QByteArray payload = QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n';
    m_daemonChannel->write(payload);
    m_daemonChannel->waitForBytesWritten(500);
    m_daemonChannel->waitForReadyRead(800);
    closeDaemonChannel();

    const QString metaPath = QDir(runtimeDir()).filePath(QStringLiteral("daemon.json"));
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 4000) {
        if (!QFileInfo::exists(metaPath)) return true;
        QThread::msleep(60);
    }
    return true;
}

bool MemoryBridge::launchDetachedDaemon(const QString &path) {
    QProcess proc;
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("MIPO_DESKTOP_PID"), QString::number(QCoreApplication::applicationPid()));
    env.insert(QStringLiteral("MIPO_DESKTOP_EXE"), QCoreApplication::applicationFilePath());
    env.insert(QStringLiteral("MIPO_PLATFORM_VERSION"), QCoreApplication::applicationVersion());
    if (!env.contains(QStringLiteral("MIPO_DATA_ROOT")) || env.value(QStringLiteral("MIPO_DATA_ROOT")).trimmed().isEmpty()) {
        env.insert(QStringLiteral("MIPO_DATA_ROOT"),
                   QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation));
    }
    proc.setProcessEnvironment(env);
    proc.setProgram(path);
    proc.setArguments({QStringLiteral("--daemon")});
#ifdef Q_OS_WIN
    proc.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
        cpArgs->flags |= CREATE_NO_WINDOW;
    });
#endif
    return proc.startDetached();
}

bool MemoryBridge::performIpcHandshake(bool devHostOverride, QIODevice *channel, bool isDaemonChannel, bool *authFailedOut) {
    if (authFailedOut) *authFailedOut = false;
    static constexpr char kClientDomain[] = "mipo-ipc-desktop-proof-v1";
    static constexpr char kServerDomain[] = "mipo-ipc-host-proof-v1";
    static const QString kHandshakeId = QStringLiteral("__mipo_handshake__");

    QByteArray challengeRaw(32, Qt::Uninitialized);
    QRandomGenerator::system()->fillRange(reinterpret_cast<quint32 *>(challengeRaw.data()), 8);
    const QByteArray challengeHex = challengeRaw.toHex();

    uint8_t rawKey[32] = {};
    MipoIpcKey::unmask(rawKey);
    QByteArray keyBytes(reinterpret_cast<const char *>(rawKey), 32);
    const QByteArray clientMsg = QByteArray(kClientDomain, sizeof(kClientDomain)) + challengeHex;
    const QByteArray serverMsg = QByteArray(kServerDomain, sizeof(kServerDomain)) + challengeHex;
    const QByteArray clientProof = QMessageAuthenticationCode::hash(clientMsg, keyBytes, QCryptographicHash::Sha256).toHex();
    const QByteArray expectedServerProof = QMessageAuthenticationCode::hash(serverMsg, keyBytes, QCryptographicHash::Sha256).toHex();
    scrubBytes(rawKey, sizeof(rawKey));
    scrubBytes(keyBytes.data(), static_cast<size_t>(keyBytes.size()));

    QJsonObject params;
    params.insert(QStringLiteral("challenge"), QString::fromLatin1(challengeHex));
    params.insert(QStringLiteral("clientProof"), QString::fromLatin1(clientProof));
    params.insert(QStringLiteral("desktopPid"), static_cast<qint64>(QCoreApplication::applicationPid()));
    params.insert(QStringLiteral("desktopExe"), QCoreApplication::applicationFilePath());
    if (envFlagEnabled("MIPO_DISABLE_MCP_RELAY")) {
        params.insert(QStringLiteral("role"), QStringLiteral("observer"));
    }

    QJsonObject req;
    req.insert(QStringLiteral("id"), kHandshakeId);
    req.insert(QStringLiteral("method"), QStringLiteral("host.handshake"));
    req.insert(QStringLiteral("params"), params);

    m_inHandshake = true;
    const QByteArray line = QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n';
    if (channel->write(line) < 0) {
        m_inHandshake = false;
        return false;
    }
    channel->waitForBytesWritten(1000);

    QByteArray pending;
    QList<QByteArray> deferredLines;
    bool verified = false;
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 4000) {
        if (!isDaemonChannel && m_host.state() == QProcess::NotRunning) break;
        if (channel->bytesAvailable() > 0 || channel->waitForReadyRead(200)) {
            pending += channel->readAll();
            while (true) {
                const qsizetype nl = pending.indexOf('\n');
                if (nl < 0) break;
                const QByteArray respLine = pending.left(nl).trimmed();
                pending.remove(0, nl + 1);
                if (respLine.isEmpty()) continue;
                const QJsonDocument doc = QJsonDocument::fromJson(respLine);
                if (!doc.isObject()) continue;
                const QJsonObject obj = doc.object();
                if (obj.value(QStringLiteral("id")).toString() != kHandshakeId) {
                    deferredLines.append(respLine);
                    continue;
                }
                if (!obj.value(QStringLiteral("ok")).toBool()) {
                    const QString errCode = obj.value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toString();
                    if (authFailedOut && errCode == QLatin1String("IPC_AUTH_FAILED")) {
                        *authFailedOut = true;
                    }
                    m_inHandshake = false;
                    return false;
                }
                const QJsonObject res = obj.value(QStringLiteral("result")).toObject();
                const bool paired = res.value(QStringLiteral("paired")).toBool();
                const QByteArray gotProof = res.value(QStringLiteral("serverProof")).toString().trimmed().toLower().toLatin1();
                if (paired) {
                    verified = constantTimeEqual(gotProof, expectedServerProof);
                } else {
                    verified = devHostOverride;
                }
                break;
            }
            if (verified) break;
        }
    }
    if (!pending.isEmpty()) {
        m_buffer.prepend(pending);
    }
    if (!deferredLines.isEmpty()) {
        QByteArray restored;
        for (const QByteArray &dl : deferredLines) {
            restored += dl + '\n';
        }
        m_buffer.prepend(restored);
    }
    m_inHandshake = false;
    return verified;
}

bool MemoryBridge::tryAttachOrSpawnDaemon(bool devHostOverride) {
    if (envFlagEnabled("MIPO_DISABLE_DAEMON_MODE") || envFlagEnabled("MIPO_DISABLE_MCP_RELAY")) {
        return false;
    }
    const QString path = hostPath();
    if (!QFileInfo::exists(path) && !path.startsWith(QStringLiteral("mipo-ai-host"))) {
        return false;
    }
    const QString metaPath = QDir(runtimeDir()).filePath(QStringLiteral("daemon.json"));
    const QString currentVersion = QCoreApplication::applicationVersion().trimmed();

    auto tryAttachExisting = [&]() -> bool {
        const QJsonObject meta = readJsonFile(metaPath);
        const QString transport = meta.value(QStringLiteral("transport")).toString();
        const QString endpoint = meta.value(QStringLiteral("endpoint")).toString();
        const QString daemonVersion = meta.value(QStringLiteral("version")).toString().trimmed();
        if (transport.isEmpty() || endpoint.isEmpty()) return false;

        // If a running daemon belongs to a different version, gracefully stop it for upgrade.
        if (!currentVersion.isEmpty() && !daemonVersion.isEmpty() && daemonVersion != currentVersion) {
            sendDaemonUpgradeShutdown(transport, endpoint);
            return false;
        }
        if (!connectDaemonSocket(transport, endpoint)) {
            return false;
        }
        bool authFailed = false;
        if (performIpcHandshake(devHostOverride, m_daemonChannel, true, &authFailed)) {
            return true;
        }
        closeDaemonChannel();
        if (authFailed) {
            // Same-version rebuild with a newer build pairing key: gracefully cycle daemon.
            sendDaemonUpgradeShutdown(transport, endpoint);
        }
        return false;
    };

    if (tryAttachExisting()) {
        return true;
    }

    if (!launchDetachedDaemon(path)) {
        return false;
    }

    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 4500) {
        if (QFileInfo::exists(metaPath)) {
            const QJsonObject meta = readJsonFile(metaPath);
            const QString transport = meta.value(QStringLiteral("transport")).toString();
            const QString endpoint = meta.value(QStringLiteral("endpoint")).toString();
            if (!transport.isEmpty() && !endpoint.isEmpty() && connectDaemonSocket(transport, endpoint)) {
                if (performIpcHandshake(devHostOverride, m_daemonChannel, true)) {
                    return true;
                }
                closeDaemonChannel();
            }
        }
        QThread::msleep(60);
    }
    return false;
}

void MemoryBridge::startHost() {
    if (m_daemonChannel != nullptr || m_host.state() != QProcess::NotRunning) return;
    m_stopping = false;
    m_buffer.clear();
#ifndef MIPO_HARDENED_BUILD
    const bool devHostOverride = !qgetenv("MIPO_AI_HOST").isEmpty() || !qgetenv("MIPO_MEMORY_HOST").isEmpty();
#else
    const bool devHostOverride = false;
#endif
    const QString path = hostPath();
    if (!QFileInfo::exists(path) && !path.startsWith(QStringLiteral("mipo-ai-host"))) {
        emit hostError(mipoTr(QStringLiteral("本地核心服务未就绪")));
        return;
    }

    // Prefer single-instance persistent background daemon so local MCP stays alive after UI exits.
    if (tryAttachOrSpawnDaemon(devHostOverride)) {
        m_restartAttempts = 0;
        if (!m_daemonMode) {
            m_daemonMode = true;
            emit daemonModeChanged();
        }
        if (!m_ready) {
            m_ready = true;
            emit readyChanged();
        }
        if (!m_buffer.isEmpty()) {
            QTimer::singleShot(0, this, &MemoryBridge::readOutput);
        }
        return;
    }

    if (m_daemonMode) {
        m_daemonMode = false;
        emit daemonModeChanged();
    }

    // Fallback: direct child-process mode (used in headless smoke / standalone observer / sandbox).
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("MIPO_DESKTOP_PID"), QString::number(QCoreApplication::applicationPid()));
    env.insert(QStringLiteral("MIPO_DESKTOP_EXE"), QCoreApplication::applicationFilePath());
    env.insert(QStringLiteral("MIPO_PLATFORM_VERSION"), QCoreApplication::applicationVersion());
    if (!env.contains(QStringLiteral("MIPO_DATA_ROOT")) || env.value(QStringLiteral("MIPO_DATA_ROOT")).trimmed().isEmpty()) {
        env.insert(QStringLiteral("MIPO_DATA_ROOT"),
                   QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation));
    }
    m_host.setProcessEnvironment(env);
#ifdef Q_OS_WIN
    m_host.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
        cpArgs->flags |= CREATE_NO_WINDOW;
    });
#endif
    m_host.start(path, {});
    if (!m_host.waitForStarted(3000)) {
        emit hostError(mipoTr(QStringLiteral("无法启动本地核心服务：%1")).arg(m_host.errorString()));
        return;
    }
    if (!performIpcHandshake(devHostOverride, &m_host, false)) {
        m_stopping = true;
        m_host.kill();
        m_host.waitForFinished(500);
        m_stopping = false;
        emit hostError(mipoTr(QStringLiteral("本地核心服务完整性校验失败")));
        return;
    }
    m_restartAttempts = 0;
    if (!m_ready) {
        m_ready = true;
        emit readyChanged();
    }
    if (!m_buffer.isEmpty()) {
        QTimer::singleShot(0, this, &MemoryBridge::readOutput);
    }
}

QString MemoryBridge::call(const QString &method, const QVariantMap &params) {
    const QString requestId = QString::number(m_nextId++);
    emit requestStarted(requestId, method, params);
    QString operation = method;
    if (method == QStringLiteral("memory.call")) {
        const QString tool = params.value(QStringLiteral("tool")).toString();
        if (!tool.isEmpty()) operation += QStringLiteral(":") + tool;
    }
    if (!m_ready) {
        emit failure(requestId, operation, QStringLiteral("HOST_UNAVAILABLE"), mipoTr(QStringLiteral("本地核心服务尚未就绪")));
        return requestId;
    }
    QJsonObject request;
    request.insert(QStringLiteral("id"), requestId);
    request.insert(QStringLiteral("method"), method);
    request.insert(QStringLiteral("params"), QJsonObject::fromVariantMap(params));
    m_methods.insert(requestId, operation);
    const QByteArray line = QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n';
    QIODevice *target = m_daemonChannel ? m_daemonChannel : static_cast<QIODevice *>(&m_host);
    if (target->write(line) < 0) {
        m_methods.remove(requestId);
        emit failure(requestId, operation, QStringLiteral("HOST_WRITE_FAILED"), target->errorString());
    }
    return requestId;
}

void MemoryBridge::stop() {
    m_stopping = true;
    m_restartScheduled = false;
    if (m_daemonChannel) {
        const bool keepAlive = QSettings().value(QStringLiteral("daemon/keepOnExit"), false).toBool();
        QJsonObject req;
        req.insert(QStringLiteral("id"), QStringLiteral("__mipo_exit__"));
        req.insert(QStringLiteral("method"), keepAlive ? QStringLiteral("desktop.detach") : QStringLiteral("daemon.stop"));
        req.insert(QStringLiteral("params"), QJsonObject{});
        m_daemonChannel->write(QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n');
        m_daemonChannel->waitForBytesWritten(300);
        if (!keepAlive) {
            m_daemonChannel->waitForReadyRead(400);
        }
        closeDaemonChannel();
    }
    if (m_host.state() != QProcess::NotRunning) {
        m_host.closeWriteChannel();
        if (!m_host.waitForFinished(500)) {
            m_host.kill();
            m_host.waitForFinished(500);
        }
    }
    if (m_ready) {
        m_ready = false;
        emit readyChanged();
    }
    if (m_appsMcpConnected) {
        m_appsMcpConnected = false;
        emit appsMcpConnectedChanged();
    }
    failPendingRequests(QStringLiteral("HOST_STOPPED"), mipoTr(QStringLiteral("本地核心服务已停止")));
}

void MemoryBridge::restart() {
    stop();
    m_restartAttempts = 0;
    m_stopping = false;
    startHost();
}

void MemoryBridge::stopDaemon() {
    if (m_daemonChannel) {
        QJsonObject req;
        req.insert(QStringLiteral("id"), QStringLiteral("__mipo_manual_stop__"));
        req.insert(QStringLiteral("method"), QStringLiteral("daemon.stop"));
        req.insert(QStringLiteral("params"), QJsonObject{});
        m_daemonChannel->write(QJsonDocument(req).toJson(QJsonDocument::Compact) + '\n');
        m_daemonChannel->waitForBytesWritten(400);
        m_daemonChannel->waitForReadyRead(600);
        closeDaemonChannel();
    } else {
        const QJsonObject meta = readJsonFile(QDir(runtimeDir()).filePath(QStringLiteral("daemon.json")));
        const QString transport = meta.value(QStringLiteral("transport")).toString();
        const QString endpoint = meta.value(QStringLiteral("endpoint")).toString();
        if (!transport.isEmpty() && !endpoint.isEmpty()) {
            sendDaemonUpgradeShutdown(transport, endpoint);
        }
    }
    if (m_ready) {
        m_ready = false;
        emit readyChanged();
    }
    if (m_appsMcpConnected) {
        m_appsMcpConnected = false;
        emit appsMcpConnectedChanged();
    }
}

void MemoryBridge::restartDaemon() {
    m_stopping = true;
    stopDaemon();
    const QString metaPath = QDir(runtimeDir()).filePath(QStringLiteral("daemon.json"));
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 3000 && QFileInfo::exists(metaPath)) {
        QThread::msleep(50);
    }
    m_restartAttempts = 0;
    m_stopping = false;
    startHost();
}

void MemoryBridge::failPendingRequests(const QString &code, const QString &message) {
    if (m_methods.isEmpty()) return;
    const auto pending = m_methods;
    m_methods.clear();
    for (auto it = pending.cbegin(); it != pending.cend(); ++it) {
        emit failure(it.key(), it.value(), code, message);
    }
}

void MemoryBridge::scheduleRestart() {
    if (m_stopping || m_restartScheduled || m_restartAttempts >= 3) return;
    m_restartScheduled = true;
    m_restartAttempts += 1;
    const int delayMs = m_restartAttempts * 1000;
    QTimer::singleShot(delayMs, this, [this]() {
        m_restartScheduled = false;
        if (!m_stopping && m_daemonChannel == nullptr && m_host.state() == QProcess::NotRunning) {
            startHost();
        }
    });
}

void MemoryBridge::daemonDisconnected() {
    if (m_stopping) return;
    closeDaemonChannel();
    if (m_ready) {
        m_ready = false;
        emit readyChanged();
    }
    if (m_appsMcpConnected) {
        m_appsMcpConnected = false;
        emit appsMcpConnectedChanged();
    }
    failPendingRequests(QStringLiteral("HOST_DISCONNECTED"), mipoTr(QStringLiteral("后台本地核心服务连接已断开，正在重连")));
    scheduleRestart();
}

void MemoryBridge::readOutput() {
    if (m_inHandshake) return;
    const QByteArray chunk = m_daemonChannel ? m_daemonChannel->readAll() : m_host.readAllStandardOutput();
    processIncomingBytes(chunk);
}

void MemoryBridge::processIncomingBytes(const QByteArray &chunk) {
    m_buffer += chunk;
    while (true) {
        const qsizetype newline = m_buffer.indexOf('\n');
        if (newline < 0) return;
        const QByteArray line = m_buffer.left(newline).trimmed();
        m_buffer.remove(0, newline + 1);
        if (line.isEmpty()) continue;
        QJsonParseError parseError{};
        const QJsonDocument document = QJsonDocument::fromJson(line, &parseError);
        if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
            emit hostError(mipoTr(QStringLiteral("本地核心服务响应格式异常")));
            continue;
        }
        const QJsonObject response = document.object();
        const QString event = response.value(QStringLiteral("event")).toString();
        if (event == QStringLiteral("mcp.device.call")) {
            const QString relayId = response.value(QStringLiteral("relay_id")).toString();
            if (!relayId.isEmpty()) {
                QVariantMap msgMap = response.value(QStringLiteral("message")).toObject().toVariantMap();
                const QString agent = response.value(QStringLiteral("agent")).toString().trimmed();
                if (!agent.isEmpty()) {
                    msgMap.insert(QStringLiteral("_mipoAgent"), agent);
                }
                emit deviceCall(relayId, msgMap);
            }
            continue;
        }
        if (event == QStringLiteral("mcp.device.status")) {
            const bool connected = response.value(QStringLiteral("connected")).toBool();
            if (m_appsMcpConnected != connected) {
                m_appsMcpConnected = connected;
                emit appsMcpConnectedChanged();
            }
            continue;
        }
        if (event == QStringLiteral("sync.completed")) {
            emit syncCompleted(response.toVariantMap());
            continue;
        }
        if (event == QStringLiteral("sync.detected")) {
            emit syncDetected(response.toVariantMap());
            continue;
        }
        if (event == QStringLiteral("remote.stream.event")) {
            emit remoteStreamEvent(response.toVariantMap());
            continue;
        }
        if (event == QStringLiteral("local.mcp.mutated")) {
            emit localMcpMutated(response.toVariantMap());
            continue;
        }
        const QString requestId = response.value(QStringLiteral("id")).toString();
        const QString method = m_methods.take(requestId);
        if (response.value(QStringLiteral("ok")).toBool()) {
            emit reply(requestId, method, response.value(QStringLiteral("result")).toVariant());
        } else {
            const QJsonObject error = response.value(QStringLiteral("error")).toObject();
            emit failure(requestId, method, error.value(QStringLiteral("code")).toString(), error.value(QStringLiteral("message")).toString());
        }
    }
}

void MemoryBridge::readErrorOutput() {
    const QByteArray stderrBytes = m_host.readAllStandardError().trimmed();
    if (!stderrBytes.isEmpty()) {
        qWarning().noquote() << "[mipo-ai-host]" << QString::fromUtf8(stderrBytes);
    }
}

void MemoryBridge::processError(QProcess::ProcessError) {
    if (m_stopping || m_daemonMode) return;
    const QString message = m_host.errorString();
    if (m_ready) {
        m_ready = false;
        emit readyChanged();
    }
    if (m_appsMcpConnected) {
        m_appsMcpConnected = false;
        emit appsMcpConnectedChanged();
    }
    failPendingRequests(QStringLiteral("HOST_ERROR"), message);
    emit hostError(message);
    scheduleRestart();
}

void MemoryBridge::processFinished(int exitCode, QProcess::ExitStatus exitStatus) {
    if (m_stopping || m_daemonMode) return;
    const QString message = exitStatus == QProcess::CrashExit
        ? QStringLiteral("Rust host crashed (exit code %1)").arg(exitCode)
        : QStringLiteral("Rust host exited unexpectedly (exit code %1)").arg(exitCode);
    if (m_ready) {
        m_ready = false;
        emit readyChanged();
    }
    if (m_appsMcpConnected) {
        m_appsMcpConnected = false;
        emit appsMcpConnectedChanged();
    }
    failPendingRequests(QStringLiteral("HOST_EXITED"), message);
    emit hostError(message);
    scheduleRestart();
}
