#pragma once

#include <QHash>
#include <QObject>
#include <QSet>
#include <QVariantMap>

class AppRegistry;
class QProcess;
class QTimer;

class SidecarManager final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool inSyncCall READ inSyncCall NOTIFY inSyncCallChanged)

public:
    explicit SidecarManager(AppRegistry *registry, QObject *parent = nullptr);
    ~SidecarManager() override;

    bool inSyncCall() const { return syncCallDepth_ > 0; }

    Q_INVOKABLE bool hasSidecar(const QString &appId) const;
    Q_INVOKABLE bool isRunning(const QString &appId) const;
    Q_INVOKABLE bool ensureStarted(const QString &appId);
    Q_INVOKABLE QVariantMap call(const QString &appId,
                                 const QString &method,
                                 const QVariantMap &params = {},
                                 int timeoutMs = 15000);
    Q_INVOKABLE QString callAsync(const QString &appId,
                                  const QString &method,
                                  const QVariantMap &params = {});
    Q_INVOKABLE void stop(const QString &appId);
    Q_INVOKABLE void stopAll();

signals:
    void reply(const QString &requestId,
               const QString &appId,
               const QString &method,
               bool ok,
               const QVariant &result,
               const QString &errorCode,
               const QString &errorMessage);
    void eventReceived(const QString &appId,
                       const QString &event,
                       const QVariantMap &payload);
    void sidecarStateChanged(const QString &appId, bool running);
    void inSyncCallChanged();

private:
    struct PendingRequest {
        QString appId;
        QString method;
    };

    struct SidecarProcess {
        QProcess *process = nullptr;
        QByteArray stdoutBuffer;
        QString restartPolicy = QStringLiteral("on-failure");
        bool stopping = false;
        bool onDemandMcpOnly = false;
        qint64 lastActivityMs = 0;
    };

    void handleStdout(const QString &appId);
    void handleFinished(const QString &appId, QProcess *proc, int exitCode);
    void failAllPendingForApp(const QString &appId, const QString &code, const QString &message);
    void reapIdleOnDemandSidecars();

    AppRegistry *registry_ = nullptr;
    QHash<QString, SidecarProcess> processes_;
    QHash<QString, PendingRequest> pending_;
    QTimer *idleReaperTimer_ = nullptr;
    quint64 nextRequestId_ = 1;
    int syncCallDepth_ = 0;
};
