#pragma once

#include <QObject>
#include <QString>
#include <QVariantMap>

class BrowserHelper final : public QObject {
    Q_OBJECT

public:
    explicit BrowserHelper(QObject *parent = nullptr);
    ~BrowserHelper() override;

    Q_INVOKABLE void captureViewport(QObject *windowObject,
                                     const QString &requestId,
                                     qreal x,
                                     qreal y,
                                     qreal width,
                                     qreal height);
    Q_INVOKABLE bool openDevTools(QObject *windowObject = nullptr);
    Q_INVOKABLE bool setPageZoom(QObject *windowObject, qreal zoomFactor);
    Q_INVOKABLE void prepareNextWebViewPartition(const QString &partitionId);
    Q_INVOKABLE void setWindowWebViewsSuppressed(QObject *windowObject, bool suppressed);
    Q_INVOKABLE QVariantMap dispatchNativeHumanInput(QObject *windowObject,
                                                     const QString &kind,
                                                     qreal vx,
                                                     qreal vy,
                                                     const QVariantMap &opts = QVariantMap());
    Q_INVOKABLE QVariantMap readApprovedMediaChunk(const QString &filePath,
                                                   qint64 offset,
                                                   qint64 maxBytes);

signals:
    void screenshotCaptured(const QString &requestId,
                            bool ok,
                            const QString &base64Png,
                            const QString &error);
    void devToolsShortcutRequested(bool nativeOpened);
    void contextActionRequested(const QString &action, const QString &payload);

private:
    void *m_platformMonitor = nullptr;
};
