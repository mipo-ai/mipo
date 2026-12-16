#pragma once

#include <QObject>
#include <QString>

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
