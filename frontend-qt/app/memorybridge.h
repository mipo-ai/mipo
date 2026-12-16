#pragma once

#include <QProcess>
#include <QVariantMap>

class QIODevice;
class QLocalSocket;
class QTcpSocket;

class MemoryBridge final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool ready READ ready NOTIFY readyChanged)
    Q_PROPERTY(bool appsMcpConnected READ appsMcpConnected NOTIFY appsMcpConnectedChanged)
    Q_PROPERTY(bool daemonMode READ daemonMode NOTIFY daemonModeChanged)

public:
    explicit MemoryBridge(QObject *parent = nullptr);
    ~MemoryBridge() override;

    bool ready() const { return m_ready; }
    bool appsMcpConnected() const { return m_appsMcpConnected; }
    bool daemonMode() const { return m_daemonMode; }
    Q_INVOKABLE QString call(const QString &method, const QVariantMap &params = {});
    Q_INVOKABLE void stop();
    Q_INVOKABLE void restart();
    Q_INVOKABLE void restartDaemon();
    Q_INVOKABLE void stopDaemon();
    Q_INVOKABLE QString resolvedHostPath() const { return locateHostBinary(); }
    static QString locateHostBinary();

signals:
    void readyChanged();
    void appsMcpConnectedChanged();
    void daemonModeChanged();
    void requestStarted(const QString &requestId, const QString &method, const QVariantMap &params);
    void reply(const QString &requestId, const QString &method, const QVariant &result);
    void failure(const QString &requestId, const QString &method, const QString &code, const QString &message);
    void hostError(const QString &message);
    void deviceCall(const QString &relayRequestId, const QVariantMap &message);
    void syncCompleted(const QVariantMap &payload);
    void syncDetected(const QVariantMap &payload);
    void remoteStreamEvent(const QVariantMap &payload);
    void localMcpMutated(const QVariantMap &payload);

private slots:
    void readOutput();
    void readErrorOutput();
    void processError(QProcess::ProcessError error);
    void processFinished(int exitCode, QProcess::ExitStatus exitStatus);
    void daemonDisconnected();

private:
    void startHost();
    bool tryAttachOrSpawnDaemon(bool devHostOverride);
    bool connectDaemonSocket(const QString &transport, const QString &endpoint);
    void closeDaemonChannel();
    bool sendDaemonUpgradeShutdown(const QString &transport, const QString &endpoint);
    bool launchDetachedDaemon(const QString &path);
    bool performIpcHandshake(bool devHostOverride, QIODevice *channel, bool isDaemonChannel, bool *authFailedOut = nullptr);
    void processIncomingBytes(const QByteArray &chunk);
    void failPendingRequests(const QString &code, const QString &message);
    void scheduleRestart();
    QString hostPath() const;
    static QString browserDataHome();
    static QString runtimeDir();

    QProcess m_host;
    QLocalSocket *m_localSocket = nullptr;
    QTcpSocket *m_tcpSocket = nullptr;
    QIODevice *m_daemonChannel = nullptr;
    QByteArray m_buffer;
    QHash<QString, QString> m_methods;
    quint64 m_nextId = 1;
    bool m_ready = false;
    bool m_appsMcpConnected = false;
    bool m_daemonMode = false;
    bool m_stopping = false;
    bool m_inHandshake = false;
    bool m_restartScheduled = false;
    int m_restartAttempts = 0;
};
