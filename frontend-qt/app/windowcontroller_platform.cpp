#include "windowcontroller_platform.h"

#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QHash>
#include <QRegularExpression>
#include <QWindow>

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objbase.h>
#include <propsys.h>
#elif defined(Q_OS_LINUX)
#include <QtGui/qguiapplication_platform.h>
#include <dlfcn.h>
#include <cstdint>
#include <cstdlib>
#endif

namespace {

QString sanitizedIdentitySlug(const QString &appId)
{
    QString slug = appId.trimmed().toLower();
    slug.replace(QRegularExpression(QStringLiteral("[^a-z0-9._-]")), QStringLiteral("-"));
    slug.replace(QRegularExpression(QStringLiteral("-{2,}")), QStringLiteral("-"));
    slug.remove(QRegularExpression(QStringLiteral("^[.-]+|[.-]+$")));
    if (slug.isEmpty()) slug = QStringLiteral("app");
    return slug;
}

#ifdef Q_OS_WIN
struct CachedWinIcons {
    HICON bigIcon = nullptr;
    HICON smallIcon = nullptr;
};

QHash<HWND, CachedWinIcons> &winIconCache()
{
    static QHash<HWND, CachedWinIcons> cache;
    return cache;
}

void destroyCachedWinIcons(HWND hwnd)
{
    auto &cache = winIconCache();
    auto it = cache.find(hwnd);
    if (it == cache.end()) return;
    if (it->bigIcon) DestroyIcon(it->bigIcon);
    if (it->smallIcon) DestroyIcon(it->smallIcon);
    cache.erase(it);
}

void setWindowPropertyString(IPropertyStore *store, const PROPERTYKEY &key, const QString &value)
{
    if (!store) return;
    PROPVARIANT pv;
    PropVariantInit(&pv);
    if (!value.isEmpty()) {
        const size_t chars = static_cast<size_t>(value.size()) + 1;
        pv.vt = VT_LPWSTR;
        pv.pwszVal = static_cast<LPWSTR>(CoTaskMemAlloc(chars * sizeof(wchar_t)));
        if (pv.pwszVal) {
            memcpy(pv.pwszVal, value.utf16(), chars * sizeof(wchar_t));
            store->SetValue(key, pv);
            PropVariantClear(&pv);
        }
    } else {
        pv.vt = VT_EMPTY;
        store->SetValue(key, pv);
    }
}

using ShGetPropStoreForWindowFn = HRESULT (WINAPI *)(HWND, REFIID, void **);

ShGetPropStoreForWindowFn resolveShGetPropStoreForWindow()
{
    HMODULE shell32 = GetModuleHandleW(L"shell32.dll");
    if (!shell32) shell32 = LoadLibraryW(L"shell32.dll");
    if (!shell32) return nullptr;
    return reinterpret_cast<ShGetPropStoreForWindowFn>(
        reinterpret_cast<void *>(GetProcAddress(shell32, "SHGetPropertyStoreForWindow")));
}
#endif

#if defined(Q_OS_LINUX) && QT_CONFIG(xcb)
struct MipoXcbVoidCookie { uint32_t sequence; };
struct MipoXcbInternAtomCookie { uint32_t sequence; };
struct MipoXcbInternAtomReply {
    uint8_t response_type;
    uint8_t pad0;
    uint16_t sequence;
    uint32_t length;
    uint32_t atom;
};

using XcbInternAtomFn = MipoXcbInternAtomCookie (*)(xcb_connection_t *, uint8_t, uint16_t, const char *);
using XcbInternAtomReplyFn = MipoXcbInternAtomReply *(*)(xcb_connection_t *, MipoXcbInternAtomCookie, void **);
using XcbChangePropertyFn = MipoXcbVoidCookie (*)(xcb_connection_t *, uint8_t, uint32_t, uint32_t, uint32_t, uint8_t, uint32_t, const void *);
using XcbFlushFn = int (*)(xcb_connection_t *);

uint32_t internXcbAtom(xcb_connection_t *conn,
                       XcbInternAtomFn internFn,
                       XcbInternAtomReplyFn replyFn,
                       const char *name)
{
    if (!conn || !internFn || !replyFn || !name) return 0;
    const uint16_t len = static_cast<uint16_t>(strlen(name));
    MipoXcbInternAtomCookie cookie = internFn(conn, 0, len, name);
    MipoXcbInternAtomReply *reply = replyFn(conn, cookie, nullptr);
    if (!reply) return 0;
    const uint32_t atom = reply->atom;
    std::free(reply);
    return atom;
}
#endif

} // namespace

void configureMacNativeWindow(QQuickWindow *, WindowController *) {}

bool toggleMacNativeFullScreen(QWindow *)
{
    return false;
}

bool isMacNativeFullScreen(QWindow *)
{
    return false;
}

bool minimizeMacNativeWindow(QWindow *window)
{
    Q_UNUSED(window);
    return false;
}

bool deminiaturizeMacNativeWindow(QWindow *window)
{
    Q_UNUSED(window);
    return false;
}

bool isMacNativeMinimized(QWindow *window)
{
    Q_UNUSED(window);
    return false;
}

bool startPlatformWindowMinimized(QWindow *window)
{
    if (!window) return false;
#ifdef Q_OS_WIN
    window->create();
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (hwnd) {
        ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        return true;
    }
#endif
    window->showMinimized();
    return true;
}

qint64 platformSystemIdleMs()
{
#ifdef Q_OS_WIN
    LASTINPUTINFO lii{};
    lii.cbSize = sizeof(LASTINPUTINFO);
    if (!GetLastInputInfo(&lii)) return -1;
    const DWORD now = GetTickCount();
    return static_cast<qint64>(static_cast<DWORD>(now - lii.dwTime));
#else
    return -1;
#endif
}

void tagNativeWindowInstance(QWindow *window, const QString &instanceKey)
{
#ifdef Q_OS_WIN
    if (!window || instanceKey.isEmpty()) return;
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return;
    const QString propName = QStringLiteral("MipoInstance-") + instanceKey;
    SetPropW(hwnd, reinterpret_cast<LPCWSTR>(propName.utf16()), reinterpret_cast<HANDLE>(1));
#else
    Q_UNUSED(window);
    Q_UNUSED(instanceKey);
#endif
}

void activateNativeWindow(QWindow *window)
{
#ifdef Q_OS_WIN
    if (!window) return;
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return;

    if (IsIconic(hwnd)) {
        ShowWindow(hwnd, SW_RESTORE);
    } else {
        ShowWindow(hwnd, SW_SHOW);
    }

    SetForegroundWindow(hwnd);
    if (GetForegroundWindow() != hwnd) {
        HWND fg = GetForegroundWindow();
        const DWORD fgThread = fg ? GetWindowThreadProcessId(fg, nullptr) : 0;
        const DWORD curThread = GetCurrentThreadId();
        const bool attached = (fgThread != 0 && fgThread != curThread && AttachThreadInput(fgThread, curThread, TRUE) != 0);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetActiveWindow(hwnd);
        if (attached) {
            AttachThreadInput(fgThread, curThread, FALSE);
        }
    }
#else
    Q_UNUSED(window);
#endif
}

bool applyNativeWindowFrame(QWindow *window, bool dark, bool active, bool maximizedOrFullScreen)
{
#ifdef Q_OS_WIN
    if (!window) return false;
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return false;

#ifndef CS_DROPSHADOW
#define CS_DROPSHADOW 0x00020000
#endif
    const LONG_PTR currentClassStyle = GetClassLongPtrW(hwnd, GCL_STYLE);
    const LONG_PTR nextClassStyle = maximizedOrFullScreen
        ? (currentClassStyle & ~static_cast<LONG_PTR>(CS_DROPSHADOW))
        : (currentClassStyle | static_cast<LONG_PTR>(CS_DROPSHADOW));
    if (nextClassStyle != currentClassStyle) {
        SetClassLongPtrW(hwnd, GCL_STYLE, nextClassStyle);
    }

    HMODULE dwmapi = GetModuleHandleW(L"dwmapi.dll");
    if (!dwmapi) {
        dwmapi = LoadLibraryW(L"dwmapi.dll");
    }
    if (!dwmapi) return false;

    using DwmSetWindowAttributeFn = HRESULT (WINAPI *)(HWND, DWORD, LPCVOID, DWORD);
    auto setAttr = reinterpret_cast<DwmSetWindowAttributeFn>(
        reinterpret_cast<void *>(GetProcAddress(dwmapi, "DwmSetWindowAttribute")));
    if (!setAttr) return false;

    const BOOL immersiveDark = dark ? TRUE : FALSE;
    const HRESULT darkHr = setAttr(hwnd, 20 /* DWMWA_USE_IMMERSIVE_DARK_MODE */, &immersiveDark, sizeof(immersiveDark));
    if (FAILED(darkHr)) {
        setAttr(hwnd, 19, &immersiveDark, sizeof(immersiveDark));
    }

    const UINT cornerPref = maximizedOrFullScreen ? 1u /* DWMWCP_DONOTROUND */ : 2u /* DWMWCP_ROUND */;
    setAttr(hwnd, 33 /* DWMWA_WINDOW_CORNER_PREFERENCE */, &cornerPref, sizeof(cornerPref));

    auto makeColorRef = [](unsigned r, unsigned g, unsigned b) -> COLORREF {
        return static_cast<COLORREF>((r & 0xFFu) | ((g & 0xFFu) << 8) | ((b & 0xFFu) << 16));
    };
    const COLORREF borderColor = maximizedOrFullScreen
        ? static_cast<COLORREF>(0xFFFFFFFEu) /* DWMWA_COLOR_NONE */
        : (dark
            ? (active ? makeColorRef(51, 65, 98) : makeColorRef(34, 44, 70))
            : (active ? makeColorRef(180, 191, 209) : makeColorRef(204, 212, 226)));
    const HRESULT borderHr = setAttr(hwnd, 34 /* DWMWA_BORDER_COLOR */, &borderColor, sizeof(borderColor));
    return SUCCEEDED(borderHr);
#else
    Q_UNUSED(window);
    Q_UNUSED(dark);
    Q_UNUSED(active);
    Q_UNUSED(maximizedOrFullScreen);
    return false;
#endif
}

void configureAuxiliaryNativeWindow(QWindow *window, bool dark)
{
#ifdef Q_OS_WIN
    if (!window) return;
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return;
    HMODULE dwmapi = GetModuleHandleW(L"dwmapi.dll");
    if (!dwmapi) dwmapi = LoadLibraryW(L"dwmapi.dll");
    if (!dwmapi) return;
    using DwmSetWindowAttributeFn = HRESULT (WINAPI *)(HWND, DWORD, LPCVOID, DWORD);
    auto setAttr = reinterpret_cast<DwmSetWindowAttributeFn>(
        reinterpret_cast<void *>(GetProcAddress(dwmapi, "DwmSetWindowAttribute")));
    if (!setAttr) return;
    const BOOL immersiveDark = dark ? TRUE : FALSE;
    const HRESULT darkHr = setAttr(hwnd, 20 /* DWMWA_USE_IMMERSIVE_DARK_MODE */, &immersiveDark, sizeof(immersiveDark));
    if (FAILED(darkHr)) {
        setAttr(hwnd, 19, &immersiveDark, sizeof(immersiveDark));
    }
    const UINT cornerPref = 2u /* DWMWCP_ROUND */;
    setAttr(hwnd, 33 /* DWMWA_WINDOW_CORNER_PREFERENCE */, &cornerPref, sizeof(cornerPref));
#else
    Q_UNUSED(window);
    Q_UNUSED(dark);
#endif
}

void focusAuxiliaryNativeWindow(QWindow *window)
{
    if (!window) return;
    activateNativeWindow(window);
}

void applyWindowPlatformIdentity(QWindow *window,
                                 const QString &appId,
                                 const QString &displayTitle,
                                 const QString &iconFilePath,
                                 const QString &relaunchCommand)
{
    if (!window || appId.trimmed().isEmpty()) return;
    const QString slug = sanitizedIdentitySlug(appId);

#ifdef Q_OS_WIN
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return;

    QString aumid = slug;
    aumid.replace(QLatin1Char('_'), QLatin1Char('-'));
#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif
    aumid = (appId.trimmed() == QLatin1String("mipo.memory"))
        ? QStringLiteral(MIPO_APP_IDENTIFIER ".memory")
        : (QStringLiteral(MIPO_APP_IDENTIFIER ".standalone.") + aumid);

    const QString nativeIco = QDir::toNativeSeparators(iconFilePath.trimmed());
    const QString iconResource = (!nativeIco.isEmpty() && QFileInfo::exists(nativeIco))
        ? (nativeIco + QStringLiteral(",0"))
        : QString();

    if (auto getStore = resolveShGetPropStoreForWindow()) {
        IPropertyStore *store = nullptr;
        if (SUCCEEDED(getStore(hwnd, IID_IPropertyStore, reinterpret_cast<void **>(&store))) && store) {
            static const PROPERTYKEY kPkeyRelaunchCmd = {
                {0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 2
            };
            static const PROPERTYKEY kPkeyRelaunchIcon = {
                {0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 3
            };
            static const PROPERTYKEY kPkeyRelaunchName = {
                {0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 4
            };
            static const PROPERTYKEY kPkeyAumid = {
                {0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 5
            };
            setWindowPropertyString(store, kPkeyAumid, aumid);
            if (!relaunchCommand.trimmed().isEmpty()) {
                setWindowPropertyString(store, kPkeyRelaunchCmd, relaunchCommand.trimmed());
            }
            if (!displayTitle.trimmed().isEmpty()) {
                setWindowPropertyString(store, kPkeyRelaunchName, displayTitle.trimmed());
            }
            if (!iconResource.isEmpty()) {
                setWindowPropertyString(store, kPkeyRelaunchIcon, iconResource);
            }
            store->Commit();
            store->Release();
        }
    }

    if (!nativeIco.isEmpty() && QFileInfo::exists(nativeIco)) {
        HICON bigIcon = static_cast<HICON>(LoadImageW(
            nullptr,
            reinterpret_cast<LPCWSTR>(nativeIco.utf16()),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_LOADFROMFILE));
        HICON smallIcon = static_cast<HICON>(LoadImageW(
            nullptr,
            reinterpret_cast<LPCWSTR>(nativeIco.utf16()),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_LOADFROMFILE));
        destroyCachedWinIcons(hwnd);
        if (bigIcon) {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, reinterpret_cast<LPARAM>(bigIcon));
        }
        if (smallIcon) {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, reinterpret_cast<LPARAM>(smallIcon));
        }
        if (bigIcon || smallIcon) {
            winIconCache().insert(hwnd, CachedWinIcons{bigIcon, smallIcon});
        }
    }
#elif defined(Q_OS_LINUX)
    Q_UNUSED(displayTitle);
    Q_UNUSED(iconFilePath);
    Q_UNUSED(relaunchCommand);
    const QString desktopId = (appId.trimmed() == QLatin1String("mipo.memory"))
        ? QStringLiteral("mipo-ai")
        : (QStringLiteral("mipo-") + slug);
    QGuiApplication::setDesktopFileName(desktopId);
#if QT_CONFIG(xcb)
    if (QGuiApplication::platformName() == QLatin1String("xcb")) {
        auto *x11App = qGuiApp ? qGuiApp->nativeInterface<QNativeInterface::QX11Application>() : nullptr;
        xcb_connection_t *conn = x11App ? x11App->connection() : nullptr;
        const uint32_t xwin = static_cast<uint32_t>(window->winId());
        if (conn && xwin != 0) {
            auto internFn = reinterpret_cast<XcbInternAtomFn>(dlsym(RTLD_DEFAULT, "xcb_intern_atom"));
            auto replyFn = reinterpret_cast<XcbInternAtomReplyFn>(dlsym(RTLD_DEFAULT, "xcb_intern_atom_reply"));
            auto changePropFn = reinterpret_cast<XcbChangePropertyFn>(dlsym(RTLD_DEFAULT, "xcb_change_property"));
            auto flushFn = reinterpret_cast<XcbFlushFn>(dlsym(RTLD_DEFAULT, "xcb_flush"));
            if (changePropFn && flushFn) {
                const QByteArray idBytes = desktopId.toUtf8();
                QByteArray wmClass;
                wmClass.append(idBytes);
                wmClass.append('\0');
                wmClass.append(idBytes);
                wmClass.append('\0');
                // XCB_PROP_MODE_REPLACE = 0, XCB_ATOM_WM_CLASS = 67, XCB_ATOM_STRING = 31
                changePropFn(conn, 0, xwin, 67u, 31u, 8u, static_cast<uint32_t>(wmClass.size()), wmClass.constData());

                if (internFn && replyFn) {
                    const uint32_t gtkAppAtom = internXcbAtom(conn, internFn, replyFn, "_GTK_APPLICATION_ID");
                    const uint32_t utf8Atom = internXcbAtom(conn, internFn, replyFn, "UTF8_STRING");
                    if (gtkAppAtom != 0 && utf8Atom != 0) {
                        changePropFn(conn, 0, xwin, gtkAppAtom, utf8Atom, 8u, static_cast<uint32_t>(idBytes.size()), idBytes.constData());
                    }
                }
                flushFn(conn);
            }
        }
    }
#endif
#else
    Q_UNUSED(slug);
    Q_UNUSED(displayTitle);
    Q_UNUSED(iconFilePath);
    Q_UNUSED(relaunchCommand);
#endif
}

void clearWindowPlatformIdentity(QWindow *window)
{
#ifdef Q_OS_WIN
    if (!window) return;
    HWND hwnd = reinterpret_cast<HWND>(window->winId());
    if (!hwnd) return;
    if (auto getStore = resolveShGetPropStoreForWindow()) {
        IPropertyStore *store = nullptr;
        if (SUCCEEDED(getStore(hwnd, IID_IPropertyStore, reinterpret_cast<void **>(&store))) && store) {
            static const PROPERTYKEY kKeys[] = {
                {{0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 2},
                {{0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 3},
                {{0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 4},
                {{0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 5},
            };
            for (const PROPERTYKEY &key : kKeys) {
                setWindowPropertyString(store, key, QString());
            }
            store->Commit();
            store->Release();
        }
    }
    destroyCachedWinIcons(hwnd);
#else
    Q_UNUSED(window);
#endif
}

void bringAllNativeWindowsToFront()
{
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        if (!w) continue;
        if (w->type() != Qt::Window) continue;
        if (w->visibility() == QWindow::Minimized) {
            w->showNormal();
        } else if (!w->isVisible()) {
            continue;
        }
        w->raise();
    }
}

void setMacDockIconVisible(bool visible)
{
    Q_UNUSED(visible);
}

void configureMacStatusTray(WindowController *controller,
                            bool visible,
                            const QString &tooltip,
                            const QString &openLabel,
                            const QString &quitLabel,
                            const QString &iconPath)
{
    Q_UNUSED(controller);
    Q_UNUSED(visible);
    Q_UNUSED(tooltip);
    Q_UNUSED(openLabel);
    Q_UNUSED(quitLabel);
    Q_UNUSED(iconPath);
}

void updateMacStatusTrayMenu(WindowController *controller, const QVariantList &items)
{
    Q_UNUSED(controller);
    Q_UNUSED(items);
}

bool isMacStatusTrayVisible()
{
    return false;
}

QSize macStatusTrayIconLogicalSize()
{
    return QSize();
}

bool macStatusTrayHasPersistentMenu()
{
    return false;
}

int macStatusTrayMenuItemCount()
{
    return 0;
}

void simulateMacStatusTrayLeftClick()
{
}
