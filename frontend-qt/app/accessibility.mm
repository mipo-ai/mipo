#import <AppKit/AppKit.h>

#include "accessibility.h"

#include <QMetaObject>
#include <QPointer>

bool systemPrefersReducedMotion() {
    return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
}

void observeSystemReducedMotion(QObject *context, std::function<void(bool)> callback) {
    QPointer<QObject> guardedContext(context);
    const std::function<void(bool)> guardedCallback = std::move(callback);
    [[NSNotificationCenter defaultCenter]
        addObserverForName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
                    object:nil
                     queue:[NSOperationQueue mainQueue]
                usingBlock:^(NSNotification *) {
                    if (!guardedContext) return;
                    const bool enabled = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
                    QMetaObject::invokeMethod(guardedContext, [guardedContext, guardedCallback, enabled] {
                        if (guardedContext) guardedCallback(enabled);
                    }, Qt::QueuedConnection);
                }];
}
