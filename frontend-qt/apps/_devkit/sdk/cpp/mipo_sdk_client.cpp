#include "mipo_sdk_client.h"

#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>
#include <QTimer>

namespace {

QVariantMap makeSdkError(const QString &code, const QString &message)
{
    return {
        {QStringLiteral("ok"), false},
        {QStringLiteral("errorCode"), code},
        {QStringLiteral("message"), message},
    };
}

QString resolvePlatformDataRoot()
{
    const QString envRoot = qEnvironmentVariable("MIPO_DATA_ROOT").trimmed();
    if (!envRoot.isEmpty()) return envRoot;
    return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
}

} // namespace

QString MipoSdkClient::discoverEndpoint(const QString &dataRootOverride)
{
    const QString envEndpoint = qEnvironmentVariable("MIPO_SDK_ENDPOINT").trimmed();
    if (!envEndpoint.isEmpty()) return envEndpoint;

    const QString root = dataRootOverride.trimmed().isEmpty()
        ? resolvePlatformDataRoot()
        : dataRootOverride.trimmed();
    QFile file(QDir(root).filePath(QStringLiteral("platform/sdk-endpoint.json")));
    if (!file.open(QIODevice::ReadOnly)) return {};
    const QJsonObject doc = QJsonDocument::fromJson(file.readAll()).object();
    return doc.value(QStringLiteral("endpoint")).toString().trimmed();
}

MipoSdkClient::MipoSdkClient(const QString &appId,
                             const QString &token,
                             const QString &endpointOverride,
                             QObject *parent)
    : QObject(parent)
    , socket_(new QLocalSocket(this))
    , appId_(appId.trimmed().isEmpty() ? qEnvironmentVariable("MIPO_APP_ID").trimmed() : appId.trimmed())
    , token_(token.trimmed().isEmpty() ? qEnvironmentVariable("MIPO_SDK_TOKEN").trimmed() : token.trimmed())
    , endpoint_(endpointOverride.trimmed().isEmpty() ? discoverEndpoint() : endpointOverride.trimmed())
    , appDataDir_(qEnvironmentVariable("MIPO_APP_DATA_DIR").trimmed())
{
    connect(socket_, &QLocalSocket::readyRead, this, &MipoSdkClient::onReadyRead);
    connect(socket_, &QLocalSocket::disconnected, this, &MipoSdkClient::onDisconnected);
}

MipoSdkClient::~MipoSdkClient()
{
    disconnectFromHost();
}

bool MipoSdkClient::connectToHost(int timeoutMs)
{
    if (connected_ && socket_->state() == QLocalSocket::ConnectedState) {
        return true;
    }
    if (endpoint_.isEmpty()) {
        endpoint_ = discoverEndpoint();
    }
    if (endpoint_.isEmpty() || appId_.isEmpty() || token_.isEmpty()) {
        return false;
    }
    socket_->abort();
    readBuffer_.clear();
    syncResponses_.clear();
    socket_->connectToServer(endpoint_, QIODevice::ReadWrite);
    if (!socket_->waitForConnected(qMax(100, timeoutMs))) {
        return false;
    }
    connected_ = true;
    const QVariantMap hs = callSync(
        QStringLiteral("mipo.auth.handshake"),
        {{QStringLiteral("app_id"), appId_}, {QStringLiteral("token"), token_}},
        qMax(500, timeoutMs));
    if (!hs.value(QStringLiteral("ok")).toBool()) {
        disconnectFromHost();
        return false;
    }
    emit connectedChanged();
    return true;
}

void MipoSdkClient::disconnectFromHost()
{
    const bool wasConnected = connected_;
    connected_ = false;
    if (socket_ && socket_->state() != QLocalSocket::UnconnectedState) {
        socket_->disconnectFromServer();
        socket_->abort();
    }
    if (wasConnected) {
        emit connectedChanged();
    }
}

QVariantMap MipoSdkClient::callSync(const QString &method,
                                    const QVariantMap &params,
                                    int timeoutMs)
{
    if (!connected_ || socket_->state() != QLocalSocket::ConnectedState) {
        if (method != QStringLiteral("mipo.auth.handshake") && !connectToHost(qMin(timeoutMs, 1000))) {
            return makeSdkError(QStringLiteral("MIPO_OFFLINE"),
                                QStringLiteral("MIPO Security Host 未运行，当前以独立离线模式运行"));
        }
    }
    const quint64 id = nextId_++;
    QJsonObject req;
    req.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    req.insert(QStringLiteral("id"), static_cast<qint64>(id));
    req.insert(QStringLiteral("method"), method);
    req.insert(QStringLiteral("params"), QJsonObject::fromVariantMap(params));

    QByteArray line = QJsonDocument(req).toJson(QJsonDocument::Compact);
    line.append('\n');
    if (socket_->write(line) != line.size() || !socket_->waitForBytesWritten(qMax(250, timeoutMs))) {
        disconnectFromHost();
        return makeSdkError(QStringLiteral("TRANSPORT_ERROR"), QStringLiteral("发送 SDK IPC 请求失败"));
    }

    QElapsedTimer timer;
    timer.start();
    while (!syncResponses_.contains(id) && timer.elapsed() < qMax(250, timeoutMs)) {
        const int remaining = qMax(10, timeoutMs - static_cast<int>(timer.elapsed()));
        if (socket_->bytesAvailable() == 0 && !socket_->waitForReadyRead(qMin(remaining, 100))) {
            if (socket_->state() != QLocalSocket::ConnectedState) break;
        }
        processIncomingBuffer();
    }

    if (!syncResponses_.contains(id)) {
        return makeSdkError(QStringLiteral("TIMEOUT"), QStringLiteral("SDK IPC 请求超时"));
    }
    const QVariantMap frame = syncResponses_.take(id);
    if (frame.contains(QStringLiteral("error")) && !frame.value(QStringLiteral("error")).isNull()) {
        const QVariantMap err = frame.value(QStringLiteral("error")).toMap();
        const QVariantMap data = err.value(QStringLiteral("data")).toMap();
        QVariantMap out = makeSdkError(
            data.value(QStringLiteral("errorCode"), QStringLiteral("RPC_ERROR")).toString(),
            err.value(QStringLiteral("message"), QStringLiteral("SDK RPC 调用失败")).toString());
        out.insert(QStringLiteral("rpcCode"), err.value(QStringLiteral("code")));
        out.insert(QStringLiteral("data"), data);
        return out;
    }
    QVariantMap out = frame.value(QStringLiteral("result")).toMap();
    if (!out.contains(QStringLiteral("ok"))) {
        out.insert(QStringLiteral("ok"), true);
    }
    return out;
}

QString MipoSdkClient::callAsync(const QString &method, const QVariantMap &params)
{
    if (!connected_ || socket_->state() != QLocalSocket::ConnectedState) {
        if (!connectToHost(600)) return {};
    }
    const quint64 id = nextId_++;
    const QString reqId = QString::number(id);
    asyncIds_.insert(id, reqId);
    QJsonObject req;
    req.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    req.insert(QStringLiteral("id"), static_cast<qint64>(id));
    req.insert(QStringLiteral("method"), method);
    req.insert(QStringLiteral("params"), QJsonObject::fromVariantMap(params));
    QByteArray line = QJsonDocument(req).toJson(QJsonDocument::Compact);
    line.append('\n');
    socket_->write(line);
    socket_->flush();
    return reqId;
}

void MipoSdkClient::onReadyRead()
{
    processIncomingBuffer();
}

void MipoSdkClient::onDisconnected()
{
    if (connected_) {
        connected_ = false;
        emit connectedChanged();
    }
}

void MipoSdkClient::processIncomingBuffer()
{
    if (!socket_) return;
    readBuffer_.append(socket_->readAll());
    while (true) {
        const qsizetype nl = readBuffer_.indexOf('\n');
        if (nl < 0) break;
        const QByteArray rawLine = readBuffer_.left(nl).trimmed();
        readBuffer_.remove(0, nl + 1);
        if (rawLine.isEmpty()) continue;
        const QJsonDocument doc = QJsonDocument::fromJson(rawLine);
        if (!doc.isObject()) continue;
        dispatchFrame(doc.object().toVariantMap());
    }
}

void MipoSdkClient::dispatchFrame(const QVariantMap &frame)
{
    if (frame.value(QStringLiteral("method")).toString() == QStringLiteral("mipo.event")
        && !frame.contains(QStringLiteral("id"))) {
        const QVariantMap params = frame.value(QStringLiteral("params")).toMap();
        emit eventReceived(params.value(QStringLiteral("topic")).toString(),
                           params.value(QStringLiteral("source")).toString(),
                           params.value(QStringLiteral("payload")).toMap());
        return;
    }
    bool okId = false;
    const quint64 id = frame.value(QStringLiteral("id")).toULongLong(&okId);
    if (!okId) return;
    if (asyncIds_.contains(id)) {
        const QString reqId = asyncIds_.take(id);
        const bool hasErr = frame.contains(QStringLiteral("error")) && !frame.value(QStringLiteral("error")).isNull();
        emit replyReceived(reqId,
                           !hasErr,
                           hasErr ? QVariantMap{} : frame.value(QStringLiteral("result")).toMap(),
                           hasErr ? frame.value(QStringLiteral("error")).toMap() : QVariantMap{});
        return;
    }
    syncResponses_.insert(id, frame);
}

QVariantMap MipoSdkClient::authStatus() { return callSync(QStringLiteral("mipo.auth.status")); }
QVariantMap MipoSdkClient::authPermissions() { return callSync(QStringLiteral("mipo.auth.permissions")); }
QVariantMap MipoSdkClient::memoryCreate(const QVariantMap &params) { return callSync(QStringLiteral("mipo.memory.create"), params); }
QVariantMap MipoSdkClient::memorySearch(const QString &query, int limit)
{
    return callSync(QStringLiteral("mipo.memory.search"),
                    {{QStringLiteral("query"), query}, {QStringLiteral("limit"), limit}});
}
QVariantMap MipoSdkClient::storageGet(const QString &key) { return callSync(QStringLiteral("mipo.storage.get"), {{QStringLiteral("key"), key}}); }
QVariantMap MipoSdkClient::storageSet(const QString &key, const QVariant &value)
{
    return callSync(QStringLiteral("mipo.storage.set"), {{QStringLiteral("key"), key}, {QStringLiteral("value"), value}});
}
QVariantMap MipoSdkClient::storageDelete(const QString &key) { return callSync(QStringLiteral("mipo.storage.delete"), {{QStringLiteral("key"), key}}); }
QVariantMap MipoSdkClient::filesDataDir() { return callSync(QStringLiteral("mipo.files.data_dir")); }
QVariantMap MipoSdkClient::filesRead(const QString &relativePath)
{
    return callSync(QStringLiteral("mipo.files.read"), {{QStringLiteral("path"), relativePath}});
}
QVariantMap MipoSdkClient::filesWrite(const QString &relativePath, const QString &content)
{
    return callSync(QStringLiteral("mipo.files.write"), {{QStringLiteral("path"), relativePath}, {QStringLiteral("content"), content}});
}
QVariantMap MipoSdkClient::eventsSubscribe(const QString &topic)
{
    return callSync(QStringLiteral("mipo.events.subscribe"), {{QStringLiteral("topic"), topic}});
}
QVariantMap MipoSdkClient::eventsPublish(const QString &topic, const QVariantMap &payload)
{
    return callSync(QStringLiteral("mipo.events.publish"), {{QStringLiteral("topic"), topic}, {QStringLiteral("payload"), payload}});
}
QVariantMap MipoSdkClient::notificationsSend(const QString &title, const QString &body, const QString &level)
{
    return callSync(QStringLiteral("mipo.notifications.send"),
                    {{QStringLiteral("title"), title}, {QStringLiteral("body"), body}, {QStringLiteral("level"), level}});
}
QVariantMap MipoSdkClient::secretsGet(const QString &key) { return callSync(QStringLiteral("mipo.secrets.get"), {{QStringLiteral("key"), key}}); }
QVariantMap MipoSdkClient::secretsSet(const QString &key, const QString &value)
{
    return callSync(QStringLiteral("mipo.secrets.set"), {{QStringLiteral("key"), key}, {QStringLiteral("value"), value}});
}
