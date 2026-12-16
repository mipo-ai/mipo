#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/message.h>
#import <objc/runtime.h>

#include "browserhelper.h"

#include <QBuffer>
#include <QGuiApplication>
#include <QImage>
#include <QMetaObject>
#include <QPointer>
#include <QQuickWindow>
#include <QRect>
#include <QWindow>

#include <cmath>
#include "mipo_i18n.h"

static bool openWebInspectorForView(WKWebView *webView, bool toggleIfVisible);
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

using AppNameForUAFn = NSString *(*)(id, SEL);
AppNameForUAFn s_origAppNameForUA = nullptr;

using InitWithFrameConfigFn = id (*)(id, SEL, NSRect, WKWebViewConfiguration *);
InitWithFrameConfigFn s_origInitWithFrameConfig = nullptr;

using WillOpenMenuFn = void (*)(id, SEL, NSMenu *, NSEvent *);
WillOpenMenuFn s_origWillOpenMenu = nullptr;
bool s_willOpenMenuAddedDirect = false;

static char kMipoMenuTargetsAssocKey = 0;
static char kMipoMenuEnhancedAssocKey = 0;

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
    id result = s_origInitWithFrameConfig ? s_origInitWithFrameConfig(self, _cmd, frame, configuration) : self;
    if (result && [result isKindOfClass:[WKWebView class]]) {
        enableDeveloperExtrasForWebView(static_cast<WKWebView *>(result));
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
