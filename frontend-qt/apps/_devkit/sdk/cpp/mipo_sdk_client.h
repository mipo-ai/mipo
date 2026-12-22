#pragma once

#include <QByteArray>
#include <QHash>
#include <QLocalSocket>
#include <QObject>
#include <QString>
#include <QVariantMap>

/// Official C++/Qt6 client for MIPO App Platform Specification v3 (MAPS v3)
/// JSON-RPC 2.0 over Unix Domain Socket (macOS/Linux) or Named Pipe (Windows).
class MipoSdkClient : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(QString appId READ appId CONSTANT)
    Q_PROPERTY(QString endpoint READ endpoint NOTIFY connectedChanged)
    Q_PROPERTY(QString appDataDir READ appDataDir CONSTANT)

public:
    explicit MipoSdkClient(const QString &appId = QString(),
                           const QString &token = QString(),
                           const QString &endpointOverride = QString(),
                           QObject *parent = nullptr);
    ~MipoSdkClient() override;

    static QString discoverEndpoint(const QString &dataRootOverride = QString());

    bool connected() const { return connected_; }
    QString appId() const { return appId_; }
    QString endpoint() const { return endpoint_; }
    QString appDataDir() const { return appDataDir_; }

    Q_INVOKABLE bool connectToHost(int timeoutMs = 1500);
    Q_INVOKABLE void disconnectFromHost();
    Q_INVOKABLE QVariantMap callSync(const QString &method,
                                     const QVariantMap &params = {},
                                     int timeoutMs = 5000);
    Q_INVOKABLE QString callAsync(const QString &method,
                                  const QVariantMap &params = {});

    // Ergonomic MAPS v3 namespace helpers
    Q_INVOKABLE QVariantMap authStatus();
    Q_INVOKABLE QVariantMap authPermissions();
    Q_INVOKABLE QVariantMap memoryCreate(const QVariantMap &params);
    Q_INVOKABLE QVariantMap memorySearch(const QString &query, int limit = 10);
    Q_INVOKABLE QVariantMap storageGet(const QString &key);
    Q_INVOKABLE QVariantMap storageSet(const QString &key, const QVariant &value);
    Q_INVOKABLE QVariantMap storageDelete(const QString &key);
    Q_INVOKABLE QVariantMap filesDataDir();
    Q_INVOKABLE QVariantMap filesRead(const QString &relativePath);
    Q_INVOKABLE QVariantMap filesWrite(const QString &relativePath, const QString &content);
    Q_INVOKABLE QVariantMap eventsSubscribe(const QString &topic);
    Q_INVOKABLE QVariantMap eventsPublish(const QString &topic, const QVariantMap &payload = {});
    Q_INVOKABLE QVariantMap notificationsSend(const QString &title,
                                              const QString &body = QString(),
                                              const QString &level = QStringLiteral("info"));
    Q_INVOKABLE QVariantMap secretsGet(const QString &key);
    Q_INVOKABLE QVariantMap secretsSet(const QString &key, const QString &value);

signals:
    void connectedChanged();
    void replyReceived(const QString &requestId, bool ok, const QVariantMap &result, const QVariantMap &error);
    void eventReceived(const QString &topic, const QString &source, const QVariantMap &payload);

private slots:
    void onReadyRead();
    void onDisconnected();

private:
    void processIncomingBuffer();
    void dispatchFrame(const QVariantMap &frame);

    QLocalSocket *socket_ = nullptr;
    QString appId_;
    QString token_;
    QString endpoint_;
    QString appDataDir_;
    bool connected_ = false;
    quint64 nextId_ = 1;
    QByteArray readBuffer_;
    QHash<quint64, QVariantMap> syncResponses_;
    QHash<quint64, QString> asyncIds_;
};
