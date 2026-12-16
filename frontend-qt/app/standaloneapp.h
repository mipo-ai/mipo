#pragma once

#include <QByteArray>
#include <QImage>
#include <QJsonObject>
#include <QString>
#include <QVariantMap>

namespace StandaloneApp {

struct BrandPalette {
    QString primary;
    QString darkPrimary;
    QString gradientStart;
    QString gradientMid;
    QString gradientEnd;
    QString glow;
};

BrandPalette appBrandPalette(const QString &appId, const QString &category = QString());

QString sanitizedBundleSlug(const QString &appId);
QString sanitizedFileName(const QString &displayName, const QString &fallbackSlug);
QString shortcutDisplayTitle(const QString &displayName, const QString &fallbackSlug);
QString bundleIdentifierForApp(const QString &appId);
QString windowsAppUserModelId(const QString &appId);
QString linuxDesktopId(const QString &appId);
QString instanceServerNameForApp(const QString &appId);
QString buildStandaloneRelaunchCommand(const QString &hostExecutablePath,
                                       const QString &appId,
                                       bool newWindow = false);

QString standaloneAppsDir();
QString standaloneDesktopDir();
QString standaloneRuntimeDir();
QString standaloneIndexPath();
QVariantMap readBundleMetadata(const QString &executablePath);

QImage renderAppIcon(const QString &appId,
                     const QString &iconName,
                     const QString &category,
                     const QString &displayName,
                     int size = 512);
QByteArray renderAppIconPng(const QString &appId,
                            const QString &iconName,
                            const QString &category,
                            const QString &displayName,
                            int size = 512);
QString ensureAppIconFile(const QVariantMap &app);
QString ensureAppTrayIconPng(const QVariantMap &app);
QString ensureRuntimeDesktopIdentity(const QVariantMap &app,
                                     const QString &hostExecutablePath);
bool sendCommandToRunningInstance(const QString &appId,
                                  const QJsonObject &command,
                                  int maxAttempts = 3);

QVariantMap shortcutStatus(const QString &appId);
QVariantMap createShortcut(const QVariantMap &app,
                           const QString &hostExecutablePath,
                           bool includeDesktop = true);
QVariantMap removeShortcut(const QString &appId);
void removeRuntimeBundle(const QString &appId);
QVariantMap revealShortcut(const QString &appId);

QVariantMap launchStandaloneProcess(const QVariantMap &app,
                                    const QString &hostExecutablePath,
                                    const QVariantMap &launchOptions = {});
QVariantMap launchMainPlatformProcess(const QString &hostExecutablePath,
                                      bool focusMemoryHome = true);

} // namespace StandaloneApp
