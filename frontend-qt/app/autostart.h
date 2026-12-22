#pragma once

#include <QByteArray>
#include <QString>
#include <QVariantMap>

namespace AutoStart {

struct Config {
    QString appId;
    QString displayName;
    QString executablePath;
    QString macLaunchAgentDir;
    QString linuxAutostartDir;
};

Config defaultConfig();
QString macBundlePathForExecutable(const QString &executablePath);
QByteArray buildMacLaunchAgentPlist(const QString &label, const QString &executablePath);
QByteArray buildLinuxDesktopEntry(const QString &displayName, const QString &executablePath);
QString startupEntryPath(const Config &cfg = defaultConfig());
bool isEnabled(const Config &cfg = defaultConfig());
QVariantMap setEnabled(bool enabled, const Config &cfg = defaultConfig());

// Background local MCP daemon autostart (macOS LaunchAgent / Windows HKCU Run / Linux systemd --user + XDG fallback)
Config defaultDaemonConfig(const QString &hostExecutablePath = QString());
QByteArray buildMacDaemonLaunchAgentPlist(const QString &label, const QString &hostExecutablePath);
QByteArray buildLinuxSystemdUserUnit(const QString &hostExecutablePath);
QByteArray buildLinuxDaemonDesktopEntry(const QString &hostExecutablePath);
QString daemonEntryPath(const Config &cfg = defaultDaemonConfig());
bool isDaemonEnabled(const Config &cfg = defaultDaemonConfig());
QVariantMap setDaemonEnabled(bool enabled, const Config &cfg = defaultDaemonConfig());
void syncDaemonPathIfEnabled(const QString &hostExecutablePath);

} // namespace AutoStart
