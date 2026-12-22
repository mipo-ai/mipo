#include "nativewebview.h"
#include "mipo_i18n.h"

#ifdef Q_OS_WIN

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objbase.h>
#include <WebView2.h>

#include <QCoreApplication>
#include <QDesktopServices>
#include <QDir>
#include <QGuiApplication>
#include <QJSEngine>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QMetaMethod>
#include <QPointer>
#include <QQuickWindow>
#include <QSettings>
#include <QStandardPaths>
#include <QStyleHints>
#include <QVariant>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <functional>

namespace {

using CreateEnvWithOptionsFn = HRESULT(STDAPICALLTYPE *)(
    PCWSTR, PCWSTR, ICoreWebView2EnvironmentOptions *,
    ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler *);
using GetBrowserVersionFn = HRESULT(STDAPICALLTYPE *)(PCWSTR, LPWSTR *);

struct WebView2LoaderApi {
    HMODULE module = nullptr;
    CreateEnvWithOptionsFn createEnv = nullptr;
    GetBrowserVersionFn getBrowserVersion = nullptr;
    bool attempted = false;
};

WebView2LoaderApi &loaderApi()
{
    static WebView2LoaderApi api;
    if (!api.attempted) {
        api.attempted = true;
        const QString localDll = QDir(QCoreApplication::applicationDirPath())
                                     .filePath(QStringLiteral("WebView2Loader.dll"));
        api.module = LoadLibraryW(reinterpret_cast<LPCWSTR>(QDir::toNativeSeparators(localDll).utf16()));
        if (!api.module) {
            api.module = LoadLibraryW(L"WebView2Loader.dll");
        }
        if (api.module) {
            api.createEnv = reinterpret_cast<CreateEnvWithOptionsFn>(
                reinterpret_cast<void *>(GetProcAddress(api.module, "CreateCoreWebView2EnvironmentWithOptions")));
            api.getBrowserVersion = reinterpret_cast<GetBrowserVersionFn>(
                reinterpret_cast<void *>(GetProcAddress(api.module, "GetAvailableCoreWebView2BrowserVersionString")));
        }
    }
    return api;
}

template <typename Interface, typename Arg1, typename Arg2>
class TwoArgComHandler final : public Interface {
public:
    using Callback = std::function<HRESULT(Arg1, Arg2)>;

    TwoArgComHandler(const IID &targetIid, Callback cb)
        : targetIid_(targetIid)
        , cb_(std::move(cb))
    {
    }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void **ppvObject) override
    {
        if (!ppvObject) return E_POINTER;
        if (IsEqualIID(riid, IID_IUnknown) || IsEqualIID(riid, targetIid_)) {
            *ppvObject = static_cast<Interface *>(this);
            AddRef();
            return S_OK;
        }
        *ppvObject = nullptr;
        return E_NOINTERFACE;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs_; }

    ULONG STDMETHODCALLTYPE Release() override
    {
        const ULONG n = --refs_;
        if (n == 0) delete this;
        return n;
    }

    HRESULT STDMETHODCALLTYPE Invoke(Arg1 a1, Arg2 a2) override
    {
        return cb_ ? cb_(a1, a2) : S_OK;
    }

private:
    IID targetIid_{};
    std::atomic<ULONG> refs_{1};
    Callback cb_;
};

// Exact MIDL_INTERFACE IIDs from official WebView2.h (no static WebView2Guid.lib needed for MinGW).
constexpr IID kIidCreateEnvHandler =
    {0x4e8a3389, 0xc9d8, 0x4bd2, {0xb6, 0xb5, 0x12, 0x4f, 0xee, 0x6c, 0xc1, 0x4d}};
constexpr IID kIidCreateCtrlHandler =
    {0x6c4819f3, 0xc9b7, 0x4260, {0x81, 0x27, 0xc9, 0xf5, 0xbd, 0xe7, 0xf6, 0x8c}};
constexpr IID kIidNavStartingHandler =
    {0x9adbe429, 0xf36d, 0x432b, {0x9d, 0xdc, 0xf8, 0x88, 0x1f, 0xbd, 0x76, 0xe3}};
constexpr IID kIidNavCompletedHandler =
    {0xd33a35bf, 0x1c49, 0x4f98, {0x93, 0xab, 0x00, 0x6e, 0x05, 0x33, 0xfe, 0x1c}};
constexpr IID kIidSourceChangedHandler =
    {0x3c067f9f, 0x5388, 0x4772, {0x8b, 0x48, 0x79, 0xf7, 0xef, 0x1a, 0xb3, 0x7c}};
constexpr IID kIidTitleChangedHandler =
    {0xf5f2b923, 0x953e, 0x4042, {0x9f, 0x95, 0xf3, 0xa1, 0x18, 0xe1, 0xaf, 0xd4}};
constexpr IID kIidHistoryChangedHandler =
    {0xc79a420c, 0xefd9, 0x4058, {0x92, 0x95, 0x3e, 0x8b, 0x4b, 0xca, 0xb6, 0x45}};
constexpr IID kIidNewWindowHandler =
    {0xd4c185fe, 0xc81c, 0x4989, {0x97, 0xaf, 0x2d, 0x3f, 0xa7, 0xab, 0x56, 0x51}};
constexpr IID kIidPermissionRequestedHandler =
    {0x15e1c6a3, 0xc72a, 0x4df3, {0x91, 0xd7, 0xd0, 0x97, 0xfb, 0xec, 0x6b, 0xfd}};
constexpr IID kIidPermissionRequestedEventArgs2 =
    {0x74d7127f, 0x9de6, 0x4200, {0x87, 0x34, 0x42, 0xd6, 0xfb, 0x4f, 0xf7, 0x41}};
constexpr IID kIidPermissionRequestedEventArgs3 =
    {0xe61670bc, 0x3dce, 0x4177, {0x86, 0xd2, 0xc6, 0x29, 0xae, 0x3c, 0xb6, 0xac}};
constexpr IID kIidExecScriptHandler =
    {0x49511172, 0xcc67, 0x4bca, {0x99, 0x23, 0x13, 0x71, 0x12, 0xf4, 0xc4, 0xcc}};
constexpr IID kIidSettings3 =
    {0xfdb5ab74, 0xaf33, 0x4854, {0x84, 0xf0, 0x0a, 0x63, 0x1d, 0xeb, 0x5e, 0xba}};
constexpr IID kIidController2 =
    {0xc979903e, 0xd4ca, 0x4228, {0x92, 0xeb, 0x47, 0xee, 0x3f, 0xa9, 0x6e, 0xab}};

const wchar_t *kHostWindowClassName = L"MipoNativeWebView2HostWnd";

COLORREF resolveHostBgColor()
{
    const QString mode = QSettings().value(QStringLiteral("appearance/theme"), QStringLiteral("dark"))
                             .toString()
                             .trimmed()
                             .toLower();
    bool isDark = true;
    if (mode == QLatin1String("light")) {
        isDark = false;
    } else if (mode == QLatin1String("system") && QGuiApplication::styleHints()) {
        isDark = (QGuiApplication::styleHints()->colorScheme() == Qt::ColorScheme::Dark);
    }
    // Match ThemeManager canvas colors (#0F172A dark, #FFFFFF light) so loading/resizing is never transparent.
    return isDark ? RGB(15, 23, 42) : RGB(255, 255, 255);
}

LRESULT CALLBACK hostWndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam)
{
    if (msg == WM_ERASEBKGND) {
        HDC hdc = reinterpret_cast<HDC>(wParam);
        RECT rc{};
        if (hdc && GetClientRect(hwnd, &rc)) {
            HBRUSH brush = CreateSolidBrush(resolveHostBgColor());
            FillRect(hdc, &rc, brush);
            DeleteObject(brush);
        }
        return 1;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps{};
        HDC hdc = BeginPaint(hwnd, &ps);
        if (hdc) {
            HBRUSH brush = CreateSolidBrush(resolveHostBgColor());
            FillRect(hdc, &ps.rcPaint, brush);
            DeleteObject(brush);
        }
        EndPaint(hwnd, &ps);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wParam, lParam);
}

void ensureHostWindowClassRegistered()
{
    static bool registered = false;
    if (registered) return;
    registered = true;
    WNDCLASSW wc{};
    wc.lpfnWndProc = hostWndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kHostWindowClassName;
    wc.hbrBackground = nullptr;
    RegisterClassW(&wc);
}

QJSValue jsonStringToJsValue(QJSEngine *engine, const QString &jsonText)
{
    if (!engine) return QJSValue();
    const QByteArray bytes = jsonText.toUtf8().trimmed();
    if (bytes.isEmpty() || bytes == "null" || bytes == "undefined") {
        return QJSValue(QJSValue::NullValue);
    }
    // Wrap primitive or object JSON in an array so QJsonDocument parses strings/numbers/booleans cleanly.
    const QJsonDocument doc = QJsonDocument::fromJson("[" + bytes + "]");
    if (doc.isArray() && !doc.array().isEmpty()) {
        return engine->toScriptValue(doc.array().at(0).toVariant());
    }
    return QJSValue(jsonText);
}

} // namespace

struct NativeWebView::Impl {
    HWND parentHwnd = nullptr;
    HWND hostHwnd = nullptr;
    ICoreWebView2Environment *env = nullptr;
    ICoreWebView2Controller *controller = nullptr;
    ICoreWebView2 *webview = nullptr;
    EventRegistrationToken navStartTok{};
    EventRegistrationToken navDoneTok{};
    EventRegistrationToken sourceTok{};
    EventRegistrationToken titleTok{};
    EventRegistrationToken historyTok{};
    EventRegistrationToken newWinTok{};
    EventRegistrationToken permTok{};
    bool hasTokens = false;
    bool creating = false;
    int lastPhysW = 1;
    int lastPhysH = 1;
    bool lastVisible = false;

    void releaseCom()
    {
        if (webview && hasTokens) {
            webview->remove_NavigationStarting(navStartTok);
            webview->remove_NavigationCompleted(navDoneTok);
            webview->remove_SourceChanged(sourceTok);
            webview->remove_DocumentTitleChanged(titleTok);
            webview->remove_HistoryChanged(historyTok);
            webview->remove_NewWindowRequested(newWinTok);
            webview->remove_PermissionRequested(permTok);
            hasTokens = false;
        }
        if (controller) {
            controller->put_IsVisible(FALSE);
            controller->Close();
            controller->Release();
            controller = nullptr;
        }
        if (webview) {
            webview->Release();
            webview = nullptr;
        }
        if (env) {
            env->Release();
            env = nullptr;
        }
        HWND prevParent = parentHwnd;
        if (hostHwnd) {
            ShowWindow(hostHwnd, SW_HIDE);
            DestroyWindow(hostHwnd);
            hostHwnd = nullptr;
        }
        parentHwnd = nullptr;
        creating = false;
        if (prevParent && IsWindow(prevParent)) {
            InvalidateRect(prevParent, nullptr, FALSE);
        }
    }
};

bool NativeWebView::platformIsSupported()
{
    static int cached = -1;
    if (cached >= 0) return cached == 1;
    auto &api = loaderApi();
    if (!api.createEnv || !api.getBrowserVersion) {
        cached = 0;
        return false;
    }
    LPWSTR ver = nullptr;
    const HRESULT hr = api.getBrowserVersion(nullptr, &ver);
    const bool ok = SUCCEEDED(hr) && ver != nullptr && ver[0] != L'\0';
    if (ver) CoTaskMemFree(ver);
    cached = ok ? 1 : 0;
    return ok;
}

void NativeWebView::platformAttach(QQuickWindow *win)
{
    if (!win || !platformIsSupported()) return;
    if (!impl_) impl_ = new Impl();
    if (impl_->hostHwnd || impl_->creating) return;

    HWND parent = reinterpret_cast<HWND>(win->winId());
    if (!parent) return;

    // Ensure the Qt host window clips child windows so D3D11/OpenGL frames do not overdraw WebView2.
    const LONG_PTR parentStyle = GetWindowLongPtrW(parent, GWL_STYLE);
    if ((parentStyle & WS_CLIPCHILDREN) == 0) {
        SetWindowLongPtrW(parent, GWL_STYLE, parentStyle | WS_CLIPCHILDREN);
    }

    ensureHostWindowClassRegistered();
    HWND host = CreateWindowExW(
        0,
        kHostWindowClassName,
        L"",
        WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        0, 0, 1, 1,
        parent,
        nullptr,
        GetModuleHandleW(nullptr),
        nullptr);
    if (!host) {
        reportUnavailable(mipoTr(QStringLiteral("无法创建 Windows WebView2 宿主窗口")));
        return;
    }

    impl_->parentHwnd = parent;
    impl_->hostHwnd = host;
    impl_->creating = true;

    const QString dataDir = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
                                .filePath(QStringLiteral("webview2"));
    QDir().mkpath(dataDir);
    const QString nativeDataDir = QDir::toNativeSeparators(dataDir);

    QPointer<NativeWebView> self(this);
    auto *envHandler = new TwoArgComHandler<
        ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
        HRESULT,
        ICoreWebView2Environment *>(
        kIidCreateEnvHandler,
        [self](HRESULT hr, ICoreWebView2Environment *createdEnv) -> HRESULT {
            if (!self || !self->impl_ || !self->impl_->hostHwnd) return S_OK;
            if (FAILED(hr) || !createdEnv) {
                self->impl_->creating = false;
                self->reportUnavailable(mipoTr(QStringLiteral("Microsoft Edge WebView2 环境初始化失败")));
                return S_OK;
            }
            self->impl_->env = createdEnv;
            self->impl_->env->AddRef();

            auto *ctrlHandler = new TwoArgComHandler<
                ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
                HRESULT,
                ICoreWebView2Controller *>(
                kIidCreateCtrlHandler,
                [self](HRESULT chr, ICoreWebView2Controller *createdCtrl) -> HRESULT {
                    if (!self || !self->impl_ || !self->impl_->hostHwnd) {
                        if (createdCtrl) createdCtrl->Close();
                        return S_OK;
                    }
                    self->impl_->creating = false;
                    if (FAILED(chr) || !createdCtrl) {
                        self->reportUnavailable(mipoTr(QStringLiteral("Microsoft Edge WebView2 控制器创建失败")));
                        return S_OK;
                    }
                    self->impl_->controller = createdCtrl;
                    self->impl_->controller->AddRef();

                    // Force an opaque WebView2 surface immediately so initial load never punches a transparent hole.
                    ICoreWebView2Controller2 *controller2 = nullptr;
                    if (SUCCEEDED(createdCtrl->QueryInterface(
                            kIidController2, reinterpret_cast<void **>(&controller2))) && controller2) {
                        const COLORREF bg = resolveHostBgColor();
                        const COREWEBVIEW2_COLOR opaqueBg{255, GetRValue(bg), GetGValue(bg), GetBValue(bg)};
                        controller2->put_DefaultBackgroundColor(opaqueBg);
                        controller2->Release();
                    }

                    ICoreWebView2 *wv = nullptr;
                    if (FAILED(createdCtrl->get_CoreWebView2(&wv)) || !wv) {
                        self->reportUnavailable(mipoTr(QStringLiteral("无法获取 WebView2 核心实例")));
                        return S_OK;
                    }
                    self->impl_->webview = wv;

                    ICoreWebView2Settings *settings = nullptr;
                    if (SUCCEEDED(wv->get_Settings(&settings)) && settings) {
                        settings->put_IsScriptEnabled(TRUE);
                        settings->put_IsWebMessageEnabled(TRUE);
                        settings->put_AreDefaultScriptDialogsEnabled(TRUE);
                        settings->put_AreDefaultContextMenusEnabled(TRUE);
                        settings->put_IsZoomControlEnabled(TRUE);
                        settings->put_IsStatusBarEnabled(FALSE);
                        settings->put_AreDevToolsEnabled(TRUE);
                        ICoreWebView2Settings3 *settings3 = nullptr;
                        if (SUCCEEDED(settings->QueryInterface(
                                kIidSettings3, reinterpret_cast<void **>(&settings3))) && settings3) {
                            settings3->put_AreBrowserAcceleratorKeysEnabled(TRUE);
                            settings3->Release();
                        }
                        settings->Release();
                    }

                    auto *navStartH = new TwoArgComHandler<
                        ICoreWebView2NavigationStartingEventHandler,
                        ICoreWebView2 *,
                        ICoreWebView2NavigationStartingEventArgs *>(
                        kIidNavStartingHandler,
                        [self](ICoreWebView2 *, ICoreWebView2NavigationStartingEventArgs *args) -> HRESULT {
                            if (!self) return S_OK;
                            if (args) {
                                LPWSTR uri = nullptr;
                                if (SUCCEEDED(args->get_Uri(&uri)) && uri) {
                                    const QUrl targetUrl(QString::fromWCharArray(uri));
                                    CoTaskMemFree(uri);
                                    const QString scheme = targetUrl.scheme().toLower();
                                    const bool webScheme = scheme.isEmpty()
                                        || scheme == QLatin1String("http")
                                        || scheme == QLatin1String("https")
                                        || scheme == QLatin1String("about")
                                        || scheme == QLatin1String("data")
                                        || scheme == QLatin1String("blob")
                                        || scheme == QLatin1String("file")
                                        || scheme == QLatin1String("javascript")
                                        || scheme == QLatin1String("ws")
                                        || scheme == QLatin1String("wss");
                                    if (!webScheme) {
                                        BOOL userInitiated = FALSE;
                                        args->get_IsUserInitiated(&userInitiated);
                                        if (!userInitiated) {
                                            args->put_Cancel(TRUE);
                                            return S_OK;
                                        }
                                    }
                                    self->updateLoadingState(true, 20);
                                    self->updateResolvedUrl(targetUrl);
                                    return S_OK;
                                }
                            }
                            self->updateLoadingState(true, 20);
                            return S_OK;
                        });
                    wv->add_NavigationStarting(navStartH, &self->impl_->navStartTok);
                    navStartH->Release();

                    auto *navDoneH = new TwoArgComHandler<
                        ICoreWebView2NavigationCompletedEventHandler,
                        ICoreWebView2 *,
                        ICoreWebView2NavigationCompletedEventArgs *>(
                        kIidNavCompletedHandler,
                        [self](ICoreWebView2 *sender, ICoreWebView2NavigationCompletedEventArgs *) -> HRESULT {
                            if (!self) return S_OK;
                            self->updateLoadingState(false, 100);
                            if (sender) {
                                BOOL back = FALSE, fwd = FALSE;
                                sender->get_CanGoBack(&back);
                                sender->get_CanGoForward(&fwd);
                                self->updateNavState(back != FALSE, fwd != FALSE);
                                LPWSTR src = nullptr;
                                if (SUCCEEDED(sender->get_Source(&src)) && src) {
                                    self->updateResolvedUrl(QUrl(QString::fromWCharArray(src)));
                                    CoTaskMemFree(src);
                                }
                            }
                            return S_OK;
                        });
                    wv->add_NavigationCompleted(navDoneH, &self->impl_->navDoneTok);
                    navDoneH->Release();

                    auto *srcH = new TwoArgComHandler<
                        ICoreWebView2SourceChangedEventHandler,
                        ICoreWebView2 *,
                        ICoreWebView2SourceChangedEventArgs *>(
                        kIidSourceChangedHandler,
                        [self](ICoreWebView2 *sender, ICoreWebView2SourceChangedEventArgs *) -> HRESULT {
                            if (!self || !sender) return S_OK;
                            LPWSTR src = nullptr;
                            if (SUCCEEDED(sender->get_Source(&src)) && src) {
                                self->updateResolvedUrl(QUrl(QString::fromWCharArray(src)));
                                CoTaskMemFree(src);
                            }
                            return S_OK;
                        });
                    wv->add_SourceChanged(srcH, &self->impl_->sourceTok);
                    srcH->Release();

                    auto *titleH = new TwoArgComHandler<
                        ICoreWebView2DocumentTitleChangedEventHandler,
                        ICoreWebView2 *,
                        IUnknown *>(
                        kIidTitleChangedHandler,
                        [self](ICoreWebView2 *sender, IUnknown *) -> HRESULT {
                            if (!self || !sender) return S_OK;
                            LPWSTR t = nullptr;
                            if (SUCCEEDED(sender->get_DocumentTitle(&t)) && t) {
                                self->updateTitleText(QString::fromWCharArray(t));
                                CoTaskMemFree(t);
                            }
                            return S_OK;
                        });
                    wv->add_DocumentTitleChanged(titleH, &self->impl_->titleTok);
                    titleH->Release();

                    auto *histH = new TwoArgComHandler<
                        ICoreWebView2HistoryChangedEventHandler,
                        ICoreWebView2 *,
                        IUnknown *>(
                        kIidHistoryChangedHandler,
                        [self](ICoreWebView2 *sender, IUnknown *) -> HRESULT {
                            if (!self || !sender) return S_OK;
                            BOOL back = FALSE, fwd = FALSE;
                            sender->get_CanGoBack(&back);
                            sender->get_CanGoForward(&fwd);
                            self->updateNavState(back != FALSE, fwd != FALSE);
                            return S_OK;
                        });
                    wv->add_HistoryChanged(histH, &self->impl_->historyTok);
                    histH->Release();

                    auto *newWinH = new TwoArgComHandler<
                        ICoreWebView2NewWindowRequestedEventHandler,
                        ICoreWebView2 *,
                        ICoreWebView2NewWindowRequestedEventArgs *>(
                        kIidNewWindowHandler,
                        [self](ICoreWebView2 *, ICoreWebView2NewWindowRequestedEventArgs *args) -> HRESULT {
                            if (!self || !args) return S_OK;
                            LPWSTR uri = nullptr;
                            if (SUCCEEDED(args->get_Uri(&uri)) && uri) {
                                const QUrl target(QString::fromWCharArray(uri));
                                CoTaskMemFree(uri);
                                args->put_Handled(TRUE);
                                if (self->isSignalConnected(QMetaMethod::fromSignal(&NativeWebView::newWindowRequested))) {
                                    emit self->newWindowRequested(target);
                                    return S_OK;
                                }
                                const QString host = target.host().toLower();
                                if (host == QStringLiteral("127.0.0.1") || host == QStringLiteral("localhost")
                                    || host == QStringLiteral("::1")) {
                                    self->setUrl(target);
                                } else if (target.scheme() == QStringLiteral("http")
                                           || target.scheme() == QStringLiteral("https")) {
                                    QDesktopServices::openUrl(target);
                                }
                            }
                            return S_OK;
                        });
                    wv->add_NewWindowRequested(newWinH, &self->impl_->newWinTok);
                    newWinH->Release();

                    auto *permH = new TwoArgComHandler<
                        ICoreWebView2PermissionRequestedEventHandler,
                        ICoreWebView2 *,
                        ICoreWebView2PermissionRequestedEventArgs *>(
                        kIidPermissionRequestedHandler,
                        [self](ICoreWebView2 *, ICoreWebView2PermissionRequestedEventArgs *args) -> HRESULT {
                            if (!self || !args) return S_OK;
                            COREWEBVIEW2_PERMISSION_KIND kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                            if (FAILED(args->get_PermissionKind(&kind))) return S_OK;
                            if (kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ) {
                                // Respect live MIPO Settings (default: allow) without persisting stale profile grants.
                                QSettings settings;
                                const QString policy = settings
                                    .value(QStringLiteral("general/webClipboardPermission"), QStringLiteral("allow"))
                                    .toString()
                                    .trimmed()
                                    .toLower();
                                ICoreWebView2PermissionRequestedEventArgs3 *args3 = nullptr;
                                if (SUCCEEDED(args->QueryInterface(
                                        kIidPermissionRequestedEventArgs3,
                                        reinterpret_cast<void **>(&args3))) && args3) {
                                    args3->put_SavesInProfile(FALSE);
                                    args3->Release();
                                }
                                ICoreWebView2PermissionRequestedEventArgs2 *args2 = nullptr;
                                const bool hasArgs2 = SUCCEEDED(args->QueryInterface(
                                    kIidPermissionRequestedEventArgs2,
                                    reinterpret_cast<void **>(&args2))) && args2 != nullptr;
                                if (policy == QLatin1String("deny")) {
                                    args->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);
                                    if (hasArgs2) args2->put_Handled(TRUE);
                                } else if (policy == QLatin1String("ask")) {
                                    args->put_State(COREWEBVIEW2_PERMISSION_STATE_DEFAULT);
                                    if (hasArgs2) args2->put_Handled(FALSE);
                                } else {
                                    args->put_State(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                                    if (hasArgs2) args2->put_Handled(TRUE);
                                }
                                if (args2) args2->Release();
                            }
                            return S_OK;
                        });
                    wv->add_PermissionRequested(permH, &self->impl_->permTok);
                    permH->Release();
                    self->impl_->hasTokens = true;

                    // Sync current geometry/visibility and navigate to any pending URL
                    const RECT bounds{0, 0, std::max(1, self->impl_->lastPhysW), std::max(1, self->impl_->lastPhysH)};
                    createdCtrl->put_Bounds(bounds);
                    createdCtrl->put_IsVisible(self->impl_->lastVisible ? TRUE : FALSE);
                    self->syncGeometryAndVisibility(true);
                    if (self->impl_->lastVisible) {
                        RedrawWindow(self->impl_->hostHwnd, nullptr, nullptr,
                                     RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN);
                    }

                    const QUrl target = self->desiredUrl();
                    if (target.isValid() && !target.isEmpty()) {
                        const QString s = target.toString();
                        wv->Navigate(reinterpret_cast<LPCWSTR>(s.utf16()));
                    }
                    return S_OK;
                });

            createdEnv->CreateCoreWebView2Controller(self->impl_->hostHwnd, ctrlHandler);
            ctrlHandler->Release();
            return S_OK;
        });

    const HRESULT hr = loaderApi().createEnv(
        nullptr,
        reinterpret_cast<LPCWSTR>(nativeDataDir.utf16()),
        nullptr,
        envHandler);
    envHandler->Release();
    if (FAILED(hr)) {
        impl_->creating = false;
        reportUnavailable(mipoTr(QStringLiteral("启动 Microsoft Edge WebView2 失败")));
    }
}

void NativeWebView::platformDetach()
{
    if (impl_) {
        impl_->releaseCom();
        delete impl_;
        impl_ = nullptr;
    }
}

void NativeWebView::platformSyncBounds(const QRectF &sceneRect, qreal dpr, bool visible)
{
    if (!impl_ || !impl_->hostHwnd) return;
    const qreal scale = dpr > 0.0 ? dpr : 1.0;
    const int x = static_cast<int>(std::lround(sceneRect.x() * scale));
    const int y = static_cast<int>(std::lround(sceneRect.y() * scale));
    const int w = std::max(1, static_cast<int>(std::lround(sceneRect.width() * scale)));
    const int h = std::max(1, static_cast<int>(std::lround(sceneRect.height() * scale)));

    impl_->lastPhysW = w;
    impl_->lastPhysH = h;
    impl_->lastVisible = visible;

    // Keep hostHwnd hidden until WebView2 controller exists so Qt's opaque QML loading backdrop shows cleanly.
    const bool shouldShow = visible && impl_->controller != nullptr;
    UINT flags = SWP_NOACTIVATE | (shouldShow ? SWP_SHOWWINDOW : SWP_HIDEWINDOW);
    SetWindowPos(impl_->hostHwnd, HWND_TOP, x, y, w, h, flags);
    if (impl_->controller) {
        impl_->controller->put_Bounds(RECT{0, 0, w, h});
        impl_->controller->put_IsVisible(visible ? TRUE : FALSE);
    }
}

void NativeWebView::platformNavigate(const QUrl &url)
{
    if (!impl_ || !impl_->webview || !url.isValid() || url.isEmpty()) return;
    const QString s = url.toString();
    impl_->webview->Navigate(reinterpret_cast<LPCWSTR>(s.utf16()));
}

void NativeWebView::platformReload()
{
    if (impl_ && impl_->webview) impl_->webview->Reload();
}

void NativeWebView::platformStop()
{
    if (impl_ && impl_->webview) impl_->webview->Stop();
}

void NativeWebView::platformGoBack()
{
    if (impl_ && impl_->webview) impl_->webview->GoBack();
}

void NativeWebView::platformGoForward()
{
    if (impl_ && impl_->webview) impl_->webview->GoForward();
}

void NativeWebView::platformRunJavaScript(const QString &script, const QJSValue &callback)
{
    if (!impl_ || !impl_->webview || script.isEmpty()) return;
    QPointer<NativeWebView> self(this);
    QJSValue cbCopy = callback;
    auto *handler = new TwoArgComHandler<
        ICoreWebView2ExecuteScriptCompletedHandler,
        HRESULT,
        LPCWSTR>(
        kIidExecScriptHandler,
        [self, cbCopy](HRESULT hr, LPCWSTR resultJson) mutable -> HRESULT {
            if (!self || !cbCopy.isCallable()) return S_OK;
            QJSEngine *engine = qjsEngine(self.data());
            const QString raw = (SUCCEEDED(hr) && resultJson) ? QString::fromWCharArray(resultJson) : QString();
            const QJSValue arg = jsonStringToJsValue(engine, raw);
            cbCopy.call({arg});
            return S_OK;
        });
    impl_->webview->ExecuteScript(reinterpret_cast<LPCWSTR>(script.utf16()), handler);
    handler->Release();
}

bool NativeWebView::platformOpenDevTools()
{
    if (!impl_ || !impl_->webview) return false;
    return SUCCEEDED(impl_->webview->OpenDevToolsWindow());
}

#endif // Q_OS_WIN
