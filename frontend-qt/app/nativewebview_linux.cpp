#include "nativewebview.h"
#include "mipo_i18n.h"

#ifdef Q_OS_LINUX

#include <QGuiApplication>
#include <QQuickWindow>
#include <QTimer>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <dlfcn.h>

namespace {

// Minimal opaque C ABI types for dynamically loaded GTK3 + WebKitGTK + X11.
using GtkWidget = void;
using GdkWindow = void;
using WebKitWebView = void;
using WebKitSettings = void;
using WebKitWebInspector = void;
using XDisplay = void;
using XWindow = unsigned long;

struct LinuxWebKitApi {
    bool attempted = false;
    bool ok = false;
    bool isWebKit41 = false;

    void *x11Lib = nullptr;
    void *gtkLib = nullptr;
    void *gdkLib = nullptr;
    void *gobjLib = nullptr;
    void *wkLib = nullptr;

    XDisplay *(*XOpenDisplay)(const char *) = nullptr;
    int (*XCloseDisplay)(XDisplay *) = nullptr;
    int (*XReparentWindow)(XDisplay *, XWindow, XWindow, int, int) = nullptr;
    int (*XMoveResizeWindow)(XDisplay *, XWindow, int, int, unsigned int, unsigned int) = nullptr;
    int (*XMapWindow)(XDisplay *, XWindow) = nullptr;
    int (*XUnmapWindow)(XDisplay *, XWindow) = nullptr;
    int (*XFlush)(XDisplay *) = nullptr;

    void (*gdk_set_allowed_backends)(const char *) = nullptr;
    int (*gtk_init_check)(int *, char ***) = nullptr;
    GtkWidget *(*gtk_window_new)(int) = nullptr;
    void (*gtk_window_set_decorated)(GtkWidget *, int) = nullptr;
    void (*gtk_window_resize)(GtkWidget *, int, int) = nullptr;
    void (*gtk_container_add)(GtkWidget *, GtkWidget *) = nullptr;
    void (*gtk_widget_realize)(GtkWidget *) = nullptr;
    void (*gtk_widget_show_all)(GtkWidget *) = nullptr;
    void (*gtk_widget_show)(GtkWidget *) = nullptr;
    void (*gtk_widget_hide)(GtkWidget *) = nullptr;
    void (*gtk_widget_destroy)(GtkWidget *) = nullptr;
    GdkWindow *(*gtk_widget_get_window)(GtkWidget *) = nullptr;
    XWindow (*gdk_x11_window_get_xid)(GdkWindow *) = nullptr;

    GtkWidget *(*webkit_web_view_new)() = nullptr;
    void (*webkit_web_view_load_uri)(WebKitWebView *, const char *) = nullptr;
    void (*webkit_web_view_reload)(WebKitWebView *) = nullptr;
    void (*webkit_web_view_stop_loading)(WebKitWebView *) = nullptr;
    void (*webkit_web_view_go_back)(WebKitWebView *) = nullptr;
    void (*webkit_web_view_go_forward)(WebKitWebView *) = nullptr;
    int (*webkit_web_view_can_go_back)(WebKitWebView *) = nullptr;
    int (*webkit_web_view_can_go_forward)(WebKitWebView *) = nullptr;
    int (*webkit_web_view_is_loading)(WebKitWebView *) = nullptr;
    double (*webkit_web_view_get_estimated_load_progress)(WebKitWebView *) = nullptr;
    const char *(*webkit_web_view_get_uri)(WebKitWebView *) = nullptr;
    const char *(*webkit_web_view_get_title)(WebKitWebView *) = nullptr;
    // WebKitGTK 4.1 evaluate_javascript / 4.0 run_javascript
    void (*webkit_web_view_evaluate_javascript)(
        WebKitWebView *, const char *, ssize_t, const char *, const char *, void *, void *, void *) = nullptr;
    void (*webkit_web_view_run_javascript)(WebKitWebView *, const char *, void *, void *, void *) = nullptr;
    WebKitSettings *(*webkit_web_view_get_settings)(WebKitWebView *) = nullptr;
    void (*webkit_settings_set_enable_developer_extras)(WebKitSettings *, int) = nullptr;
    WebKitWebInspector *(*webkit_web_view_get_inspector)(WebKitWebView *) = nullptr;
    void (*webkit_web_inspector_show)(WebKitWebInspector *) = nullptr;
};

template <typename Fn>
bool resolveSym(void *lib, const char *name, Fn &out)
{
    out = reinterpret_cast<Fn>(dlsym(lib, name));
    return out != nullptr;
}

LinuxWebKitApi &wkApi()
{
    static LinuxWebKitApi api;
    if (api.attempted) return api;
    api.attempted = true;

    const QString platform = QGuiApplication::platformName().trimmed().toLower();
    if (platform != QStringLiteral("xcb")) {
        return api;
    }

    api.x11Lib = dlopen("libX11.so.6", RTLD_LAZY | RTLD_LOCAL);
    api.gdkLib = dlopen("libgdk-3.so.0", RTLD_LAZY | RTLD_LOCAL);
    api.gtkLib = dlopen("libgtk-3.so.0", RTLD_LAZY | RTLD_LOCAL);
    api.wkLib = dlopen("libwebkit2gtk-4.1.so.0", RTLD_LAZY | RTLD_LOCAL);
    if (api.wkLib) {
        api.isWebKit41 = true;
    } else {
        api.wkLib = dlopen("libwebkit2gtk-4.0.so.37", RTLD_LAZY | RTLD_LOCAL);
    }
    if (!api.x11Lib || !api.gdkLib || !api.gtkLib || !api.wkLib) {
        return api;
    }

    bool ok = true;
    ok &= resolveSym(api.x11Lib, "XOpenDisplay", api.XOpenDisplay);
    ok &= resolveSym(api.x11Lib, "XCloseDisplay", api.XCloseDisplay);
    ok &= resolveSym(api.x11Lib, "XReparentWindow", api.XReparentWindow);
    ok &= resolveSym(api.x11Lib, "XMoveResizeWindow", api.XMoveResizeWindow);
    ok &= resolveSym(api.x11Lib, "XMapWindow", api.XMapWindow);
    ok &= resolveSym(api.x11Lib, "XUnmapWindow", api.XUnmapWindow);
    ok &= resolveSym(api.x11Lib, "XFlush", api.XFlush);

    resolveSym(api.gdkLib, "gdk_set_allowed_backends", api.gdk_set_allowed_backends);
    ok &= resolveSym(api.gtkLib, "gtk_init_check", api.gtk_init_check);
    ok &= resolveSym(api.gtkLib, "gtk_window_new", api.gtk_window_new);
    ok &= resolveSym(api.gtkLib, "gtk_window_set_decorated", api.gtk_window_set_decorated);
    ok &= resolveSym(api.gtkLib, "gtk_window_resize", api.gtk_window_resize);
    ok &= resolveSym(api.gtkLib, "gtk_container_add", api.gtk_container_add);
    ok &= resolveSym(api.gtkLib, "gtk_widget_realize", api.gtk_widget_realize);
    ok &= resolveSym(api.gtkLib, "gtk_widget_show_all", api.gtk_widget_show_all);
    ok &= resolveSym(api.gtkLib, "gtk_widget_show", api.gtk_widget_show);
    ok &= resolveSym(api.gtkLib, "gtk_widget_hide", api.gtk_widget_hide);
    ok &= resolveSym(api.gtkLib, "gtk_widget_destroy", api.gtk_widget_destroy);
    ok &= resolveSym(api.gtkLib, "gtk_widget_get_window", api.gtk_widget_get_window);
    ok &= resolveSym(api.gdkLib, "gdk_x11_window_get_xid", api.gdk_x11_window_get_xid);

    ok &= resolveSym(api.wkLib, "webkit_web_view_new", api.webkit_web_view_new);
    ok &= resolveSym(api.wkLib, "webkit_web_view_load_uri", api.webkit_web_view_load_uri);
    ok &= resolveSym(api.wkLib, "webkit_web_view_reload", api.webkit_web_view_reload);
    ok &= resolveSym(api.wkLib, "webkit_web_view_stop_loading", api.webkit_web_view_stop_loading);
    ok &= resolveSym(api.wkLib, "webkit_web_view_go_back", api.webkit_web_view_go_back);
    ok &= resolveSym(api.wkLib, "webkit_web_view_go_forward", api.webkit_web_view_go_forward);
    ok &= resolveSym(api.wkLib, "webkit_web_view_can_go_back", api.webkit_web_view_can_go_back);
    ok &= resolveSym(api.wkLib, "webkit_web_view_can_go_forward", api.webkit_web_view_can_go_forward);
    ok &= resolveSym(api.wkLib, "webkit_web_view_is_loading", api.webkit_web_view_is_loading);
    ok &= resolveSym(api.wkLib, "webkit_web_view_get_estimated_load_progress", api.webkit_web_view_get_estimated_load_progress);
    ok &= resolveSym(api.wkLib, "webkit_web_view_get_uri", api.webkit_web_view_get_uri);
    ok &= resolveSym(api.wkLib, "webkit_web_view_get_title", api.webkit_web_view_get_title);
    resolveSym(api.wkLib, "webkit_web_view_evaluate_javascript", api.webkit_web_view_evaluate_javascript);
    resolveSym(api.wkLib, "webkit_web_view_run_javascript", api.webkit_web_view_run_javascript);
    resolveSym(api.wkLib, "webkit_web_view_get_settings", api.webkit_web_view_get_settings);
    resolveSym(api.wkLib, "webkit_settings_set_enable_developer_extras", api.webkit_settings_set_enable_developer_extras);
    resolveSym(api.wkLib, "webkit_web_view_get_inspector", api.webkit_web_view_get_inspector);
    resolveSym(api.wkLib, "webkit_web_inspector_show", api.webkit_web_inspector_show);

    if (!ok) return api;
    if (api.gdk_set_allowed_backends) {
        api.gdk_set_allowed_backends("x11");
    }
    int argc = 0;
    char **argv = nullptr;
    if (!api.gtk_init_check(&argc, &argv)) {
        return api;
    }
    api.ok = true;
    return api;
}

} // namespace

struct NativeWebView::Impl {
    XDisplay *display = nullptr;
    XWindow parentXid = 0;
    XWindow childXid = 0;
    GtkWidget *gtkWin = nullptr;
    WebKitWebView *webView = nullptr;
    QTimer *statePollTimer = nullptr;

    void destroy()
    {
        if (statePollTimer) {
            statePollTimer->stop();
            statePollTimer->deleteLater();
            statePollTimer = nullptr;
        }
        auto &api = wkApi();
        if (gtkWin && api.gtk_widget_destroy) {
            api.gtk_widget_destroy(gtkWin);
            gtkWin = nullptr;
            webView = nullptr;
            childXid = 0;
        }
        if (display && api.XCloseDisplay) {
            api.XCloseDisplay(display);
            display = nullptr;
        }
        parentXid = 0;
    }
};

bool NativeWebView::platformIsSupported()
{
    return wkApi().ok;
}

void NativeWebView::platformAttach(QQuickWindow *win)
{
    auto &api = wkApi();
    if (!win || !api.ok) return;
    if (!impl_) impl_ = new Impl();
    if (impl_->gtkWin) return;

    const XWindow parentXid = static_cast<XWindow>(win->winId());
    if (!parentXid) return;

    XDisplay *dpy = api.XOpenDisplay(nullptr);
    if (!dpy) {
        reportUnavailable(mipoTr(QStringLiteral("无法连接 X11 显示服务以嵌入 WebKitGTK")));
        return;
    }

    // GTK_WINDOW_POPUP = 1 (borderless window suitable for X11 reparenting into Qt)
    GtkWidget *gtkWin = api.gtk_window_new(1);
    WebKitWebView *wv = api.webkit_web_view_new();
    if (!gtkWin || !wv) {
        if (gtkWin) api.gtk_widget_destroy(gtkWin);
        api.XCloseDisplay(dpy);
        reportUnavailable(mipoTr(QStringLiteral("无法初始化 WebKitGTK 视图")));
        return;
    }

    if (api.webkit_web_view_get_settings && api.webkit_settings_set_enable_developer_extras) {
        if (WebKitSettings *settings = api.webkit_web_view_get_settings(wv)) {
            api.webkit_settings_set_enable_developer_extras(settings, 1);
        }
    }

    api.gtk_window_set_decorated(gtkWin, 0);
    api.gtk_container_add(gtkWin, wv);
    api.gtk_widget_realize(gtkWin);
    GdkWindow *gdkWin = api.gtk_widget_get_window(gtkWin);
    const XWindow childXid = gdkWin ? api.gdk_x11_window_get_xid(gdkWin) : 0;
    if (!childXid) {
        api.gtk_widget_destroy(gtkWin);
        api.XCloseDisplay(dpy);
        reportUnavailable(mipoTr(QStringLiteral("无法获取 WebKitGTK X11 窗口句柄")));
        return;
    }

    api.XReparentWindow(dpy, childXid, parentXid, 0, 0);
    api.XFlush(dpy);
    api.gtk_widget_show_all(gtkWin);
    api.XUnmapWindow(dpy, childXid);
    api.XFlush(dpy);

    impl_->display = dpy;
    impl_->parentXid = parentXid;
    impl_->childXid = childXid;
    impl_->gtkWin = gtkWin;
    impl_->webView = wv;

    // Lightweight state sync timer (200ms) keeps title/url/loading/back/forward reactive without GObject ABI traps.
    impl_->statePollTimer = new QTimer(this);
    impl_->statePollTimer->setInterval(200);
    connect(impl_->statePollTimer, &QTimer::timeout, this, [this]() {
        if (!impl_ || !impl_->webView) return;
        auto &a = wkApi();
        const bool isLoading = a.webkit_web_view_is_loading(impl_->webView) != 0;
        const int prog = static_cast<int>(std::lround(a.webkit_web_view_get_estimated_load_progress(impl_->webView) * 100.0));
        updateLoadingState(isLoading, isLoading ? prog : 100);
        updateNavState(a.webkit_web_view_can_go_back(impl_->webView) != 0,
                       a.webkit_web_view_can_go_forward(impl_->webView) != 0);
        if (const char *t = a.webkit_web_view_get_title(impl_->webView)) {
            updateTitleText(QString::fromUtf8(t));
        }
        if (const char *u = a.webkit_web_view_get_uri(impl_->webView)) {
            const QUrl parsed(QString::fromUtf8(u));
            if (parsed.isValid() && !parsed.isEmpty()) updateResolvedUrl(parsed);
        }
    });
    impl_->statePollTimer->start();

    const QUrl target = desiredUrl();
    if (target.isValid() && !target.isEmpty()) {
        platformNavigate(target);
    }
}

void NativeWebView::platformDetach()
{
    if (impl_) {
        impl_->destroy();
        delete impl_;
        impl_ = nullptr;
    }
}

void NativeWebView::platformSyncBounds(const QRectF &sceneRect, qreal dpr, bool visible)
{
    if (!impl_ || !impl_->display || !impl_->childXid || !impl_->gtkWin) return;
    auto &api = wkApi();
    const qreal scale = dpr > 0.0 ? dpr : 1.0;
    const int x = static_cast<int>(std::lround(sceneRect.x() * scale));
    const int y = static_cast<int>(std::lround(sceneRect.y() * scale));
    const int w = std::max(1, static_cast<int>(std::lround(sceneRect.width() * scale)));
    const int h = std::max(1, static_cast<int>(std::lround(sceneRect.height() * scale)));
    const int logicalW = std::max(1, static_cast<int>(std::lround(sceneRect.width())));
    const int logicalH = std::max(1, static_cast<int>(std::lround(sceneRect.height())));

    if (visible) {
        api.gtk_widget_show(impl_->gtkWin);
        api.gtk_window_resize(impl_->gtkWin, logicalW, logicalH);
        api.XMoveResizeWindow(impl_->display, impl_->childXid, x, y,
                              static_cast<unsigned int>(w), static_cast<unsigned int>(h));
        api.XMapWindow(impl_->display, impl_->childXid);
    } else {
        api.XUnmapWindow(impl_->display, impl_->childXid);
    }
    api.XFlush(impl_->display);
}

void NativeWebView::platformNavigate(const QUrl &url)
{
    if (!impl_ || !impl_->webView || !url.isValid() || url.isEmpty()) return;
    const QByteArray uri = url.toString().toUtf8();
    wkApi().webkit_web_view_load_uri(impl_->webView, uri.constData());
}

void NativeWebView::platformReload()
{
    if (impl_ && impl_->webView) wkApi().webkit_web_view_reload(impl_->webView);
}

void NativeWebView::platformStop()
{
    if (impl_ && impl_->webView) wkApi().webkit_web_view_stop_loading(impl_->webView);
}

void NativeWebView::platformGoBack()
{
    if (impl_ && impl_->webView) wkApi().webkit_web_view_go_back(impl_->webView);
}

void NativeWebView::platformGoForward()
{
    if (impl_ && impl_->webView) wkApi().webkit_web_view_go_forward(impl_->webView);
}

void NativeWebView::platformRunJavaScript(const QString &script, const QJSValue &callback)
{
    if (!impl_ || !impl_->webView || script.isEmpty()) return;
    auto &api = wkApi();
    const QByteArray js = script.toUtf8();
    if (api.webkit_web_view_evaluate_javascript) {
        api.webkit_web_view_evaluate_javascript(
            impl_->webView, js.constData(), static_cast<ssize_t>(js.size()),
            nullptr, nullptr, nullptr, nullptr, nullptr);
    } else if (api.webkit_web_view_run_javascript) {
        api.webkit_web_view_run_javascript(impl_->webView, js.constData(), nullptr, nullptr, nullptr);
    }
    Q_UNUSED(callback);
}

bool NativeWebView::platformOpenDevTools()
{
    if (!impl_ || !impl_->webView) return false;
    auto &api = wkApi();
    if (!api.webkit_web_view_get_inspector || !api.webkit_web_inspector_show) return false;
    if (WebKitWebInspector *inspector = api.webkit_web_view_get_inspector(impl_->webView)) {
        api.webkit_web_inspector_show(inspector);
        return true;
    }
    return false;
}

#endif // Q_OS_LINUX
