#pragma once

#include <QElapsedTimer>
#include <QHash>
#include <QObject>
#include <QPointer>
#include <QRect>
#include <QVariantList>
#include <QVariantMap>

class QQuickWindow;
class QWindow;

class WindowController final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool maximized READ maximized NOTIFY maximizedChanged)
    Q_PROPERTY(bool fullScreen READ fullScreen NOTIFY fullScreenChanged)
    Q_PROPERTY(bool nativeWindowBorder READ nativeWindowBorder NOTIFY nativeWindowBorderChanged)
    Q_PROPERTY(QString closeAction READ closeAction WRITE setCloseAction NOTIFY closeActionChanged)
    Q_PROPERTY(QString externalAppCloseAction READ externalAppCloseAction WRITE setExternalAppCloseAction NOTIFY externalAppCloseActionChanged)
    Q_PROPERTY(QString webClipboardPermission READ webClipboardPermission WRITE setWebClipboardPermission NOTIFY webClipboardPermissionChanged)
    Q_PROPERTY(bool autoStartEnabled READ autoStartEnabled NOTIFY autoStartEnabledChanged)
    Q_PROPERTY(bool daemonAutoStartEnabled READ daemonAutoStartEnabled NOTIFY daemonAutoStartEnabledChanged)
    Q_PROPERTY(bool keepDaemonOnExit READ keepDaemonOnExit WRITE setKeepDaemonOnExit NOTIFY keepDaemonOnExitChanged)
    Q_PROPERTY(bool autoWakeUiForMcp READ autoWakeUiForMcp WRITE setAutoWakeUiForMcp NOTIFY autoWakeUiForMcpChanged)
    Q_PROPERTY(bool autoRefreshEnabled READ autoRefreshEnabled WRITE setAutoRefreshEnabled NOTIFY autoRefreshEnabledChanged)
    Q_PROPERTY(bool minimizeToTrayOnMac READ minimizeToTrayOnMac WRITE setMinimizeToTrayOnMac NOTIFY minimizeToTrayOnMacChanged)
    Q_PROPERTY(bool minimizeToTrayOnMinimize READ minimizeToTrayOnMinimize WRITE setMinimizeToTrayOnMinimize NOTIFY minimizeToTrayOnMinimizeChanged)
    Q_PROPERTY(QString initialLaunchMode READ initialLaunchMode NOTIFY initialLaunchModeChanged)
    Q_PROPERTY(bool beginnerGuideCompleted READ beginnerGuideCompleted WRITE setBeginnerGuideCompleted NOTIFY beginnerGuideCompletedChanged)

public:
    explicit WindowController(QObject *parent = nullptr);
    ~WindowController() override;

    bool maximized() const { return m_maximized; }
    bool fullScreen() const { return m_fullScreen; }
    bool nativeWindowBorder() const { return m_nativeWindowBorder; }
    QString closeAction() const { return m_closeAction; }
    QString externalAppCloseAction() const { return m_externalAppCloseAction; }
    QString webClipboardPermission() const { return m_webClipboardPermission; }
    bool autoStartEnabled() const { return m_autoStartEnabled; }
    bool daemonAutoStartEnabled() const { return m_daemonAutoStartEnabled; }
    bool keepDaemonOnExit() const { return m_keepDaemonOnExit; }
    bool autoWakeUiForMcp() const { return m_autoWakeUiForMcp; }
    bool autoRefreshEnabled() const { return m_autoRefreshEnabled; }
    bool minimizeToTrayOnMac() const { return m_minimizeToTrayOnMac; }
    bool minimizeToTrayOnMinimize() const { return m_minimizeToTrayOnMinimize; }
    QString initialLaunchMode() const { return m_initialLaunchMode; }
    bool beginnerGuideCompleted() const { return m_beginnerGuideCompleted; }

    void attach(QQuickWindow *window);
    void setInitialLaunchMode(const QString &mode);
    bool shouldSuppressInitialActivation() const;
    void setFullScreen(bool value);
    void setDarkTheme(bool dark);
    void setInstanceKey(const QString &key);
    void updateWindowMask(QQuickWindow *window);
    void requestActivation(bool focusMemoryHome);
    void notifyNativeClickOutsidePopups();
    void notifyMacTrayOpenRequested();
    void notifyMacTrayQuitRequested();
    void notifyMacTrayMenuOpening();
    void notifyMacTrayActionTriggered(const QString &action, const QVariantMap &payload);

    Q_INVOKABLE void bringToFront(QWindow *window);
    Q_INVOKABLE void focusNativeWindow(QWindow *window);
    Q_INVOKABLE void styleAuxiliaryWindow(QWindow *window, bool dark);
    Q_INVOKABLE void applyAppWindowIdentity(QWindow *window,
                                            const QString &appId,
                                            const QString &displayTitle,
                                            const QString &iconFilePath,
                                            const QString &relaunchCommand);
    Q_INVOKABLE void clearAppWindowIdentity(QWindow *window);
    Q_INVOKABLE void bringAllWindowsToFront();
    Q_INVOKABLE void rememberInitialGeometry(QWindow *window);
    Q_INVOKABLE void minimizeWindow(QWindow *window);
    Q_INVOKABLE void minimizeWindowToTaskbar(QWindow *window);
    Q_INVOKABLE void setMinimizeToTrayOnMac(bool enabled);
    Q_INVOKABLE void setMinimizeToTrayOnMinimize(bool enabled);
    Q_INVOKABLE void setDockIconVisible(bool visible);
    Q_INVOKABLE void setMacTrayIcon(bool visible,
                                    const QString &tooltip,
                                    const QString &openLabel,
                                    const QString &quitLabel,
                                    const QString &iconPath = QString());
    Q_INVOKABLE void setMacTrayMenuItems(const QVariantList &items);
    Q_INVOKABLE void toggleMaximize(QWindow *window);
    Q_INVOKABLE void toggleFullScreen(QWindow *window);
    Q_INVOKABLE void setCloseAction(const QString &action);
    Q_INVOKABLE QString refreshCloseAction();
    Q_INVOKABLE void setExternalAppCloseAction(const QString &action);
    Q_INVOKABLE QString refreshExternalAppCloseAction();
    Q_INVOKABLE void setWebClipboardPermission(const QString &policy);
    Q_INVOKABLE QVariantMap setAutoStartEnabled(bool enabled);
    Q_INVOKABLE QVariantMap setDaemonAutoStartEnabled(bool enabled);
    Q_INVOKABLE void setKeepDaemonOnExit(bool enabled);
    Q_INVOKABLE void setAutoWakeUiForMcp(bool enabled);
    Q_INVOKABLE void setAutoRefreshEnabled(bool enabled);
    Q_INVOKABLE void setBeginnerGuideCompleted(bool completed);
    Q_INVOKABLE bool featureAnnouncementSeen(const QString &accountKey, const QString &featureKey) const;
    Q_INVOKABLE void setFeatureAnnouncementSeen(const QString &accountKey, const QString &featureKey, bool seen);
    Q_INVOKABLE QVariantMap restoreForDrag(QWindow *window, qreal globalX, qreal globalY, qreal ratioX);
    Q_INVOKABLE qint64 userIdleMs() const;
    Q_INVOKABLE void noteUserActivity();
    Q_INVOKABLE bool isWindowMinimized(QWindow *window) const;
    Q_INVOKABLE void startWindowMinimized(QWindow *window);

    bool eventFilter(QObject *watched, QEvent *event) override;

signals:
    void maximizedChanged();
    void fullScreenChanged();
    void nativeWindowBorderChanged();
    void closeActionChanged();
    void externalAppCloseActionChanged();
    void webClipboardPermissionChanged();
    void autoStartEnabledChanged();
    void daemonAutoStartEnabledChanged();
    void keepDaemonOnExitChanged();
    void autoWakeUiForMcpChanged();
    void autoRefreshEnabledChanged();
    void minimizeToTrayOnMacChanged();
    void minimizeToTrayOnMinimizeChanged();
    void initialLaunchModeChanged();
    void beginnerGuideCompletedChanged();
    void minimizeToTrayRequested();
    void macTrayOpenRequested();
    void macTrayQuitRequested();
    void macTrayMenuOpening();
    void macTrayActionTriggered(const QString &action, const QVariantMap &payload);
    void activationRequested(bool focusMemoryHome);
    void nativeClickOutsidePopups();

private:
    void setMaximized(bool value);
    void centerOnScreen(QQuickWindow *window);
    void syncNativeFrame();
    void trackWindowCleanup(QWindow *window);
    bool isEffectivelyMaximized(QWindow *window, const QRect &available) const;
    QRect resolveRestoreGeometry(QWindow *window, const QRect &available) const;

    QPointer<QQuickWindow> m_window;
    QRect m_initialGeometry;
    QRect m_normalGeometry;
    QHash<QWindow *, QRect> m_initialGeometries;
    QHash<QWindow *, QRect> m_normalGeometries;
    QHash<QWindow *, bool> m_windowMaximized;
    QString m_instanceKey;
    QString m_closeAction = QStringLiteral("ask");
    QString m_externalAppCloseAction = QStringLiteral("ask");
    QString m_webClipboardPermission = QStringLiteral("allow");
    bool m_maximized = false;
    bool m_fullScreen = false;
    bool m_darkTheme = true;
    bool m_nativeWindowBorder = false;
    bool m_initialCentered = false;
    bool m_autoStartEnabled = false;
    bool m_daemonAutoStartEnabled = false;
    bool m_keepDaemonOnExit = false;
    bool m_autoWakeUiForMcp = false;
    bool m_autoRefreshEnabled = false;
    bool m_minimizeToTrayOnMac = false;
    bool m_minimizeToTrayOnMinimize = false;
    bool m_beginnerGuideCompleted = false;
    QString m_initialLaunchMode = QStringLiteral("normal");
    QElapsedTimer m_lastUserActivityTimer;
    QElapsedTimer m_launchSuppressionTimer;
    bool m_eventFilterInstalled = false;
};
