#include "appregistry.h"
#include "standaloneapp.h"

#include <QApplication>
#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QGuiApplication>
#include <QWindow>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRandomGenerator>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpServer>
#include <QTcpSocket>
#include <QThread>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#include <functional>
#include <limits>
#include <memory>

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

#include "appregistry_internal.h"
#include "mipo_i18n.h"
#include "openidewindowmanager.h"
#include "sidecarmanager.h"

using namespace AppRegistryInternal;

QString AppRegistry::runtimeExecutablePath() const
{
    const QString envPath = qEnvironmentVariable("MIPO_APP_RUNTIME_PATH").trimmed();
    if (!envPath.isEmpty() && QFileInfo::exists(envPath)) return QFileInfo(envPath).canonicalFilePath();
    const QString appDir = QCoreApplication::applicationDirPath();
#ifdef Q_OS_WIN
    const QString binName = QStringLiteral("mipo-app-runtime.exe");
#else
    const QString binName = QStringLiteral("mipo-app-runtime");
#endif
    const QStringList candidates{
        QDir(appDir).filePath(binName),
        QDir(appDir).filePath(QStringLiteral("../Resources/") + binName),
        QDir(appDir).filePath(QStringLiteral("../MacOS/") + binName),
    };
    for (const QString &candidate : candidates) {
        if (QFileInfo::exists(candidate)) return QFileInfo(candidate).canonicalFilePath();
    }
    return {};
}

QVariantMap AppRegistry::launchApp(const QString &appId)
{
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")))
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    if (isReservedBrowserId(appId)) {
        return failure(QStringLiteral("BUILTIN_INTERNAL_ONLY"),
                       mipoTr(QStringLiteral("内置浏览器已在 MIPO HUB 内部直接运行，请在应用内打开")));
    }
    QString directory;
    if (!locateInstalledApp(appId, &directory))
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    const QVariantMap app = readManifest(directory);
    if (app.isEmpty() || app.value(QStringLiteral("id")).toString() != appId)
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    const QVariantMap access = checkSubAppAccess(appId);
    if (!access.value(QStringLiteral("allowed"), true).toBool()) {
        return failure(
            access.value(QStringLiteral("reasonCode"), QStringLiteral("APP_NOT_AUTHORIZED")).toString(),
            access.value(QStringLiteral("message"), mipoTr(QStringLiteral("当前账号尚未获得这个应用的使用权限"))).toString());
    }
    if (!isAppEnabled(appId))
        return failure(QStringLiteral("APP_DISABLED"), mipoTr(QStringLiteral("该应用已停用，请先启用后再启动")));

    const QVariantMap runtimeCfg = app.value(QStringLiteral("runtimeConfig")).toMap();
    const bool singleInstance = runtimeCfg.value(QStringLiteral("singleInstance"), true).toBool();
    if (singleInstance) {
        if (QProcess *existing = runningProcesses_.value(appId, nullptr)) {
            if (existing->state() != QProcess::NotRunning) {
                return {
                    {QStringLiteral("ok"), true},
                    {QStringLiteral("appId"), appId},
                    {QStringLiteral("alreadyRunning"), true},
                    {QStringLiteral("pid"), static_cast<qint64>(existing->processId())},
                    {QStringLiteral("type"), app.value(QStringLiteral("type"))},
                    {QStringLiteral("isolatedProcess"), true}
                };
            }
            runningProcesses_.remove(appId);
            stdioControlApps_.remove(appId);
            existing->deleteLater();
        }
    }

    // Prepare standard MAPS v3 runtime environment & isolated app-data directory
    const QString dataDir = appDataPath(appId);
    const QString sdkToken = ensureAppSdkToken(appId);
    QString sdkEndpoint;
    {
        QFile epFile(QDir(platformDir()).filePath(QStringLiteral("sdk-endpoint.json")));
        if (epFile.open(QIODevice::ReadOnly)) {
            sdkEndpoint = QJsonDocument::fromJson(epFile.readAll()).object()
                .value(QStringLiteral("endpoint")).toString().trimmed();
        }
    }
    QMap<QString, QString> overrides;
    overrides.insert(QStringLiteral("MIPO_APP_ID"), appId);
    overrides.insert(QStringLiteral("MIPO_APP_VERSION"), app.value(QStringLiteral("version")).toString());
    overrides.insert(QStringLiteral("MIPO_APP_DIR"), directory);
    overrides.insert(QStringLiteral("MIPO_APP_DATA_DIR"), dataDir);
    overrides.insert(QStringLiteral("MIPO_ACCOUNT_ID"), accountKey_);
    overrides.insert(QStringLiteral("MIPO_DATA_ROOT"), platformDataRoot());
    if (!sdkEndpoint.isEmpty()) overrides.insert(QStringLiteral("MIPO_SDK_ENDPOINT"), sdkEndpoint);
    if (!sdkToken.isEmpty()) overrides.insert(QStringLiteral("MIPO_SDK_TOKEN"), sdkToken);
    overrides.insert(QStringLiteral("MIPO_STANDALONE"), QStringLiteral("0"));
    const QProcessEnvironment env = buildSanitizedSubprocessEnv(overrides, {}, classifyPluginTrustTier(app));

    const QString appType = app.value(QStringLiteral("type")).toString();
    const QString entry = app.value(QStringLiteral("entryPath")).toString();
    if ((appType == QStringLiteral("native") || appType == QStringLiteral("background")) && !entry.isEmpty()) {
        const QVariantMap approval = sidecarApprovalStatus(appId);
        if (!approval.value(QStringLiteral("allowed"), true).toBool()) {
            return failure(QStringLiteral("SIDECAR_APPROVAL_REQUIRED"),
                           mipoTr(QStringLiteral("运行未验证或第三方原生插件可执行文件前需先确认 SHA-256 授权")));
        }
    }
    const QStringList entryArgs = app.value(QStringLiteral("entryArgs")).toStringList();
    const QVariantMap automation = resolvedAppAutomation(app);
    const QString autoProto = automation.value(QStringLiteral("protocol")).toString();
    const bool usesStdioControl =
        (autoProto == QStringLiteral("mipo-app-control-v1") || autoProto == QStringLiteral("jsonrpc-stdio-v1"))
        && (appType == QStringLiteral("native") || appType == QStringLiteral("background"));

    QString program;
    QStringList args;
    QString workingDir = directory;

    if (appType == QStringLiteral("qml") || appType == QStringLiteral("web")) {
        program = runtimeExecutablePath();
        if (program.isEmpty()) {
            return failure(QStringLiteral("RUNTIME_NOT_FOUND"),
                           mipoTr(QStringLiteral("未找到独立子应用运行时 mipo-app-runtime")));
        }
        args << QStringLiteral("--app") << appId
             << QStringLiteral("--app-dir") << directory
             << QStringLiteral("--data-dir") << dataDir;
        workingDir = directory;
    } else if (appType == QStringLiteral("background")) {
        if (!QFileInfo(entry).isFile() || !QFileInfo(entry).isExecutable())
            return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("后台工具启动文件不可执行")));
        program = entry;
        args = entryArgs;
        if (usesStdioControl && !args.contains(QStringLiteral("--mipo-app-control-stdio"))) {
            args << QStringLiteral("--mipo-app-control-stdio");
        }
        workingDir = QFileInfo(entry).absolutePath();
    } else {
        // Native independent application
        if (!QFileInfo(entry).exists())
            return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("原生应用启动文件缺失")));
#ifdef Q_OS_MACOS
        if (!usesStdioControl) {
            QString macBundlePath;
            if (entry.endsWith(QStringLiteral(".app"), Qt::CaseInsensitive) && QFileInfo(entry).isDir()) {
                macBundlePath = entry;
            } else {
                const int marker = entry.indexOf(QStringLiteral(".app/Contents/MacOS/"), 0, Qt::CaseInsensitive);
                if (marker > 0) {
                    const QString candidate = entry.left(marker + 4);
                    if (QFileInfo(candidate).isDir()) macBundlePath = candidate;
                }
            }
            if (!macBundlePath.isEmpty()) {
                const bool started = QProcess::startDetached(QStringLiteral("/usr/bin/open"), {QStringLiteral("-a"), macBundlePath});
                if (!started) return failure(QStringLiteral("LAUNCH_FAILED"), mipoTr(QStringLiteral("系统未能启动这个本地应用")));
                return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), appId}, {QStringLiteral("type"), appType}, {QStringLiteral("isolatedProcess"), true}, {QStringLiteral("subApp"), true}};
            }
        }
#endif
        if (!QFileInfo(entry).isFile() || !QFileInfo(entry).isExecutable())
            return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("应用启动文件不可执行")));
        program = entry;
        args = entryArgs;
        if (usesStdioControl && !args.contains(QStringLiteral("--mipo-app-control-stdio"))) {
            args << QStringLiteral("--mipo-app-control-stdio");
        }
        workingDir = QFileInfo(entry).absolutePath();
    }

    auto *proc = new QProcess(this);
    proc->setProgram(program);
    proc->setArguments(args);
    proc->setWorkingDirectory(workingDir);
    proc->setProcessEnvironment(env);
#ifdef Q_OS_WIN
    if (appType == QStringLiteral("background") || usesStdioControl) {
        proc->setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
            cpArgs->flags |= CREATE_NO_WINDOW;
        });
    }
#endif

    QDir().mkpath(logsRoot());
    const QString logFilePath = QDir(logsRoot()).filePath(appId + QStringLiteral(".log"));
    if (usesStdioControl) {
        proc->setProcessChannelMode(QProcess::SeparateChannels);
        proc->setStandardErrorFile(logFilePath, QIODevice::Append);
    } else {
        proc->setProcessChannelMode(QProcess::MergedChannels);
        proc->setStandardOutputFile(logFilePath, QIODevice::Append);
    }

    connect(proc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this, appId, proc](int, QProcess::ExitStatus) {
        if (runningProcesses_.value(appId, nullptr) == proc) {
            runningProcesses_.remove(appId);
            stdioControlApps_.remove(appId);
            emit appsChanged();
        }
        proc->deleteLater();
    });

    proc->start();
    if (!proc->waitForStarted(5000)) {
        const QString errStr = proc->errorString();
        proc->deleteLater();
        return failure(QStringLiteral("LAUNCH_FAILED"),
                       mipoTr(QStringLiteral("系统未能启动独立应用进程：")) + errStr);
    }

    if (QProcess *old = runningProcesses_.value(appId, nullptr); old && old != proc) {
        old->deleteLater();
    }
    runningProcesses_.insert(appId, proc);
    if (usesStdioControl) stdioControlApps_.insert(appId);
    emit appsChanged();

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), appId},
        {QStringLiteral("type"), appType},
        {QStringLiteral("pid"), static_cast<qint64>(proc->processId())},
        {QStringLiteral("appDataDir"), dataDir},
        {QStringLiteral("isolatedProcess"), true},
        {QStringLiteral("subApp"), true}
    };
}

namespace {

QByteArray staticMimeTypeForPath(const QString &filePath)
{
    const QString lower = filePath.toLower();
    if (lower.endsWith(QStringLiteral(".html")) || lower.endsWith(QStringLiteral(".htm")))
        return QByteArrayLiteral("text/html; charset=utf-8");
    if (lower.endsWith(QStringLiteral(".js")) || lower.endsWith(QStringLiteral(".mjs")) || lower.endsWith(QStringLiteral(".cjs")))
        return QByteArrayLiteral("application/javascript; charset=utf-8");
    if (lower.endsWith(QStringLiteral(".css")))
        return QByteArrayLiteral("text/css; charset=utf-8");
    if (lower.endsWith(QStringLiteral(".wasm")))
        return QByteArrayLiteral("application/wasm");
    if (lower.endsWith(QStringLiteral(".json")) || lower.endsWith(QStringLiteral(".map")) || lower.endsWith(QStringLiteral(".webmanifest")))
        return QByteArrayLiteral("application/json; charset=utf-8");
    if (lower.endsWith(QStringLiteral(".svg")))
        return QByteArrayLiteral("image/svg+xml");
    if (lower.endsWith(QStringLiteral(".png")))
        return QByteArrayLiteral("image/png");
    if (lower.endsWith(QStringLiteral(".jpg")) || lower.endsWith(QStringLiteral(".jpeg")))
        return QByteArrayLiteral("image/jpeg");
    if (lower.endsWith(QStringLiteral(".gif")))
        return QByteArrayLiteral("image/gif");
    if (lower.endsWith(QStringLiteral(".webp")))
        return QByteArrayLiteral("image/webp");
    if (lower.endsWith(QStringLiteral(".ico")))
        return QByteArrayLiteral("image/x-icon");
    if (lower.endsWith(QStringLiteral(".woff2")))
        return QByteArrayLiteral("font/woff2");
    if (lower.endsWith(QStringLiteral(".woff")))
        return QByteArrayLiteral("font/woff");
    if (lower.endsWith(QStringLiteral(".ttf")))
        return QByteArrayLiteral("font/ttf");
    if (lower.endsWith(QStringLiteral(".otf")))
        return QByteArrayLiteral("font/otf");
    if (lower.endsWith(QStringLiteral(".mp4")))
        return QByteArrayLiteral("video/mp4");
    if (lower.endsWith(QStringLiteral(".webm")))
        return QByteArrayLiteral("video/webm");
    if (lower.endsWith(QStringLiteral(".mp3")))
        return QByteArrayLiteral("audio/mpeg");
    if (lower.endsWith(QStringLiteral(".wav")))
        return QByteArrayLiteral("audio/wav");
    if (lower.endsWith(QStringLiteral(".glb")))
        return QByteArrayLiteral("model/gltf-binary");
    if (lower.endsWith(QStringLiteral(".gltf")))
        return QByteArrayLiteral("model/gltf+json");
    if (lower.endsWith(QStringLiteral(".txt")) || lower.endsWith(QStringLiteral(".md"))
        || lower.endsWith(QStringLiteral(".xml")) || lower.endsWith(QStringLiteral(".yaml"))
        || lower.endsWith(QStringLiteral(".yml")))
        return QByteArrayLiteral("text/plain; charset=utf-8");
    return QByteArrayLiteral("application/octet-stream");
}

void sendStaticError(QTcpSocket *socket, int statusCode, const QByteArray &reason, bool coopCoep)
{
    QByteArray body = QByteArray::number(statusCode) + " " + reason + "\n";
    QByteArray header;
    header += "HTTP/1.1 " + QByteArray::number(statusCode) + " " + reason + "\r\n";
    header += "Content-Type: text/plain; charset=utf-8\r\n";
    header += "Content-Length: " + QByteArray::number(body.size()) + "\r\n";
    header += "Cache-Control: no-store\r\n";
    if (coopCoep) {
        header += "Cross-Origin-Opener-Policy: same-origin\r\n";
        header += "Cross-Origin-Embedder-Policy: require-corp\r\n";
        header += "Cross-Origin-Resource-Policy: same-origin\r\n";
    }
    header += "Connection: close\r\n\r\n";
    socket->write(header);
    socket->write(body);
    socket->disconnectFromHost();
}

void attachStaticHttpHandlers(QTcpServer *server, const QString &canonicalRoot, bool coopCoep)
{
    QObject::connect(server, &QTcpServer::newConnection, server, [server, canonicalRoot, coopCoep]() {
        while (QTcpSocket *socket = server->nextPendingConnection()) {
            auto buffer = std::make_shared<QByteArray>();
            auto handled = std::make_shared<bool>(false);
            QObject::connect(socket, &QTcpSocket::disconnected, socket, &QObject::deleteLater);
            QObject::connect(socket, &QTcpSocket::readyRead, socket, [socket, buffer, handled, canonicalRoot, coopCoep]() {
                if (*handled) return;
                buffer->append(socket->readAll());
                if (buffer->size() > 65536) {
                    *handled = true;
                    sendStaticError(socket, 413, QByteArrayLiteral("Payload Too Large"), coopCoep);
                    return;
                }
                const int headerEnd = buffer->indexOf("\r\n\r\n");
                if (headerEnd < 0) return;
                *handled = true;

                const QList<QByteArray> lines = buffer->left(headerEnd).split('\n');
                if (lines.isEmpty()) {
                    sendStaticError(socket, 400, QByteArrayLiteral("Bad Request"), coopCoep);
                    return;
                }
                const QList<QByteArray> parts = lines.first().trimmed().split(' ');
                if (parts.size() < 2) {
                    sendStaticError(socket, 400, QByteArrayLiteral("Bad Request"), coopCoep);
                    return;
                }
                const QByteArray method = parts[0].toUpper();
                if (method != "GET" && method != "HEAD") {
                    sendStaticError(socket, 405, QByteArrayLiteral("Method Not Allowed"), coopCoep);
                    return;
                }

                QByteArray rawTarget = parts[1];
                const int qIdx = rawTarget.indexOf('?');
                if (qIdx >= 0) rawTarget = rawTarget.left(qIdx);
                QString relPath = QUrl::fromPercentEncoding(rawTarget);
                if (relPath.isEmpty() || relPath == QStringLiteral("/")) {
                    relPath = QStringLiteral("/index.html");
                } else if (relPath.endsWith(QLatin1Char('/'))) {
                    relPath += QStringLiteral("index.html");
                }
                while (relPath.startsWith(QLatin1Char('/'))) relPath.remove(0, 1);
                relPath = QDir::cleanPath(relPath);
                if (relPath.isEmpty() || relPath == QStringLiteral(".") || relPath == QStringLiteral("..")
                    || relPath.startsWith(QStringLiteral("../")) || QDir::isAbsolutePath(relPath)
                    || relPath.contains(QLatin1Char('\\'))) {
                    sendStaticError(socket, 403, QByteArrayLiteral("Forbidden"), coopCoep);
                    return;
                }

                const QDir rootDir(canonicalRoot);
                QString candidate = rootDir.filePath(relPath);
                QFileInfo fi(candidate);
                if (fi.isDir()) {
                    candidate = QDir(candidate).filePath(QStringLiteral("index.html"));
                    fi = QFileInfo(candidate);
                }
                if (!fi.exists() || !fi.isFile()) {
                    const QString baseName = QFileInfo(relPath).fileName();
                    if (!baseName.contains(QLatin1Char('.'))) {
                        candidate = rootDir.filePath(QStringLiteral("index.html"));
                        fi = QFileInfo(candidate);
                    }
                }
                const QString canonicalFile = fi.canonicalFilePath();
                if (canonicalFile.isEmpty() || !fi.isFile()) {
                    sendStaticError(socket, 404, QByteArrayLiteral("Not Found"), coopCoep);
                    return;
                }
                const QString relCheck = rootDir.relativeFilePath(canonicalFile);
                if (relCheck == QStringLiteral("..") || relCheck.startsWith(QStringLiteral("../"))
                    || QDir::isAbsolutePath(relCheck)) {
                    sendStaticError(socket, 403, QByteArrayLiteral("Forbidden"), coopCoep);
                    return;
                }

                auto *file = new QFile(canonicalFile, socket);
                if (!file->open(QIODevice::ReadOnly)) {
                    sendStaticError(socket, 500, QByteArrayLiteral("Internal Server Error"), coopCoep);
                    return;
                }
                const qint64 totalSize = file->size();
                qint64 rangeStart = 0;
                qint64 rangeEnd = totalSize > 0 ? totalSize - 1 : 0;
                bool partial = false;
                for (int i = 1; i < lines.size(); ++i) {
                    const QByteArray line = lines[i].trimmed();
                    if (line.toLower().startsWith("range:")) {
                        const QByteArray val = line.mid(6).trimmed();
                        if (val.startsWith("bytes=")) {
                            const QList<QByteArray> bounds = val.mid(6).split(',');
                            if (!bounds.isEmpty()) {
                                const QList<QByteArray> se = bounds.first().trimmed().split('-');
                                if (se.size() == 2) {
                                    bool okStart = false, okEnd = false;
                                    const qint64 s = se[0].isEmpty() ? 0 : se[0].toLongLong(&okStart);
                                    const qint64 e = se[1].isEmpty() ? (totalSize - 1) : se[1].toLongLong(&okEnd);
                                    if ((se[0].isEmpty() || okStart) && (se[1].isEmpty() || okEnd)
                                        && s >= 0 && s < totalSize && e >= s) {
                                        rangeStart = s;
                                        rangeEnd = std::min(e, totalSize - 1);
                                        partial = true;
                                    }
                                }
                            }
                        }
                    }
                }

                const qint64 contentLen = totalSize == 0 ? 0 : (rangeEnd - rangeStart + 1);
                const QByteArray mime = staticMimeTypeForPath(canonicalFile);
                const bool isHtml = mime.startsWith("text/html");

                QByteArray header;
                header += partial ? "HTTP/1.1 206 Partial Content\r\n" : "HTTP/1.1 200 OK\r\n";
                header += "Content-Type: " + mime + "\r\n";
                header += "Content-Length: " + QByteArray::number(contentLen) + "\r\n";
                header += "Accept-Ranges: bytes\r\n";
                if (partial) {
                    header += "Content-Range: bytes " + QByteArray::number(rangeStart) + "-"
                        + QByteArray::number(rangeEnd) + "/" + QByteArray::number(totalSize) + "\r\n";
                }
                header += isHtml
                    ? "Cache-Control: no-cache\r\n"
                    : "Cache-Control: public, max-age=3600\r\n";
                if (coopCoep) {
                    header += "Cross-Origin-Opener-Policy: same-origin\r\n";
                    header += "Cross-Origin-Embedder-Policy: require-corp\r\n";
                    header += "Cross-Origin-Resource-Policy: same-origin\r\n";
                }
                header += "Connection: close\r\n\r\n";
                socket->write(header);

                if (method == "HEAD" || contentLen == 0) {
                    file->close();
                    socket->disconnectFromHost();
                    return;
                }

                if (rangeStart > 0) file->seek(rangeStart);
                auto remaining = std::make_shared<qint64>(contentLen);
                auto pump = std::make_shared<std::function<void()>>();
                *pump = [socket, file, remaining]() {
                    while (*remaining > 0 && socket->bytesToWrite() < 512 * 1024) {
                        const qint64 toRead = std::min<qint64>(*remaining, 128 * 1024);
                        const QByteArray chunk = file->read(toRead);
                        if (chunk.isEmpty()) {
                            *remaining = 0;
                            break;
                        }
                        *remaining -= chunk.size();
                        socket->write(chunk);
                    }
                    if (*remaining <= 0) {
                        file->close();
                        socket->disconnectFromHost();
                    }
                };
                QObject::connect(socket, &QTcpSocket::bytesWritten, socket, [pump](qint64) {
                    (*pump)();
                });
                (*pump)();
            });
        }
    });
}

} // namespace

void AppRegistry::cleanupLocalWebServer(const QString &appId, bool terminateProcess)
{
    if (!localWebServers_.contains(appId)) return;
    LocalWebServerEntry entry = localWebServers_.take(appId);
    if (entry.timeoutTimer) {
        entry.timeoutTimer->stop();
        entry.timeoutTimer->deleteLater();
    }
    if (entry.staticServer) {
        entry.staticServer->disconnect(this);
        entry.staticServer->close();
        entry.staticServer->deleteLater();
    }
    if (entry.process) {
        entry.process->disconnect(this);
        if (terminateProcess && entry.process->state() != QProcess::NotRunning) {
            entry.process->terminate();
            if (!entry.process->waitForFinished(1500)) {
                entry.process->kill();
                entry.process->waitForFinished(1000);
            }
        }
        entry.process->deleteLater();
    }
}

QVariantMap AppRegistry::ensureLocalWebApp(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    QString directory;
    if (!locateInstalledApp(trimmed, &directory)) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    }
    const QVariantMap app = readManifest(directory);
    if (app.isEmpty() || app.value(QStringLiteral("id")).toString() != trimmed) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    }
    if (!canAccessApp(app)) {
        return failure(QStringLiteral("APP_NOT_AUTHORIZED"), mipoTr(QStringLiteral("当前账号尚未获得这个应用的使用权限")));
    }
    if (!isAppEnabled(trimmed)) {
        return failure(QStringLiteral("APP_DISABLED"), mipoTr(QStringLiteral("该应用已停用，请先启用后再启动")));
    }
    if (!app.value(QStringLiteral("hasLocalWebServer")).toBool()) {
        return failure(QStringLiteral("NO_LOCAL_WEB_SERVER"), mipoTr(QStringLiteral("该应用未配置本地 Web 运行引擎")));
    }

    if (localWebServers_.contains(trimmed)) {
        const LocalWebServerEntry &existing = localWebServers_.value(trimmed);
        if (existing.staticServer && existing.staticServer->isListening()) {
            return {
                {QStringLiteral("ok"), true},
                {QStringLiteral("appId"), trimmed},
                {QStringLiteral("ready"), true},
                {QStringLiteral("starting"), false},
                {QStringLiteral("url"), existing.url},
                {QStringLiteral("pid"), static_cast<qint64>(QCoreApplication::applicationPid())}
            };
        }
        if (existing.process && existing.process->state() != QProcess::NotRunning) {
            return {
                {QStringLiteral("ok"), true},
                {QStringLiteral("appId"), trimmed},
                {QStringLiteral("ready"), existing.ready && !existing.url.isEmpty()},
                {QStringLiteral("starting"), !existing.ready},
                {QStringLiteral("url"), existing.ready ? existing.url : QString()},
                {QStringLiteral("pid"), static_cast<qint64>(existing.process->processId())}
            };
        }
        cleanupLocalWebServer(trimmed, false);
    }

    const QString staticRoot = app.value(QStringLiteral("webServerStaticRoot")).toString();
    if (!staticRoot.isEmpty()) {
        const QString canonicalRoot = QFileInfo(staticRoot).canonicalFilePath();
        if (canonicalRoot.isEmpty() || !QFileInfo(canonicalRoot).isDir()) {
            return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("本地应用静态资源目录缺失")));
        }
        auto *server = new QTcpServer(this);
        if (!server->listen(QHostAddress::LocalHost, 0)) {
            const QString errStr = server->errorString();
            server->deleteLater();
            return failure(QStringLiteral("LAUNCH_FAILED"),
                           mipoTr(QStringLiteral("未能启动本地静态服务：")) + errStr);
        }
        const bool coopCoep = app.value(QStringLiteral("webServerCoopCoep")).toBool();
        attachStaticHttpHandlers(server, canonicalRoot, coopCoep);

        LocalWebServerEntry entry;
        entry.staticServer = server;
        entry.url = QStringLiteral("http://127.0.0.1:%1/").arg(server->serverPort());
        entry.ready = true;
        entry.isStatic = true;
        localWebServers_.insert(trimmed, entry);
        emit appsChanged();
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("appId"), trimmed},
            {QStringLiteral("ready"), true},
            {QStringLiteral("starting"), false},
            {QStringLiteral("url"), entry.url},
            {QStringLiteral("pid"), static_cast<qint64>(QCoreApplication::applicationPid())}
        };
    }

    const QString program = app.value(QStringLiteral("webServerEntryPath")).toString();
    const QFileInfo progInfo(program);
    if (!progInfo.isFile()) {
        return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("本地应用引擎文件缺失")));
    }
#ifndef Q_OS_WIN
    if (!progInfo.isExecutable()) {
        QFile::setPermissions(program, progInfo.permissions() | QFileDevice::ExeOwner | QFileDevice::ExeGroup | QFileDevice::ExeOther);
    }
    if (!QFileInfo(program).isExecutable()) {
        return failure(QStringLiteral("ENTRY_NOT_EXECUTABLE"), mipoTr(QStringLiteral("本地应用引擎文件不可执行")));
    }
#endif

    const QString dataDir = appDataPath(trimmed);
    QDir().mkpath(dataDir);
    QDir().mkpath(logsRoot());
    const QString logFilePath = QDir(logsRoot()).filePath(trimmed + QStringLiteral(".log"));

    // Generate 24-byte (48 hex chars) CSPRNG session token
    QByteArray rawToken(24, Qt::Uninitialized);
    QRandomGenerator *rng = QRandomGenerator::system();
    for (int i = 0; i < rawToken.size(); i += 4) {
        const quint32 v = rng->generate();
        rawToken[i] = static_cast<char>((v >> 24) & 0xff);
        rawToken[i + 1] = static_cast<char>((v >> 16) & 0xff);
        rawToken[i + 2] = static_cast<char>((v >> 8) & 0xff);
        rawToken[i + 3] = static_cast<char>(v & 0xff);
    }
    const QString sessionToken = QString::fromLatin1(rawToken.toHex());

    QStringList resolvedArgs;
    bool usesToken = false;
    const QStringList rawArgs = app.value(QStringLiteral("webServerArgs")).toStringList();
    for (QString arg : rawArgs) {
        if (arg.contains(QStringLiteral("{token}"))) {
            usesToken = true;
            arg.replace(QStringLiteral("{token}"), sessionToken);
        }
        arg.replace(QStringLiteral("{app_dir}"), directory);
        arg.replace(QStringLiteral("{data_dir}"), dataDir);
        resolvedArgs.append(arg);
    }

    QMap<QString, QString> overrides;
    overrides.insert(QStringLiteral("MIPO_APP_ID"), trimmed);
    overrides.insert(QStringLiteral("MIPO_APP_VERSION"), app.value(QStringLiteral("version")).toString());
    overrides.insert(QStringLiteral("MIPO_APP_DIR"), directory);
    overrides.insert(QStringLiteral("MIPO_APP_DATA_DIR"), dataDir);
    overrides.insert(QStringLiteral("MIPO_ACCOUNT_ID"), accountKey_);
    overrides.insert(QStringLiteral("MIPO_DATA_ROOT"), platformDataRoot());
    const QProcessEnvironment env = buildSanitizedSubprocessEnv(overrides, {}, classifyPluginTrustTier(app));

    auto *proc = new QProcess(this);
    proc->setProgram(program);
    proc->setArguments(resolvedArgs);
    proc->setWorkingDirectory(dataDir);
    proc->setProcessEnvironment(env);
    proc->setProcessChannelMode(QProcess::MergedChannels);
#ifdef Q_OS_WIN
    proc->setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
        args->flags |= CREATE_NO_WINDOW;
    });
#endif

    auto *timer = new QTimer(this);
    timer->setSingleShot(true);
    timer->setInterval(20000);

    LocalWebServerEntry entry;
    entry.process = proc;
    entry.timeoutTimer = timer;
    entry.token = sessionToken;
    entry.logFilePath = logFilePath;
    entry.ready = false;
    entry.usesToken = usesToken;
    localWebServers_.insert(trimmed, entry);

    auto parseReadyUrl = [this, trimmed, proc]() {
        if (!localWebServers_.contains(trimmed)) return;
        LocalWebServerEntry &st = localWebServers_[trimmed];
        if (st.process != proc) return;
        const QByteArray chunk = proc->readAllStandardOutput();
        if (chunk.isEmpty()) return;

        // Persist redacted output to app log file (never write session token to disk)
        QString text = QString::fromUtf8(chunk);
        {
            QString safeLog = text;
            if (!st.token.isEmpty()) safeLog.replace(st.token, QStringLiteral("<redacted>"));
            QFile lf(st.logFilePath);
            if (lf.open(QIODevice::WriteOnly | QIODevice::Append)) {
                lf.write(safeLog.toUtf8());
            }
        }
        if (st.ready) return;

        st.outputBuffer.append(text);
        if (st.outputBuffer.size() > 65536) {
            st.outputBuffer = st.outputBuffer.right(32768);
        }

        static const QRegularExpression tokenUrlRe(
            QStringLiteral(R"(Access URL with token:\s*(http://(?:127\.0\.0\.1|localhost):\d+[^\s"']*))"));
        static const QRegularExpression listenUrlRe(
            QStringLiteral(R"((?:listening on|serving at|ready at)\s+(http://(?:127\.0\.0\.1|localhost):\d+[^\s"']*))"),
            QRegularExpression::CaseInsensitiveOption);

        QString candidate;
        const auto m1 = tokenUrlRe.match(st.outputBuffer);
        if (m1.hasMatch()) {
            candidate = m1.captured(1).trimmed();
        } else {
            const auto m2 = listenUrlRe.match(st.outputBuffer);
            if (m2.hasMatch()) {
                candidate = m2.captured(1).trimmed();
            }
        }
        if (candidate.isEmpty()) return;

        QUrl parsed(candidate);
        if (!parsed.isValid() || parsed.scheme() != QStringLiteral("http") ||
            (parsed.host() != QStringLiteral("127.0.0.1") && parsed.host() != QStringLiteral("localhost")) ||
            parsed.port() <= 0) {
            return;
        }
        if (st.usesToken && !st.token.isEmpty()) {
            QUrlQuery query(parsed);
            if (!query.hasQueryItem(QStringLiteral("token"))) {
                query.addQueryItem(QStringLiteral("token"), st.token);
                parsed.setQuery(query);
            }
        }
        st.url = parsed.toString();
        st.ready = true;
        st.outputBuffer.clear();
        if (st.timeoutTimer) st.timeoutTimer->stop();
        emit appsChanged();
        emit localWebAppReady(trimmed, st.url);
    };

    connect(proc, &QProcess::readyReadStandardOutput, this, parseReadyUrl);
    connect(proc, &QProcess::finished, this,
            [this, trimmed, proc](int exitCode, QProcess::ExitStatus exitStatus) {
        if (!localWebServers_.contains(trimmed)) return;
        const LocalWebServerEntry st = localWebServers_.value(trimmed);
        if (st.process != proc) return;
        const bool wasReady = st.ready;
        cleanupLocalWebServer(trimmed, false);
        emit appsChanged();
        if (!wasReady) {
            const QString msg = exitStatus == QProcess::CrashExit
                ? mipoTr(QStringLiteral("本地应用引擎异常崩溃退出"))
                : mipoTr(QStringLiteral("本地应用引擎提前退出（exit %1）")).arg(exitCode);
            emit localWebAppFailed(trimmed, msg);
        }
    });
    connect(timer, &QTimer::timeout, this, [this, trimmed, proc]() {
        if (!localWebServers_.contains(trimmed)) return;
        const LocalWebServerEntry st = localWebServers_.value(trimmed);
        if (st.process != proc || st.ready) return;
        cleanupLocalWebServer(trimmed, true);
        emit appsChanged();
        emit localWebAppFailed(trimmed, mipoTr(QStringLiteral("本地应用引擎启动超时，请查看日志后重试")));
    });

    // Clear previous log on fresh launch
    {
        QFile lf(logFilePath);
        if (lf.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
            lf.write(QStringLiteral("=== Starting %1 local web engine ===\n").arg(trimmed).toUtf8());
        }
    }

    proc->start();
    if (!proc->waitForStarted(4000)) {
        const QString errStr = proc->errorString();
        cleanupLocalWebServer(trimmed, false);
        return failure(QStringLiteral("LAUNCH_FAILED"),
                       mipoTr(QStringLiteral("未能启动本地应用引擎：")) + errStr);
    }
    timer->start();
    emit appsChanged();

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), trimmed},
        {QStringLiteral("ready"), false},
        {QStringLiteral("starting"), true},
        {QStringLiteral("pid"), static_cast<qint64>(proc->processId())}
    };
}

bool AppRegistry::isMultiWindowApp(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty()) return false;
    const QVariantMap app = appById(trimmed);
    if (!app.isEmpty()) {
        if (app.value(QStringLiteral("multiWindow")).toBool()) return true;
        if (app.value(QStringLiteral("runtimeConfig")).toMap().value(QStringLiteral("multiWindow")).toBool()) return true;
        return false;
    }
    return trimmed == QLatin1String("mipo.openide");
}

QVariantMap AppRegistry::stopLocalWebApp(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    const bool wasRunning = localWebServers_.contains(trimmed);
    if (isMultiWindowApp(trimmed)
        && openIdeWindowManager_
        && openIdeWindowManager_->independentWindowCount() > 0) {
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("appId"), trimmed},
            {QStringLiteral("wasRunning"), wasRunning},
            {QStringLiteral("keptAliveForIndependentWindows"), true}
        };
    }
    if (wasRunning) {
        cleanupLocalWebServer(trimmed, true);
        emit appsChanged();
    }
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("wasRunning"), wasRunning}};
}

QVariantMap AppRegistry::stopApp(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    bool stoppedAny = false;
    if (sidecarManager_ && sidecarManager_->isRunning(trimmed)) {
        sidecarManager_->stop(trimmed);
        stoppedAny = true;
    }
    if (localWebServers_.contains(trimmed)) {
        const bool keepMultiWinAlive = (isMultiWindowApp(trimmed)
            && openIdeWindowManager_
            && openIdeWindowManager_->independentWindowCount() > 0);
        if (!keepMultiWinAlive) {
            cleanupLocalWebServer(trimmed, true);
            stoppedAny = true;
        }
    }
    QProcess *proc = runningProcesses_.take(trimmed);
    stdioControlApps_.remove(trimmed);
    if (!proc || proc->state() == QProcess::NotRunning) {
        if (proc) {
            proc->disconnect(this);
            proc->deleteLater();
        }
        if (stoppedAny) emit appsChanged();
        return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("wasRunning"), stoppedAny}};
    }
    proc->disconnect(this);
    proc->closeWriteChannel();
    proc->terminate();
    if (!proc->waitForFinished(2500)) {
        proc->kill();
        proc->waitForFinished(1500);
    }
    proc->deleteLater();
    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("wasRunning"), true}};
}

bool AppRegistry::isAppRunning(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (sidecarManager_ && sidecarManager_->isRunning(trimmed)) return true;
    QProcess *proc = runningProcesses_.value(trimmed, nullptr);
    if (proc && proc->state() != QProcess::NotRunning) return true;
    if (localWebServers_.contains(trimmed)) {
        const auto &ws = localWebServers_.value(trimmed);
        if ((ws.process && ws.process->state() != QProcess::NotRunning)
            || (ws.staticServer && ws.staticServer->isListening())) return true;
    }
    return false;
}

QVariantList AppRegistry::listRunningApps() const
{
    QVariantList out;
    QSet<QString> seen;
    for (auto it = runningProcesses_.constBegin(); it != runningProcesses_.constEnd(); ++it) {
        QProcess *proc = it.value();
        if (!proc || proc->state() == QProcess::NotRunning) continue;
        seen.insert(it.key());
        out.append(QVariantMap{
            {QStringLiteral("appId"), it.key()},
            {QStringLiteral("pid"), static_cast<qint64>(proc->processId())},
            {QStringLiteral("stdioControl"), stdioControlApps_.contains(it.key())}
        });
    }
    for (auto it = localWebServers_.constBegin(); it != localWebServers_.constEnd(); ++it) {
        const LocalWebServerEntry &ws = it.value();
        const bool procAlive = ws.process && ws.process->state() != QProcess::NotRunning;
        const bool staticAlive = ws.staticServer && ws.staticServer->isListening();
        if (seen.contains(it.key()) || (!procAlive && !staticAlive)) continue;
        out.append(QVariantMap{
            {QStringLiteral("appId"), it.key()},
            {QStringLiteral("pid"), procAlive ? static_cast<qint64>(ws.process->processId()) : static_cast<qint64>(QCoreApplication::applicationPid())},
            {QStringLiteral("localWebServer"), true}
        });
    }
    return out;
}

QString AppRegistry::appLogTail(const QString &appId, int maxBytes) const
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) return {};
    QFile file(QDir(logsRoot()).filePath(trimmed + QStringLiteral(".log")));
    if (!file.open(QIODevice::ReadOnly)) return {};
    const qint64 limit = qBound(256, maxBytes, 1024 * 1024);
    if (file.size() > limit) file.seek(file.size() - limit);
    return QString::fromUtf8(file.readAll());
}

QVariantMap AppRegistry::launchStandaloneApp(const QString &appId)
{
    return launchStandaloneAppWithOptions(appId, {});
}

QVariantMap AppRegistry::launchStandaloneAppWithOptions(const QString &appId, const QVariantMap &options)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral("..")) ||
        trimmed == kBuiltInMemoryId) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效或不支持独立启动")));
    }
    const QVariantMap app = appById(trimmed);
    if (app.isEmpty()) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("未找到已安装的该应用")));
    }
    if (!canAccessApp(app)) {
        return failure(QStringLiteral("APP_NOT_AUTHORIZED"), mipoTr(QStringLiteral("当前账号尚未获得这个应用的使用权限")));
    }
    const QString appType = app.value(QStringLiteral("type")).toString();
    if (appType == QStringLiteral("native") || appType == QStringLiteral("background")) {
        return launchApp(trimmed);
    }
    return StandaloneApp::launchStandaloneProcess(app, QCoreApplication::applicationFilePath(), options);
}

QVariantMap AppRegistry::appPlatformIdentity(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty()) return {};
    const QVariantMap app = appById(trimmed);
    const QString rawName = app.value(QStringLiteral("name")).toString().trimmed();
    const QString displayName = rawName.isEmpty() ? trimmed : rawName;
    const QString slug = StandaloneApp::sanitizedBundleSlug(trimmed);
    const QString displayTitle = StandaloneApp::shortcutDisplayTitle(displayName, slug);
    const QVariantMap iconSpec = app.isEmpty()
        ? QVariantMap{{QStringLiteral("id"), trimmed}, {QStringLiteral("name"), displayName}}
        : app;
    const QString iconPath = StandaloneApp::ensureAppIconFile(iconSpec);
    const QString trayIconPath = StandaloneApp::ensureAppTrayIconPng(iconSpec);
    const bool newWindowRelaunch = isMultiWindowApp(trimmed);
    const QString relaunchCmd = StandaloneApp::buildStandaloneRelaunchCommand(
        QCoreApplication::applicationFilePath(), trimmed, newWindowRelaunch);
    return {
        {QStringLiteral("appId"), trimmed},
        {QStringLiteral("name"), displayName},
        {QStringLiteral("displayTitle"), displayTitle},
        {QStringLiteral("bundleId"), StandaloneApp::bundleIdentifierForApp(trimmed)},
        {QStringLiteral("aumid"), StandaloneApp::windowsAppUserModelId(trimmed)},
        {QStringLiteral("desktopId"), StandaloneApp::linuxDesktopId(trimmed)},
        {QStringLiteral("iconPath"), iconPath},
        {QStringLiteral("trayIconPath"), trayIconPath},
        {QStringLiteral("relaunchCommand"), relaunchCmd}
    };
}

QVariantMap AppRegistry::launchMainPlatform(bool focusMemory)
{
    return StandaloneApp::launchMainPlatformProcess(QCoreApplication::applicationFilePath(), focusMemory);
}

QVariantMap AppRegistry::createStandaloneShortcut(const QString &appId, bool includeDesktop)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral("..")) ||
        trimmed == kBuiltInMemoryId) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效或不支持创建独立图标")));
    }
    const QVariantMap app = appById(trimmed);
    if (app.isEmpty()) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("请先安装该应用后再创建独立图标")));
    }
    const QVariantMap res = StandaloneApp::createShortcut(app, QCoreApplication::applicationFilePath(), includeDesktop);
    if (res.value(QStringLiteral("ok")).toBool()) {
        emit appsChanged();
    }
    return res;
}

QVariantMap AppRegistry::removeStandaloneShortcut(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    const QVariantMap res = StandaloneApp::removeShortcut(trimmed);
    emit appsChanged();
    return res;
}

QVariantMap AppRegistry::standaloneShortcutStatus(const QString &appId) const
{
    return StandaloneApp::shortcutStatus(appId.trimmed());
}

QVariantMap AppRegistry::revealStandaloneShortcut(const QString &appId) const
{
    return StandaloneApp::revealShortcut(appId.trimmed());
}

QVariantMap AppRegistry::appBrandColors(const QString &appId, const QString &category) const
{
    const QVariantMap app = appById(appId.trimmed());
    const QVariantMap theme = app.value(QStringLiteral("theme")).toMap();
    const auto fallback = StandaloneApp::appBrandPalette(appId, category);
    auto pick = [&](const QString &key, const QString &fb) {
        const QString v = theme.value(key).toString().trimmed();
        return v.isEmpty() ? fb : v;
    };
    return {
        {QStringLiteral("primary"), pick(QStringLiteral("primary"), fallback.primary)},
        {QStringLiteral("darkPrimary"), pick(QStringLiteral("darkPrimary"), fallback.darkPrimary)},
        {QStringLiteral("gradientStart"), pick(QStringLiteral("gradientStart"), fallback.gradientStart)},
        {QStringLiteral("gradientMid"), pick(QStringLiteral("gradientMid"), fallback.gradientMid)},
        {QStringLiteral("gradientEnd"), pick(QStringLiteral("gradientEnd"), fallback.gradientEnd)},
        {QStringLiteral("glow"), pick(QStringLiteral("glow"), fallback.glow)}
    };
}

QVariantList AppRegistry::listBuiltinAppSkills() const
{
#ifdef MIPO_OFFLINE_EDITION
    return {};
#endif
    auto formatSkillMd = [](const QString &slug, const QString &description,
                            const QStringList &triggers, const QString &body) -> QString {
        QString out;
        out += QStringLiteral("---\nname: ") + slug + QStringLiteral("\n");
        out += QStringLiteral("description: ") + description + QStringLiteral("\n");
        if (!triggers.isEmpty()) {
            out += QStringLiteral("triggers:\n");
            for (const QString &t : triggers) {
                out += QStringLiteral("  - ") + t + QStringLiteral("\n");
            }
        }
        out += QStringLiteral("---\n\n") + body;
        return out;
    };

    const QVariantList installed = listInstalledApps();
    QHash<QString, QVariantMap> installedById;
    for (const QVariant &v : installed) {
        const QVariantMap m = v.toMap();
        const QString id = m.value(QStringLiteral("id")).toString();
        if (!id.isEmpty()) installedById.insert(id, m);
    }

    auto makeEntry = [&](const QString &id,
                         const QString &slug,
                         const QString &name,
                         const QString &appId,
                         const QString &appName,
                         const QString &appIcon,
                         bool appInstalled,
                         bool appEnabled,
                         bool official,
                         const QString &summary,
                         const QString &description,
                         const QStringList &tags,
                         const QStringList &triggers,
                         const QString &body,
                         const QString &brandColor,
                         const QString &brandColorDark) -> QVariantMap {
        return {
            {QStringLiteral("id"), id},
            {QStringLiteral("slug"), slug},
            {QStringLiteral("name"), name},
            {QStringLiteral("appId"), appId},
            {QStringLiteral("appName"), appName},
            {QStringLiteral("appIcon"), appIcon},
            {QStringLiteral("appInstalled"), appInstalled},
            {QStringLiteral("appEnabled"), appEnabled},
            {QStringLiteral("official"), official},
            {QStringLiteral("isBuiltinApp"), true},
            {QStringLiteral("author"), official ? QStringLiteral("MIPO Official") : appName},
            {QStringLiteral("repo"), mipoTr(QStringLiteral("应用自带 · ")) + appName},
            {QStringLiteral("summary"), summary},
            {QStringLiteral("description"), description},
            {QStringLiteral("tags"), tags},
            {QStringLiteral("triggers"), triggers},
            {QStringLiteral("body"), body},
            {QStringLiteral("skillMd"), formatSkillMd(slug, description, triggers, body)},
            {QStringLiteral("brandColor"), brandColor},
            {QStringLiteral("brandColorDark"), brandColorDark}
        };
    };

    QVariantList out;
    // v3.0.0: System-level core/builtin skills have been retired; Skill Market retains ONLY
    // official and installed third-party sub-app skills.

    // Official built-in / bundled sub-apps automation skills
    const QVariantList officialCatalog = builtinOfficialCatalogApps();
    for (const QVariant &v : officialCatalog) {
        const QVariantMap app = v.toMap();
        const QString appId = app.value(QStringLiteral("id")).toString();
        if (appId.isEmpty() || appId == kBuiltInBrowserId || appId == kBuiltInMemoryId) continue;

        const bool isInstalled = installedById.contains(appId);
        const QVariantMap liveApp = isInstalled ? installedById.value(appId) : app;
        const bool isEnabled = isInstalled ? liveApp.value(QStringLiteral("enabled"), true).toBool() : false;
        const QString appName = liveApp.value(QStringLiteral("name")).toString();
        const QString appIcon = liveApp.value(QStringLiteral("icon"), QStringLiteral("window")).toString();
        const QVariantMap automation = resolvedAppAutomation(liveApp);
        const QVariantList actions = automation.value(QStringLiteral("actions")).toList();

        QString slug = appId;
        slug.replace(QLatin1Char('.'), QLatin1Char('-'));
        slug += QStringLiteral("-automation");

        QStringList tags{appName, QStringLiteral("apps_invoke")};
        QStringList triggers{appName, appId};
        QString body = QStringLiteral("# %1 (%2) AI Control Skill\n\nUse `apps_invoke` with `app_id: \"%2\"` to automate this built-in MIPO app.\n\n## Available Actions\n\n")
                           .arg(appName, appId);
        for (const QVariant &actVar : actions) {
            const QVariantMap act = actVar.toMap();
            const QString actId = act.value(QStringLiteral("id")).toString();
            const QString actTitle = act.value(QStringLiteral("title")).toString();
            const QString actDesc = act.value(QStringLiteral("description")).toString();
            const QString access = act.value(QStringLiteral("access"), QStringLiteral("write")).toString();
            if (!actId.isEmpty()) {
                if (tags.size() < 6) tags.append(actId);
                triggers.append(actId);
                body += QStringLiteral("- `%1` (`%2`) — **%3**: %4\n").arg(actId, access, actTitle, actDesc);
            }
        }

        out.append(makeEntry(
            QStringLiteral("builtin-") + slug,
            slug,
            appName + mipoTr(QStringLiteral(" · AI 操控与自动化技能")),
            appId,
            appName,
            appIcon,
            isInstalled,
            isEnabled,
            true,
            mipoTr(QStringLiteral("「%1」自带的官方 AI 技能（包含 %2 个可调用沙箱动作），支持通过 apps_invoke 协同操控。"))
                .arg(appName)
                .arg(actions.size()),
            liveApp.value(QStringLiteral("descEn"), liveApp.value(QStringLiteral("description"))).toString(),
            tags,
            triggers,
            body,
            liveApp.value(QStringLiteral("brandColor")).toString(),
            liveApp.value(QStringLiteral("brandColorDark")).toString()));
    }

    // Any installed third-party .mipoapp that declares automation actions
    QSet<QString> coveredApps;
    for (const QVariant &v : out) coveredApps.insert(v.toMap().value(QStringLiteral("appId")).toString());
    for (const QVariant &v : installed) {
        const QVariantMap app = v.toMap();
        const QString appId = app.value(QStringLiteral("id")).toString();
        if (appId.isEmpty() || coveredApps.contains(appId)) continue;
        const QVariantMap automation = resolvedAppAutomation(app);
        const QVariantList actions = automation.value(QStringLiteral("actions")).toList();
        if (actions.isEmpty()) continue;

        const QString appName = app.value(QStringLiteral("name"), appId).toString();
        QString slug = appId;
        slug.replace(QLatin1Char('.'), QLatin1Char('-'));
        slug += QStringLiteral("-app-skill");

        QStringList tags{appName, mipoTr(QStringLiteral("第三方扩展")), QStringLiteral("apps_invoke")};
        QStringList triggers{appName, appId};
        QString body = QStringLiteral("# %1 (%2) Automation Skill\n\nAuto-generated from installed `.mipoapp` manifest.\n\n## Declared Actions\n\n")
                           .arg(appName, appId);
        for (const QVariant &actVar : actions) {
            const QVariantMap act = actVar.toMap();
            const QString actId = act.value(QStringLiteral("id")).toString();
            const QString actTitle = act.value(QStringLiteral("title")).toString();
            const QString actDesc = act.value(QStringLiteral("description")).toString();
            const QString access = act.value(QStringLiteral("access"), QStringLiteral("write")).toString();
            if (!actId.isEmpty()) {
                if (tags.size() < 6) tags.append(actId);
                triggers.append(actId);
                body += QStringLiteral("- `%1` (`%2`) — **%3**: %4\n").arg(actId, access, actTitle, actDesc);
            }
        }
        out.append(makeEntry(
            QStringLiteral("builtin-") + slug,
            slug,
            appName + mipoTr(QStringLiteral(" · 已安装应用技能")),
            appId,
            appName,
            app.value(QStringLiteral("icon"), QStringLiteral("window")).toString(),
            true,
            app.value(QStringLiteral("enabled"), true).toBool(),
            false,
            app.value(QStringLiteral("description")).toString(),
            app.value(QStringLiteral("description")).toString(),
            tags,
            triggers,
            body,
            app.value(QStringLiteral("brandColor"), QStringLiteral("#3B82F6")).toString(),
            app.value(QStringLiteral("brandColorDark"), QStringLiteral("#60A5FA")).toString()));
    }

    return out;
}

namespace {

QString sanitizeLocalSkillSlug(const QString &raw)
{
    QString s = raw.trimmed().toLower();
    s.replace(QRegularExpression(QStringLiteral("[^a-z0-9._-]+")), QStringLiteral("-"));
    s.replace(QRegularExpression(QStringLiteral("-{2,}")), QStringLiteral("-"));
    while (s.startsWith(QLatin1Char('-')) || s.startsWith(QLatin1Char('.'))) s.remove(0, 1);
    while (s.endsWith(QLatin1Char('-')) || s.endsWith(QLatin1Char('.'))) s.chop(1);
    if (s.size() > 80) s = s.left(80);
    return s;
}

QVariantMap parseLocalSkillMdFile(const QString &filePath,
                                  const QString &fallbackSlug,
                                  const QString &defaultOrigin,
                                  const QString &defaultAgent,
                                  bool removable)
{
    QFile f(filePath);
    if (!f.open(QIODevice::ReadOnly) || f.size() > 512 * 1024) return {};
    const QString raw = QString::fromUtf8(f.readAll());
    QString name = fallbackSlug;
    QString description;
    QString status = QStringLiteral("verified");
    QString origin = defaultOrigin;
    QString sourceAgent = defaultAgent;
    QStringList triggers;
    QString body = raw;

    const QString normalized = QString(raw).replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
    if (normalized.startsWith(QStringLiteral("---\n"))) {
        const int endIdx = normalized.indexOf(QStringLiteral("\n---\n"), 4);
        if (endIdx > 4) {
            const QString fm = normalized.mid(4, endIdx - 4);
            body = normalized.mid(endIdx + 5).trimmed();
            bool inTriggers = false;
            for (const QString &rawLine : fm.split(QLatin1Char('\n'))) {
                const QString trimmed = rawLine.trimmed();
                if (trimmed.isEmpty() || trimmed.startsWith(QLatin1Char('#'))) continue;
                if (inTriggers && trimmed.startsWith(QStringLiteral("- "))) {
                    const QString t = trimmed.mid(2).trimmed().remove(QLatin1Char('"')).remove(QLatin1Char('\''));
                    if (!t.isEmpty()) triggers.append(t);
                    continue;
                }
                const int colon = rawLine.indexOf(QLatin1Char(':'));
                if (colon <= 0) continue;
                inTriggers = false;
                const QString key = rawLine.left(colon).trimmed().toLower();
                QString val = rawLine.mid(colon + 1).trimmed();
                if ((val.startsWith(QLatin1Char('"')) && val.endsWith(QLatin1Char('"')) && val.size() >= 2)
                    || (val.startsWith(QLatin1Char('\'')) && val.endsWith(QLatin1Char('\'')) && val.size() >= 2)) {
                    val = val.mid(1, val.size() - 2);
                }
                if (key == QStringLiteral("name") && !val.isEmpty()) name = val;
                else if (key == QStringLiteral("description") && !val.isEmpty()) description = val;
                else if (key == QStringLiteral("status") && !val.isEmpty()) status = val;
                else if (key == QStringLiteral("origin") && !val.isEmpty()) origin = val;
                else if ((key == QStringLiteral("source_agent") || key == QStringLiteral("agent")) && !val.isEmpty()) sourceAgent = val;
                else if (key == QStringLiteral("triggers")) {
                    if (val.startsWith(QLatin1Char('[')) && val.endsWith(QLatin1Char(']'))) {
                        for (QString tok : val.mid(1, val.size() - 2).split(QLatin1Char(','))) {
                            tok = tok.trimmed().remove(QLatin1Char('"')).remove(QLatin1Char('\''));
                            if (!tok.isEmpty()) triggers.append(tok);
                        }
                    } else if (val.isEmpty()) {
                        inTriggers = true;
                    }
                }
            }
        }
    }

    if (description.isEmpty()) {
        for (const QString &line : body.split(QLatin1Char('\n'))) {
            const QString t = line.trimmed();
            if (!t.isEmpty() && !t.startsWith(QLatin1Char('#'))) {
                description = t.left(180);
                break;
            }
        }
    }

    const QString slug = sanitizeLocalSkillSlug(name.isEmpty() ? fallbackSlug : name);
    return {
        {QStringLiteral("id"), QStringLiteral("local-") + slug},
        {QStringLiteral("slug"), slug},
        {QStringLiteral("name"), name.isEmpty() ? slug : name},
        {QStringLiteral("description"), description},
        {QStringLiteral("summary"), description},
        {QStringLiteral("triggers"), triggers},
        {QStringLiteral("body"), body},
        {QStringLiteral("skillMd"), normalized},
        {QStringLiteral("status"), status},
        {QStringLiteral("origin"), origin},
        {QStringLiteral("source_agent"), sourceAgent},
        {QStringLiteral("localPath"), QFileInfo(filePath).canonicalFilePath()},
        {QStringLiteral("localInstalled"), true},
        {QStringLiteral("removable"), removable}
    };
}

} // namespace

QString AppRegistry::defaultSkillsRootPath() const
{
    return QDir::toNativeSeparators(QDir::cleanPath(QDir(platformDataRootPath()).filePath(QStringLiteral("skills"))));
}

QString AppRegistry::skillsRootPath() const
{
    QSettings settings;
    const QString custom = settings.value(QStringLiteral("skills/customRootDir")).toString().trimmed();
    if (!custom.isEmpty()) {
        return QDir::toNativeSeparators(QDir::cleanPath(custom));
    }
    return defaultSkillsRootPath();
}

QVariantMap AppRegistry::setSkillsRootPath(const QString &dirPath)
{
    const QString trimmed = urlToLocalPath(dirPath).trimmed();
    QSettings settings;
    if (trimmed.isEmpty()) {
        settings.remove(QStringLiteral("skills/customRootDir"));
        settings.sync();
        emit skillsChanged();
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("path"), defaultSkillsRootPath()},
            {QStringLiteral("isCustom"), false}
        };
    }
    const QString cleaned = QDir::cleanPath(trimmed);
    if (!QDir().mkpath(cleaned)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("message"), mipoTr(QStringLiteral("无法创建或写入指定的技能保存目录"))}
        };
    }
    const QString defClean = QDir::cleanPath(QDir(platformDataRootPath()).filePath(QStringLiteral("skills")));
    if (cleaned == defClean) {
        settings.remove(QStringLiteral("skills/customRootDir"));
    } else {
        settings.setValue(QStringLiteral("skills/customRootDir"), cleaned);
        QStringList extras = settings.value(QStringLiteral("skills/extraDirs")).toStringList();
        if (!extras.contains(cleaned)) {
            extras.append(cleaned);
            settings.setValue(QStringLiteral("skills/extraDirs"), extras);
        }
    }
    settings.sync();
    emit skillsChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), QDir::toNativeSeparators(cleaned)},
        {QStringLiteral("isCustom"), cleaned != defClean}
    };
}

QVariantMap AppRegistry::revealLocalDirectory(const QString &dirPath) const
{
    const QString cleaned = QDir::cleanPath(urlToLocalPath(dirPath).trimmed());
    if (cleaned.isEmpty()) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("目录路径为空"))}};
    }
    QFileInfo info(cleaned);
    const QString targetDir = info.isFile() ? info.absolutePath() : cleaned;
    if (!QDir().mkpath(targetDir)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("目录不存在且无法创建"))}};
    }
    const bool opened = QDesktopServices::openUrl(QUrl::fromLocalFile(targetDir));
    return {
        {QStringLiteral("ok"), opened},
        {QStringLiteral("path"), QDir::toNativeSeparators(targetDir)},
        {QStringLiteral("message"), opened ? QString() : mipoTr(QStringLiteral("无法打开本地目录"))}
    };
}

QVariantList AppRegistry::listWindowsWslDistros() const
{
    QVariantList distros;
#ifdef Q_OS_WIN
    QProcess proc;
    proc.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
        args->flags |= CREATE_NO_WINDOW;
    });
    proc.start(QStringLiteral("wsl.exe"), {QStringLiteral("-l"), QStringLiteral("-q")});
    if (proc.waitForFinished(2500) && proc.exitStatus() == QProcess::NormalExit && proc.exitCode() == 0) {
        const QByteArray raw = proc.readAllStandardOutput();
        QString text;
        // wsl.exe typically outputs UTF-16LE on Windows; detect NUL bytes to decode accurately.
        if (raw.size() >= 2 && raw.contains('\0')) {
            const int count = raw.size() / 2;
            const auto *u16 = reinterpret_cast<const char16_t *>(raw.constData());
            text = QString::fromUtf16(u16, count);
        } else {
            text = QString::fromUtf8(raw);
        }
        text.remove(QChar(0xFEFF));
        const QStringList lines = text.split(QRegularExpression(QStringLiteral("[\r\n]+")), Qt::SkipEmptyParts);
        QSet<QString> seen;
        for (QString name : lines) {
            name = name.trimmed();
            if (name.isEmpty() || seen.contains(name)) continue;
            seen.insert(name);
            const QString modernUnc = QStringLiteral("\\\\wsl.localhost\\") + name;
            const QString legacyUnc = QStringLiteral("\\\\wsl$\\") + name;
            const QString preferredUnc = QFileInfo::exists(modernUnc) ? modernUnc
                : (QFileInfo::exists(legacyUnc) ? legacyUnc : modernUnc);
            distros.append(QVariantMap{
                {QStringLiteral("name"), name},
                {QStringLiteral("uncPath"), preferredUnc},
                {QStringLiteral("legacyUncPath"), legacyUnc}
            });
        }
    }
#endif
    return distros;
}

QVariantMap AppRegistry::pickNativePath(const QVariantMap &options) const
{
    if (!qobject_cast<QApplication *>(QCoreApplication::instance()) || QStandardPaths::isTestModeEnabled()) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("cancelled"), true}, {QStringLiteral("message"), mipoTr(QStringLiteral("当前环境不支持原生文件对话框"))}};
    }
    if (nativeDialogOpen_) {
        return {{QStringLiteral("ok"), true}, {QStringLiteral("cancelled"), true}, {QStringLiteral("path"), QVariant()}, {QStringLiteral("paths"), QStringList{}}};
    }

    const bool directory = options.value(QStringLiteral("directory"), false).toBool();
    const bool multiple = options.value(QStringLiteral("multiple"), false).toBool();
    const bool save = options.value(QStringLiteral("save"), false).toBool();
    const QString title = options.value(QStringLiteral("title")).toString().trimmed();
    const QString wslDistro = options.value(QStringLiteral("wslDistro")).toString().trimmed();
    QString defaultPath = urlToLocalPath(options.value(QStringLiteral("defaultPath")).toString().trimmed());
#ifdef Q_OS_WIN
    if (!wslDistro.isEmpty() && defaultPath.isEmpty()) {
        QString linuxHome;
        QProcess wslProbe;
        wslProbe.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
            args->flags |= CREATE_NO_WINDOW;
        });
        wslProbe.start(QStringLiteral("wsl.exe"), {
            QStringLiteral("-d"),
            wslDistro,
            QStringLiteral("--exec"),
            QStringLiteral("sh"),
            QStringLiteral("-c"),
            QStringLiteral("printf %s \"$HOME\""),
        });
        if (wslProbe.waitForFinished(1500) && wslProbe.exitStatus() == QProcess::NormalExit && wslProbe.exitCode() == 0) {
            const QString rawHome = QString::fromUtf8(wslProbe.readAllStandardOutput()).trimmed();
            if (rawHome.startsWith(QLatin1Char('/'))) {
                linuxHome = rawHome;
            }
        }
        const QString modernUnc = QStringLiteral("\\\\wsl.localhost\\") + wslDistro;
        const QString legacyUnc = QStringLiteral("\\\\wsl$\\") + wslDistro;
        QStringList candidates;
        if (!linuxHome.isEmpty() && linuxHome != QStringLiteral("/")) {
            const QString winSub = QDir::toNativeSeparators(linuxHome);
            candidates << (modernUnc + winSub) << (legacyUnc + winSub);
        }
        candidates << modernUnc << legacyUnc;
        for (const QString &cand : std::as_const(candidates)) {
            if (QFileInfo::exists(cand)) {
                defaultPath = cand;
                break;
            }
        }
        if (defaultPath.isEmpty()) defaultPath = modernUnc;
    }
    const bool isWslUnc = defaultPath.startsWith(QStringLiteral("\\\\wsl.localhost\\"), Qt::CaseInsensitive)
        || defaultPath.startsWith(QStringLiteral("//wsl.localhost/"), Qt::CaseInsensitive)
        || defaultPath.startsWith(QStringLiteral("\\\\wsl$\\"), Qt::CaseInsensitive)
        || defaultPath.startsWith(QStringLiteral("//wsl$/"), Qt::CaseInsensitive);
    if (defaultPath.isEmpty() || defaultPath == QStringLiteral("/") || (!isWslUnc && !QFileInfo::exists(defaultPath))) {
        defaultPath = QDir::homePath();
    }
#else
    if (defaultPath.isEmpty() || !QFileInfo::exists(defaultPath)) {
        defaultPath = QDir::homePath();
    }
#endif

    QStringList filterParts;
    const QVariantList rawFilters = options.value(QStringLiteral("filters")).toList();
    for (const QVariant &fv : rawFilters) {
        const QVariantMap fm = fv.toMap();
        const QString fname = fm.value(QStringLiteral("name")).toString().trimmed();
        const QStringList exts = fm.value(QStringLiteral("extensions")).toStringList();
        if (exts.isEmpty()) continue;
        QStringList globs;
        for (const QString &ext : exts) {
            const QString e = ext.trimmed();
            if (e.isEmpty()) continue;
            globs.append(e == QStringLiteral("*") ? QStringLiteral("*") : (QStringLiteral("*.") + e));
        }
        if (!globs.isEmpty()) {
            filterParts.append((fname.isEmpty() ? QStringLiteral("Files") : fname)
                               + QStringLiteral(" (") + globs.join(QLatin1Char(' ')) + QStringLiteral(")"));
        }
    }

    auto normalizeNative = [this](const QString &p) -> QString {
        QString trimmed = p.trimmed();
        if (trimmed.isEmpty()) return {};
        if (trimmed.startsWith(QStringLiteral("file:"), Qt::CaseInsensitive)) {
            trimmed = urlToLocalPath(trimmed);
        }
#ifdef Q_OS_WIN
        if (trimmed.startsWith(QStringLiteral("\\\\?\\UNC\\"), Qt::CaseInsensitive)) {
            trimmed = QStringLiteral("\\\\") + trimmed.mid(8);
        } else if (trimmed.startsWith(QStringLiteral("\\\\?\\"))) {
            trimmed = trimmed.mid(4);
        }
        // Convert Qt forward-slash UNC paths (e.g. //wsl.localhost/Ubuntu/...) to native Windows \\wsl.localhost\Ubuntu\...
        return QDir::toNativeSeparators(trimmed);
#else
        return trimmed;
#endif
    };

    struct DialogGuard {
        bool &flag;
        explicit DialogGuard(bool &f) : flag(f) { flag = true; }
        ~DialogGuard() { flag = false; }
    } guard(nativeDialogOpen_);

    QFileDialog dlg;
    dlg.setWindowModality(Qt::ApplicationModal);
    dlg.setOption(QFileDialog::DontUseNativeDialog, false);
    dlg.setWindowTitle(title.isEmpty()
        ? (directory ? mipoTr(QStringLiteral("选择目录")) : (save ? mipoTr(QStringLiteral("保存文件")) : mipoTr(QStringLiteral("选择文件"))))
        : title);
    if (!filterParts.isEmpty() && !directory) {
        dlg.setNameFilters(filterParts);
    }

    // Native OS directory/file dialog: on Windows uses IFileOpenDialog (FOS_PICKFOLDERS for dirs),
    // which natively exposes local drives, network shares, and the Linux/WSL sidebar (\\wsl.localhost\...).
    if (directory) {
        dlg.setAcceptMode(QFileDialog::AcceptOpen);
        dlg.setFileMode(QFileDialog::Directory);
        dlg.setOption(QFileDialog::ShowDirsOnly, true);
    } else if (save) {
        dlg.setAcceptMode(QFileDialog::AcceptSave);
        dlg.setFileMode(QFileDialog::AnyFile);
    } else if (multiple) {
        dlg.setAcceptMode(QFileDialog::AcceptOpen);
        dlg.setFileMode(QFileDialog::ExistingFiles);
    } else {
        dlg.setAcceptMode(QFileDialog::AcceptOpen);
        dlg.setFileMode(QFileDialog::ExistingFile);
    }

    const QFileInfo defInfo(defaultPath);
    if (!directory && save && !defInfo.isDir() && !defInfo.fileName().isEmpty()) {
        dlg.setDirectoryUrl(QUrl::fromLocalFile(defInfo.absolutePath()));
        dlg.selectFile(defInfo.fileName());
    } else {
        dlg.setDirectoryUrl(QUrl::fromLocalFile(defaultPath));
    }

    QStringList chosen;
    if (dlg.exec() == QDialog::Accepted) {
        const QList<QUrl> urls = dlg.selectedUrls();
        for (const QUrl &u : urls) {
            QString local = u.toLocalFile();
            if (local.isEmpty()) {
                local = urlToLocalPath(u.toString(QUrl::FullyDecoded));
            }
            const QString n = normalizeNative(local);
            if (!n.isEmpty()) chosen.append(n);
        }
        if (chosen.isEmpty()) {
            for (const QString &f : dlg.selectedFiles()) {
                const QString n = normalizeNative(f);
                if (!n.isEmpty()) chosen.append(n);
            }
        }
    }

    if (chosen.isEmpty()) {
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("cancelled"), true},
            {QStringLiteral("path"), QVariant()},
            {QStringLiteral("paths"), QStringList{}}
        };
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("cancelled"), false},
        {QStringLiteral("path"), chosen.first()},
        {QStringLiteral("paths"), chosen}
    };
}

QString AppRegistry::pickNativeDirectory(const QString &title, const QString &initialDir) const
{
    const QVariantMap res = pickNativePath(QVariantMap{
        {QStringLiteral("directory"), true},
        {QStringLiteral("title"), title},
        {QStringLiteral("defaultPath"), initialDir}
    });
    return res.value(QStringLiteral("cancelled"), true).toBool()
        ? QString()
        : res.value(QStringLiteral("path")).toString();
}

QVariantMap AppRegistry::nativeWebBridgeInfo()
{
    if (!nativeBridgeServer_) {
        nativeBridgeServer_ = new QTcpServer(this);
        QByteArray tokenBytes(24, '\0');
        for (int i = 0; i < tokenBytes.size(); ++i) {
            tokenBytes[i] = static_cast<char>(QRandomGenerator::global()->bounded(256));
        }
        nativeBridgeToken_ = QString::fromLatin1(tokenBytes.toHex());

        connect(nativeBridgeServer_, &QTcpServer::newConnection, this, [this]() {
            while (nativeBridgeServer_ && nativeBridgeServer_->hasPendingConnections()) {
                QTcpSocket *sock = nativeBridgeServer_->nextPendingConnection();
                if (!sock) continue;
                auto buf = std::make_shared<QByteArray>();
                QPointer<QTcpSocket> safeSock(sock);
                connect(sock, &QTcpSocket::readyRead, this, [this, safeSock, buf]() {
                    if (!safeSock) return;
                    buf->append(safeSock->readAll());
                    const int hdrEnd = buf->indexOf("\r\n\r\n");
                    if (hdrEnd < 0) return;

                    const QByteArray headerBlock = buf->left(hdrEnd);
                    const QList<QByteArray> headerLines = headerBlock.split('\n');
                    if (headerLines.isEmpty()) { safeSock->disconnectFromHost(); return; }
                    const QList<QByteArray> reqLine = headerLines.first().trimmed().split(' ');
                    const QByteArray method = reqLine.size() >= 1 ? reqLine.at(0).toUpper() : QByteArray();
                    const QByteArray path = reqLine.size() >= 2 ? reqLine.at(1) : QByteArray("/");

                    int contentLength = 0;
                    QString origin;
                    QString suppliedToken;
                    for (int i = 1; i < headerLines.size(); ++i) {
                        const QByteArray line = headerLines.at(i).trimmed();
                        const int colon = line.indexOf(':');
                        if (colon <= 0) continue;
                        const QByteArray key = line.left(colon).trimmed().toLower();
                        const QByteArray val = line.mid(colon + 1).trimmed();
                        if (key == "content-length") contentLength = val.toInt();
                        else if (key == "origin") origin = QString::fromUtf8(val);
                        else if (key == "x-mipo-bridge-token") suppliedToken = QString::fromUtf8(val);
                    }
                    const int totalNeeded = hdrEnd + 4 + std::max(0, contentLength);
                    if (buf->size() < totalNeeded) return;

                    const QByteArray body = buf->mid(hdrEnd + 4, std::max(0, contentLength));
                    const bool localOrigin = origin.isEmpty()
                        || origin.startsWith(QStringLiteral("http://127.0.0.1"))
                        || origin.startsWith(QStringLiteral("http://localhost"));
                    const QString corsOrigin = (localOrigin && !origin.isEmpty()) ? origin : QStringLiteral("http://127.0.0.1");

                    auto writeReply = [safeSock, corsOrigin](int status, const QByteArray &statusText, const QByteArray &jsonBody) {
                        if (!safeSock || safeSock->state() != QAbstractSocket::ConnectedState) return;
                        QByteArray resp;
                        resp += "HTTP/1.1 " + QByteArray::number(status) + " " + statusText + "\r\n";
                        resp += "Access-Control-Allow-Origin: " + corsOrigin.toUtf8() + "\r\n";
                        resp += "Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n";
                        resp += "Access-Control-Allow-Headers: Content-Type, X-Mipo-Bridge-Token\r\n";
                        resp += "Content-Type: application/json; charset=utf-8\r\n";
                        resp += "Content-Length: " + QByteArray::number(jsonBody.size()) + "\r\n";
                        resp += "Connection: close\r\n\r\n";
                        resp += jsonBody;
                        safeSock->write(resp);
                        safeSock->flush();
                        safeSock->disconnectFromHost();
                    };

                    if (method == "OPTIONS") {
                        writeReply(204, "No Content", QByteArray());
                        return;
                    }
                    if (!localOrigin || suppliedToken != nativeBridgeToken_) {
                        writeReply(403, "Forbidden", R"({"ok":false,"error":"FORBIDDEN"})");
                        return;
                    }

                    const QByteArray routePath = path.contains('?') ? path.left(path.indexOf('?')) : path;

                    if (method == "GET" && routePath == "/v1/wsl/distros") {
                        QJsonObject out;
                        out.insert(QStringLiteral("ok"), true);
#ifdef Q_OS_WIN
                        out.insert(QStringLiteral("platform"), QStringLiteral("windows"));
#elif defined(Q_OS_MACOS)
                        out.insert(QStringLiteral("platform"), QStringLiteral("macos"));
#else
                        out.insert(QStringLiteral("platform"), QStringLiteral("linux"));
#endif
                        out.insert(QStringLiteral("distros"), QJsonArray::fromVariantList(listWindowsWslDistros()));
                        writeReply(200, "OK", QJsonDocument(out).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/dialog/pick") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QVariantMap res = pickNativePath(opts);
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/window/open") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        if (opts.value(QStringLiteral("baseUrl")).toString().trimmed().isEmpty()) {
                            const QString reqAppId = opts.value(QStringLiteral("appId")).toString().trimmed();
                            QString srvUrl;
                            if (!reqAppId.isEmpty() && localWebServers_.contains(reqAppId)) {
                                srvUrl = localWebServers_.value(reqAppId).url;
                            } else {
                                for (auto it = localWebServers_.constBegin(); it != localWebServers_.constEnd(); ++it) {
                                    if (isMultiWindowApp(it.key()) && !it.value().url.isEmpty()) {
                                        srvUrl = it.value().url;
                                        break;
                                    }
                                }
                            }
                            if (!srvUrl.isEmpty()) opts.insert(QStringLiteral("baseUrl"), srvUrl);
                        }
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->openWindow(opts)
                            : QVariantMap{{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("NO_WINDOW_MANAGER")}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/window/update") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->updateWindow(opts)
                            : QVariantMap{{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("NO_WINDOW_MANAGER")}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/window/focus") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->focusWindow(opts)
                            : QVariantMap{{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("NO_WINDOW_MANAGER")}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "GET" && routePath == "/v1/window/list") {
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->listWindowsResponse()
                            : QVariantMap{{QStringLiteral("ok"), true}, {QStringLiteral("windows"), QVariantList{}}, {QStringLiteral("independentCount"), 0}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/window/cycle") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QString wid = opts.value(QStringLiteral("windowId")).toString();
                        const bool forward = opts.value(QStringLiteral("forward"), true).toBool();
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->cycleWindow(wid, forward)
                            : QVariantMap{{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("NO_WINDOW_MANAGER")}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/window/action") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QString wid = opts.value(QStringLiteral("windowId")).toString();
                        const QString action = opts.value(QStringLiteral("action")).toString();
                        const QVariantMap res = openIdeWindowManager_
                            ? openIdeWindowManager_->requestWindowAction(wid, action)
                            : QVariantMap{{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("NO_WINDOW_MANAGER")}};
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/idea/import") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QString projectDir = opts.value(QStringLiteral("projectDir")).toString().trimmed();
                        const bool force = opts.value(QStringLiteral("force"), false).toBool();
                        const QVariantMap res = importIdeaProject(projectDir, force);
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    if (method == "POST" && routePath == "/v1/sidecar/call") {
                        const QJsonDocument reqDoc = QJsonDocument::fromJson(body);
                        const QVariantMap opts = reqDoc.isObject() ? reqDoc.object().toVariantMap() : QVariantMap{};
                        const QString scAppId = opts.value(QStringLiteral("appId")).toString().trimmed();
                        const QString scMethod = opts.value(QStringLiteral("method")).toString().trimmed();
                        const QVariantMap scParams = opts.value(QStringLiteral("params")).toMap();
                        const int timeoutMs = opts.value(QStringLiteral("timeoutMs"), 15000).toInt();
                        const QVariantMap res = sidecarManager_
                            ? sidecarManager_->call(scAppId, scMethod, scParams, timeoutMs)
                            : failure(QStringLiteral("SIDECAR_UNAVAILABLE"), QStringLiteral("SidecarManager unavailable"));
                        writeReply(200, "OK", QJsonDocument(QJsonObject::fromVariantMap(res)).toJson(QJsonDocument::Compact));
                        return;
                    }

                    writeReply(404, "Not Found", R"({"ok":false,"error":"NOT_FOUND"})");
                });
                connect(sock, &QTcpSocket::disconnected, sock, &QTcpSocket::deleteLater);
            }
        });

        if (!nativeBridgeServer_->listen(QHostAddress::LocalHost, 0)) {
            delete nativeBridgeServer_;
            nativeBridgeServer_ = nullptr;
            nativeBridgeToken_.clear();
            return {{QStringLiteral("ok"), false}};
        }
    }

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("url"), QStringLiteral("http://127.0.0.1:%1").arg(nativeBridgeServer_->serverPort())},
        {QStringLiteral("token"), nativeBridgeToken_}
    };
}

QVariantMap AppRegistry::importIdeaProject(const QString &projectDir, bool forceReimport) const
{
    if (!sidecarManager_) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("detected"), false}, {QStringLiteral("error"), QStringLiteral("SIDECAR_UNAVAILABLE")}};
    }
    const QVariantMap reply = sidecarManager_->call(
        QStringLiteral("mipo.openide"),
        QStringLiteral("idea.import"),
        {{QStringLiteral("projectDir"), projectDir}, {QStringLiteral("force"), forceReimport}},
        15000);
    if (reply.value(QStringLiteral("ok")).toBool() && reply.contains(QStringLiteral("result"))) {
        return reply.value(QStringLiteral("result")).toMap();
    }
    return {
        {QStringLiteral("ok"), false},
        {QStringLiteral("detected"), false},
        {QStringLiteral("error"), reply.value(QStringLiteral("errorCode"), QStringLiteral("SIDECAR_ERROR")).toString()},
        {QStringLiteral("message"), reply.value(QStringLiteral("message")).toString()},
    };
}

QVariantList AppRegistry::listInstalledLocalSkills() const
{
    QVariantList out;
    QSet<QString> seenSlugs;

    struct ScanSource {
        QString dirPath;
        QString origin;
        QString agent;
        bool removable;
    };

    const QString configuredDir = QDir::cleanPath(skillsRootPath());
    const QString defaultDir = QDir::cleanPath(QDir(platformDataRootPath()).filePath(QStringLiteral("skills")));
    QList<ScanSource> sources{
        {configuredDir, QStringLiteral("local"), QStringLiteral("mipo"), true}
    };
    QSet<QString> addedDirs{configuredDir};
    if (!addedDirs.contains(defaultDir)) {
        sources.append({defaultDir, QStringLiteral("local"), QStringLiteral("mipo"), true});
        addedDirs.insert(defaultDir);
    }

    QSettings settings;
    const QStringList extraDirs = settings.value(QStringLiteral("skills/extraDirs")).toStringList();
    for (const QString &extra : extraDirs) {
        const QString c = QDir::cleanPath(extra.trimmed());
        if (!c.isEmpty() && !addedDirs.contains(c)) {
            sources.append({c, QStringLiteral("local"), QStringLiteral("mipo"), true});
            addedDirs.insert(c);
        }
    }

    if (!QStandardPaths::isTestModeEnabled()) {
        const QString home = QDir::homePath();
        for (const auto &pair : QList<QPair<QString, QString>>{
                 {QDir(home).filePath(QStringLiteral(".mipo/skills")), QStringLiteral("mipo")},
                 {QDir(home).filePath(QStringLiteral(".claude/skills")), QStringLiteral("claude-code")},
                 {QDir(home).filePath(QStringLiteral(".codex/skills")), QStringLiteral("codex")},
                 {QDir(home).filePath(QStringLiteral(".cursor/skills")), QStringLiteral("cursor")},
                 {QDir(home).filePath(QStringLiteral(".gemini/antigravity/skills")), QStringLiteral("antigravity")}
             }) {
            const QString c = QDir::cleanPath(pair.first);
            if (!addedDirs.contains(c)) {
                sources.append({c, pair.second == QStringLiteral("mipo") ? QStringLiteral("local") : QStringLiteral("agent-local"), pair.second, pair.second == QStringLiteral("mipo")});
                addedDirs.insert(c);
            }
        }
    }

    for (const ScanSource &src : sources) {
        QDir root(src.dirPath);
        if (!root.exists()) continue;
        const QFileInfoList entries = root.entryInfoList(QDir::Dirs | QDir::Files | QDir::NoDotAndDotDot, QDir::Name);
        for (const QFileInfo &entry : entries) {
            QString skillFile;
            QString fallbackSlug;
            if (entry.isDir()) {
                const QString candidate = QDir(entry.absoluteFilePath()).filePath(QStringLiteral("SKILL.md"));
                if (!QFileInfo::exists(candidate)) continue;
                skillFile = candidate;
                fallbackSlug = entry.fileName();
            } else if (entry.fileName().endsWith(QStringLiteral(".md"), Qt::CaseInsensitive)) {
                skillFile = entry.absoluteFilePath();
                fallbackSlug = entry.completeBaseName();
            } else {
                continue;
            }
            const QVariantMap parsed = parseLocalSkillMdFile(skillFile, fallbackSlug, src.origin, src.agent, src.removable);
            const QString key = parsed.value(QStringLiteral("slug")).toString().toLower();
            if (key.isEmpty() || seenSlugs.contains(key)) continue;
            seenSlugs.insert(key);
            out.append(parsed);
        }
    }
    return out;
}

QVariantMap AppRegistry::installLocalSkill(const QVariantMap &skill)
{
    const QString rawName = skill.value(QStringLiteral("slug"), skill.value(QStringLiteral("name"))).toString().trimmed();
    const QString slug = sanitizeLocalSkillSlug(rawName);
    if (slug.isEmpty()) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("技能名称无效"))}};
    }
    const QString requestedRoot = urlToLocalPath(skill.value(QStringLiteral("targetDir")).toString().trimmed());
    const QString managedRoot = requestedRoot.isEmpty() ? QDir::cleanPath(skillsRootPath()) : QDir::cleanPath(requestedRoot);
    const QString targetDir = QDir(managedRoot).filePath(slug);
    if (!QDir().mkpath(targetDir)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法创建本地技能目录"))}};
    }
    if (!requestedRoot.isEmpty()) {
        QSettings settings;
        QStringList extras = settings.value(QStringLiteral("skills/extraDirs")).toStringList();
        if (!extras.contains(managedRoot)) {
            extras.append(managedRoot);
            settings.setValue(QStringLiteral("skills/extraDirs"), extras);
            settings.sync();
        }
    }

    const QString displayName = skill.value(QStringLiteral("name"), slug).toString().trimmed();
    QString description = skill.value(QStringLiteral("description"), skill.value(QStringLiteral("summary"))).toString().trimmed();
    description.replace(QLatin1Char('\n'), QLatin1Char(' '));
    const QString status = skill.value(QStringLiteral("status"), QStringLiteral("verified")).toString().trimmed();
    const QString origin = skill.value(QStringLiteral("origin"), QStringLiteral("store")).toString().trimmed();
    const QString sourceAgent = skill.value(QStringLiteral("source_agent"), QStringLiteral("mipo")).toString().trimmed();
    const QString body = skill.value(QStringLiteral("body")).toString();
    const QVariantList rawTriggers = skill.value(QStringLiteral("triggers")).toList();

    QString content;
    content += QStringLiteral("---\n");
    content += QStringLiteral("name: ") + (displayName.isEmpty() ? slug : displayName) + QStringLiteral("\n");
    content += QStringLiteral("description: ") + description + QStringLiteral("\n");
    content += QStringLiteral("status: ") + (status.isEmpty() ? QStringLiteral("verified") : status) + QStringLiteral("\n");
    content += QStringLiteral("origin: ") + (origin.isEmpty() ? QStringLiteral("store") : origin) + QStringLiteral("\n");
    if (!sourceAgent.isEmpty()) {
        content += QStringLiteral("source_agent: ") + sourceAgent + QStringLiteral("\n");
    }
    if (!rawTriggers.isEmpty()) {
        content += QStringLiteral("triggers:\n");
        for (const QVariant &tv : rawTriggers) {
            const QString t = tv.toString().trimmed();
            if (!t.isEmpty()) content += QStringLiteral("  - ") + t + QStringLiteral("\n");
        }
    }
    content += QStringLiteral("---\n\n");
    content += body.trimmed().isEmpty() ? (QStringLiteral("# ") + (displayName.isEmpty() ? slug : displayName) + QStringLiteral("\n\n") + description) : body;
    content += QStringLiteral("\n");

    const QString filePath = QDir(targetDir).filePath(QStringLiteral("SKILL.md"));
    QFile f(filePath);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入本地 SKILL.md"))}};
    }
    f.write(content.toUtf8());
    f.close();

    emit skillsChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("slug"), slug},
        {QStringLiteral("path"), QDir::toNativeSeparators(filePath)},
        {QStringLiteral("dir"), QDir::toNativeSeparators(managedRoot)}
    };
}

QVariantMap AppRegistry::uninstallLocalSkill(const QString &slugRaw, const QString &localPathHint)
{
    const QString slug = sanitizeLocalSkillSlug(slugRaw);
    if (slug.isEmpty()) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("removed"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("技能名称无效"))}};
    }

    QStringList managedRoots{
        QDir::cleanPath(skillsRootPath()),
        QDir::cleanPath(QDir(platformDataRootPath()).filePath(QStringLiteral("skills")))
    };
    QSettings settings;
    for (const QString &extra : settings.value(QStringLiteral("skills/extraDirs")).toStringList()) {
        const QString c = QDir::cleanPath(extra.trimmed());
        if (!c.isEmpty() && !managedRoots.contains(c)) managedRoots.append(c);
    }
    if (!QStandardPaths::isTestModeEnabled()) {
        const QString mipoHomeSkills = QDir::cleanPath(QDir(QDir::homePath()).filePath(QStringLiteral(".mipo/skills")));
        if (!managedRoots.contains(mipoHomeSkills)) managedRoots.append(mipoHomeSkills);
    }

    auto removeFromRoot = [&](const QString &rootPath) -> bool {
        const QString rootCanon = QFileInfo(rootPath).canonicalFilePath();
        if (rootCanon.isEmpty()) return false;
        const QString candidateDir = QDir(rootCanon).filePath(slug);
        const QFileInfo dirInfo(candidateDir);
        if (dirInfo.exists() && dirInfo.isDir() && !dirInfo.isSymLink()
            && dirInfo.canonicalFilePath().startsWith(rootCanon + QLatin1Char('/'))) {
            return QDir(candidateDir).removeRecursively();
        }
        const QString candidateMd = QDir(rootCanon).filePath(slug + QStringLiteral(".md"));
        const QFileInfo mdInfo(candidateMd);
        if (mdInfo.exists() && mdInfo.isFile() && !mdInfo.isSymLink()
            && mdInfo.canonicalFilePath().startsWith(rootCanon + QLatin1Char('/'))) {
            return QFile::remove(candidateMd);
        }
        return false;
    };

    bool removed = false;
    const QString hintClean = QDir::cleanPath(urlToLocalPath(localPathHint).trimmed());
    if (!hintClean.isEmpty()) {
        const QFileInfo hintInfo(hintClean);
        const QString hintCanon = hintInfo.canonicalFilePath();
        for (const QString &root : managedRoots) {
            const QString rootCanon = QFileInfo(root).canonicalFilePath();
            if (!rootCanon.isEmpty() && !hintCanon.isEmpty() && hintCanon.startsWith(rootCanon + QLatin1Char('/'))) {
                if (hintInfo.fileName().compare(QStringLiteral("SKILL.md"), Qt::CaseInsensitive) == 0) {
                    const QString parentDir = hintInfo.absolutePath();
                    if (QFileInfo(parentDir).canonicalFilePath().startsWith(rootCanon + QLatin1Char('/'))) {
                        removed = QDir(parentDir).removeRecursively();
                    }
                } else if (hintInfo.isFile()) {
                    removed = QFile::remove(hintCanon);
                }
                if (removed) break;
            }
        }
    }

    if (!removed) {
        for (const QString &root : managedRoots) {
            if (removeFromRoot(root)) {
                removed = true;
                break;
            }
        }
    }

    if (removed) emit skillsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("removed"), removed}};
}
