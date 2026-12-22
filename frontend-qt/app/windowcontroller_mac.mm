#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <objc/runtime.h>

#include "windowcontroller_platform.h"
#include "windowcontroller.h"
#include "mipo_i18n.h"

#include <QColor>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QMetaObject>
#include <QObject>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QQuickWindow>
#include <QRegion>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QWindow>

#include <algorithm>
#include <cstring>
#include <vector>

static bool hasAnyVisibleTopLevelNormalWindow() {
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        if (!w) continue;
        const Qt::WindowType type = w->type();
        if (type != Qt::Window && type != Qt::Dialog) continue;
        if (!w->isVisible()) continue;
        if (w->visibility() == QWindow::Minimized || w->visibility() == QWindow::Hidden) continue;
        if (isMacNativeMinimized(w)) continue;
        return true;
    }
    return false;
}

@interface MipoMacReopenHandler : NSObject
@property (nonatomic, assign) WindowController *controller;
- (void)handleReopenEvent:(NSAppleEventDescriptor *)event withReplyEvent:(NSAppleEventDescriptor *)replyEvent;
@end

@implementation MipoMacReopenHandler
- (void)handleReopenEvent:(NSAppleEventDescriptor *)event withReplyEvent:(NSAppleEventDescriptor *)replyEvent {
    Q_UNUSED(event);
    Q_UNUSED(replyEvent);
    if (hasAnyVisibleTopLevelNormalWindow()) return;
    QPointer<WindowController> ctrl(_controller);
    if (!ctrl) return;
    QMetaObject::invokeMethod(ctrl.data(), [ctrl]() {
        if (ctrl && !hasAnyVisibleTopLevelNormalWindow()) ctrl->requestActivation(false);
    }, Qt::QueuedConnection);
}
@end

namespace {

class MacWindowObserver;
MacWindowObserver *s_activeReopenOwner = nullptr;
QPointer<WindowController> s_dockReopenController;
bool s_dockReopenHookInstalled = false;
using ShouldHandleReopenFn = BOOL (*)(id, SEL, NSApplication *, BOOL);
ShouldHandleReopenFn s_origShouldHandleReopen = nullptr;

BOOL mipoApplicationShouldHandleReopen(id self, SEL _cmd, NSApplication *sender, BOOL flag) {
    if (!flag && s_dockReopenController && !hasAnyVisibleTopLevelNormalWindow()) {
        QPointer<WindowController> ctrl = s_dockReopenController;
        QMetaObject::invokeMethod(ctrl.data(), [ctrl]() {
            if (ctrl && !hasAnyVisibleTopLevelNormalWindow()) ctrl->requestActivation(false);
        }, Qt::QueuedConnection);
    }
    if (s_origShouldHandleReopen) {
        return s_origShouldHandleReopen(self, _cmd, sender, flag);
    }
    return YES;
}

void installMacDockReopenHook(WindowController *controller) {
    s_dockReopenController = controller;
    if (s_dockReopenHookInstalled || QGuiApplication::platformName() != QLatin1String("cocoa") || !NSApp) {
        return;
    }
    id<NSApplicationDelegate> delegate = [NSApp delegate];
    if (!delegate) return;
    Class cls = object_getClass(delegate);
    if (!cls) return;
    SEL sel = @selector(applicationShouldHandleReopen:hasVisibleWindows:);
    if (Method existing = class_getInstanceMethod(cls, sel)) {
        if (method_getImplementation(existing) != reinterpret_cast<IMP>(mipoApplicationShouldHandleReopen)) {
            s_origShouldHandleReopen = reinterpret_cast<ShouldHandleReopenFn>(method_getImplementation(existing));
            method_setImplementation(existing, reinterpret_cast<IMP>(mipoApplicationShouldHandleReopen));
        }
    } else {
        class_addMethod(cls, sel, reinterpret_cast<IMP>(mipoApplicationShouldHandleReopen), "B@:@B");
    }
    s_dockReopenHookInstalled = true;
}

void hideTrafficLightsAndTitlebar(NSWindow *nsWindow) {
    if (!nsWindow) return;
    static const NSWindowButton kButtons[] = {
        NSWindowCloseButton,
        NSWindowMiniaturizeButton,
        NSWindowZoomButton,
    };
    for (NSWindowButton btnType : kButtons) {
        if (NSButton *btn = [nsWindow standardWindowButton:btnType]) {
            btn.hidden = YES;
            btn.alphaValue = 0.0;
            btn.enabled = NO;
            if (NSView *titlebarView = btn.superview) {
                if (NSView *containerView = titlebarView.superview) {
                    containerView.hidden = YES;
                }
            }
        }
    }
}

void prepareWindowForNativeFullScreen(NSWindow *nsWindow) {
    if (!nsWindow) return;
    nsWindow.styleMask |= NSWindowStyleMaskTitled
                        | NSWindowStyleMaskClosable
                        | NSWindowStyleMaskMiniaturizable
                        | NSWindowStyleMaskResizable
                        | NSWindowStyleMaskFullSizeContentView;
    nsWindow.titleVisibility = NSWindowTitleHidden;
    nsWindow.titlebarAppearsTransparent = YES;
    nsWindow.movableByWindowBackground = NO;
    if (@available(macOS 11.0, *)) {
        nsWindow.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    }
    NSWindowCollectionBehavior behavior = nsWindow.collectionBehavior;
    behavior &= ~NSWindowCollectionBehaviorFullScreenNone;
    behavior |= NSWindowCollectionBehaviorFullScreenPrimary;
    nsWindow.collectionBehavior = behavior;
    hideTrafficLightsAndTitlebar(nsWindow);
}

void restoreBorderlessWindowStyle(NSWindow *nsWindow) {
    if (!nsWindow) return;
    if ((nsWindow.styleMask & NSWindowStyleMaskFullScreen) != 0) return;
    NSWindowStyleMask mask = nsWindow.styleMask;
    mask &= ~(NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView);
    mask |= NSWindowStyleMaskBorderless | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable;
    nsWindow.styleMask = mask;
    nsWindow.movableByWindowBackground = NO;
    nsWindow.hasShadow = YES;
}

NSWindow *resolveNSWindow(QWindow *window) {
    if (!window || QGuiApplication::platformName() != QLatin1String("cocoa")) {
        return nil;
    }
    NSView *view = reinterpret_cast<NSView *>(window->winId());
    return view ? view.window : nil;
}

class MacWindowObserver final : public QObject {
public:
    MacWindowObserver(NSWindow *nsWindow, QQuickWindow *qtWindow, WindowController *controller)
        : QObject(controller), m_nsWindow(nsWindow), m_qtWindow(qtWindow), m_controller(controller) {
        NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
        const QPointer<MacWindowObserver> guardedSelf(this);

        NSArray<NSNotificationName> *names = @[
            NSWindowWillEnterFullScreenNotification,
            NSWindowDidEnterFullScreenNotification,
            NSWindowWillExitFullScreenNotification,
            NSWindowDidExitFullScreenNotification,
            NSWindowDidDeminiaturizeNotification,
        ];

        for (NSNotificationName name in names) {
            id<NSObject> token = [center addObserverForName:name
                                                     object:nsWindow
                                                      queue:[NSOperationQueue mainQueue]
                                                 usingBlock:^(NSNotification *note) {
                if (!guardedSelf) return;
                NSWindow *targetWindow = note.object;
                const QPointer<WindowController> ctrl = guardedSelf->m_controller;
                const QPointer<QQuickWindow> qwin = guardedSelf->m_qtWindow;

                if (name == NSWindowWillEnterFullScreenNotification
                    || name == NSWindowDidEnterFullScreenNotification) {
                    hideTrafficLightsAndTitlebar(targetWindow);
                    if (qwin) qwin->setMask(QRegion());
                    if (ctrl) {
                        QMetaObject::invokeMethod(ctrl.data(), [ctrl]() {
                            if (ctrl) ctrl->setFullScreen(true);
                        }, Qt::QueuedConnection);
                    }
                } else if (name == NSWindowWillExitFullScreenNotification) {
                    hideTrafficLightsAndTitlebar(targetWindow);
                } else if (name == NSWindowDidExitFullScreenNotification) {
                    restoreBorderlessWindowStyle(targetWindow);
                    if (ctrl) {
                        QMetaObject::invokeMethod(ctrl.data(), [ctrl, qwin]() {
                            if (!ctrl) return;
                            ctrl->setFullScreen(false);
                            if (qwin) ctrl->updateWindowMask(qwin);
                        }, Qt::QueuedConnection);
                    }
                } else if (name == NSWindowDidDeminiaturizeNotification) {
                    restoreBorderlessWindowStyle(targetWindow);
                    if (ctrl) {
                        QMetaObject::invokeMethod(ctrl.data(), [ctrl, qwin]() {
                            if (!ctrl || !qwin) return;
                            ctrl->updateWindowMask(qwin);
                            activateNativeWindow(qwin);
                        }, Qt::QueuedConnection);
                    }
                }
            }];
            if (token) {
#if !__has_feature(objc_arc)
                [token retain];
#endif
                m_tokens.push_back(token);
            }
        }

        id<NSObject> activeToken = [center addObserverForName:NSApplicationDidBecomeActiveNotification
                                                      object:nil
                                                       queue:[NSOperationQueue mainQueue]
                                                  usingBlock:^(NSNotification *) {
            if (!guardedSelf) return;
            const QPointer<WindowController> ctrl = guardedSelf->m_controller;
            const QPointer<QQuickWindow> qwin = guardedSelf->m_qtWindow;
            if (!ctrl || !qwin) return;
            if ((!qwin->isVisible() || qwin->visibility() == QWindow::Minimized || isMacNativeMinimized(qwin))
                && !ctrl->shouldSuppressInitialActivation()
                && !hasAnyVisibleTopLevelNormalWindow()) {
                QMetaObject::invokeMethod(ctrl.data(), [ctrl]() {
                    if (ctrl && !hasAnyVisibleTopLevelNormalWindow()) ctrl->requestActivation(false);
                }, Qt::QueuedConnection);
            }
        }];
        if (activeToken) {
#if !__has_feature(objc_arc)
            [activeToken retain];
#endif
            m_tokens.push_back(activeToken);
        }

        id<NSObject> resignToken = [center addObserverForName:NSApplicationDidResignActiveNotification
                                                       object:nil
                                                        queue:[NSOperationQueue mainQueue]
                                                   usingBlock:^(NSNotification *) {
            if (!guardedSelf) return;
            const QPointer<WindowController> ctrl = guardedSelf->m_controller;
            if (ctrl) ctrl->notifyNativeClickOutsidePopups();
        }];
        if (resignToken) {
#if !__has_feature(objc_arc)
            [resignToken retain];
#endif
            m_tokens.push_back(resignToken);
        }

        // Dismiss Qt Popup.Window overlays when clicking anywhere on the main window
        // (including native WKWebView / embedded sub-app views, which otherwise consume
        // AppKit mouse events before Qt Quick's Popup overlay sees them).
        m_mouseMonitor = [NSEvent addLocalMonitorForEventsMatchingMask:
            (NSEventMaskLeftMouseDown | NSEventMaskRightMouseDown | NSEventMaskOtherMouseDown)
            handler:^NSEvent *(NSEvent *event) {
                if (!guardedSelf || !event) return event;
                NSWindow *mainWin = guardedSelf->m_nsWindow;
                if (!mainWin || event.window != mainWin) {
                    return event;
                }
                BOOL shouldDismiss = NO;
                for (NSWindow *child in mainWin.childWindows) {
                    if (child.visible && child != mainWin) {
                        shouldDismiss = YES;
                        break;
                    }
                }
                if (!shouldDismiss && mainWin.contentView) {
                    NSView *hit = [mainWin.contentView hitTest:event.locationInWindow];
                    for (NSView *v = hit; v != nil; v = v.superview) {
                        NSString *clsName = NSStringFromClass([v class]);
                        if ([clsName containsString:@"WKWebView"] || [clsName containsString:@"WKContentView"]) {
                            shouldDismiss = YES;
                            break;
                        }
                    }
                }
                if (shouldDismiss) {
                    const QPointer<WindowController> ctrl = guardedSelf->m_controller;
                    if (ctrl) ctrl->notifyNativeClickOutsidePopups();
                }
                return event;
            }];
#if !__has_feature(objc_arc)
        if (m_mouseMonitor) [m_mouseMonitor retain];
#endif

        installMacDockReopenHook(controller);

        if (!s_activeReopenOwner) {
            m_reopenHandler = [[MipoMacReopenHandler alloc] init];
            m_reopenHandler.controller = controller;
            [[NSAppleEventManager sharedAppleEventManager]
                setEventHandler:m_reopenHandler
                    andSelector:@selector(handleReopenEvent:withReplyEvent:)
                  forEventClass:kCoreEventClass
                     andEventID:kAEReopenApplication];
            s_activeReopenOwner = this;
        }
    }

    ~MacWindowObserver() override {
        if (s_dockReopenController == m_controller) {
            s_dockReopenController = nullptr;
        }
        if (s_activeReopenOwner == this) {
            [[NSAppleEventManager sharedAppleEventManager]
                removeEventHandlerForEventClass:kCoreEventClass
                                     andEventID:kAEReopenApplication];
            s_activeReopenOwner = nullptr;
        }
        if (m_reopenHandler) {
            m_reopenHandler.controller = nil;
#if !__has_feature(objc_arc)
            [m_reopenHandler release];
#endif
            m_reopenHandler = nil;
        }
        if (m_mouseMonitor) {
            [NSEvent removeMonitor:m_mouseMonitor];
#if !__has_feature(objc_arc)
            [m_mouseMonitor release];
#endif
            m_mouseMonitor = nil;
        }
        NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
        for (id<NSObject> token : m_tokens) {
            [center removeObserver:token];
#if !__has_feature(objc_arc)
            [token release];
#endif
        }
        m_tokens.clear();
    }

    NSWindow *nsWindow() const { return m_nsWindow; }
    QQuickWindow *qtWindow() const { return m_qtWindow.data(); }

private:
    NSWindow *m_nsWindow = nil;
    QPointer<QQuickWindow> m_qtWindow;
    QPointer<WindowController> m_controller;
    MipoMacReopenHandler *m_reopenHandler = nil;
    id m_mouseMonitor = nil;
    std::vector<id<NSObject>> m_tokens;
};

}  // namespace

void configureMacNativeWindow(QQuickWindow *window, WindowController *controller) {
    if (!window || !controller) return;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return;
        if ((nsWindow.styleMask & NSWindowStyleMaskFullScreen) == 0 && !nsWindow.isMiniaturized) {
            nsWindow.styleMask |= NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable;
        }
        nsWindow.movableByWindowBackground = NO;
        nsWindow.hasShadow = YES;
        NSWindowCollectionBehavior behavior = nsWindow.collectionBehavior;
        behavior &= ~NSWindowCollectionBehaviorFullScreenNone;
        behavior |= NSWindowCollectionBehaviorFullScreenPrimary;
        nsWindow.collectionBehavior = behavior;

        const bool alreadyObserved = [&]() {
            for (QObject *child : controller->children()) {
                if (auto *existing = dynamic_cast<MacWindowObserver *>(child)) {
                    if (existing->nsWindow() == nsWindow && existing->qtWindow() == window) {
                        return true;
                    }
                }
            }
            return false;
        }();
        if (!alreadyObserved) {
            new MacWindowObserver(nsWindow, window, controller);
        }
        const bool fs = (nsWindow.styleMask & NSWindowStyleMaskFullScreen) != 0;
        controller->setFullScreen(fs);
    }
}

bool toggleMacNativeFullScreen(QWindow *window) {
    if (!window) return false;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return false;
        const bool inFullScreen = (nsWindow.styleMask & NSWindowStyleMaskFullScreen) != 0;
        if (!inFullScreen) {
            window->setMask(QRegion());
            prepareWindowForNativeFullScreen(nsWindow);
        }
        [nsWindow toggleFullScreen:nil];
        return true;
    }
}

bool isMacNativeFullScreen(QWindow *window) {
    if (!window) return false;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return false;
        return (nsWindow.styleMask & NSWindowStyleMaskFullScreen) != 0;
    }
}

bool minimizeMacNativeWindow(QWindow *window) {
    if (!window) return false;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return false;
        if ((nsWindow.styleMask & NSWindowStyleMaskFullScreen) != 0) {
            return true;
        }
        nsWindow.styleMask |= NSWindowStyleMaskMiniaturizable;
        [nsWindow miniaturize:nil];
        if (!nsWindow.isMiniaturized) {
            prepareWindowForNativeFullScreen(nsWindow);
            [nsWindow miniaturize:nil];
        }
        return nsWindow.isMiniaturized;
    }
}

bool deminiaturizeMacNativeWindow(QWindow *window) {
    if (!window) return false;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow || !nsWindow.isMiniaturized) return false;
        [nsWindow deminiaturize:nil];
        restoreBorderlessWindowStyle(nsWindow);
        return true;
    }
}

bool isMacNativeMinimized(QWindow *window) {
    if (!window) return false;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        return nsWindow && nsWindow.isMiniaturized;
    }
}

bool startPlatformWindowMinimized(QWindow *window) {
    if (!window) return false;
    if (QGuiApplication::platformName() != QLatin1String("cocoa")) {
        window->showMinimized();
        return true;
    }
    window->create();
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) {
            window->showMinimized();
            return true;
        }
        nsWindow.styleMask |= NSWindowStyleMaskMiniaturizable;
        const CGFloat prevAlpha = nsWindow.alphaValue;
        nsWindow.alphaValue = 0.0;
        [nsWindow orderBack:nil];
        [nsWindow miniaturize:nil];
        if (!nsWindow.isMiniaturized) {
            prepareWindowForNativeFullScreen(nsWindow);
            [nsWindow miniaturize:nil];
        }
        nsWindow.alphaValue = prevAlpha > 0.01 ? prevAlpha : 1.0;
        return nsWindow.isMiniaturized;
    }
}

qint64 platformSystemIdleMs() {
    const CFTimeInterval secs = CGEventSourceSecondsSinceLastEventType(
        kCGEventSourceStateCombinedSessionState,
        kCGAnyInputEventType);
    if (secs < 0.0) return -1;
    return static_cast<qint64>(secs * 1000.0);
}

void activateNativeWindow(QWindow *window) {
    if (QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        if ([NSApp activationPolicy] != NSApplicationActivationPolicyRegular) {
            [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        }
        [NSApp unhide:nil];
        NSWindow *nsWindow = resolveNSWindow(window);
        if (nsWindow) {
            if (nsWindow.isMiniaturized) {
                [nsWindow deminiaturize:nil];
                restoreBorderlessWindowStyle(nsWindow);
            }
            [nsWindow orderFrontRegardless];
            [nsWindow makeKeyAndOrderFront:nil];
        }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        [[NSRunningApplication currentApplication]
            activateWithOptions:(NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps)];
#pragma clang diagnostic pop
#if defined(__MAC_OS_X_VERSION_MAX_ALLOWED) && __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
        if (@available(macOS 14.0, *)) {
            [NSApp activate];
        } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
        }
#else
        [NSApp activateIgnoringOtherApps:YES];
#endif
        if (nsWindow) {
            [nsWindow makeKeyAndOrderFront:nil];
        }
    }
}

void tagNativeWindowInstance(QWindow *window, const QString &instanceKey) {
    Q_UNUSED(window);
    Q_UNUSED(instanceKey);
}

bool applyNativeWindowFrame(QWindow *window, bool dark, bool active, bool maximizedOrFullScreen) {
    Q_UNUSED(window);
    Q_UNUSED(dark);
    Q_UNUSED(active);
    Q_UNUSED(maximizedOrFullScreen);
    return false;
}

void configureAuxiliaryNativeWindow(QWindow *window, bool dark) {
    if (!window || QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return;
        nsWindow.appearance = [NSAppearance appearanceNamed:(dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua)];
        NSWindowCollectionBehavior behavior = nsWindow.collectionBehavior;
        behavior &= ~NSWindowCollectionBehaviorFullScreenNone;
        behavior |= NSWindowCollectionBehaviorFullScreenPrimary | NSWindowCollectionBehaviorManaged;
        nsWindow.collectionBehavior = behavior;
        nsWindow.excludedFromWindowsMenu = NO;
        nsWindow.restorable = NO;
    }
}

void focusAuxiliaryNativeWindow(QWindow *window) {
    if (!window || QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        [NSApp unhide:nil];
        NSWindow *nsWindow = resolveNSWindow(window);
        if (nsWindow) {
            if (nsWindow.isMiniaturized) {
                [nsWindow deminiaturize:nil];
            }
            [nsWindow orderFrontRegardless];
            [nsWindow makeKeyAndOrderFront:nil];
        }
#if defined(__MAC_OS_X_VERSION_MAX_ALLOWED) && __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
        if (@available(macOS 14.0, *)) {
            [NSApp activate];
        } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
        }
#else
        [NSApp activateIgnoringOtherApps:YES];
#endif
        if (nsWindow) {
            [nsWindow makeKeyAndOrderFront:nil];
        }
    }
}

void applyWindowPlatformIdentity(QWindow *window,
                                 const QString &appId,
                                 const QString &displayTitle,
                                 const QString &iconFilePath,
                                 const QString &relaunchCommand) {
    Q_UNUSED(appId);
    Q_UNUSED(displayTitle);
    Q_UNUSED(iconFilePath);
    Q_UNUSED(relaunchCommand);
    if (!window || QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return;
        nsWindow.excludedFromWindowsMenu = NO;
        NSWindowCollectionBehavior behavior = nsWindow.collectionBehavior;
        behavior &= ~NSWindowCollectionBehaviorFullScreenNone;
        behavior |= NSWindowCollectionBehaviorFullScreenPrimary | NSWindowCollectionBehaviorManaged;
        nsWindow.collectionBehavior = behavior;
        if (nsWindow.title.length > 0) {
            [NSApp addWindowsItem:nsWindow title:nsWindow.title filename:NO];
        }
    }
}

void clearWindowPlatformIdentity(QWindow *window) {
    if (!window || QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        NSWindow *nsWindow = resolveNSWindow(window);
        if (!nsWindow) return;
        [NSApp removeWindowsItem:nsWindow];
    }
}

void bringAllNativeWindowsToFront() {
    if (QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        if ([NSApp activationPolicy] != NSApplicationActivationPolicyRegular) {
            [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        }
        [NSApp unhide:nil];
        [NSApp arrangeInFront:nil];
#if defined(__MAC_OS_X_VERSION_MAX_ALLOWED) && __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
        if (@available(macOS 14.0, *)) {
            [NSApp activate];
        } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
        }
#else
        [NSApp activateIgnoringOtherApps:YES];
#endif
    }
}

void setMacDockIconVisible(bool visible) {
    if (QGuiApplication::platformName() != QLatin1String("cocoa") || !NSApp) return;
    if (visible) {
        @autoreleasepool {
            if ([NSApp activationPolicy] != NSApplicationActivationPolicyRegular) {
                [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
            }
            [NSApp unhide:nil];
#if defined(__MAC_OS_X_VERSION_MAX_ALLOWED) && __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
            if (@available(macOS 14.0, *)) {
                [NSApp activate];
            } else {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
                [NSApp activateIgnoringOtherApps:YES];
#pragma clang diagnostic pop
            }
#else
            [NSApp activateIgnoringOtherApps:YES];
#endif
        }
        return;
    }
    // Defer Accessory policy until after Qt's window->hide() finishes ordering out,
    // and double-check no normal window was reopened before hiding the Dock icon.
    dispatch_async(dispatch_get_main_queue(), ^{
        @autoreleasepool {
            if (!NSApp) return;
            if (hasAnyVisibleTopLevelNormalWindow()) return;
            if ([NSApp activationPolicy] != NSApplicationActivationPolicyAccessory) {
                [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
            }
        }
    });
}

namespace {

NSImage *nsImageFromQImageMultiScale(const QImage &source, CGFloat logicalSize, bool isTemplate) {
    if (source.isNull() || logicalSize <= 0.0) return nil;
    NSImage *image = [[NSImage alloc] initWithSize:NSMakeSize(logicalSize, logicalSize)];
    const int scales[] = {1, 2, 3};
    for (int scale : scales) {
        const int px = std::max(1, static_cast<int>(logicalSize * scale + 0.5));
        QImage scaled = source.scaled(px, px, Qt::KeepAspectRatio, Qt::SmoothTransformation)
                              .convertToFormat(QImage::Format_RGBA8888_Premultiplied);
        if (scaled.isNull()) continue;
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
            initWithBitmapDataPlanes:nullptr
                          pixelsWide:scaled.width()
                          pixelsHigh:scaled.height()
                       bitsPerSample:8
                     samplesPerPixel:4
                            hasAlpha:YES
                            isPlanar:NO
                      colorSpaceName:NSCalibratedRGBColorSpace
                        bitmapFormat:0
                         bytesPerRow:scaled.width() * 4
                        bitsPerPixel:32];
        if (!rep) continue;
        unsigned char *dst = rep.bitmapData;
        const NSInteger dstStride = rep.bytesPerRow;
        const int rowBytes = scaled.width() * 4;
        for (int y = 0; y < scaled.height(); ++y) {
            std::memcpy(dst + y * dstStride, scaled.constScanLine(y), static_cast<size_t>(rowBytes));
        }
        rep.size = NSMakeSize(logicalSize, logicalSize);
        [image addRepresentation:rep];
#if !__has_feature(objc_arc)
        [rep release];
#endif
    }
    [image setTemplate:(isTemplate ? YES : NO)];
#if !__has_feature(objc_arc)
    return [image autorelease];
#else
    return image;
#endif
}

QImage trimTransparentMargins(const QImage &raw) {
    if (raw.isNull()) return raw;
    const QImage rgba = raw.convertToFormat(QImage::Format_RGBA8888);
    int minX = rgba.width();
    int minY = rgba.height();
    int maxX = -1;
    int maxY = -1;
    for (int y = 0; y < rgba.height(); ++y) {
        const uchar *row = rgba.constScanLine(y);
        for (int x = 0; x < rgba.width(); ++x) {
            if (row[x * 4 + 3] > 8) {
                if (x < minX) minX = x;
                if (x > maxX) maxX = x;
                if (y < minY) minY = y;
                if (y > maxY) maxY = y;
            }
        }
    }
    if (maxX < minX || maxY < minY) return rgba;
    const int cropW = maxX - minX + 1;
    const int cropH = maxY - minY + 1;
    const int side = std::max(cropW, cropH);
    const int cx = std::max(0, minX - (side - cropW) / 2);
    const int cy = std::max(0, minY - (side - cropH) / 2);
    const int w = std::min(side, rgba.width() - cx);
    const int h = std::min(side, rgba.height() - cy);
    return rgba.copy(cx, cy, w, h);
}

NSImage *buildMacMenuBarIconImage(const QString &iconPath = QString()) {
    QImage source;
    QString customPath = iconPath.trimmed();
    if (customPath.startsWith(QStringLiteral("file://"), Qt::CaseInsensitive)) {
        customPath = QUrl(customPath).toLocalFile();
    }
    if (!customPath.isEmpty() && (customPath.startsWith(QStringLiteral(":/")) || QFileInfo::exists(customPath))) {
        source.load(customPath);
    }
    if (source.isNull()) {
        source.load(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-logo.png"));
    }
    if (source.isNull()) {
        source.load(QStringLiteral(":/qt/qml/MipoAi/assets/mipo-ai.png"));
    }
    if (source.isNull()) {
        // Fallback so off-bundle unit tests still get a clean 20x20pt brand glyph.
        source = QImage(128, 128, QImage::Format_RGBA8888_Premultiplied);
        source.fill(Qt::transparent);
        QPainter painter(&source);
        painter.setRenderHint(QPainter::Antialiasing, true);
        QPainterPath tile;
        tile.addRoundedRect(QRectF(4, 4, 120, 120), 28, 28);
        painter.fillPath(tile, QColor(QStringLiteral("#131C3A")));
        painter.setPen(Qt::NoPen);
        painter.setBrush(Qt::white);
        painter.drawEllipse(QRectF(40, 40, 48, 48));
    } else {
        source = trimTransparentMargins(source);
    }
    // 20x20pt fills the 22pt macOS menu bar cleanly (1pt top/bottom margin) and matches
    // neighboring menu bar icons at 2x/3x Retina sharpness.
    return nsImageFromQImageMultiScale(source, 20.0, false);
}

NSImage *buildMacMenuItemIcon(const QVariantMap &spec) {
    const QString iconPathRaw = spec.value(QStringLiteral("iconPath")).toString().trimmed();
    if (!iconPathRaw.isEmpty()) {
        QString localPath = iconPathRaw;
        if (localPath.startsWith(QStringLiteral("file://"), Qt::CaseInsensitive)) {
            localPath = QUrl(localPath).toLocalFile();
        }
        if (localPath.startsWith(QStringLiteral(":/")) || QFileInfo::exists(localPath)) {
            QImage loaded(localPath);
            if (!loaded.isNull()) {
                return nsImageFromQImageMultiScale(trimTransparentMargins(loaded), 16.0, false);
            }
        }
    }

    const QString accentHex = spec.value(QStringLiteral("accentColor")).toString().trimmed();
    const QString badgeLetter = spec.value(QStringLiteral("badgeLetter")).toString().trimmed().left(1).toUpper();
    if (!accentHex.isEmpty()) {
        QColor color(accentHex);
        if (color.isValid()) {
            QImage canvas(64, 64, QImage::Format_RGBA8888_Premultiplied);
            canvas.fill(Qt::transparent);
            QPainter p(&canvas);
            p.setRenderHint(QPainter::Antialiasing, true);
            QPainterPath path;
            path.addRoundedRect(QRectF(4, 4, 56, 56), 15, 15);
            QLinearGradient grad(0, 0, 64, 64);
            grad.setColorAt(0.0, color.lighter(118));
            grad.setColorAt(1.0, color.darker(118));
            p.fillPath(path, grad);
            p.setPen(QPen(QColor(255, 255, 255, 55), 2.0));
            p.drawPath(path);
            if (!badgeLetter.isEmpty()) {
                QFont f = p.font();
                f.setPixelSize(31);
                f.setBold(true);
                p.setFont(f);
                p.setPen(Qt::white);
                p.drawText(QRectF(4, 4, 56, 56), Qt::AlignCenter, badgeLetter);
            }
            return nsImageFromQImageMultiScale(canvas, 16.0, false);
        }
    }

    const QString symbolName = spec.value(QStringLiteral("symbol")).toString().trimmed();
    if (!symbolName.isEmpty()) {
        if (@available(macOS 11.0, *)) {
            NSImage *sym = [NSImage imageWithSystemSymbolName:symbolName.toNSString()
                                     accessibilityDescription:nil];
            if (sym) {
                [sym setTemplate:YES];
                return sym;
            }
        }
    }
    return nil;
}

}  // namespace

@interface MipoMacMenuActionPayload : NSObject {
@public
    QString action;
    QVariantMap payload;
}
@end

@implementation MipoMacMenuActionPayload
@end

@interface MipoMacStatusTray : NSObject <NSMenuDelegate> {
    QPointer<WindowController> _controller;
    NSStatusItem *_statusItem;
    NSMenu *_contextMenu;
    BOOL _menuVisible;
    QString _fallbackOpenLabel;
    QString _fallbackQuitLabel;
    QString _iconPath;
    BOOL _hasCustomMenu;
}
@property (nonatomic, readonly) NSStatusItem *statusItem;
@property (nonatomic, readonly) NSMenu *contextMenu;
- (void)configureForController:(WindowController *)controller
                       tooltip:(const QString &)tooltip
                     openLabel:(const QString &)openLabel
                     quitLabel:(const QString &)quitLabel
                      iconPath:(const QString &)iconPath;
- (void)updateMenuItems:(const QVariantList &)items;
- (void)handleStatusButtonClick:(id)sender;
- (void)simulateLeftClick;
- (void)teardown;
@end

@implementation MipoMacStatusTray

- (NSStatusItem *)statusItem {
    return _statusItem;
}

- (NSMenu *)contextMenu {
    return _contextMenu;
}

- (void)dealloc {
    [self teardown];
#if !__has_feature(objc_arc)
    [super dealloc];
#endif
}

- (void)ensureStatusItem {
    if (!_statusItem) {
        NSStatusItem *item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
#if !__has_feature(objc_arc)
        _statusItem = [item retain];
#else
        _statusItem = item;
#endif
        if (NSStatusBarButton *btn = _statusItem.button) {
            btn.image = buildMacMenuBarIconImage();
            btn.imagePosition = NSImageOnly;
            btn.imageScaling = NSImageScaleProportionallyDown;
            btn.target = self;
            btn.action = @selector(handleStatusButtonClick:);
            [btn sendActionOn:(NSEventMaskLeftMouseUp | NSEventMaskRightMouseUp)];
        }
        // Keep statusItem.menu nil at rest so left-click triggers our action directly
        // instead of popping up the context menu.
        _statusItem.menu = nil;
    }
    if (!_contextMenu) {
        _contextMenu = [[NSMenu alloc] initWithTitle:@""];
        _contextMenu.autoenablesItems = NO;
        _contextMenu.delegate = self;
    }
}

- (void)rebuildFallbackMenu {
    if (!_contextMenu) return;
    [_contextMenu removeAllItems];
    QVariantList items;
    items.append(QVariantMap{
        {QStringLiteral("type"), QStringLiteral("item")},
        {QStringLiteral("title"), _fallbackOpenLabel.isEmpty() ? mipoTr(QStringLiteral("打开 MIPO")) : _fallbackOpenLabel},
        {QStringLiteral("action"), QStringLiteral("open")},
        {QStringLiteral("symbol"), QStringLiteral("macwindow")}
    });
    items.append(QVariantMap{{QStringLiteral("type"), QStringLiteral("separator")}});
    items.append(QVariantMap{
        {QStringLiteral("type"), QStringLiteral("item")},
        {QStringLiteral("title"), _fallbackQuitLabel.isEmpty() ? mipoTr(QStringLiteral("退出 MIPO")) : _fallbackQuitLabel},
        {QStringLiteral("action"), QStringLiteral("quit")},
        {QStringLiteral("symbol"), QStringLiteral("power")}
    });
    [self populateMenu:_contextMenu withItems:items];
}

- (void)populateMenu:(NSMenu *)menu withItems:(const QVariantList &)items {
    if (!menu) return;
    [menu removeAllItems];
    for (const QVariant &entryVar : items) {
        const QVariantMap spec = entryVar.toMap();
        const QString type = spec.value(QStringLiteral("type"), QStringLiteral("item")).toString();

        if (type == QStringLiteral("separator")) {
            [menu addItem:[NSMenuItem separatorItem]];
            continue;
        }

        const QString title = spec.value(QStringLiteral("title")).toString();
        if (type == QStringLiteral("header")) {
            if (@available(macOS 14.0, *)) {
                NSMenuItem *hdr = [NSMenuItem sectionHeaderWithTitle:title.toNSString()];
                [menu addItem:hdr];
            } else {
                NSMenuItem *hdr = [[NSMenuItem alloc] initWithTitle:title.toNSString() action:nil keyEquivalent:@""];
                hdr.enabled = NO;
                [menu addItem:hdr];
#if !__has_feature(objc_arc)
                [hdr release];
#endif
            }
            continue;
        }

        if (type == QStringLiteral("submenu")) {
            NSMenuItem *subItem = [[NSMenuItem alloc] initWithTitle:title.toNSString() action:nil keyEquivalent:@""];
            subItem.enabled = spec.value(QStringLiteral("enabled"), true).toBool();
            if (NSImage *icon = buildMacMenuItemIcon(spec)) {
                subItem.image = icon;
            }
            NSMenu *childMenu = [[NSMenu alloc] initWithTitle:title.toNSString()];
            childMenu.autoenablesItems = NO;
            [self populateMenu:childMenu withItems:spec.value(QStringLiteral("children")).toList()];
            subItem.submenu = childMenu;
            [menu addItem:subItem];
#if !__has_feature(objc_arc)
            [childMenu release];
            [subItem release];
#endif
            continue;
        }

        const bool enabled = spec.value(QStringLiteral("enabled"), true).toBool();
        const QString action = spec.value(QStringLiteral("action")).toString();
        const QVariantMap payload = spec.value(QStringLiteral("payload")).toMap();

        NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title.toNSString()
                                                      action:(enabled && !action.isEmpty() ? @selector(handleMenuAction:) : nil)
                                               keyEquivalent:@""];
        item.enabled = enabled && !action.isEmpty();
        if (item.enabled) {
            item.target = self;
            MipoMacMenuActionPayload *box = [[MipoMacMenuActionPayload alloc] init];
            box->action = action;
            box->payload = payload;
            item.representedObject = box;
#if !__has_feature(objc_arc)
            [box release];
#endif
        }
        const QString tooltip = spec.value(QStringLiteral("tooltip")).toString();
        if (!tooltip.isEmpty()) {
            item.toolTip = tooltip.toNSString();
        }
        if (NSImage *icon = buildMacMenuItemIcon(spec)) {
            item.image = icon;
        }
        [menu addItem:item];
#if !__has_feature(objc_arc)
        [item release];
#endif
    }
}

- (void)configureForController:(WindowController *)controller
                       tooltip:(const QString &)tooltip
                     openLabel:(const QString &)openLabel
                     quitLabel:(const QString &)quitLabel
                      iconPath:(const QString &)iconPath {
    _controller = controller;
    _fallbackOpenLabel = openLabel;
    _fallbackQuitLabel = quitLabel;
    const bool iconChanged = (_iconPath != iconPath);
    _iconPath = iconPath;
    [self ensureStatusItem];
    if (_statusItem && _statusItem.button) {
        if (iconChanged || !_statusItem.button.image) {
            _statusItem.button.image = buildMacMenuBarIconImage(_iconPath);
        }
        const QString tip = tooltip.trimmed().isEmpty() ? QStringLiteral("MIPO HUB") : tooltip.trimmed();
        _statusItem.button.toolTip = tip.toNSString();
    }
    if (!_hasCustomMenu) {
        [self rebuildFallbackMenu];
    }
}

- (void)updateMenuItems:(const QVariantList &)items {
    if (!_contextMenu) return;
    _hasCustomMenu = !items.isEmpty();
    if (_hasCustomMenu) {
        [self populateMenu:_contextMenu withItems:items];
    } else {
        [self rebuildFallbackMenu];
    }
}

- (void)dispatchOpen {
    QPointer<WindowController> ctrl = _controller;
    if (!ctrl) return;
    QMetaObject::invokeMethod(ctrl.data(), [ctrl]() {
        if (ctrl) ctrl->notifyMacTrayOpenRequested();
    }, Qt::QueuedConnection);
}

- (void)handleMenuAction:(id)sender {
    if (![sender isKindOfClass:[NSMenuItem class]]) return;
    NSMenuItem *item = (NSMenuItem *)sender;
    if (![item.representedObject isKindOfClass:[MipoMacMenuActionPayload class]]) return;
    MipoMacMenuActionPayload *box = (MipoMacMenuActionPayload *)item.representedObject;
    const QString action = box->action;
    const QVariantMap payload = box->payload;
    if (_contextMenu) {
        [_contextMenu cancelTrackingWithoutAnimation];
    }
    _menuVisible = NO;
    if (_statusItem) {
        _statusItem.menu = nil;
    }
    QPointer<WindowController> ctrl = _controller;
    if (!ctrl || action.isEmpty()) return;
    QMetaObject::invokeMethod(ctrl.data(), [ctrl, action, payload]() {
        if (!ctrl) return;
        if (action == QStringLiteral("open")) {
            ctrl->notifyMacTrayOpenRequested();
        } else if (action == QStringLiteral("quit")) {
            ctrl->notifyMacTrayQuitRequested();
        } else {
            ctrl->notifyMacTrayActionTriggered(action, payload);
        }
    }, Qt::QueuedConnection);
}

- (void)showContextMenu {
    if (!_statusItem || !_statusItem.button || !_contextMenu) return;
    if (_menuVisible) {
        [_contextMenu cancelTrackingWithoutAnimation];
        _menuVisible = NO;
        _statusItem.menu = nil;
        return;
    }
    if (_controller) {
        _controller->notifyMacTrayMenuOpening();
    }
    _menuVisible = NO;
    _statusItem.menu = _contextMenu;
    [_statusItem.button performClick:nil];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!self->_menuVisible && self->_statusItem) {
            self->_statusItem.menu = nil;
        }
    });
}

- (void)handleStatusButtonClick:(id)sender {
    Q_UNUSED(sender);
    NSEvent *event = [NSApp currentEvent];
    const NSEventType type = event ? event.type : NSEventTypeLeftMouseUp;
    const NSEventModifierFlags mods = event ? event.modifierFlags : 0;
    const BOOL isContextClick =
        (type == NSEventTypeRightMouseDown || type == NSEventTypeRightMouseUp)
        || ((type == NSEventTypeLeftMouseDown || type == NSEventTypeLeftMouseUp)
            && (mods & NSEventModifierFlagControl) != 0);

    if (isContextClick) {
        [self showContextMenu];
        return;
    }
    if (_statusItem) {
        _statusItem.menu = nil;
    }
    [self dispatchOpen];
}

- (void)simulateLeftClick {
    if (_statusItem) {
        _statusItem.menu = nil;
    }
    [self dispatchOpen];
}

- (void)menuWillOpen:(NSMenu *)menu {
    Q_UNUSED(menu);
    _menuVisible = YES;
}

- (void)menuDidClose:(NSMenu *)menu {
    Q_UNUSED(menu);
    _menuVisible = NO;
    if (_statusItem) {
        _statusItem.menu = nil;
    }
}

- (void)teardown {
    _controller = nullptr;
    _menuVisible = NO;
    _hasCustomMenu = NO;
    if (_statusItem) {
        _statusItem.menu = nil;
    }
    if (_contextMenu) {
        [_contextMenu cancelTrackingWithoutAnimation];
        _contextMenu.delegate = nil;
#if !__has_feature(objc_arc)
        [_contextMenu release];
#endif
        _contextMenu = nil;
    }
    if (_statusItem) {
        if (_statusItem.button) {
            _statusItem.button.target = nil;
            _statusItem.button.action = nil;
        }
        [[NSStatusBar systemStatusBar] removeStatusItem:_statusItem];
#if !__has_feature(objc_arc)
        [_statusItem release];
#endif
        _statusItem = nil;
    }
}

@end

namespace {
MipoMacStatusTray *s_macStatusTray = nil;
WindowController *s_macStatusTrayOwner = nullptr;
}  // namespace

void configureMacStatusTray(WindowController *controller,
                            bool visible,
                            const QString &tooltip,
                            const QString &openLabel,
                            const QString &quitLabel,
                            const QString &iconPath) {
    if (QGuiApplication::platformName() != QLatin1String("cocoa") || !NSApp) return;
    @autoreleasepool {
        if (!visible) {
            if (s_macStatusTray && (!controller || s_macStatusTrayOwner == controller)) {
                [s_macStatusTray teardown];
#if !__has_feature(objc_arc)
                [s_macStatusTray release];
#endif
                s_macStatusTray = nil;
                s_macStatusTrayOwner = nullptr;
            }
            return;
        }
        if (!s_macStatusTray) {
            s_macStatusTray = [[MipoMacStatusTray alloc] init];
        }
        s_macStatusTrayOwner = controller;
        [s_macStatusTray configureForController:controller
                                        tooltip:tooltip
                                      openLabel:openLabel
                                      quitLabel:quitLabel
                                       iconPath:iconPath];
    }
}

void updateMacStatusTrayMenu(WindowController *controller, const QVariantList &items) {
    if (QGuiApplication::platformName() != QLatin1String("cocoa") || !NSApp) return;
    if (!s_macStatusTray || (controller && s_macStatusTrayOwner && s_macStatusTrayOwner != controller)) return;
    @autoreleasepool {
        [s_macStatusTray updateMenuItems:items];
    }
}

bool isMacStatusTrayVisible() {
    return s_macStatusTray != nil && s_macStatusTray.statusItem != nil;
}

QSize macStatusTrayIconLogicalSize() {
    if (!s_macStatusTray || !s_macStatusTray.statusItem || !s_macStatusTray.statusItem.button
        || !s_macStatusTray.statusItem.button.image) {
        return QSize();
    }
    const NSSize sz = s_macStatusTray.statusItem.button.image.size;
    return QSize(static_cast<int>(sz.width + 0.5), static_cast<int>(sz.height + 0.5));
}

bool macStatusTrayHasPersistentMenu() {
    return s_macStatusTray != nil && s_macStatusTray.statusItem != nil && s_macStatusTray.statusItem.menu != nil;
}

int macStatusTrayMenuItemCount() {
    return (s_macStatusTray && s_macStatusTray.contextMenu)
        ? static_cast<int>(s_macStatusTray.contextMenu.numberOfItems)
        : 0;
}

void simulateMacStatusTrayLeftClick() {
    if (!s_macStatusTray) return;
    @autoreleasepool {
        [s_macStatusTray simulateLeftClick];
    }
}
