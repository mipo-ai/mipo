#pragma once

#include <QSize>
#include <QString>
#include <QVariantList>

class QQuickWindow;
class QWindow;
class WindowController;

void configureMacNativeWindow(QQuickWindow *window, WindowController *controller);
bool toggleMacNativeFullScreen(QWindow *window);
bool isMacNativeFullScreen(QWindow *window);
bool minimizeMacNativeWindow(QWindow *window);
bool deminiaturizeMacNativeWindow(QWindow *window);
bool isMacNativeMinimized(QWindow *window);
bool startPlatformWindowMinimized(QWindow *window);
qint64 platformSystemIdleMs();
void activateNativeWindow(QWindow *window);
void tagNativeWindowInstance(QWindow *window, const QString &instanceKey);
bool applyNativeWindowFrame(QWindow *window, bool dark, bool active, bool maximizedOrFullScreen);
void configureAuxiliaryNativeWindow(QWindow *window, bool dark);
void focusAuxiliaryNativeWindow(QWindow *window);
void applyWindowPlatformIdentity(QWindow *window,
                                 const QString &appId,
                                 const QString &displayTitle,
                                 const QString &iconFilePath,
                                 const QString &relaunchCommand);
void clearWindowPlatformIdentity(QWindow *window);
void bringAllNativeWindowsToFront();
void setMacDockIconVisible(bool visible);
void configureMacStatusTray(WindowController *controller,
                            bool visible,
                            const QString &tooltip,
                            const QString &openLabel,
                            const QString &quitLabel,
                            const QString &iconPath = QString());
void updateMacStatusTrayMenu(WindowController *controller, const QVariantList &items);
bool isMacStatusTrayVisible();
QSize macStatusTrayIconLogicalSize();
bool macStatusTrayHasPersistentMenu();
int macStatusTrayMenuItemCount();
void simulateMacStatusTrayLeftClick();
