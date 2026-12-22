#include "windowcontroller.h"
#include "windowcontroller_platform.h"
#include "autostart.h"

#include <QCoreApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QPainterPath>
#include <QQuickWindow>
#include <QRegion>
#include <QScreen>
#include <QSettings>
#include <QTimer>
#include <QWindow>

#include <algorithm>

namespace {

QString normalizeCloseAction(const QString &raw)
{
    const QString cleaned = raw.trimmed().toLower();
    if (cleaned == QStringLiteral("tray") || cleaned == QStringLiteral("quit")) {
        return cleaned;
    }
    return QStringLiteral("ask");
}

QString normalizeExternalAppCloseAction(const QString &raw)
{
    const QString cleaned = raw.trimmed().toLower();
    if (cleaned == QStringLiteral("minimize") || cleaned == QStringLiteral("tray")) {
        return QStringLiteral("minimize");
    }
    if (cleaned == QStringLiteral("quit")) {
        return QStringLiteral("quit");
    }
    return QStringLiteral("ask");
}

QString normalizeWebClipboardPermission(const QString &raw)
{
    const QString cleaned = raw.trimmed().toLower();
    if (cleaned == QStringLiteral("ask") || cleaned == QStringLiteral("deny")) {
        return cleaned;
    }
    return QStringLiteral("allow");
}

}

WindowController::WindowController(QObject *parent)
    : QObject(parent)
    , m_closeAction(normalizeCloseAction(QSettings().value(QStringLiteral("window/closeAction"), QStringLiteral("ask")).toString()))
    , m_externalAppCloseAction(normalizeExternalAppCloseAction(
          QSettings().value(QStringLiteral("window/externalAppCloseAction"), QStringLiteral("ask")).toString()))
    , m_webClipboardPermission(normalizeWebClipboardPermission(
          QSettings().value(QStringLiteral("general/webClipboardPermission"), QStringLiteral("allow")).toString()))
    , m_autoStartEnabled(AutoStart::isEnabled())
    , m_daemonAutoStartEnabled(AutoStart::isDaemonEnabled())
    , m_keepDaemonOnExit(QSettings().value(QStringLiteral("daemon/keepOnExit"), false).toBool())
    , m_autoWakeUiForMcp(QSettings().value(QStringLiteral("daemon/autoWakeUiForMcp"), false).toBool())
    , m_autoRefreshEnabled(QSettings().value(QStringLiteral("general/autoRefreshEnabled"), false).toBool())
    , m_beginnerGuideCompleted(QSettings().value(QStringLiteral("onboarding/beginnerGuideCompleted"), false).toBool())
{
    m_lastUserActivityTimer.start();
    if (auto *app = QCoreApplication::instance()) {
        app->installEventFilter(this);
        m_eventFilterInstalled = true;
    }
}

WindowController::~WindowController()
{
    if (m_eventFilterInstalled) {
        if (auto *app = QCoreApplication::instance()) {
            app->removeEventFilter(this);
        }
        m_eventFilterInstalled = false;
    }
    configureMacStatusTray(this, false, QString(), QString(), QString());
}

void WindowController::setInitialLaunchMode(const QString &mode)
{
    const QString lowered = mode.trimmed().toLower();
    const QString normalized = (lowered == QLatin1String("minimized") || lowered == QLatin1String("tray"))
        ? lowered
        : QStringLiteral("normal");
    if (normalized != QLatin1String("normal")) {
        m_launchSuppressionTimer.start();
    } else {
        m_launchSuppressionTimer.invalidate();
    }
    if (m_initialLaunchMode == normalized) return;
    m_initialLaunchMode = normalized;
    emit initialLaunchModeChanged();
}

bool WindowController::shouldSuppressInitialActivation() const
{
    return m_initialLaunchMode != QLatin1String("normal")
        && m_launchSuppressionTimer.isValid()
        && m_launchSuppressionTimer.elapsed() < 1500;
}

void WindowController::noteUserActivity()
{
    m_lastUserActivityTimer.restart();
}

qint64 WindowController::userIdleMs() const
{
    const qint64 appIdle = m_lastUserActivityTimer.isValid() ? m_lastUserActivityTimer.elapsed() : 0;
    const bool appActive = (QGuiApplication::applicationState() == Qt::ApplicationActive);
    if (appActive) {
        const qint64 sysIdle = platformSystemIdleMs();
        if (sysIdle >= 0) {
            return std::min(appIdle, sysIdle);
        }
    }
    return appIdle;
}

bool WindowController::isWindowMinimized(QWindow *window) const
{
    if (!window) return false;
    return window->visibility() == QWindow::Minimized || isMacNativeMinimized(window);
}

void WindowController::startWindowMinimized(QWindow *window)
{
    if (!window) return;
    if (!m_initialCentered && !m_maximized && !m_fullScreen) {
        if (auto *quick = qobject_cast<QQuickWindow *>(window)) {
            centerOnScreen(quick);
            m_initialCentered = true;
        }
    }
    if (!m_instanceKey.isEmpty()) {
        tagNativeWindowInstance(window, m_instanceKey);
    }
    startPlatformWindowMinimized(window);
}

bool WindowController::eventFilter(QObject *watched, QEvent *event)
{
    if (event) {
        switch (event->type()) {
        case QEvent::MouseButtonPress:
        case QEvent::MouseButtonRelease:
        case QEvent::MouseButtonDblClick:
        case QEvent::MouseMove:
        case QEvent::Wheel:
        case QEvent::KeyPress:
        case QEvent::KeyRelease:
        case QEvent::TouchBegin:
        case QEvent::TouchUpdate:
        case QEvent::TabletPress:
        case QEvent::TabletMove:
        case QEvent::InputMethod:
        case QEvent::ApplicationActivate:
            m_lastUserActivityTimer.restart();
            break;
        default:
            break;
        }
    }
    return QObject::eventFilter(watched, event);
}

QVariantMap WindowController::setAutoStartEnabled(bool enabled)
{
    const QVariantMap res = AutoStart::setEnabled(enabled);
    const bool actual = res.value(QStringLiteral("enabled"), m_autoStartEnabled).toBool();
    if (m_autoStartEnabled != actual) {
        m_autoStartEnabled = actual;
        emit autoStartEnabledChanged();
    }
    return res;
}

QVariantMap WindowController::setDaemonAutoStartEnabled(bool enabled)
{
    const QVariantMap res = AutoStart::setDaemonEnabled(enabled);
    const bool actual = res.value(QStringLiteral("enabled"), m_daemonAutoStartEnabled).toBool();
    if (m_daemonAutoStartEnabled != actual) {
        m_daemonAutoStartEnabled = actual;
        emit daemonAutoStartEnabledChanged();
    }
    return res;
}

void WindowController::setKeepDaemonOnExit(bool enabled)
{
    QSettings settings;
    settings.setValue(QStringLiteral("daemon/keepOnExit"), enabled);
    settings.sync();
    if (m_keepDaemonOnExit == enabled) return;
    m_keepDaemonOnExit = enabled;
    emit keepDaemonOnExitChanged();
}

void WindowController::setAutoWakeUiForMcp(bool enabled)
{
    QSettings settings;
    settings.setValue(QStringLiteral("daemon/autoWakeUiForMcp"), enabled);
    settings.sync();
    if (m_autoWakeUiForMcp == enabled) return;
    m_autoWakeUiForMcp = enabled;
    emit autoWakeUiForMcpChanged();
}

void WindowController::setAutoRefreshEnabled(bool enabled)
{
    QSettings settings;
    settings.setValue(QStringLiteral("general/autoRefreshEnabled"), enabled);
    settings.sync();
    if (m_autoRefreshEnabled == enabled) return;
    m_autoRefreshEnabled = enabled;
    emit autoRefreshEnabledChanged();
}

void WindowController::setBeginnerGuideCompleted(bool completed)
{
    QSettings settings;
    settings.setValue(QStringLiteral("onboarding/beginnerGuideCompleted"), completed);
    settings.sync();
    if (m_beginnerGuideCompleted == completed) return;
    m_beginnerGuideCompleted = completed;
    emit beginnerGuideCompletedChanged();
}

void WindowController::setCloseAction(const QString &action)
{
    const QString normalized = normalizeCloseAction(action);
    QSettings settings;
    settings.setValue(QStringLiteral("window/closeAction"), normalized);
    settings.sync();
    if (m_closeAction == normalized) return;
    m_closeAction = normalized;
    emit closeActionChanged();
}

QString WindowController::refreshCloseAction()
{
    QSettings settings;
    settings.sync();
    const QString normalized = normalizeCloseAction(
        settings.value(QStringLiteral("window/closeAction"), QStringLiteral("ask")).toString());
    if (m_closeAction != normalized) {
        m_closeAction = normalized;
        emit closeActionChanged();
    }
    return m_closeAction;
}

void WindowController::setExternalAppCloseAction(const QString &action)
{
    const QString normalized = normalizeExternalAppCloseAction(action);
    QSettings settings;
    settings.setValue(QStringLiteral("window/externalAppCloseAction"), normalized);
    settings.sync();
    if (m_externalAppCloseAction == normalized) return;
    m_externalAppCloseAction = normalized;
    emit externalAppCloseActionChanged();
}

QString WindowController::refreshExternalAppCloseAction()
{
    QSettings settings;
    settings.sync();
    const QString normalized = normalizeExternalAppCloseAction(
        settings.value(QStringLiteral("window/externalAppCloseAction"), QStringLiteral("ask")).toString());
    if (m_externalAppCloseAction != normalized) {
        m_externalAppCloseAction = normalized;
        emit externalAppCloseActionChanged();
    }
    return m_externalAppCloseAction;
}

void WindowController::setWebClipboardPermission(const QString &policy)
{
    const QString normalized = normalizeWebClipboardPermission(policy);
    QSettings settings;
    settings.setValue(QStringLiteral("general/webClipboardPermission"), normalized);
    settings.sync();
    if (m_webClipboardPermission == normalized) return;
    m_webClipboardPermission = normalized;
    emit webClipboardPermissionChanged();
}

bool WindowController::featureAnnouncementSeen(const QString &accountKey, const QString &featureKey) const
{
    const QString acct = accountKey.trimmed().toLower();
    const QString feat = featureKey.trimmed().toLower();
    if (acct.isEmpty() || feat.isEmpty()) return false;
    QSettings settings;
    return settings.value(QStringLiteral("featureLaunch/%1/%2").arg(acct, feat), false).toBool();
}

void WindowController::setFeatureAnnouncementSeen(const QString &accountKey, const QString &featureKey, bool seen)
{
    const QString acct = accountKey.trimmed().toLower();
    const QString feat = featureKey.trimmed().toLower();
    if (acct.isEmpty() || feat.isEmpty()) return;
    QSettings settings;
    settings.setValue(QStringLiteral("featureLaunch/%1/%2").arg(acct, feat), seen);
    settings.sync();
}

void WindowController::notifyNativeClickOutsidePopups()
{
    emit nativeClickOutsidePopups();
}

void WindowController::notifyMacTrayOpenRequested()
{
    emit macTrayOpenRequested();
}

void WindowController::notifyMacTrayQuitRequested()
{
    emit macTrayQuitRequested();
}

void WindowController::notifyMacTrayMenuOpening()
{
    emit macTrayMenuOpening();
}

void WindowController::notifyMacTrayActionTriggered(const QString &action, const QVariantMap &payload)
{
    emit macTrayActionTriggered(action, payload);
}

void WindowController::setInstanceKey(const QString &key)
{
    m_instanceKey = key.trimmed();
    if (m_window && !m_instanceKey.isEmpty()) {
        tagNativeWindowInstance(m_window, m_instanceKey);
    }
}

void WindowController::bringToFront(QWindow *window)
{
    if (!window) return;
    setInitialLaunchMode(QStringLiteral("normal"));
    noteUserActivity();
    const bool wasMinimized = (window->visibility() == QWindow::Minimized) || isMacNativeMinimized(window);
    if (wasMinimized) {
        deminiaturizeMacNativeWindow(window);
        window->showNormal();
        if (!window->isVisible()) {
            window->show();
        }
    } else {
        window->show();
    }
    if (!m_instanceKey.isEmpty()) {
        tagNativeWindowInstance(window, m_instanceKey);
    }
    window->raise();
    window->requestActivate();
    activateNativeWindow(window);
#ifdef Q_OS_MACOS
    if (auto *quick = qobject_cast<QQuickWindow *>(window)) {
        configureMacNativeWindow(quick, this);
        updateWindowMask(quick);
    }
    QTimer::singleShot(40, window, [guarded = QPointer<QWindow>(window)] {
        if (guarded && guarded->isVisible()
            && guarded->visibility() != QWindow::Minimized
            && !isMacNativeMinimized(guarded)) {
            guarded->raise();
            guarded->requestActivate();
            activateNativeWindow(guarded);
        }
    });
#endif
}

void WindowController::focusNativeWindow(QWindow *window)
{
    if (!window) return;
    const bool wasMinimized = (window->visibility() == QWindow::Minimized) || isMacNativeMinimized(window);
    if (wasMinimized) {
        window->showNormal();
    } else if (!window->isVisible()) {
        window->show();
    }
    window->raise();
    window->requestActivate();
    focusAuxiliaryNativeWindow(window);
}

void WindowController::styleAuxiliaryWindow(QWindow *window, bool dark)
{
    if (!window) return;
    configureAuxiliaryNativeWindow(window, dark);
}

void WindowController::applyAppWindowIdentity(QWindow *window,
                                              const QString &appId,
                                              const QString &displayTitle,
                                              const QString &iconFilePath,
                                              const QString &relaunchCommand)
{
    if (!window) return;
    applyWindowPlatformIdentity(window, appId, displayTitle, iconFilePath, relaunchCommand);
}

void WindowController::clearAppWindowIdentity(QWindow *window)
{
    if (!window) return;
    clearWindowPlatformIdentity(window);
}

void WindowController::bringAllWindowsToFront()
{
    bringAllNativeWindowsToFront();
}

void WindowController::trackWindowCleanup(QWindow *window)
{
    if (!window || m_initialGeometries.contains(window)) return;
    connect(window, &QObject::destroyed, this, [this, window]() {
        m_initialGeometries.remove(window);
        m_normalGeometries.remove(window);
        m_windowMaximized.remove(window);
    });
}

void WindowController::rememberInitialGeometry(QWindow *window)
{
    if (!window) return;
    const QRect geom = window->geometry();
    if (!geom.isValid() || geom.width() <= 0 || geom.height() <= 0) return;
    trackWindowCleanup(window);
    if (!m_initialGeometries.contains(window)) {
        m_initialGeometries.insert(window, geom);
    }
    if (!m_normalGeometries.contains(window)) {
        m_normalGeometries.insert(window, geom);
    }
    if (window == m_window) {
        if (!m_initialGeometry.isValid()) m_initialGeometry = geom;
        if (!m_normalGeometry.isValid()) m_normalGeometry = geom;
    }
}

bool WindowController::isEffectivelyMaximized(QWindow *window, const QRect &available) const
{
    if (!window) return false;
    if (window->visibility() == QWindow::Maximized) return true;
    if (window == m_window && m_maximized) return true;
    if (m_windowMaximized.value(window, false)) return true;
    if (available.isValid() && available.width() > 0 && available.height() > 0) {
        const QRect g = window->geometry();
        if (g.width() >= available.width() - 8 && g.height() >= available.height() - 8) {
            return true;
        }
    }
    return false;
}

QRect WindowController::resolveRestoreGeometry(QWindow *window, const QRect &available) const
{
    const int minW = std::max(640, window ? window->minimumWidth() : 640);
    const int minH = std::max(440, window ? window->minimumHeight() : 440);

    auto isReasonableNormal = [&](const QRect &r) -> bool {
        if (!r.isValid() || r.width() < minW || r.height() < minH) return false;
        if (available.isValid() && available.width() > minW + 24 && available.height() > minH + 24) {
            if (r.width() >= available.width() - 8 && r.height() >= available.height() - 8) {
                return false;
            }
        }
        return true;
    };

    const QRect savedNormal = (window == m_window)
        ? m_normalGeometry
        : m_normalGeometries.value(window);
    if (isReasonableNormal(savedNormal)) return savedNormal;

    const QRect savedInitial = (window == m_window)
        ? m_initialGeometry
        : m_initialGeometries.value(window);
    if (isReasonableNormal(savedInitial)) return savedInitial;

    if (available.isValid() && available.width() > 0 && available.height() > 0) {
        const int targetW = std::min(1440, std::max(minW, available.width() - 80));
        const int targetH = std::min(900, std::max(minH, available.height() - 68));
        return QRect(available.x() + std::max(0, (available.width() - targetW) / 2),
                     available.y() + std::max(0, (available.height() - targetH) / 2),
                     targetW, targetH);
    }
    return QRect(120, 80, std::max(minW, 1280), std::max(minH, 800));
}

void WindowController::setMinimizeToTrayOnMac(bool enabled)
{
    if (m_minimizeToTrayOnMac == enabled) return;
    m_minimizeToTrayOnMac = enabled;
    emit minimizeToTrayOnMacChanged();
}

void WindowController::setMinimizeToTrayOnMinimize(bool enabled)
{
    if (m_minimizeToTrayOnMinimize == enabled) return;
    m_minimizeToTrayOnMinimize = enabled;
    emit minimizeToTrayOnMinimizeChanged();
}

void WindowController::setDockIconVisible(bool visible)
{
    setMacDockIconVisible(visible);
}

void WindowController::setMacTrayIcon(bool visible,
                                      const QString &tooltip,
                                      const QString &openLabel,
                                      const QString &quitLabel,
                                      const QString &iconPath)
{
    configureMacStatusTray(this, visible, tooltip, openLabel, quitLabel, iconPath);
}

void WindowController::setMacTrayMenuItems(const QVariantList &items)
{
    updateMacStatusTrayMenu(this, items);
}

void WindowController::minimizeWindow(QWindow *window)
{
    if (!window) return;
#ifdef Q_OS_MACOS
    if ((m_minimizeToTrayOnMac || m_minimizeToTrayOnMinimize) && window == m_window) {
        if (QGuiApplication::platformName() == QLatin1String("cocoa")
            && isMacNativeFullScreen(window)) {
            toggleMacNativeFullScreen(window);
        }
        emit minimizeToTrayRequested();
        return;
    }
    if (minimizeMacNativeWindow(window)) {
        return;
    }
#else
    if (m_minimizeToTrayOnMinimize && window == m_window) {
        emit minimizeToTrayRequested();
        return;
    }
#endif
    window->showMinimized();
}

void WindowController::minimizeWindowToTaskbar(QWindow *window)
{
    if (!window) return;
#ifdef Q_OS_MACOS
    if (QGuiApplication::platformName() == QLatin1String("cocoa")
        && isMacNativeFullScreen(window)) {
        toggleMacNativeFullScreen(window);
    }
    if (minimizeMacNativeWindow(window)) {
        return;
    }
#endif
    window->showMinimized();
}

void WindowController::requestActivation(bool focusMemoryHome)
{
    setInitialLaunchMode(QStringLiteral("normal"));
    noteUserActivity();
    if (m_window) {
        bringToFront(m_window);
    }
    emit activationRequested(focusMemoryHome);
}

void WindowController::attach(QQuickWindow *window)
{
    if (!window) return;
    m_window = window;
    m_initialCentered = false;
    centerOnScreen(window);
    if (!m_instanceKey.isEmpty()) {
        tagNativeWindowInstance(window, m_instanceKey);
    }

    auto syncState = [this, window] {
        if (!window) return;
#ifndef Q_OS_MACOS
        setMaximized(window->visibility() == QWindow::Maximized);
        setFullScreen(window->visibility() == QWindow::FullScreen);
        syncNativeFrame();
#else
        if (!window->isVisible()
            || window->visibility() == QWindow::Minimized
            || window->visibility() == QWindow::Hidden
            || isMacNativeMinimized(window)) {
            return;
        }
        const bool fs = window->visibility() == QWindow::FullScreen || isMacNativeFullScreen(window);
        setFullScreen(fs);
        if (fs) {
            setMaximized(false);
        }
        updateWindowMask(window);
        configureMacNativeWindow(window, this);
#endif
    };

    connect(window, &QQuickWindow::visibilityChanged, this, [syncState](QWindow::Visibility) {
        syncState();
    });
#ifdef Q_OS_MACOS
    connect(window, &QQuickWindow::widthChanged, this, [this, window] { updateWindowMask(window); });
    connect(window, &QQuickWindow::heightChanged, this, [this, window] { updateWindowMask(window); });
    configureMacNativeWindow(window, this);
    connect(window, &QWindow::visibleChanged, this, [this, window](bool visible) {
        if (visible && window) {
            configureMacNativeWindow(window, this);
        }
    });
    QTimer::singleShot(100, window, [this, window] {
        if (!window) return;
        if (!m_initialCentered && !m_maximized && !m_fullScreen
            && window->visibility() != QWindow::FullScreen && !isMacNativeFullScreen(window)) {
            centerOnScreen(window);
            m_initialCentered = true;
        }
        if (m_initialLaunchMode == QLatin1String("tray")) {
            window->hide();
            return;
        }
        if (m_initialLaunchMode == QLatin1String("minimized")) {
            configureMacNativeWindow(window, this);
            startWindowMinimized(window);
            return;
        }
        updateWindowMask(window);
        window->show();
        configureMacNativeWindow(window, this);
        window->raise();
        window->requestActivate();
    });
#else
    connect(window, &QWindow::visibleChanged, this, [this, window](bool visible) {
        if (visible && window) {
            if (!m_instanceKey.isEmpty()) {
                tagNativeWindowInstance(window, m_instanceKey);
            }
            syncNativeFrame();
        }
    });
    connect(window, &QWindow::activeChanged, this, [this] {
        syncNativeFrame();
    });
    syncNativeFrame();
    QTimer::singleShot(0, window, [this, window] {
        if (!window || m_initialCentered) return;
        if (!m_maximized && window->visibility() != QWindow::Maximized && window->visibility() != QWindow::FullScreen) {
            centerOnScreen(window);
        }
        if (!m_instanceKey.isEmpty()) {
            tagNativeWindowInstance(window, m_instanceKey);
        }
        syncNativeFrame();
        m_initialCentered = true;
        if (m_initialLaunchMode == QLatin1String("tray")) {
            window->hide();
        } else if (m_initialLaunchMode == QLatin1String("minimized")) {
            startWindowMinimized(window);
        }
    });
#endif
}

void WindowController::centerOnScreen(QQuickWindow *window)
{
    if (!window) return;
    QScreen *screen = window->screen() ? window->screen() : QGuiApplication::primaryScreen();
    if (!screen) return;
    const QRect available = screen->availableGeometry();
    if (!available.isValid()) return;

    const int minW = std::max(980, window->minimumWidth());
    const int minH = std::max(640, window->minimumHeight());
    const int preferredW = window->width() > 0 ? window->width() : 1360;
    const int preferredH = window->height() > 0 ? window->height() : 840;
    const int targetW = std::min(preferredW, std::max(minW, available.width() - 80));
    const int targetH = std::min(preferredH, std::max(minH, available.height() - 68));
    const int targetX = available.x() + std::max(0, (available.width() - targetW) / 2);
    const int targetY = available.y() + std::max(0, (available.height() - targetH) / 2);

    m_normalGeometry = QRect(targetX, targetY, targetW, targetH);
    if (!m_initialGeometry.isValid()) {
        m_initialGeometry = m_normalGeometry;
    }
    trackWindowCleanup(window);
    m_initialGeometries.insert(window, m_initialGeometry);
    m_normalGeometries.insert(window, m_normalGeometry);
    window->setGeometry(m_normalGeometry);
}

void WindowController::setMaximized(bool value)
{
    if (m_maximized == value) return;
    m_maximized = value;
    emit maximizedChanged();
#ifdef Q_OS_MACOS
    if (m_window) updateWindowMask(m_window);
#else
    syncNativeFrame();
#endif
}

void WindowController::setFullScreen(bool value)
{
    if (m_fullScreen == value) return;
    m_fullScreen = value;
    emit fullScreenChanged();
#ifdef Q_OS_MACOS
    if (m_window) updateWindowMask(m_window);
#else
    syncNativeFrame();
#endif
}

void WindowController::setDarkTheme(bool dark)
{
    if (m_darkTheme == dark) return;
    m_darkTheme = dark;
#ifndef Q_OS_MACOS
    syncNativeFrame();
#endif
}

void WindowController::syncNativeFrame()
{
    if (!m_window) return;
    const bool maxOrFs = m_maximized
        || m_fullScreen
        || m_window->visibility() == QWindow::Maximized
        || m_window->visibility() == QWindow::FullScreen;
    const bool hasNative = applyNativeWindowFrame(m_window, m_darkTheme, m_window->isActive(), maxOrFs);
    if (m_nativeWindowBorder != hasNative) {
        m_nativeWindowBorder = hasNative;
        emit nativeWindowBorderChanged();
    }
}

void WindowController::updateWindowMask(QQuickWindow *window)
{
#ifdef Q_OS_MACOS
    if (!window || window->width() <= 0 || window->height() <= 0
        || !window->isVisible()
        || window->visibility() == QWindow::Minimized
        || window->visibility() == QWindow::Hidden
        || isMacNativeMinimized(window)) {
        return;
    }
    // On macOS, native apps keep rounded corners when zoomed (double-clicking the
    // titlebar to fill availableGeometry) and only drop rounded corners in true
    // full-screen Space mode.
    if (m_fullScreen || window->visibility() == QWindow::FullScreen
        || isMacNativeFullScreen(window)) {
        window->setMask(QRegion());
        return;
    }
    QPainterPath path;
    path.addRoundedRect(QRectF(0, 0, window->width(), window->height()), 14, 14);
    window->setMask(QRegion(path.toFillPolygon().toPolygon()));
#else
    Q_UNUSED(window);
#endif
}

void WindowController::toggleMaximize(QWindow *window)
{
    if (!window) return;
    const bool isMainWin = (window == m_window);

    if ((isMainWin && m_fullScreen) || window->visibility() == QWindow::FullScreen || isMacNativeFullScreen(window)) {
        toggleFullScreen(window);
        return;
    }

    QScreen *screen = window->screen() ? window->screen() : QGuiApplication::primaryScreen();
    const QRect available = screen ? screen->availableGeometry() : QRect();
    trackWindowCleanup(window);

    if (isEffectivelyMaximized(window, available)) {
        const QRect target = resolveRestoreGeometry(window, available);
        m_windowMaximized.insert(window, false);
        if (isMainWin) {
            setMaximized(false);
        }
        if (window->visibility() == QWindow::Maximized) {
            window->showNormal();
        }
        window->setGeometry(target);
        QTimer::singleShot(0, window, [this, guarded = QPointer<QWindow>(window), target, isMainWin] {
            if (!guarded) return;
            if (guarded->visibility() != QWindow::Maximized && guarded->visibility() != QWindow::FullScreen) {
                if (guarded->geometry() != target) {
                    guarded->setGeometry(target);
                }
            }
#ifdef Q_OS_MACOS
            if (isMainWin) {
                if (auto *quick = qobject_cast<QQuickWindow *>(guarded.data())) {
                    updateWindowMask(quick);
                }
            }
#else
            Q_UNUSED(isMainWin);
#endif
        });
#ifdef Q_OS_MACOS
        if (isMainWin) {
            if (auto *quick = qobject_cast<QQuickWindow *>(window)) {
                updateWindowMask(quick);
            }
        }
#endif
        return;
    }

    // Save current non-maximized geometry so the next double-click returns cleanly to the exact starting size.
    const QRect currentGeom = window->geometry();
    if (currentGeom.isValid() && currentGeom.width() > 0 && currentGeom.height() > 0) {
        if (!m_initialGeometries.contains(window)) {
            m_initialGeometries.insert(window, currentGeom);
        }
        m_normalGeometries.insert(window, currentGeom);
        if (isMainWin) {
            if (!m_initialGeometry.isValid()) m_initialGeometry = currentGeom;
            m_normalGeometry = currentGeom;
        }
    }

    m_windowMaximized.insert(window, true);
    if (isMainWin) {
        setMaximized(true);
    }

#ifdef Q_OS_MACOS
    if (available.isValid() && available.width() > 0 && available.height() > 0) {
        window->setGeometry(available);
    } else {
        window->showMaximized();
    }
    if (isMainWin) {
        if (auto *quick = qobject_cast<QQuickWindow *>(window)) {
            updateWindowMask(quick);
            QTimer::singleShot(0, quick, [this, guarded = QPointer<QQuickWindow>(quick)] {
                if (guarded) updateWindowMask(guarded);
            });
        }
    }
#else
    window->showMaximized();
#endif
}

void WindowController::toggleFullScreen(QWindow *window)
{
    if (!window) return;
#ifdef Q_OS_MACOS
    const bool currentlyFs = m_fullScreen
        || window->visibility() == QWindow::FullScreen
        || isMacNativeFullScreen(window);
    if (!currentlyFs && !m_maximized) {
        m_normalGeometry = window->geometry();
    }
    setMaximized(false);
    if (toggleMacNativeFullScreen(window)) {
        return;
    }
#endif
    if (window->visibility() == QWindow::FullScreen) {
        window->showNormal();
        setMaximized(false);
        setFullScreen(false);
    } else {
        if (!m_maximized) m_normalGeometry = window->geometry();
        setMaximized(false);
        window->showFullScreen();
        setFullScreen(true);
    }
}

QVariantMap WindowController::restoreForDrag(QWindow *window, qreal globalX, qreal globalY, qreal ratioX)
{
    if (!window) return {};
    if (m_fullScreen || window->visibility() == QWindow::FullScreen || isMacNativeFullScreen(window)) {
        return {{QStringLiteral("x"), window->x()}, {QStringLiteral("y"), window->y()}};
    }
    if (!m_maximized && window->visibility() != QWindow::Maximized) {
        return {{QStringLiteral("x"), window->x()}, {QStringLiteral("y"), window->y()}};
    }

    QScreen *screen = window->screen() ? window->screen() : QGuiApplication::primaryScreen();
    const QRect available = screen ? screen->availableGeometry() : QRect(0, 0, 1440, 900);
    const QRect restoreGeom = resolveRestoreGeometry(window, available);
    const int targetW = restoreGeom.width();
    const int targetH = restoreGeom.height();

    const qreal clampedRatio = std::clamp(ratioX, 0.15, 0.85);
    const int nextX = static_cast<int>(globalX - targetW * clampedRatio);
    const int nextY = std::max(available.y(), static_cast<int>(globalY - 21));

    m_windowMaximized.insert(window, false);
    if (window == m_window) setMaximized(false);
#ifndef Q_OS_MACOS
    window->showNormal();
#endif
    window->setGeometry(QRect(nextX, nextY, targetW, targetH));
    if (auto *quick = qobject_cast<QQuickWindow *>(window)) updateWindowMask(quick);
    return {{QStringLiteral("x"), nextX}, {QStringLiteral("y"), nextY}};
}
