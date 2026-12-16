#pragma once

#include <QJSValue>
#include <QQuickItem>
#include <QRectF>
#include <QString>
#include <QUrl>

class QTimer;

class NativeWebView : public QQuickItem {
    Q_OBJECT
    Q_PROPERTY(QUrl url READ url WRITE setUrl NOTIFY urlChanged)
    Q_PROPERTY(QString title READ title NOTIFY titleChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    Q_PROPERTY(int loadProgress READ loadProgress NOTIFY loadProgressChanged)
    Q_PROPERTY(bool canGoBack READ canGoBack NOTIFY canGoBackChanged)
    Q_PROPERTY(bool canGoForward READ canGoForward NOTIFY canGoForwardChanged)
    Q_PROPERTY(bool nativeAvailable READ nativeAvailable CONSTANT)

public:
    explicit NativeWebView(QQuickItem *parent = nullptr);
    ~NativeWebView() override;

    static bool isSupportedOnCurrentPlatform();
    static bool nativeAvailable() { return isSupportedOnCurrentPlatform(); }

    QUrl url() const { return url_; }
    void setUrl(const QUrl &url);

    QString title() const { return title_; }
    bool loading() const { return loading_; }
    int loadProgress() const { return loadProgress_; }
    bool canGoBack() const { return canGoBack_; }
    bool canGoForward() const { return canGoForward_; }

    Q_INVOKABLE void reload();
    Q_INVOKABLE void stop();
    Q_INVOKABLE void goBack();
    Q_INVOKABLE void goForward();
    Q_INVOKABLE void runJavaScript(const QString &script, const QJSValue &callback = QJSValue());
    Q_INVOKABLE bool openDevTools();

signals:
    void urlChanged();
    void titleChanged();
    void loadingChanged();
    void loadProgressChanged();
    void canGoBackChanged();
    void canGoForwardChanged();
    void nativeUnavailable(const QString &reason);
    void newWindowRequested(const QUrl &url);

protected:
    void componentComplete() override;
    void itemChange(ItemChange change, const ItemChangeData &value) override;
    void geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry) override;

public:
    // Internal state updaters invoked by platform backends
    void updateLoadingState(bool loading, int progress);
    void updateTitleText(const QString &title);
    void updateNavState(bool canBack, bool canForward);
    void updateResolvedUrl(const QUrl &url);
    void reportUnavailable(const QString &reason);
    bool isEffectivelyVisible() const;
    QRectF sceneTargetRect() const;
    QUrl desiredUrl() const { return !pendingUrl_.isEmpty() ? pendingUrl_ : url_; }

private:
    struct Impl;
    Impl *impl_ = nullptr;
    QTimer *syncTimer_ = nullptr;
    QQuickWindow *attachedWindow_ = nullptr;
    QRectF lastSyncedRect_;
    bool lastSyncedVisible_ = false;
    bool initialized_ = false;

    QUrl url_;
    QUrl pendingUrl_;
    QString title_;
    bool loading_ = false;
    int loadProgress_ = 0;
    bool canGoBack_ = false;
    bool canGoForward_ = false;

    void scheduleSync();
    void attachToWindow();
    void detachFromWindow();
    void syncGeometryAndVisibility(bool force = false);

    // Platform-specific hooks (implemented per OS)
    static bool platformIsSupported();
    void platformAttach(QQuickWindow *win);
    void platformDetach();
    void platformSyncBounds(const QRectF &sceneRect, qreal dpr, bool visible);
    void platformNavigate(const QUrl &url);
    void platformReload();
    void platformStop();
    void platformGoBack();
    void platformGoForward();
    void platformRunJavaScript(const QString &script, const QJSValue &callback);
    bool platformOpenDevTools();
};
