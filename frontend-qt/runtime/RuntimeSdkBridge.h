#pragma once

#include "mipo_sdk_client.h"

#include <QHash>
#include <QObject>
#include <QString>
#include <QVariantMap>
#include "mipo_i18n.h"

/// Lightweight compatibility adapter inside `mipo-app-runtime` so sub-apps that
/// optionally reference `memoryBridge` communicate strictly through the MAPS v3
/// JSON-RPC 2.0 MipoSdkClient (never touching MIPO's SQLite DB or master keys).
class RuntimeSdkBridge final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool ready READ ready NOTIFY readyChanged)

public:
    explicit RuntimeSdkBridge(MipoSdkClient *sdk, QObject *parent = nullptr)
        : QObject(parent), sdk_(sdk)
    {
        if (sdk_) {
            connect(sdk_, &MipoSdkClient::connectedChanged, this, &RuntimeSdkBridge::readyChanged);
            connect(sdk_, &MipoSdkClient::replyReceived, this,
                    [this](const QString &reqId, bool ok, const QVariantMap &res, const QVariantMap &err) {
                const QString origMethod = pendingMethods_.take(reqId);
                const QString methodName = origMethod.isEmpty() ? QStringLiteral("sdk") : origMethod;
                if (ok) {
                    emit reply(reqId, methodName, res);
                } else {
                    emit failure(reqId,
                                 methodName,
                                 err.value(QStringLiteral("data")).toMap().value(QStringLiteral("errorCode"), QStringLiteral("SDK_ERROR")).toString(),
                                 err.value(QStringLiteral("message"), mipoTr(QStringLiteral("SDK 调用失败"))).toString());
                }
            });
            connect(sdk_, &MipoSdkClient::eventReceived, this,
                    [this](const QString &topic, const QString &, const QVariantMap &payload) {
                if (topic == QStringLiteral("remote.stream.event")) {
                    emit remoteStreamEvent(payload);
                }
            });
        }
    }

    bool ready() const { return sdk_ && sdk_->connected(); }

    Q_INVOKABLE QString call(const QString &method, const QVariantMap &params = {})
    {
        if (!sdk_ || !sdk_->connected()) return {};
        // Map host bridge calls cleanly to MAPS v3 SDK RPCs.
        QString mapped = method;
        if (method == QStringLiteral("remote.agent.devices")) mapped = QStringLiteral("mipo.remote.devices");
        else if (method == QStringLiteral("remote.agent.call")) mapped = QStringLiteral("mipo.remote.call");
        else if (method == QStringLiteral("remote.local.dispatch")) mapped = QStringLiteral("mipo.remote.local_dispatch");
        else if (method == QStringLiteral("remote.stream.connect")) mapped = QStringLiteral("mipo.remote.stream.connect");
        else if (method == QStringLiteral("remote.stream.send")) mapped = QStringLiteral("mipo.remote.stream.send");
        else if (method == QStringLiteral("remote.stream.disconnect")) mapped = QStringLiteral("mipo.remote.stream.disconnect");
        else if (method == QStringLiteral("mcp.activity.read")) mapped = QStringLiteral("mipo.mcp.list_tools");
        else if (!method.startsWith(QStringLiteral("mipo."))) return {};
        const QString reqId = sdk_->callAsync(mapped, params);
        if (!reqId.isEmpty()) {
            pendingMethods_.insert(reqId, method);
            emit requestStarted(reqId, method, params);
        }
        return reqId;
    }

signals:
    void readyChanged();
    void requestStarted(const QString &requestId, const QString &method, const QVariantMap &params);
    void reply(const QString &requestId, const QString &method, const QVariantMap &result);
    void failure(const QString &requestId, const QString &method, const QString &code, const QString &message);
    void remoteStreamEvent(const QVariantMap &payload);

private:
    MipoSdkClient *sdk_ = nullptr;
    QHash<QString, QString> pendingMethods_;
};
