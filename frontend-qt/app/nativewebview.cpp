#include "nativewebview.h"

#include <QGuiApplication>
#include <QQuickWindow>
#include <QTimer>

#include <cmath>

NativeWebView::NativeWebView(QQuickItem *parent)
    : QQuickItem(parent)
{
    syncTimer_ = new QTimer(this);
    syncTimer_->setSingleShot(true);
    syncTimer_->setInterval(16);
    connect(syncTimer_, &QTimer::timeout, this, [this]() {
        syncGeometryAndVisibility(false);
    });
}

NativeWebView::~NativeWebView()
{
    detachFromWindow();
}

bool NativeWebView::isSupportedOnCurrentPlatform()
{
    if (!QGuiApplication::instance()) return false;
    const QString platform = QGuiApplication::platformName().trimmed().toLower();
    if (platform == QStringLiteral("offscreen") || platform == QStringLiteral("minimal")) {
        return false;
    }
    return platformIsSupported();
}

void NativeWebView::setUrl(const QUrl &url)
{
    if (url_ == url && pendingUrl_ == url) return;
    url_ = url;
    pendingUrl_ = url;
    emit urlChanged();
    if (url.isValid() && !url.isEmpty()) {
        platformNavigate(url);
    }
}

void NativeWebView::reload() { platformReload(); }
void NativeWebView::stop() { platformStop(); }
void NativeWebView::goBack() { platformGoBack(); }
void NativeWebView::goForward() { platformGoForward(); }
void NativeWebView::runJavaScript(const QString &script, const QJSValue &callback)
{
    platformRunJavaScript(script, callback);
}
bool NativeWebView::openDevTools()
{
    return platformOpenDevTools();
}

void NativeWebView::updateLoadingState(bool loading, int progress)
{
    const int clamped = std::clamp(progress, 0, 100);
    if (loading_ != loading) {
        loading_ = loading;
        emit loadingChanged();
    }
    if (loadProgress_ != clamped) {
        loadProgress_ = clamped;
        emit loadProgressChanged();
    }
}

void NativeWebView::updateTitleText(const QString &title)
{
    if (title_ != title) {
        title_ = title;
        emit titleChanged();
    }
}

void NativeWebView::updateNavState(bool canBack, bool canForward)
{
    if (canGoBack_ != canBack) {
        canGoBack_ = canBack;
        emit canGoBackChanged();
    }
    if (canGoForward_ != canForward) {
        canGoForward_ = canForward;
        emit canGoForwardChanged();
    }
}

void NativeWebView::updateResolvedUrl(const QUrl &url)
{
    if (url.isValid() && !url.isEmpty() && url_ != url) {
        url_ = url;
        emit urlChanged();
    }
}

void NativeWebView::reportUnavailable(const QString &reason)
{
    emit nativeUnavailable(reason);
}

bool NativeWebView::isEffectivelyVisible() const
{
    if (!attachedWindow_ || !attachedWindow_->isVisible()) return false;
    if (attachedWindow_->windowState() == Qt::WindowMinimized) return false;
    if (width() < 2.0 || height() < 2.0) return false;
    for (const QQuickItem *it = this; it != nullptr; it = it->parentItem()) {
        if (!it->isVisible() || it->opacity() <= 0.001) return false;
    }
    return true;
}

QRectF NativeWebView::sceneTargetRect() const
{
    const QPointF topLeft = mapToScene(QPointF(0.0, 0.0));
    return QRectF(topLeft.x(), topLeft.y(), std::max(0.0, width()), std::max(0.0, height()));
}

void NativeWebView::componentComplete()
{
    QQuickItem::componentComplete();
    initialized_ = true;
    if (window()) {
        attachToWindow();
    }
}

void NativeWebView::itemChange(ItemChange change, const ItemChangeData &value)
{
    QQuickItem::itemChange(change, value);
    if (change == ItemSceneChange) {
        if (value.window != attachedWindow_) {
            detachFromWindow();
            if (value.window && initialized_) {
                attachToWindow();
            }
        }
    } else if (change == ItemVisibleHasChanged || change == ItemOpacityHasChanged
               || change == ItemParentHasChanged || change == ItemEnabledHasChanged) {
        scheduleSync();
    }
}

void NativeWebView::geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry)
{
    QQuickItem::geometryChange(newGeometry, oldGeometry);
    scheduleSync();
}

void NativeWebView::scheduleSync()
{
    if (!syncTimer_) return;
    if (!syncTimer_->isActive()) {
        syncTimer_->start();
    }
}

void NativeWebView::attachToWindow()
{
    QQuickWindow *win = window();
    if (!win || attachedWindow_ == win) return;
    attachedWindow_ = win;

    connect(win, &QQuickWindow::widthChanged, this, &NativeWebView::scheduleSync);
    connect(win, &QQuickWindow::heightChanged, this, &NativeWebView::scheduleSync);
    connect(win, &QQuickWindow::visibilityChanged, this, &NativeWebView::scheduleSync);
    connect(win, &QQuickWindow::windowStateChanged, this, &NativeWebView::scheduleSync);
    connect(win, &QQuickWindow::afterAnimating, this, [this]() {
        syncGeometryAndVisibility(false);
    });
    connect(win, &QObject::destroyed, this, [this]() {
        detachFromWindow();
    });

    platformAttach(win);
    syncGeometryAndVisibility(true);
}

void NativeWebView::detachFromWindow()
{
    if (syncTimer_) syncTimer_->stop();
    if (attachedWindow_) {
        disconnect(attachedWindow_, nullptr, this, nullptr);
        attachedWindow_ = nullptr;
    }
    platformDetach();
    lastSyncedRect_ = QRectF();
    lastSyncedVisible_ = false;
}

void NativeWebView::syncGeometryAndVisibility(bool force)
{
    if (!attachedWindow_) return;
    const bool vis = isEffectivelyVisible();
    const QRectF rect = sceneTargetRect();
    const bool rectChanged = std::abs(rect.x() - lastSyncedRect_.x()) > 0.5
        || std::abs(rect.y() - lastSyncedRect_.y()) > 0.5
        || std::abs(rect.width() - lastSyncedRect_.width()) > 0.5
        || std::abs(rect.height() - lastSyncedRect_.height()) > 0.5;
    if (!force && vis == lastSyncedVisible_ && (!vis || !rectChanged)) {
        return;
    }
    lastSyncedVisible_ = vis;
    lastSyncedRect_ = rect;
    platformSyncBounds(rect, attachedWindow_->devicePixelRatio(), vis);
}

#if !defined(Q_OS_WIN) && !defined(Q_OS_LINUX)
struct NativeWebView::Impl {};
bool NativeWebView::platformIsSupported() { return false; }
void NativeWebView::platformAttach(QQuickWindow *) {}
void NativeWebView::platformDetach() {}
void NativeWebView::platformSyncBounds(const QRectF &, qreal, bool) {}
void NativeWebView::platformNavigate(const QUrl &) {}
void NativeWebView::platformReload() {}
void NativeWebView::platformStop() {}
void NativeWebView::platformGoBack() {}
void NativeWebView::platformGoForward() {}
void NativeWebView::platformRunJavaScript(const QString &, const QJSValue &) {}
bool NativeWebView::platformOpenDevTools() { return false; }
#endif
