#include "standaloneapp_platform.h"
#include "mipo_i18n.h"

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <objc/runtime.h>

#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QProcess>
#include <QRegularExpression>
#include <QThread>
#include <QWindow>

namespace {

struct MacStandaloneAppCallbacks {
    QPointer<QObject> owner;
    std::function<void()> onNewWindow;
    std::function<void()> onOpenProjectWindow;
    std::function<void()> onBringAllToFront;
    std::function<void()> onReopenApp;
};

MacStandaloneAppCallbacks *s_macStandaloneCallbacks = nullptr;

void invokeCallbackSafe(const std::function<void()> &fn)
{
    if (!s_macStandaloneCallbacks || !s_macStandaloneCallbacks->owner || !fn) return;
    QPointer<QObject> owner = s_macStandaloneCallbacks->owner;
    QMetaObject::invokeMethod(owner.data(), [owner, fn]() {
        if (owner && fn) fn();
    }, Qt::QueuedConnection);
}

bool hasAnyVisibleAppWindow()
{
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        if (!w) continue;
        if (w->type() != Qt::Window && w->type() != Qt::Dialog) continue;
        if (!w->isVisible()) continue;
        if (w->visibility() == QWindow::Minimized || w->visibility() == QWindow::Hidden) continue;
        return true;
    }
    return false;
}

} // namespace

@interface MipoStandaloneMacActionTarget : NSObject
- (void)actionNewWindow:(id)sender;
- (void)actionOpenProjectWindow:(id)sender;
- (void)actionBringAllToFront:(id)sender;
- (void)handleReopenEvent:(NSAppleEventDescriptor *)event withReplyEvent:(NSAppleEventDescriptor *)replyEvent;
@end

@implementation MipoStandaloneMacActionTarget

- (void)actionNewWindow:(id)sender
{
    Q_UNUSED(sender);
    if (s_macStandaloneCallbacks) invokeCallbackSafe(s_macStandaloneCallbacks->onNewWindow);
}

- (void)actionOpenProjectWindow:(id)sender
{
    Q_UNUSED(sender);
    if (s_macStandaloneCallbacks) invokeCallbackSafe(s_macStandaloneCallbacks->onOpenProjectWindow);
}

- (void)actionBringAllToFront:(id)sender
{
    Q_UNUSED(sender);
    [NSApp arrangeInFront:nil];
    if (s_macStandaloneCallbacks) invokeCallbackSafe(s_macStandaloneCallbacks->onBringAllToFront);
}

- (void)handleReopenEvent:(NSAppleEventDescriptor *)event withReplyEvent:(NSAppleEventDescriptor *)replyEvent
{
    Q_UNUSED(event);
    Q_UNUSED(replyEvent);
    if (hasAnyVisibleAppWindow()) return;
    if (s_macStandaloneCallbacks) invokeCallbackSafe(s_macStandaloneCallbacks->onReopenApp);
}

@end

namespace {

MipoStandaloneMacActionTarget *s_actionTarget = nil;
bool s_dockMenuHookInstalled = false;
bool s_reopenHookInstalled = false;
using ShouldHandleReopenFn = BOOL (*)(id, SEL, NSApplication *, BOOL);
ShouldHandleReopenFn s_origStandaloneReopen = nullptr;

NSMenu *mipoStandaloneDockMenu(id self, SEL _cmd, NSApplication *sender)
{
    Q_UNUSED(self);
    Q_UNUSED(_cmd);
    Q_UNUSED(sender);
    if (!s_actionTarget) return nil;

    NSMenu *dockMenu = [[NSMenu alloc] initWithTitle:@""];
    NSMenuItem *newWinItem = [[NSMenuItem alloc]
        initWithTitle:mipoTr(QStringLiteral("新建窗口")).toNSString()
               action:@selector(actionNewWindow:)
        keyEquivalent:@""];
    newWinItem.target = s_actionTarget;
    [dockMenu addItem:newWinItem];

    NSMenuItem *openProjItem = [[NSMenuItem alloc]
        initWithTitle:mipoTr(QStringLiteral("在新窗口打开项目…")).toNSString()
               action:@selector(actionOpenProjectWindow:)
        keyEquivalent:@""];
    openProjItem.target = s_actionTarget;
    [dockMenu addItem:openProjItem];

    [dockMenu addItem:[NSMenuItem separatorItem]];

    NSMenuItem *bringFrontItem = [[NSMenuItem alloc]
        initWithTitle:mipoTr(QStringLiteral("前置所有窗口")).toNSString()
               action:@selector(actionBringAllToFront:)
        keyEquivalent:@""];
    bringFrontItem.target = s_actionTarget;
    [dockMenu addItem:bringFrontItem];

#if !__has_feature(objc_arc)
    [newWinItem release];
    [openProjItem release];
    [bringFrontItem release];
    return [dockMenu autorelease];
#else
    return dockMenu;
#endif
}

BOOL mipoStandaloneShouldHandleReopen(id self, SEL _cmd, NSApplication *sender, BOOL flag)
{
    if (!flag && !hasAnyVisibleAppWindow() && s_macStandaloneCallbacks) {
        invokeCallbackSafe(s_macStandaloneCallbacks->onReopenApp);
    }
    if (s_origStandaloneReopen) {
        return s_origStandaloneReopen(self, _cmd, sender, flag);
    }
    return YES;
}

void installNativeStandaloneMenuBar(const QString &appTitle)
{
    if (!NSApp || !s_actionTarget) return;
    NSString *nsAppTitle = appTitle.trimmed().isEmpty() ? @"MIPO openIDE" : appTitle.toNSString();

    NSMenu *mainMenu = [[NSMenu alloc] initWithTitle:@""];

    // 1. Application Menu
    NSMenuItem *appMenuItem = [[NSMenuItem alloc] initWithTitle:nsAppTitle action:nil keyEquivalent:@""];
    NSMenu *appMenu = [[NSMenu alloc] initWithTitle:nsAppTitle];
    [appMenu addItemWithTitle:[NSString stringWithFormat:@"%@ %@", mipoTr(QStringLiteral("隐藏")).toNSString(), nsAppTitle]
                       action:@selector(hide:)
                keyEquivalent:@"h"];
    NSMenuItem *hideOthers = [appMenu addItemWithTitle:mipoTr(QStringLiteral("隐藏其他")).toNSString()
                                                action:@selector(hideOtherApplications:)
                                         keyEquivalent:@"h"];
    hideOthers.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagOption;
    [appMenu addItemWithTitle:mipoTr(QStringLiteral("全部显示")).toNSString()
                       action:@selector(unhideAllApplications:)
                keyEquivalent:@""];
    [appMenu addItem:[NSMenuItem separatorItem]];
    [appMenu addItemWithTitle:[NSString stringWithFormat:@"%@ %@", mipoTr(QStringLiteral("退出")).toNSString(), nsAppTitle]
                       action:@selector(terminate:)
                keyEquivalent:@"q"];
    appMenuItem.submenu = appMenu;
    [mainMenu addItem:appMenuItem];

    // 2. File Menu (Multi-Window actions)
    NSMenuItem *fileMenuItem = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("文件")).toNSString()
                                                          action:nil
                                                   keyEquivalent:@""];
    NSMenu *fileMenu = [[NSMenu alloc] initWithTitle:mipoTr(QStringLiteral("文件")).toNSString()];
    NSMenuItem *newWin = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("新建窗口")).toNSString()
                                                    action:@selector(actionNewWindow:)
                                             keyEquivalent:@"N"];
    newWin.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    newWin.target = s_actionTarget;
    [fileMenu addItem:newWin];

    NSMenuItem *openProj = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("在新窗口打开项目…")).toNSString()
                                                      action:@selector(actionOpenProjectWindow:)
                                               keyEquivalent:@"O"];
    openProj.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    openProj.target = s_actionTarget;
    [fileMenu addItem:openProj];

    [fileMenu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *closeWin = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("关闭窗口")).toNSString()
                                                      action:@selector(performClose:)
                                               keyEquivalent:@"W"];
    closeWin.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    [fileMenu addItem:closeWin];
    fileMenuItem.submenu = fileMenu;
    [mainMenu addItem:fileMenuItem];

    // 3. Edit Menu (ensures Cmd+C/V/X/A/Z work seamlessly in WKWebView & dialogs)
    NSMenuItem *editMenuItem = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("编辑")).toNSString()
                                                          action:nil
                                                   keyEquivalent:@""];
    NSMenu *editMenu = [[NSMenu alloc] initWithTitle:mipoTr(QStringLiteral("编辑")).toNSString()];
    [editMenu addItemWithTitle:mipoTr(QStringLiteral("撤销")).toNSString() action:@selector(undo:) keyEquivalent:@"z"];
    NSMenuItem *redoItem = [editMenu addItemWithTitle:mipoTr(QStringLiteral("重做")).toNSString() action:@selector(redo:) keyEquivalent:@"Z"];
    redoItem.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    [editMenu addItem:[NSMenuItem separatorItem]];
    [editMenu addItemWithTitle:mipoTr(QStringLiteral("剪切")).toNSString() action:@selector(cut:) keyEquivalent:@"x"];
    [editMenu addItemWithTitle:mipoTr(QStringLiteral("拷贝")).toNSString() action:@selector(copy:) keyEquivalent:@"c"];
    [editMenu addItemWithTitle:mipoTr(QStringLiteral("粘贴")).toNSString() action:@selector(paste:) keyEquivalent:@"v"];
    [editMenu addItemWithTitle:mipoTr(QStringLiteral("全选")).toNSString() action:@selector(selectAll:) keyEquivalent:@"a"];
    editMenuItem.submenu = editMenu;
    [mainMenu addItem:editMenuItem];

    // 4. Window Menu (macOS automatically appends all open titled NSWindows under this app)
    NSMenuItem *winMenuItem = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("窗口")).toNSString()
                                                         action:nil
                                                  keyEquivalent:@""];
    NSMenu *winMenu = [[NSMenu alloc] initWithTitle:mipoTr(QStringLiteral("窗口")).toNSString()];
    [winMenu addItemWithTitle:mipoTr(QStringLiteral("最小化")).toNSString() action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    [winMenu addItemWithTitle:mipoTr(QStringLiteral("缩放")).toNSString() action:@selector(performZoom:) keyEquivalent:@""];
    [winMenu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *bringAll = [[NSMenuItem alloc] initWithTitle:mipoTr(QStringLiteral("前置所有窗口")).toNSString()
                                                      action:@selector(actionBringAllToFront:)
                                               keyEquivalent:@""];
    bringAll.target = s_actionTarget;
    [winMenu addItem:bringAll];
    winMenuItem.submenu = winMenu;
    [mainMenu addItem:winMenuItem];

    [NSApp setMainMenu:mainMenu];
    [NSApp setWindowsMenu:winMenu];

#if !__has_feature(objc_arc)
    [newWin release];
    [openProj release];
    [closeWin release];
    [bringAll release];
    [appMenu release];
    [appMenuItem release];
    [fileMenu release];
    [fileMenuItem release];
    [editMenu release];
    [editMenuItem release];
    [winMenu release];
    [winMenuItem release];
    [mainMenu release];
#endif
}

} // namespace

void setMacPlatformAppIcon(const QByteArray &pngBytes)
{
    if (pngBytes.isEmpty()) return;
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:pngBytes.constData()
                                      length:static_cast<NSUInteger>(pngBytes.size())];
        if (!data) return;
        NSImage *image = [[NSImage alloc] initWithData:data];
        if (!image) return;
        [[NSApplication sharedApplication] setApplicationIconImage:image];
#if !__has_feature(objc_arc)
        [image release];
#endif
    }
}

void setProcessPlatformAppIdentity(const QString &appId,
                                   const QString &displayTitle)
{
    Q_UNUSED(appId);
    if (!displayTitle.trimmed().isEmpty()) {
        QGuiApplication::setApplicationDisplayName(displayTitle.trimmed());
    }
}

void ensureCanonicalMacBundleRegistration(const QString &resolvedExecutablePath)
{
    const QFileInfo exeInfo(resolvedExecutablePath);
    const QString canonicalExe = exeInfo.canonicalFilePath();
    if (canonicalExe.isEmpty()) return;

    // Only run when launched from a genuinely installed MIPO HUB.app (or legacy MIPO AI.app) inside /Applications or ~/Applications.
    // Development builds, temporary copies, and .before-* backups MUST NEVER alter LaunchServices.
    const QString markerHub = QStringLiteral("/MIPO HUB.app/Contents/MacOS/");
    const QString markerLegacy = QStringLiteral("/MIPO AI.app/Contents/MacOS/");
    QString appNameSeg = QStringLiteral("/MIPO HUB.app");
    int markerIdx = canonicalExe.indexOf(markerHub);
    if (markerIdx < 0) {
        markerIdx = canonicalExe.indexOf(markerLegacy);
        appNameSeg = QStringLiteral("/MIPO AI.app");
    }
    if (markerIdx < 0) return;
    const QString bundlePath = canonicalExe.left(markerIdx + appNameSeg.size());
    const QString homeApps = QDir::homePath() + QStringLiteral("/Applications/");
    const bool inCanonicalInstallDir =
        bundlePath == QStringLiteral("/Applications/MIPO HUB.app")
        || bundlePath == QStringLiteral("/Applications/MIPO AI.app")
        || (bundlePath.startsWith(homeApps) && !bundlePath.contains(QStringLiteral("/.Trash/")));
    if (!inCanonicalInstallDir || !QFileInfo(bundlePath).isDir()) return;

    const QString lsregister = QStringLiteral(
        "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister");
    if (!QFileInfo(lsregister).isExecutable()) return;

#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif
        const QString escapedId = QRegularExpression::escape(QStringLiteral(MIPO_APP_IDENTIFIER ".memory"));
        QThread *worker = QThread::create([lsregister, bundlePath, escapedId]() {
        // Unregister stale / Trash / updater-temp / backup copies sharing the main app identifier
        // so macOS TCC (Screen Recording / Accessibility) always displays "MIPO HUB".
        QProcess dumpProc;
        dumpProc.start(lsregister, {QStringLiteral("-dump")});
        if (dumpProc.waitForFinished(5000) && dumpProc.exitCode() == 0) {
            const QString dump = QString::fromUtf8(dumpProc.readAllStandardOutput());
            const QStringList blocks = dump.split(QStringLiteral("--------------------------------------------------------------------------------"));
            static const QRegularExpression kPathRe(QStringLiteral("^\\s*path:\\s*(.+?)\\s*(?:\\(0x[0-9a-fA-F]+\\))?\\s*$"),
                                                    QRegularExpression::MultilineOption);
            const QRegularExpression kIdRe(QStringLiteral("^\\s*identifier:\\s*") + escapedId + QStringLiteral("\\s*$"),
                                           QRegularExpression::MultilineOption);
            for (const QString &block : blocks) {
                if (!kIdRe.match(block).hasMatch()) continue;
                const QRegularExpressionMatch pm = kPathRe.match(block);
                if (!pm.hasMatch()) continue;
                const QString regPath = pm.captured(1).trimmed();
                if (regPath.isEmpty() || regPath == bundlePath) continue;
                const bool isStaleOrTransient =
                    !QFileInfo::exists(regPath)
                    || regPath.contains(QStringLiteral("/.Trash/"))
                    || regPath.contains(QStringLiteral(".before-"))
                    || regPath.contains(QStringLiteral("/mipo-qt-updater/"))
                    || regPath.contains(QStringLiteral("/local-preview-backups/"))
                    || regPath.startsWith(QStringLiteral("/private/tmp/"))
                    || regPath.startsWith(QStringLiteral("/tmp/"))
                    || regPath.startsWith(QStringLiteral("/private/var/folders/"))
                    || regPath.startsWith(QStringLiteral("/Volumes/"));
                if (isStaleOrTransient) {
                    QProcess::execute(lsregister, {QStringLiteral("-u"), regPath});
                }
            }
        }
        QProcess::execute(lsregister, {QStringLiteral("-f"), bundlePath});
    });
    QObject::connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void configureMacStandaloneMultiWindowApp(const QString &appTitle,
                                          const QByteArray &iconPng,
                                          QObject *contextOwner,
                                          std::function<void()> onNewWindow,
                                          std::function<void()> onOpenProjectWindow,
                                          std::function<void()> onBringAllToFront,
                                          std::function<void()> onReopenApp)
{
    if (QGuiApplication::platformName() != QLatin1String("cocoa")) return;
    @autoreleasepool {
        setMacPlatformAppIcon(iconPng);

        if (!s_macStandaloneCallbacks) {
            s_macStandaloneCallbacks = new MacStandaloneAppCallbacks();
        }
        s_macStandaloneCallbacks->owner = contextOwner;
        s_macStandaloneCallbacks->onNewWindow = std::move(onNewWindow);
        s_macStandaloneCallbacks->onOpenProjectWindow = std::move(onOpenProjectWindow);
        s_macStandaloneCallbacks->onBringAllToFront = std::move(onBringAllToFront);
        s_macStandaloneCallbacks->onReopenApp = std::move(onReopenApp);

        if (!s_actionTarget) {
            s_actionTarget = [[MipoStandaloneMacActionTarget alloc] init];
        }

        installNativeStandaloneMenuBar(appTitle);

        id<NSApplicationDelegate> delegate = [NSApp delegate];
        if (delegate) {
            Class cls = object_getClass(delegate);
            if (cls && !s_dockMenuHookInstalled) {
                SEL dockSel = @selector(applicationDockMenu:);
                if (Method existingDock = class_getInstanceMethod(cls, dockSel)) {
                    method_setImplementation(existingDock, reinterpret_cast<IMP>(mipoStandaloneDockMenu));
                } else {
                    class_addMethod(cls, dockSel, reinterpret_cast<IMP>(mipoStandaloneDockMenu), "@@:@");
                }
                s_dockMenuHookInstalled = true;
            }
            if (cls && !s_reopenHookInstalled) {
                SEL reopenSel = @selector(applicationShouldHandleReopen:hasVisibleWindows:);
                if (Method existingReopen = class_getInstanceMethod(cls, reopenSel)) {
                    if (method_getImplementation(existingReopen) != reinterpret_cast<IMP>(mipoStandaloneShouldHandleReopen)) {
                        s_origStandaloneReopen = reinterpret_cast<ShouldHandleReopenFn>(method_getImplementation(existingReopen));
                        method_setImplementation(existingReopen, reinterpret_cast<IMP>(mipoStandaloneShouldHandleReopen));
                    }
                } else {
                    class_addMethod(cls, reopenSel, reinterpret_cast<IMP>(mipoStandaloneShouldHandleReopen), "B@:@B");
                }
                s_reopenHookInstalled = true;
            }
        }

        [[NSAppleEventManager sharedAppleEventManager]
            setEventHandler:s_actionTarget
                andSelector:@selector(handleReopenEvent:withReplyEvent:)
              forEventClass:kCoreEventClass
                 andEventID:kAEReopenApplication];
    }
}
