#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/message.h>
#import <objc/runtime.h>

#include "browserhelper.h"

#include <QBuffer>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaObject>
#include <QPointer>
#include <QQuickWindow>
#include <QRect>
#include <QStandardPaths>
#include <QSysInfo>
#include <QWindow>

#include <cmath>
#include <mutex>
#include <set>
#include <unordered_map>
#include "mipo_i18n.h"

static bool openWebInspectorForView(WKWebView *webView, bool toggleIfVisible);
static void collectAllWebViews(NSView *view, NSMutableArray<WKWebView *> *out);
static QPointer<BrowserHelper> s_activeBrowserHelper;

@interface MipoWebContextMenuTarget : NSObject
@property (nonatomic, assign) WKWebView *webView;
@property (nonatomic, copy) NSString *actionName;
@property (nonatomic, copy) NSString *payload;
- (void)handleMenuAction:(id)sender;
@end

@implementation MipoWebContextMenuTarget

#if !__has_feature(objc_arc)
- (void)dealloc {
    [_actionName release];
    [_payload release];
    [super dealloc];
}
#endif

- (void)handleMenuAction:(id)sender {
    Q_UNUSED(sender);
    WKWebView *wv = _webView;
    NSString *act = _actionName ? _actionName : @"";
    NSString *pay = _payload ? _payload : @"";

    if ([act isEqualToString:@"go_back"]) {
        if (wv && wv.canGoBack) [wv goBack];
        return;
    }
    if ([act isEqualToString:@"go_forward"]) {
        if (wv && wv.canGoForward) [wv goForward];
        return;
    }
    if ([act isEqualToString:@"reload"]) {
        if (wv) [wv reload];
        return;
    }
    if ([act isEqualToString:@"inspect_element"]) {
        if (wv) {
            const bool opened = openWebInspectorForView(wv, false);
            if (!opened && s_activeBrowserHelper) {
                QPointer<BrowserHelper> helper = s_activeBrowserHelper;
                QMetaObject::invokeMethod(helper.data(), [helper]() {
                    if (helper) emit helper->contextActionRequested(QStringLiteral("toggle_console"), QString());
                }, Qt::QueuedConnection);
            }
        }
        return;
    }
    if ([act isEqualToString:@"copy_url"]) {
        NSString *urlStr = pay.length > 0 ? pay : (wv.URL ? wv.URL.absoluteString : @"");
        if (urlStr.length > 0) {
            NSPasteboard *pb = [NSPasteboard generalPasteboard];
            [pb clearContents];
            [pb setString:urlStr forType:NSPasteboardTypeString];
        }
        if (s_activeBrowserHelper) {
            QPointer<BrowserHelper> helper = s_activeBrowserHelper;
            const QString qUrl = QString::fromNSString(urlStr);
            QMetaObject::invokeMethod(helper.data(), [helper, qUrl]() {
                if (helper) emit helper->contextActionRequested(QStringLiteral("copy_url"), qUrl);
            }, Qt::QueuedConnection);
        }
        return;
    }

    if (s_activeBrowserHelper) {
        QPointer<BrowserHelper> helper = s_activeBrowserHelper;
        const QString qAction = QString::fromNSString(act);
        const QString qPayload = QString::fromNSString(pay);
        QMetaObject::invokeMethod(helper.data(), [helper, qAction, qPayload]() {
            if (helper) emit helper->contextActionRequested(qAction, qPayload);
        }, Qt::QueuedConnection);
    }
}

@end

namespace {

bool s_wkUserAgentHookInstalled = false;
bool s_wkDevExtrasHookInstalled = false;
bool s_wkContextMenuHookInstalled = false;
bool s_wkNavDelegateHookInstalled = false;
bool s_wkVisibilityHookInstalled = false;

using AppNameForUAFn = NSString *(*)(id, SEL);
AppNameForUAFn s_origAppNameForUA = nullptr;

using InitWithFrameConfigFn = id (*)(id, SEL, NSRect, WKWebViewConfiguration *);
InitWithFrameConfigFn s_origInitWithFrameConfig = nullptr;

using WillOpenMenuFn = void (*)(id, SEL, NSMenu *, NSEvent *);
WillOpenMenuFn s_origWillOpenMenu = nullptr;
bool s_willOpenMenuAddedDirect = false;

using SetNavDelegateFn = void (*)(id, SEL, id<WKNavigationDelegate>);
SetNavDelegateFn s_origSetNavDelegate = nullptr;

using SetHiddenFn = void (*)(id, SEL, BOOL);
SetHiddenFn s_origWKSetHidden = nullptr;
bool s_setHiddenAddedDirect = false;

using ViewDidMoveToWindowFn = void (*)(id, SEL);
ViewDidMoveToWindowFn s_origWKViewDidMoveToWindow = nullptr;
bool s_viewDidMoveAddedDirect = false;

NSHashTable<NSWindow *> *s_suppressedWindows = nil;
NSHashTable<NSWindow *> *s_suppressedChildWindows = nil;
NSHashTable<WKWebView *> *s_suppressedWebViews = nil;
NSMapTable<WKWebView *, NSNumber *> *s_desiredHiddenByWebView = nil;

void ensureSuppressionTables() {
    if (!s_suppressedWindows) {
        s_suppressedWindows = [NSHashTable weakObjectsHashTable];
#if !__has_feature(objc_arc)
        [s_suppressedWindows retain];
#endif
    }
    if (!s_suppressedChildWindows) {
        s_suppressedChildWindows = [NSHashTable weakObjectsHashTable];
#if !__has_feature(objc_arc)
        [s_suppressedChildWindows retain];
#endif
    }
    if (!s_suppressedWebViews) {
        s_suppressedWebViews = [NSHashTable weakObjectsHashTable];
#if !__has_feature(objc_arc)
        [s_suppressedWebViews retain];
#endif
    }
    if (!s_desiredHiddenByWebView) {
        s_desiredHiddenByWebView = [NSMapTable weakToStrongObjectsMapTable];
#if !__has_feature(objc_arc)
        [s_desiredHiddenByWebView retain];
#endif
    }
}

bool isWindowChainSuppressed(NSWindow *win) {
    if (!win || !s_suppressedWindows || s_suppressedWindows.count == 0) return false;
    NSWindow *cur = win;
    for (int depth = 0; cur && depth < 6; ++depth) {
        if ([s_suppressedWindows containsObject:cur]) return true;
        cur = cur.parentWindow;
    }
    return false;
}

void callOrigWKSetHidden(id self, BOOL hidden) {
    if (s_setHiddenAddedDirect) {
        struct objc_super sup = { self, class_getSuperclass([WKWebView class]) };
        ((void (*)(struct objc_super *, SEL, BOOL))objc_msgSendSuper)(&sup, @selector(setHidden:), hidden);
    } else if (s_origWKSetHidden) {
        s_origWKSetHidden(self, @selector(setHidden:), hidden);
    } else if ([self isKindOfClass:[NSView class]]) {
        static_cast<NSView *>(self).hidden = hidden;
    }
}

void enforceWebViewSuppressionIfNeeded(WKWebView *wv) {
    if (!wv) return;
    NSWindow *hostWin = wv.window;
    const bool shouldSuppress = (hostWin && isWindowChainSuppressed(hostWin))
        || (!hostWin && s_suppressedWindows && s_suppressedWindows.count > 0);
    if (!shouldSuppress) return;
    ensureSuppressionTables();
    [s_suppressedWebViews addObject:wv];
    callOrigWKSetHidden(wv, YES);
    if (hostWin && hostWin.parentWindow && isWindowChainSuppressed(hostWin.parentWindow)) {
        [s_suppressedChildWindows addObject:hostWin];
        hostWin.alphaValue = 0.0;
        hostWin.ignoresMouseEvents = YES;
    }
}

void syncChildWindowVisibilityFromWebViews(NSWindow *child) {
    if (!child || !child.parentWindow || !child.contentView) return;
    NSMutableArray<WKWebView *> *childViews = [NSMutableArray array];
    collectAllWebViews(child.contentView, childViews);
    if (childViews.count == 0) return;
    bool anyVisible = false;
    for (WKWebView *wv in childViews) {
        NSNumber *desired = s_desiredHiddenByWebView ? [s_desiredHiddenByWebView objectForKey:wv] : nil;
        const BOOL isHidden = desired ? desired.boolValue : wv.isHidden;
        if (!isHidden) {
            anyVisible = true;
            break;
        }
    }
    child.alphaValue = anyVisible ? 1.0 : 0.0;
    child.ignoresMouseEvents = anyVisible ? NO : YES;
}

void mipoWKWebViewSetHidden(id self, SEL _cmd, BOOL hidden) {
    Q_UNUSED(_cmd);
    if ([self isKindOfClass:[WKWebView class]]) {
        WKWebView *wv = static_cast<WKWebView *>(self);
        ensureSuppressionTables();
        [s_desiredHiddenByWebView setObject:@(hidden) forKey:wv];
        NSWindow *hostWin = wv.window;
        if (!hidden && ((hostWin && isWindowChainSuppressed(hostWin))
            || (!hostWin && s_suppressedWindows && s_suppressedWindows.count > 0))) {
            enforceWebViewSuppressionIfNeeded(wv);
            return;
        }
        callOrigWKSetHidden(self, hidden);
        if (hostWin && hostWin.parentWindow && !isWindowChainSuppressed(hostWin)) {
            syncChildWindowVisibilityFromWebViews(hostWin);
        }
        return;
    }
    callOrigWKSetHidden(self, hidden);
}

void mipoWKWebViewViewDidMoveToWindow(id self, SEL _cmd) {
    if (s_viewDidMoveAddedDirect) {
        struct objc_super sup = { self, class_getSuperclass([WKWebView class]) };
        ((void (*)(struct objc_super *, SEL))objc_msgSendSuper)(&sup, _cmd);
    } else if (s_origWKViewDidMoveToWindow) {
        s_origWKViewDidMoveToWindow(self, _cmd);
    }
    if ([self isKindOfClass:[WKWebView class]]) {
        enforceWebViewSuppressionIfNeeded(static_cast<WKWebView *>(self));
    }
}

using DecidePolicy3Fn = void (*)(id, SEL, WKWebView *, WKNavigationAction *, void (^)(WKNavigationActionPolicy));
using DecidePolicy4Fn = void (*)(id, SEL, WKWebView *, WKNavigationAction *, WKWebpagePreferences *, void (^)(WKNavigationActionPolicy, WKWebpagePreferences *));

std::mutex s_navDelegateHookMutex;
std::unordered_map<Class, DecidePolicy3Fn> s_origDecidePolicy3;
std::unordered_map<Class, DecidePolicy4Fn> s_origDecidePolicy4;

bool isAllowedWebScheme(NSString *scheme) {
    if (!scheme || scheme.length == 0) return true;
    NSString *low = scheme.lowercaseString;
    return [low isEqualToString:@"http"]
        || [low isEqualToString:@"https"]
        || [low isEqualToString:@"about"]
        || [low isEqualToString:@"data"]
        || [low isEqualToString:@"blob"]
        || [low isEqualToString:@"file"]
        || [low isEqualToString:@"javascript"]
        || [low isEqualToString:@"qrc"]
        || [low isEqualToString:@"ws"]
        || [low isEqualToString:@"wss"]
        || [low isEqualToString:@"webkit-pdfjs-extension"];
}

bool shouldBlockExternalProtocolNavigation(WKWebView *webView, WKNavigationAction *action) {
    NSURL *url = action ? action.request.URL : nil;
    if (!url) return false;
    NSString *scheme = url.scheme;
    if (isAllowedWebScheme(scheme)) return false;
    if (webView && [WKWebView handlesURLScheme:scheme]) return false;
    if (webView && webView.configuration && [webView.configuration urlSchemeHandlerForURLScheme:scheme] != nil) {
        return false;
    }
    // Block silent script / hidden iframe custom-protocol probes (e.g. Douyin's `bitbrowser://cc/` check)
    // and any custom URL scheme with no registered macOS handler, preventing Finder's unhandled-URL modal.
    const BOOL isExplicitMainFrameClick =
        (action.navigationType == WKNavigationTypeLinkActivated)
        && (action.targetFrame == nil || action.targetFrame.isMainFrame);
    if (!isExplicitMainFrameClick) {
        return true;
    }
    NSURL *handlerApp = [[NSWorkspace sharedWorkspace] URLForApplicationToOpenURL:url];
    return (handlerApp == nil);
}

void mipoDecidePolicyForNavAction3(id self,
                                   SEL _cmd,
                                   WKWebView *webView,
                                   WKNavigationAction *navigationAction,
                                   void (^decisionHandler)(WKNavigationActionPolicy)) {
    if (shouldBlockExternalProtocolNavigation(webView, navigationAction)) {
        if (decisionHandler) decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    DecidePolicy3Fn orig = nullptr;
    {
        std::lock_guard<std::mutex> lock(s_navDelegateHookMutex);
        for (Class cls = object_getClass(self); cls != nil; cls = class_getSuperclass(cls)) {
            auto it = s_origDecidePolicy3.find(cls);
            if (it != s_origDecidePolicy3.end()) {
                orig = it->second;
                break;
            }
        }
    }
    if (orig) {
        orig(self, _cmd, webView, navigationAction, decisionHandler);
    } else if (decisionHandler) {
        decisionHandler(WKNavigationActionPolicyAllow);
    }
}

void mipoDecidePolicyForNavAction4(id self,
                                   SEL _cmd,
                                   WKWebView *webView,
                                   WKNavigationAction *navigationAction,
                                   WKWebpagePreferences *preferences,
                                   void (^decisionHandler)(WKNavigationActionPolicy, WKWebpagePreferences *)) {
    if (shouldBlockExternalProtocolNavigation(webView, navigationAction)) {
        if (decisionHandler) decisionHandler(WKNavigationActionPolicyCancel, preferences);
        return;
    }
    DecidePolicy4Fn orig = nullptr;
    {
        std::lock_guard<std::mutex> lock(s_navDelegateHookMutex);
        for (Class cls = object_getClass(self); cls != nil; cls = class_getSuperclass(cls)) {
            auto it = s_origDecidePolicy4.find(cls);
            if (it != s_origDecidePolicy4.end()) {
                orig = it->second;
                break;
            }
        }
    }
    if (orig) {
        orig(self, _cmd, webView, navigationAction, preferences, decisionHandler);
    } else if (decisionHandler) {
        decisionHandler(WKNavigationActionPolicyAllow, preferences);
    }
}

void hookNavigationDelegateClass(id<WKNavigationDelegate> delegate) {
    if (!delegate) return;
    Class cls = object_getClass(delegate);
    if (!cls) return;
    std::lock_guard<std::mutex> lock(s_navDelegateHookMutex);

    SEL sel3 = @selector(webView:decidePolicyForNavigationAction:decisionHandler:);
    if (s_origDecidePolicy3.find(cls) == s_origDecidePolicy3.end()) {
        if (Method m3 = class_getInstanceMethod(cls, sel3)) {
            IMP cur = method_getImplementation(m3);
            if (cur != reinterpret_cast<IMP>(mipoDecidePolicyForNavAction3)) {
                s_origDecidePolicy3[cls] = reinterpret_cast<DecidePolicy3Fn>(cur);
                if (!class_addMethod(cls, sel3, reinterpret_cast<IMP>(mipoDecidePolicyForNavAction3), method_getTypeEncoding(m3))) {
                    method_setImplementation(m3, reinterpret_cast<IMP>(mipoDecidePolicyForNavAction3));
                }
            }
        }
    }

    SEL sel4 = @selector(webView:decidePolicyForNavigationAction:preferences:decisionHandler:);
    if (s_origDecidePolicy4.find(cls) == s_origDecidePolicy4.end()) {
        if (Method m4 = class_getInstanceMethod(cls, sel4)) {
            IMP cur = method_getImplementation(m4);
            if (cur != reinterpret_cast<IMP>(mipoDecidePolicyForNavAction4)) {
                s_origDecidePolicy4[cls] = reinterpret_cast<DecidePolicy4Fn>(cur);
                if (!class_addMethod(cls, sel4, reinterpret_cast<IMP>(mipoDecidePolicyForNavAction4), method_getTypeEncoding(m4))) {
                    method_setImplementation(m4, reinterpret_cast<IMP>(mipoDecidePolicyForNavAction4));
                }
            }
        }
    }
}

void mipoWKWebViewSetNavigationDelegate(id self, SEL _cmd, id<WKNavigationDelegate> delegate) {
    if (delegate) {
        hookNavigationDelegateClass(delegate);
    }
    if (s_origSetNavDelegate) {
        s_origSetNavDelegate(self, _cmd, delegate);
    }
}

static char kMipoMenuTargetsAssocKey = 0;
static char kMipoMenuEnhancedAssocKey = 0;
static QString s_pendingWebViewPartitionId;

static QString machineCookieVaultDirMac() {
    QByteArray rawMachine = QSysInfo::machineUniqueId();
    if (rawMachine.isEmpty()) {
        rawMachine = QSysInfo::machineHostName().toUtf8();
    }
    const QByteArray digest = QCryptographicHash::hash(
        QByteArrayLiteral("mipo.machine.cookies.v1:") + rawMachine,
        QCryptographicHash::Sha256
    ).toHex().left(16);
    const QString appData = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    const QString baseRoot = !appData.isEmpty()
        ? QDir(appData).filePath(QStringLiteral("automation/browser-sessions"))
        : QDir(QDir::homePath()).filePath(QStringLiteral("Library/Application Support/MIPO/automation/browser-sessions"));
    return QDir(baseRoot).filePath(QStringLiteral("machine_") + QString::fromLatin1(digest));
}

static QString cookieFileForPartitionMac(const QString &partitionId) {
    QString safe = partitionId.trimmed();
    if (safe.isEmpty()) safe = QStringLiteral("default");
    for (QChar &ch : safe) {
        if (!ch.isLetterOrNumber() && ch != QLatin1Char('_') && ch != QLatin1Char('-')) {
            ch = QLatin1Char('_');
        }
    }
    const QString dirPath = machineCookieVaultDirMac();
    QDir().mkpath(dirPath);
    return QDir(dirPath).filePath(safe + QStringLiteral(".json"));
}

static void savePartitionCookiesToDiskMac(const QString &partitionId, NSArray<NSHTTPCookie *> *cookies) {
    if (!cookies) return;
    const QString filePath = cookieFileForPartitionMac(partitionId);
    const double nowSec = static_cast<double>(QDateTime::currentSecsSinceEpoch());
    QJsonArray arr;
    for (NSHTTPCookie *c in cookies) {
        if (!c || !c.name || !c.domain) continue;
        double expSec = 0.0;
        if (c.expiresDate) {
            expSec = [c.expiresDate timeIntervalSince1970];
            if (expSec > 0.0 && expSec < nowSec) continue; // skip already-expired cookies
        }
        QJsonObject obj;
        obj.insert(QStringLiteral("name"), QString::fromNSString(c.name));
        obj.insert(QStringLiteral("value"), c.value ? QString::fromNSString(c.value) : QString());
        obj.insert(QStringLiteral("domain"), QString::fromNSString(c.domain));
        obj.insert(QStringLiteral("path"), c.path ? QString::fromNSString(c.path) : QStringLiteral("/"));
        obj.insert(QStringLiteral("expires"), expSec);
        obj.insert(QStringLiteral("sessionOnly"), c.isSessionOnly ? true : false);
        obj.insert(QStringLiteral("secure"), c.isSecure ? true : false);
        obj.insert(QStringLiteral("httpOnly"), c.isHTTPOnly ? true : false);
        if (@available(macOS 10.15, *)) {
            if (c.sameSitePolicy) {
                obj.insert(QStringLiteral("sameSite"), QString::fromNSString(c.sameSitePolicy));
            }
        }
        arr.append(obj);
    }
    QJsonObject root;
    root.insert(QStringLiteral("partition"), partitionId);
    root.insert(QStringLiteral("savedAtMs"), static_cast<qint64>(QDateTime::currentMSecsSinceEpoch()));
    root.insert(QStringLiteral("cookies"), arr);
    const QByteArray bytes = QJsonDocument(root).toJson(QJsonDocument::Compact);
    const QString tmpPath = filePath + QStringLiteral(".tmp");
    QFile f(tmpPath);
    if (f.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        f.write(bytes);
        f.close();
        f.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
        QFile::remove(filePath);
        QFile::rename(tmpPath, filePath);
        QFile::setPermissions(filePath, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
    }
}

static void restorePartitionCookiesFromDiskMac(const QString &partitionId, WKHTTPCookieStore *cookieStore) {
    if (!cookieStore) return;
    const QString filePath = cookieFileForPartitionMac(partitionId);
    QFile f(filePath);
    if (!f.exists() || !f.open(QIODevice::ReadOnly)) return;
    const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
    f.close();
    if (!doc.isObject()) return;
    const QJsonArray arr = doc.object().value(QStringLiteral("cookies")).toArray();
    if (arr.isEmpty()) return;

    const double nowSec = static_cast<double>(QDateTime::currentSecsSinceEpoch());
    const double fallbackPersistSec = nowSec + 30.0 * 86400.0; // persist session cookies 30d locally on this computer
    for (const QJsonValue &val : arr) {
        if (!val.isObject()) continue;
        const QJsonObject obj = val.toObject();
        const QString name = obj.value(QStringLiteral("name")).toString();
        const QString domain = obj.value(QStringLiteral("domain")).toString();
        if (name.isEmpty() || domain.isEmpty()) continue;
        const QString value = obj.value(QStringLiteral("value")).toString();
        const QString path = obj.value(QStringLiteral("path")).toString(QStringLiteral("/"));
        double expSec = obj.value(QStringLiteral("expires")).toDouble(0.0);
        const bool isSession = obj.value(QStringLiteral("sessionOnly")).toBool(false);
        if (expSec > 0.0 && expSec < nowSec) continue;
        if (isSession || expSec <= 0.0) expSec = fallbackPersistSec;

        NSMutableDictionary<NSHTTPCookiePropertyKey, id> *props = [NSMutableDictionary dictionary];
        props[NSHTTPCookieName] = name.toNSString();
        props[NSHTTPCookieValue] = value.toNSString();
        props[NSHTTPCookieDomain] = domain.toNSString();
        props[NSHTTPCookiePath] = path.toNSString();
        props[NSHTTPCookieExpires] = [NSDate dateWithTimeIntervalSince1970:expSec];
        if (obj.value(QStringLiteral("secure")).toBool(false)) {
            props[NSHTTPCookieSecure] = @"TRUE";
        }
        if (obj.value(QStringLiteral("httpOnly")).toBool(false)) {
            props[@"HttpOnly"] = @"TRUE";
        }
        if (@available(macOS 10.15, *)) {
            const QString sameSite = obj.value(QStringLiteral("sameSite")).toString();
            if (!sameSite.isEmpty()) {
                props[NSHTTPCookieSameSitePolicy] = sameSite.toNSString();
            }
        }
        NSHTTPCookie *cookie = [NSHTTPCookie cookieWithProperties:props];
        if (cookie) {
            [cookieStore setCookie:cookie completionHandler:nil];
        }
    }
}

}  // namespace

@interface MipoPartitionCookieObserver : NSObject <WKHTTPCookieStoreObserver>
@property (nonatomic, copy) NSString *partitionId;
@property (nonatomic, assign) uint64_t saveGeneration;
@end

@implementation MipoPartitionCookieObserver
#if !__has_feature(objc_arc)
- (void)dealloc {
    [_partitionId release];
    [super dealloc];
}
#endif
- (void)cookiesDidChangeInCookieStore:(WKHTTPCookieStore *)cookieStore {
    if (!cookieStore || !self.partitionId || self.partitionId.length == 0) return;
    const uint64_t gen = ++self.saveGeneration;
    NSString *partCopy = [self.partitionId copy];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1200 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
        if (self.saveGeneration != gen) {
#if !__has_feature(objc_arc)
            [partCopy release];
#endif
            return;
        }
        const QString qPart = QString::fromNSString(partCopy);
        [cookieStore getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
            if (cookies && cookies.count > 0) {
                savePartitionCookiesToDiskMac(qPart, cookies);
            }
        }];
#if !__has_feature(objc_arc)
        [partCopy release];
#endif
    });
}
@end

namespace {

static std::mutex s_cookieObserverMutex;
static std::set<QString> s_attachedCookiePartitions;
static NSMutableArray<MipoPartitionCookieObserver *> *s_cookieObservers = nil;

static void ensurePerMachineCookiePersistenceForStore(const QString &partitionId, WKWebsiteDataStore *dataStore) {
    if (partitionId.trimmed().isEmpty() || !dataStore) return;
    WKHTTPCookieStore *cookieStore = dataStore.httpCookieStore;
    if (!cookieStore) return;
    {
        std::lock_guard<std::mutex> lock(s_cookieObserverMutex);
        if (s_attachedCookiePartitions.count(partitionId) > 0) return;
        s_attachedCookiePartitions.insert(partitionId);
    }
    restorePartitionCookiesFromDiskMac(partitionId, cookieStore);
    MipoPartitionCookieObserver *obs = [[MipoPartitionCookieObserver alloc] init];
    obs.partitionId = partitionId.toNSString();
    obs.saveGeneration = 0;
    if (!s_cookieObservers) {
        s_cookieObservers = [[NSMutableArray alloc] init];
    }
    [s_cookieObservers addObject:obs];
    [cookieStore addObserver:obs];
#if !__has_feature(objc_arc)
    [obs release];
#endif
}

static NSUUID *deterministicUuidForPartition(const QString &partitionId) {
    const QString key = partitionId.trimmed();
    if (key.isEmpty()) return nil;
    QByteArray digest = QCryptographicHash::hash((QStringLiteral("mipo.wkdatastore.v1:") + key).toUtf8(),
                                                 QCryptographicHash::Sha256);
    if (digest.size() < 16) return nil;
    unsigned char bytes[16];
    memcpy(bytes, digest.constData(), 16);
    bytes[6] = static_cast<unsigned char>((bytes[6] & 0x0F) | 0x50); // UUID v5
    bytes[8] = static_cast<unsigned char>((bytes[8] & 0x3F) | 0x80); // RFC 4122 variant
    return [[NSUUID alloc] initWithUUIDBytes:bytes];
}

void enableDeveloperExtrasForConfig(WKWebViewConfiguration *config) {
    if (!config || !config.preferences) return;
    @try {
        [config.preferences setValue:@YES forKey:@"developerExtrasEnabled"];
    } @catch (NSException *) {
    }
}

void enableDeveloperExtrasForWebView(WKWebView *webView) {
    if (!webView) return;
    enableDeveloperExtrasForConfig(webView.configuration);
    @try {
        SEL setInspectableSel = @selector(setInspectable:);
        if ([webView respondsToSelector:setInspectableSel]) {
            ((void (*)(id, SEL, BOOL))objc_msgSend)(webView, setInspectableSel, YES);
        }
    } @catch (NSException *) {
    }
}

NSString *mipoApplicationNameForUserAgent(id self, SEL _cmd) {
    NSString *existing = s_origAppNameForUA ? s_origAppNameForUA(self, _cmd) : nil;
    if (existing && existing.length > 0) {
        return existing;
    }
    return @"Version/18.2 Safari/605.1.15";
}

id mipoWKWebViewInitWithFrameConfig(id self, SEL _cmd, NSRect frame, WKWebViewConfiguration *configuration) {
    enableDeveloperExtrasForConfig(configuration);
    if (configuration && !s_pendingWebViewPartitionId.isEmpty()) {
        const QString partition = s_pendingWebViewPartitionId;
        s_pendingWebViewPartitionId.clear();
        if (@available(macOS 14.0, *)) {
            NSUUID *uuid = deterministicUuidForPartition(partition);
            if (uuid) {
                @try {
                    WKWebsiteDataStore *isolatedStore = [WKWebsiteDataStore dataStoreForIdentifier:uuid];
                    if (isolatedStore) {
                        configuration.websiteDataStore = isolatedStore;
                        ensurePerMachineCookiePersistenceForStore(partition, isolatedStore);
                    }
                } @catch (NSException *) {
                }
            }
        }
    }
    id result = s_origInitWithFrameConfig ? s_origInitWithFrameConfig(self, _cmd, frame, configuration) : self;
    if (result && [result isKindOfClass:[WKWebView class]]) {
        WKWebView *created = static_cast<WKWebView *>(result);
        enableDeveloperExtrasForWebView(created);
        enforceWebViewSuppressionIfNeeded(created);
    }
    return result;
}

NSMenuItem *createMenuItem(NSString *title,
                           WKWebView *webView,
                           NSString *actionName,
                           NSString *payload,
                           BOOL enabled,
                           NSMutableArray *targets) {
    MipoWebContextMenuTarget *target = [[MipoWebContextMenuTarget alloc] init];
    target.webView = webView;
    target.actionName = actionName;
    target.payload = payload;
    [targets addObject:target];
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title
                                                  action:@selector(handleMenuAction:)
                                           keyEquivalent:@""];
    item.target = target;
    item.enabled = enabled;
#if !__has_feature(objc_arc)
    [target release];
    return [item autorelease];
#else
    return item;
#endif
}

void mipoWKWebViewWillOpenMenu(id self, SEL _cmd, NSMenu *menu, NSEvent *event) {
    if (s_willOpenMenuAddedDirect) {
        struct objc_super sup = { self, class_getSuperclass([WKWebView class]) };
        ((void (*)(struct objc_super *, SEL, NSMenu *, NSEvent *))objc_msgSendSuper)(&sup, _cmd, menu, event);
    } else if (s_origWillOpenMenu) {
        s_origWillOpenMenu(self, _cmd, menu, event);
    }
    if (!menu || ![self isKindOfClass:[WKWebView class]]) return;
    if (objc_getAssociatedObject(menu, &kMipoMenuEnhancedAssocKey) != nil) return;
    objc_setAssociatedObject(menu, &kMipoMenuEnhancedAssocKey, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);

    WKWebView *webView = static_cast<WKWebView *>(self);
    enableDeveloperExtrasForWebView(webView);

    BOOL hasBack = NO;
    BOOL hasForward = NO;
    BOOL hasReload = NO;
    BOOL hasInspect = NO;
    for (NSMenuItem *item in menu.itemArray) {
        NSString *ident = item.identifier ? item.identifier : @"";
        if ([ident isEqualToString:@"WKMenuItemIdentifierGoBack"]) hasBack = YES;
        else if ([ident isEqualToString:@"WKMenuItemIdentifierGoForward"]) hasForward = YES;
        else if ([ident isEqualToString:@"WKMenuItemIdentifierReload"]) hasReload = YES;
        else if ([ident isEqualToString:@"WKMenuItemIdentifierInspectElement"]) hasInspect = YES;
    }

    NSMutableArray *targets = [NSMutableArray array];
    objc_setAssociatedObject(menu, &kMipoMenuTargetsAssocKey, targets, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    NSString *pageUrl = webView.URL ? webView.URL.absoluteString : @"";

    // Ensure standard Back / Forward / Reload navigation controls appear at the top
    if (!hasBack && !hasForward && !hasReload) {
        NSInteger insertAt = 0;
        [menu insertItem:createMenuItem(mipoTr(QStringLiteral("返回")).toNSString(), webView, @"go_back", @"", webView.canGoBack, targets)
                 atIndex:insertAt++];
        [menu insertItem:createMenuItem(mipoTr(QStringLiteral("前进")).toNSString(), webView, @"go_forward", @"", webView.canGoForward, targets)
                 atIndex:insertAt++];
        [menu insertItem:createMenuItem(mipoTr(QStringLiteral("重新加载")).toNSString(), webView, @"reload", @"", YES, targets)
                 atIndex:insertAt++];
        if (menu.numberOfItems > insertAt) {
            [menu insertItem:[NSMenuItem separatorItem] atIndex:insertAt];
        }
    }

    if (menu.numberOfItems > 0 && !menu.itemArray.lastObject.isSeparatorItem) {
        [menu addItem:[NSMenuItem separatorItem]];
    }

    [menu addItem:createMenuItem(mipoTr(QStringLiteral("复制当前网址")).toNSString(), webView, @"copy_url", pageUrl, pageUrl.length > 0, targets)];
    [menu addItem:createMenuItem(mipoTr(QStringLiteral("查看网页源代码")).toNSString(), webView, @"view_source", pageUrl, pageUrl.length > 0, targets)];
    [menu addItem:createMenuItem(mipoTr(QStringLiteral("网页另存为…")).toNSString(), webView, @"save_page", pageUrl, pageUrl.length > 0, targets)];
    [menu addItem:createMenuItem(mipoTr(QStringLiteral("打印…")).toNSString(), webView, @"print", pageUrl, pageUrl.length > 0, targets)];
    [menu addItem:[NSMenuItem separatorItem]];
    [menu addItem:createMenuItem(mipoTr(QStringLiteral("打开控制台 / 网络")).toNSString(), webView, @"toggle_console", pageUrl, YES, targets)];
    if (!hasInspect) {
        [menu addItem:createMenuItem(mipoTr(QStringLiteral("检查元素 (F12)")).toNSString(), webView, @"inspect_element", pageUrl, YES, targets)];
    }
}

void installDefaultSafariWebViewUserAgent() {
    if (s_wkUserAgentHookInstalled) return;
    Class cls = [WKWebViewConfiguration class];
    if (!cls) return;
    SEL sel = @selector(applicationNameForUserAgent);
    if (Method m = class_getInstanceMethod(cls, sel)) {
        IMP cur = method_getImplementation(m);
        if (cur != reinterpret_cast<IMP>(mipoApplicationNameForUserAgent)) {
            s_origAppNameForUA = reinterpret_cast<AppNameForUAFn>(cur);
            method_setImplementation(m, reinterpret_cast<IMP>(mipoApplicationNameForUserAgent));
        }
        s_wkUserAgentHookInstalled = true;
    }
}

void installWebViewDevExtrasAndMenuHooks() {
    Class wkCls = [WKWebView class];
    if (!wkCls) return;

    if (!s_wkDevExtrasHookInstalled) {
        SEL initSel = @selector(initWithFrame:configuration:);
        if (Method m = class_getInstanceMethod(wkCls, initSel)) {
            IMP cur = method_getImplementation(m);
            if (cur != reinterpret_cast<IMP>(mipoWKWebViewInitWithFrameConfig)) {
                s_origInitWithFrameConfig = reinterpret_cast<InitWithFrameConfigFn>(cur);
                method_setImplementation(m, reinterpret_cast<IMP>(mipoWKWebViewInitWithFrameConfig));
            }
            s_wkDevExtrasHookInstalled = true;
        }
    }

    if (!s_wkContextMenuHookInstalled) {
        SEL menuSel = @selector(willOpenMenu:withEvent:);
        Method m = class_getInstanceMethod(wkCls, menuSel);
        const char *types = m ? method_getTypeEncoding(m) : "v@:@@";
        if (class_addMethod(wkCls, menuSel, reinterpret_cast<IMP>(mipoWKWebViewWillOpenMenu), types)) {
            s_willOpenMenuAddedDirect = true;
            s_wkContextMenuHookInstalled = true;
        } else if (m) {
            IMP cur = method_getImplementation(m);
            if (cur != reinterpret_cast<IMP>(mipoWKWebViewWillOpenMenu)) {
                s_origWillOpenMenu = reinterpret_cast<WillOpenMenuFn>(cur);
                method_setImplementation(m, reinterpret_cast<IMP>(mipoWKWebViewWillOpenMenu));
            }
            s_willOpenMenuAddedDirect = false;
            s_wkContextMenuHookInstalled = true;
        }
    }

    if (!s_wkNavDelegateHookInstalled) {
        SEL navSel = @selector(setNavigationDelegate:);
        if (Method m = class_getInstanceMethod(wkCls, navSel)) {
            IMP cur = method_getImplementation(m);
            if (cur != reinterpret_cast<IMP>(mipoWKWebViewSetNavigationDelegate)) {
                s_origSetNavDelegate = reinterpret_cast<SetNavDelegateFn>(cur);
                method_setImplementation(m, reinterpret_cast<IMP>(mipoWKWebViewSetNavigationDelegate));
            }
            s_wkNavDelegateHookInstalled = true;
        }
    }

    if (!s_wkVisibilityHookInstalled) {
        SEL hiddenSel = @selector(setHidden:);
        Method hm = class_getInstanceMethod(wkCls, hiddenSel);
        const char *hTypes = hm ? method_getTypeEncoding(hm) : "v@:B";
        if (class_addMethod(wkCls, hiddenSel, reinterpret_cast<IMP>(mipoWKWebViewSetHidden), hTypes)) {
            s_setHiddenAddedDirect = true;
        } else if (hm) {
            IMP cur = method_getImplementation(hm);
            if (cur != reinterpret_cast<IMP>(mipoWKWebViewSetHidden)) {
                s_origWKSetHidden = reinterpret_cast<SetHiddenFn>(cur);
                method_setImplementation(hm, reinterpret_cast<IMP>(mipoWKWebViewSetHidden));
            }
            s_setHiddenAddedDirect = false;
        }

        SEL moveSel = @selector(viewDidMoveToWindow);
        Method mm = class_getInstanceMethod(wkCls, moveSel);
        const char *mTypes = mm ? method_getTypeEncoding(mm) : "v@:";
        if (class_addMethod(wkCls, moveSel, reinterpret_cast<IMP>(mipoWKWebViewViewDidMoveToWindow), mTypes)) {
            s_viewDidMoveAddedDirect = true;
        } else if (mm) {
            IMP cur = method_getImplementation(mm);
            if (cur != reinterpret_cast<IMP>(mipoWKWebViewViewDidMoveToWindow)) {
                s_origWKViewDidMoveToWindow = reinterpret_cast<ViewDidMoveToWindowFn>(cur);
                method_setImplementation(mm, reinterpret_cast<IMP>(mipoWKWebViewViewDidMoveToWindow));
            }
            s_viewDidMoveAddedDirect = false;
        }
        s_wkVisibilityHookInstalled = true;
    }
}

WKWebView *findVisibleWebView(NSView *view) {
    if (!view || view.hidden || view.isHiddenOrHasHiddenAncestor) return nil;
    if ([view isKindOfClass:[WKWebView class]]) {
        const NSRect bounds = view.bounds;
        if (bounds.size.width > 10.0 && bounds.size.height > 10.0) {
            return static_cast<WKWebView *>(view);
        }
    }
    for (NSView *subview in view.subviews) {
        if (WKWebView *found = findVisibleWebView(subview)) {
            return found;
        }
    }
    return nil;
}

WKWebView *findWebViewForNSWindow(NSWindow *nsWindow) {
    if (!nsWindow) return nil;
    if (WKWebView *direct = findVisibleWebView(nsWindow.contentView)) {
        return direct;
    }
    for (NSWindow *child in nsWindow.childWindows) {
        if (!child.visible) continue;
        if (WKWebView *nested = findWebViewForNSWindow(child)) {
            return nested;
        }
    }
    return nil;
}

QQuickWindow *resolveQuickWindow(QObject *windowObject) {
    if (auto *qw = qobject_cast<QQuickWindow *>(windowObject)) {
        return qw;
    }
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        if (auto *qw = qobject_cast<QQuickWindow *>(w)) {
            if (qw->isVisible()) return qw;
        }
    }
    return nullptr;
}

QByteArray encodeGrabbedViewport(QQuickWindow *window, qreal x, qreal y, qreal width, qreal height) {
    QImage image = window->grabWindow();
    if (image.isNull()) return {};
    if (width > 1.0 && height > 1.0) {
        const qreal dpr = window->devicePixelRatio();
        const QRect cropRect = QRect(
            static_cast<int>(std::round(x * dpr)),
            static_cast<int>(std::round(y * dpr)),
            static_cast<int>(std::round(width * dpr)),
            static_cast<int>(std::round(height * dpr))
        ).intersected(image.rect());
        if (!cropRect.isEmpty()) {
            image = image.copy(cropRect);
        }
    }
    QByteArray pngBytes;
    QBuffer buffer(&pngBytes);
    if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
        return {};
    }
    return pngBytes.toBase64();
}

}  // namespace

static bool openWebInspectorForView(WKWebView *webView, bool toggleIfVisible) {
    if (!webView) return false;
    enableDeveloperExtrasForWebView(webView);
    @try {
        SEL inspectorSel = NSSelectorFromString(@"_inspector");
        if (![webView respondsToSelector:inspectorSel]) return false;
        id inspector = ((id (*)(id, SEL))objc_msgSend)(webView, inspectorSel);
        if (!inspector) return false;
        SEL isVisibleSel = NSSelectorFromString(@"isVisible");
        SEL closeSel = NSSelectorFromString(@"close");
        SEL showSel = NSSelectorFromString(@"show");
        if (toggleIfVisible && [inspector respondsToSelector:isVisibleSel] && [inspector respondsToSelector:closeSel]) {
            const BOOL vis = ((BOOL (*)(id, SEL))objc_msgSend)(inspector, isVisibleSel);
            if (vis) {
                ((void (*)(id, SEL))objc_msgSend)(inspector, closeSel);
                return true;
            }
        }
        if ([inspector respondsToSelector:showSel]) {
            ((void (*)(id, SEL))objc_msgSend)(inspector, showSel);
            return true;
        }
    } @catch (NSException *) {
    }
    return false;
}

BrowserHelper::BrowserHelper(QObject *parent) : QObject(parent) {
    s_activeBrowserHelper = this;
    installDefaultSafariWebViewUserAgent();
    installWebViewDevExtrasAndMenuHooks();

    if (QGuiApplication::platformName() == QLatin1String("cocoa")) {
        QPointer<BrowserHelper> guardedThis(this);
        id monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
                                                           handler:^NSEvent *(NSEvent *event) {
            if (!guardedThis || !event) return event;
            const NSEventModifierFlags mods = event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask;
            const unsigned short keyCode = event.keyCode;
            const bool isF12 = (keyCode == 111)
                && ((mods & (NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption)) == 0);
            const bool isCmdOptIJ = ((mods & (NSEventModifierFlagCommand | NSEventModifierFlagOption))
                                     == (NSEventModifierFlagCommand | NSEventModifierFlagOption))
                && (keyCode == 34 || keyCode == 38);
            const bool isCmdShiftI = ((mods & (NSEventModifierFlagCommand | NSEventModifierFlagShift))
                                      == (NSEventModifierFlagCommand | NSEventModifierFlagShift))
                && (keyCode == 34);
            if (!isF12 && !isCmdOptIJ && !isCmdShiftI) {
                return event;
            }
            NSWindow *win = event.window ? event.window : [NSApp keyWindow];
            WKWebView *wv = win ? findWebViewForNSWindow(win) : nil;
            if (!wv) {
                // Let Qt/QML handle F12 when no WKWebView is visible (e.g. Terminal or New Tab page).
                return event;
            }
            const bool nativeOpened = openWebInspectorForView(wv, true);
            QMetaObject::invokeMethod(guardedThis.data(), [guardedThis, nativeOpened]() {
                if (guardedThis) emit guardedThis->devToolsShortcutRequested(nativeOpened);
            }, Qt::QueuedConnection);
            return nil;
        }];
#if !__has_feature(objc_arc)
        if (monitor) [monitor retain];
#endif
        m_platformMonitor = reinterpret_cast<void *>(monitor);
    }
}

BrowserHelper::~BrowserHelper() {
    if (s_activeBrowserHelper == this) {
        s_activeBrowserHelper = nullptr;
    }
    if (m_platformMonitor) {
        id monitor = reinterpret_cast<id>(m_platformMonitor);
        [NSEvent removeMonitor:monitor];
#if !__has_feature(objc_arc)
        [monitor release];
#endif
        m_platformMonitor = nullptr;
    }
}

bool BrowserHelper::openDevTools(QObject *windowObject) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) return false;
    NSView *rootView = reinterpret_cast<NSView *>(quickWindow->winId());
    NSWindow *nsWindow = rootView ? rootView.window : nil;
    WKWebView *webView = nsWindow ? findWebViewForNSWindow(nsWindow) : nil;
    if (!webView) return false;
    return openWebInspectorForView(webView, false);
}

void BrowserHelper::captureViewport(QObject *windowObject,
                                    const QString &requestId,
                                    qreal x,
                                    qreal y,
                                    qreal width,
                                    qreal height) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) {
        emit screenshotCaptured(requestId, false, QString(), mipoTr(QStringLiteral("浏览器窗口尚未就绪")));
        return;
    }

    NSView *rootView = reinterpret_cast<NSView *>(quickWindow->winId());
    NSWindow *nsWindow = rootView ? rootView.window : nil;
    WKWebView *webView = nsWindow ? findWebViewForNSWindow(nsWindow) : nil;

    if (webView) {
        QPointer<BrowserHelper> guardedThis(this);
        const QString reqIdCopy = requestId;
        WKSnapshotConfiguration *config = [[WKSnapshotConfiguration alloc] init];
        config.afterScreenUpdates = YES;
        [webView takeSnapshotWithConfiguration:config
                             completionHandler:^(NSImage *snapshotImage, NSError *error) {
            QString base64Png;
            QString errMsg;
            if (error || !snapshotImage) {
                errMsg = error ? QString::fromNSString(error.localizedDescription)
                               : mipoTr(QStringLiteral("无法获取网页截图"));
            } else {
                NSData *tiffData = [snapshotImage TIFFRepresentation];
                NSBitmapImageRep *rep = tiffData ? [NSBitmapImageRep imageRepWithData:tiffData] : nil;
                NSData *pngData = rep ? [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] : nil;
                if (pngData && pngData.length > 0) {
                    const QByteArray raw(static_cast<const char *>(pngData.bytes),
                                         static_cast<qsizetype>(pngData.length));
                    base64Png = QString::fromLatin1(raw.toBase64());
                } else {
                    errMsg = mipoTr(QStringLiteral("PNG 图像编码失败"));
                }
            }
            if (!guardedThis) return;
            const bool ok = errMsg.isEmpty() && !base64Png.isEmpty();
            QMetaObject::invokeMethod(guardedThis.data(),
                                      [guardedThis, reqIdCopy, ok, base64Png, errMsg]() {
                if (guardedThis) {
                    emit guardedThis->screenshotCaptured(reqIdCopy, ok, base64Png, errMsg);
                }
            }, Qt::QueuedConnection);
        }];
#if !__has_feature(objc_arc)
        [config release];
#endif
        return;
    }

    const QByteArray b64 = encodeGrabbedViewport(quickWindow, x, y, width, height);
    if (b64.isEmpty()) {
        emit screenshotCaptured(requestId, false, QString(), mipoTr(QStringLiteral("截取内置浏览器画面失败")));
        return;
    }
    emit screenshotCaptured(requestId, true, QString::fromLatin1(b64), QString());
}

namespace {

bool isAllowedMediaExtMac(const QString &suffix) {
    static const QStringList kAllowed{
        QStringLiteral("mp4"), QStringLiteral("mov"), QStringLiteral("webm"),
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"),
        QStringLiteral("webp"), QStringLiteral("gif")
    };
    return kAllowed.contains(suffix.toLower());
}

QString guessMediaMimeMac(const QString &suffix) {
    const QString s = suffix.toLower();
    if (s == QStringLiteral("mp4")) return QStringLiteral("video/mp4");
    if (s == QStringLiteral("mov")) return QStringLiteral("video/quicktime");
    if (s == QStringLiteral("webm")) return QStringLiteral("video/webm");
    if (s == QStringLiteral("png")) return QStringLiteral("image/png");
    if (s == QStringLiteral("jpg") || s == QStringLiteral("jpeg")) return QStringLiteral("image/jpeg");
    if (s == QStringLiteral("webp")) return QStringLiteral("image/webp");
    if (s == QStringLiteral("gif")) return QStringLiteral("image/gif");
    return QStringLiteral("application/octet-stream");
}

QStringList approvedMediaRootsMac() {
    QStringList roots;
    const QString envDir = QString::fromUtf8(qgetenv("MIPO_MEDIA_OUTPUT_DIR")).trimmed();
    if (!envDir.isEmpty()) roots.append(envDir);
    const QString appData = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    if (!appData.isEmpty()) {
        roots.append(QDir(appData).filePath(QStringLiteral("automation")));
        roots.append(QDir(appData).filePath(QStringLiteral("MIPO-Colab-Outputs")));
    }
    const QString home = QDir::homePath();
    roots.append(QDir(home).filePath(QStringLiteral("Library/Application Support/MIPO/automation")));
    roots.append(QDir(home).filePath(QStringLiteral("Library/Application Support/MIPO/MIPO AI Automation Platform/automation")));
    roots.append(QDir::current().filePath(QStringLiteral("promo/github-factory/output")));
    roots.append(QDir::current().filePath(QStringLiteral("promo/github-factory/.work")));
    return roots;
}

bool isApprovedMediaPathMac(const QString &filePath, QString *canonicalOut) {
    const QFileInfo fi(filePath);
    if (!fi.exists() || !fi.isFile() || fi.isSymLink()) return false;
    if (!isAllowedMediaExtMac(fi.suffix())) return false;
    const QString canon = fi.canonicalFilePath();
    if (canon.isEmpty()) return false;
    for (const QString &rawRoot : approvedMediaRootsMac()) {
        const QFileInfo rfi(rawRoot);
        if (!rfi.exists() || !rfi.isDir()) continue;
        const QString rootCanon = rfi.canonicalFilePath();
        if (rootCanon.isEmpty()) continue;
        if (canon == rootCanon || canon.startsWith(rootCanon + QLatin1Char('/'))) {
            if (canonicalOut) *canonicalOut = canon;
            return true;
        }
    }
    return false;
}

}  // namespace

static void collectVisibleWebViews(NSView *view, NSMutableArray<WKWebView *> *out) {
    if (!view || view.isHidden) return;
    if ([view isKindOfClass:[WKWebView class]]) {
        const NSRect b = view.bounds;
        if (b.size.width > 1.0 && b.size.height > 1.0) {
            [out addObject:static_cast<WKWebView *>(view)];
        }
        return;
    }
    for (NSView *subview in view.subviews) {
        collectVisibleWebViews(subview, out);
    }
}

static void collectAllWebViews(NSView *view, NSMutableArray<WKWebView *> *out) {
    if (!view) return;
    if ([view isKindOfClass:[WKWebView class]]) {
        [out addObject:static_cast<WKWebView *>(view)];
        return;
    }
    for (NSView *subview in view.subviews) {
        collectAllWebViews(subview, out);
    }
}

bool BrowserHelper::setPageZoom(QObject *windowObject, qreal zoomFactor) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) return false;
    NSView *rootView = reinterpret_cast<NSView *>(quickWindow->winId());
    NSWindow *nsWindow = rootView ? rootView.window : nil;
    if (!nsWindow || !nsWindow.contentView) return false;

    const CGFloat clamped = static_cast<CGFloat>(qBound(0.5, zoomFactor, 2.0));
    NSMutableArray<WKWebView *> *views = [NSMutableArray array];
    collectVisibleWebViews(nsWindow.contentView, views);
    for (NSWindow *child in nsWindow.childWindows) {
        if (child.isVisible && child.contentView) {
            collectVisibleWebViews(child.contentView, views);
        }
    }
    if (views.count == 0) return false;
    for (WKWebView *wv in views) {
        if (@available(macOS 11.0, *)) {
            if (std::abs(wv.pageZoom - clamped) > 0.005) {
                wv.pageZoom = clamped;
            }
        }
    }
    return true;
}

void BrowserHelper::prepareNextWebViewPartition(const QString &partitionId) {
    s_pendingWebViewPartitionId = partitionId.trimmed();
}

void BrowserHelper::setWindowWebViewsSuppressed(QObject *windowObject, bool suppressed) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) return;
    NSView *rootView = reinterpret_cast<NSView *>(quickWindow->winId());
    NSWindow *nsWindow = rootView ? rootView.window : nil;
    if (!nsWindow) return;

    ensureSuppressionTables();

    if (suppressed) {
        [s_suppressedWindows addObject:nsWindow];
        NSMutableArray<WKWebView *> *views = [NSMutableArray array];
        if (nsWindow.contentView) collectAllWebViews(nsWindow.contentView, views);
        for (NSWindow *child in nsWindow.childWindows) {
            if (!child.contentView) continue;
            NSMutableArray<WKWebView *> *childViews = [NSMutableArray array];
            collectAllWebViews(child.contentView, childViews);
            if (childViews.count > 0) {
                [views addObjectsFromArray:childViews];
                [s_suppressedChildWindows addObject:child];
                child.alphaValue = 0.0;
                child.ignoresMouseEvents = YES;
            }
        }
        for (WKWebView *wv in views) {
            if (![s_desiredHiddenByWebView objectForKey:wv]) {
                [s_desiredHiddenByWebView setObject:@(wv.isHidden) forKey:wv];
            }
            [s_suppressedWebViews addObject:wv];
            callOrigWKSetHidden(wv, YES);
        }
    } else {
        [s_suppressedWindows removeObject:nsWindow];
        NSArray<WKWebView *> *all = [s_suppressedWebViews allObjects];
        for (WKWebView *wv in all) {
            if (!wv.window || wv.window == nsWindow || wv.window.parentWindow == nsWindow) {
                NSNumber *desired = [s_desiredHiddenByWebView objectForKey:wv];
                const BOOL shouldStayHidden = desired ? desired.boolValue : YES;
                callOrigWKSetHidden(wv, shouldStayHidden);
                [s_suppressedWebViews removeObject:wv];
            }
        }
        NSArray<NSWindow *> *children = [s_suppressedChildWindows allObjects];
        for (NSWindow *child in children) {
            if (child == nsWindow || child.parentWindow == nsWindow) {
                syncChildWindowVisibilityFromWebViews(child);
                [s_suppressedChildWindows removeObject:child];
            }
        }
    }
}

QVariantMap BrowserHelper::dispatchNativeHumanInput(QObject *windowObject,
                                                    const QString &kind,
                                                    qreal vx,
                                                    qreal vy,
                                                    const QVariantMap &opts) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("nativeTrusted"), false}, {QStringLiteral("fallbackToJs"), true}};
    }
    NSView *rootView = reinterpret_cast<NSView *>(quickWindow->winId());
    NSWindow *nsWindow = rootView ? rootView.window : nil;
    WKWebView *webView = nsWindow ? findWebViewForNSWindow(nsWindow) : nil;
    if (!webView || !nsWindow) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("nativeTrusted"), false}, {QStringLiteral("fallbackToJs"), true}};
    }

    // Map viewport CSS coordinates (top-left origin) into NSWindow coordinates without moving the global cursor
    // or stealing focus from other macOS applications. Multiply by WKWebView.pageZoom so zoomed pages stay pixel-accurate.
    CGFloat pz = 1.0;
    if (@available(macOS 11.0, *)) {
        if (webView.pageZoom > 0.1) pz = webView.pageZoom;
    }
    const CGFloat scaledX = (CGFloat)vx * pz;
    const CGFloat scaledY = (CGFloat)vy * pz;
    const NSRect bounds = webView.bounds;
    NSWindow *targetWin = webView.window ? webView.window : nsWindow;
    if (!targetWin || !targetWin.visible
        || scaledX < 0.0 || scaledY < 0.0
        || scaledX > bounds.size.width || scaledY > bounds.size.height) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("nativeTrusted"), false}, {QStringLiteral("fallbackToJs"), true}};
    }
    const CGFloat localY = webView.isFlipped ? scaledY : (bounds.size.height - scaledY);
    const NSPoint localPt = NSMakePoint(scaledX, localY);
    const NSPoint winPt = [webView convertPoint:localPt toView:nil];
    const NSTimeInterval ts = [[NSProcessInfo processInfo] systemUptime];
    const NSInteger winNum = targetWin.windowNumber;

    const QString k = kind.trimmed().toLower();
    if (k == QStringLiteral("move")) {
        NSEvent *mv = [NSEvent mouseEventWithType:NSEventTypeMouseMoved
                                         location:winPt
                                    modifierFlags:0
                                        timestamp:ts
                                     windowNumber:winNum
                                          context:nil
                                      eventNumber:0
                                       clickCount:0
                                         pressure:0.0];
        if (mv) [webView mouseMoved:mv];
        return {{QStringLiteral("ok"), true}, {QStringLiteral("nativeTrusted"), true}, {QStringLiteral("kind"), k}};
    }
    if (k == QStringLiteral("click")) {
        // On macOS AppKit, synthetic mouseDown on an unfocused QtWebView child NSWindow is often consumed
        // as window-focus activation without triggering the page button. Fall back cleanly to DOM click unless key.
        if (!targetWin.isKeyWindow) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("nativeTrusted"), false}, {QStringLiteral("fallbackToJs"), true}};
        }
        NSView *hitView = webView.superview
            ? [webView hitTest:[webView.superview convertPoint:localPt fromView:webView]]
            : nil;
        NSView *dispatchView = hitView ? hitView : webView;
        const int clickCount = qBound(1, opts.value(QStringLiteral("clickCount"), 1).toInt(), 3);
        NSEvent *mv = [NSEvent mouseEventWithType:NSEventTypeMouseMoved
                                         location:winPt
                                    modifierFlags:0
                                        timestamp:ts
                                     windowNumber:winNum
                                          context:nil
                                      eventNumber:0
                                       clickCount:0
                                         pressure:0.0];
        if (mv) [dispatchView mouseMoved:mv];
        NSEvent *down = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
                                           location:winPt
                                      modifierFlags:0
                                          timestamp:ts + 0.015
                                       windowNumber:winNum
                                            context:nil
                                        eventNumber:1
                                         clickCount:clickCount
                                           pressure:1.0];
        NSEvent *up = [NSEvent mouseEventWithType:NSEventTypeLeftMouseUp
                                         location:winPt
                                    modifierFlags:0
                                        timestamp:ts + 0.065
                                     windowNumber:winNum
                                          context:nil
                                      eventNumber:2
                                       clickCount:clickCount
                                         pressure:0.0];
        if (down) [dispatchView mouseDown:down];
        if (up) [dispatchView mouseUp:up];
        return {{QStringLiteral("ok"), true}, {QStringLiteral("nativeTrusted"), true}, {QStringLiteral("kind"), k}};
    }
    if (k == QStringLiteral("key")) {
        const QString ch = opts.value(QStringLiteral("chars")).toString();
        const unsigned short keyCode = static_cast<unsigned short>(opts.value(QStringLiteral("keyCode"), 0).toUInt());
        NSString *nsChars = ch.toNSString();
        NSEvent *kd = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                       location:winPt
                                  modifierFlags:0
                                      timestamp:ts
                                   windowNumber:winNum
                                        context:nil
                                     characters:nsChars
                    charactersIgnoringModifiers:nsChars
                                      isARepeat:NO
                                        keyCode:keyCode];
        NSEvent *ku = [NSEvent keyEventWithType:NSEventTypeKeyUp
                                       location:winPt
                                  modifierFlags:0
                                      timestamp:ts + 0.035
                                   windowNumber:winNum
                                        context:nil
                                     characters:nsChars
                    charactersIgnoringModifiers:nsChars
                                      isARepeat:NO
                                        keyCode:keyCode];
        if (kd) [webView keyDown:kd];
        if (ku) [webView keyUp:ku];
        return {{QStringLiteral("ok"), true}, {QStringLiteral("nativeTrusted"), true}, {QStringLiteral("kind"), k}};
    }

    return {{QStringLiteral("ok"), false}, {QStringLiteral("nativeTrusted"), false}, {QStringLiteral("fallbackToJs"), true}};
}

QVariantMap BrowserHelper::readApprovedMediaChunk(const QString &filePath,
                                                  qint64 offset,
                                                  qint64 maxBytes) {
    QString canonical;
    if (!isApprovedMediaPathMac(filePath, &canonical)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("文件路径不在允许的自动化媒体输出目录内或扩展名不受支持"))}
        };
    }
    QFile f(canonical);
    if (!f.open(QIODevice::ReadOnly)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("无法读取本地媒体文件"))}
        };
    }
    const qint64 totalSize = f.size();
    const qint64 safeOffset = qMax(qint64(0), offset);
    const qint64 chunkCap = qBound(qint64(65536), maxBytes, qint64(1024 * 1024));
    if (safeOffset > totalSize || !f.seek(safeOffset)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("文件读取偏移越界"))}
        };
    }
    const QByteArray bytes = f.read(chunkCap);
    const qint64 nextOffset = safeOffset + bytes.size();
    const QFileInfo fi(canonical);
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("fileName"), fi.fileName()},
        {QStringLiteral("mimeType"), guessMediaMimeMac(fi.suffix())},
        {QStringLiteral("size"), totalSize},
        {QStringLiteral("offset"), safeOffset},
        {QStringLiteral("nextOffset"), nextOffset},
        {QStringLiteral("eof"), nextOffset >= totalSize},
        {QStringLiteral("base64"), QString::fromLatin1(bytes.toBase64())}
    };
}
