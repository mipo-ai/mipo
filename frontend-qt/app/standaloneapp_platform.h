#pragma once

#include <QByteArray>
#include <QString>

#include <functional>

class QObject;

void setMacPlatformAppIcon(const QByteArray &pngBytes);

void setProcessPlatformAppIdentity(const QString &appId,
                                   const QString &displayTitle);

void ensureCanonicalMacBundleRegistration(const QString &resolvedExecutablePath);

void configureMacStandaloneMultiWindowApp(const QString &appTitle,
                                          const QByteArray &iconPng,
                                          QObject *contextOwner,
                                          std::function<void()> onNewWindow,
                                          std::function<void()> onOpenProjectWindow,
                                          std::function<void()> onBringAllToFront,
                                          std::function<void()> onReopenApp);
