#include "autostart.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QSaveFile>
#include <QSettings>
#include <QStandardPaths>
#include <QXmlStreamWriter>
#include "mipo_i18n.h"

namespace AutoStart {

namespace {

constexpr auto kPrivatePerms = QFileDevice::ReadOwner | QFileDevice::WriteOwner;

QString xdgAutostartDir()
{
    const QString cfgRoot = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    if (!cfgRoot.isEmpty()) {
        return QDir(cfgRoot).filePath(QStringLiteral("autostart"));
    }
    return QDir::home().filePath(QStringLiteral(".config/autostart"));
}

bool writeAtomicFile(const QString &path, const QByteArray &bytes, QFileDevice::Permissions perms)
{
    if (QFileInfo(path).isSymLink()) return false;
    if (!QDir().mkpath(QFileInfo(path).absolutePath())) return false;
    QSaveFile file(path);
    return file.open(QIODevice::WriteOnly)
        && file.setPermissions(perms)
        && file.write(bytes) == bytes.size()
        && file.commit();
}

} // namespace

#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif

#ifndef MIPO_DAEMON_IDENTIFIER
#  define MIPO_DAEMON_IDENTIFIER MIPO_APP_IDENTIFIER ".daemon"
#endif

Config defaultConfig()
{
    return {
        QStringLiteral(MIPO_APP_IDENTIFIER ".memory"),
        QStringLiteral("MIPO HUB"),
        QCoreApplication::applicationFilePath(),
        QDir::home().filePath(QStringLiteral("Library/LaunchAgents")),
        xdgAutostartDir(),
    };
}

QString macBundlePathForExecutable(const QString &executablePath)
{
    const QString clean = QDir::cleanPath(executablePath.trimmed());
    const QString marker = QStringLiteral(".app/Contents/MacOS/");
    const int idx = clean.indexOf(marker, 0, Qt::CaseInsensitive);
    if (idx > 0) {
        return clean.left(idx + 4);
    }
    if (clean.endsWith(QStringLiteral(".app"), Qt::CaseInsensitive)) {
        return clean;
    }
    return {};
}

QByteArray buildMacLaunchAgentPlist(const QString &label, const QString &executablePath)
{
    QByteArray xml;
    QXmlStreamWriter out(&xml);
    out.setAutoFormatting(true);
    out.writeStartDocument(QStringLiteral("1.0"));
    out.writeDTD(QStringLiteral("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">"));
    out.writeStartElement(QStringLiteral("plist"));
    out.writeAttribute(QStringLiteral("version"), QStringLiteral("1.0"));
    out.writeStartElement(QStringLiteral("dict"));

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("Label"));
    out.writeTextElement(QStringLiteral("string"), label);

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("ProgramArguments"));
    out.writeStartElement(QStringLiteral("array"));
    const QString bundlePath = macBundlePathForExecutable(executablePath);
    if (!bundlePath.isEmpty()) {
        out.writeTextElement(QStringLiteral("string"), QStringLiteral("/usr/bin/open"));
        out.writeTextElement(QStringLiteral("string"), QStringLiteral("-a"));
        out.writeTextElement(QStringLiteral("string"), bundlePath);
    } else {
        out.writeTextElement(QStringLiteral("string"), executablePath);
    }
    out.writeEndElement(); // array

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("RunAtLoad"));
    out.writeEmptyElement(QStringLiteral("true"));
    out.writeTextElement(QStringLiteral("key"), QStringLiteral("KeepAlive"));
    out.writeEmptyElement(QStringLiteral("false"));
    out.writeTextElement(QStringLiteral("key"), QStringLiteral("LimitLoadToSessionType"));
    out.writeTextElement(QStringLiteral("string"), QStringLiteral("Aqua"));

    out.writeEndElement(); // dict
    out.writeEndElement(); // plist
    out.writeEndDocument();
    return xml;
}

QByteArray buildLinuxDesktopEntry(const QString &displayName, const QString &executablePath)
{
    const QString escapedExec = QString(executablePath).replace(QLatin1Char('"'), QStringLiteral("\\\""));
    const QString content = QStringLiteral(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Version=1.0\n"
        "Name=%1\n"
        "Comment=MIPO HUB Workspace\n"
        "Exec=\"%2\"\n"
        "Terminal=false\n"
        "X-GNOME-Autostart-enabled=true\n")
        .arg(displayName, escapedExec);
    return content.toUtf8();
}

QString startupEntryPath(const Config &cfg)
{
#ifdef Q_OS_MACOS
    return QDir(cfg.macLaunchAgentDir).filePath(cfg.appId + QStringLiteral(".plist"));
#elif defined(Q_OS_LINUX)
    return QDir(cfg.linuxAutostartDir).filePath(QStringLiteral("mipo-ai.desktop"));
#else
    Q_UNUSED(cfg);
    return QStringLiteral("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\MIPO HUB");
#endif
}

bool isEnabled(const Config &cfg)
{
#ifdef Q_OS_MACOS
    const QString path = startupEntryPath(cfg);
    QFile file(path);
    if (!file.exists() || file.size() > 16384 || !file.open(QIODevice::ReadOnly)) return false;
    return file.readAll().contains(cfg.appId.toUtf8());
#elif defined(Q_OS_WIN)
    Q_UNUSED(cfg);
    QSettings reg(QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                  QSettings::NativeFormat);
    return !reg.value(QStringLiteral("MIPO HUB")).toString().trimmed().isEmpty()
        || !reg.value(QStringLiteral("MIPO AI")).toString().trimmed().isEmpty();
#elif defined(Q_OS_LINUX)
    QFile file(startupEntryPath(cfg));
    if (!file.exists() || file.size() > 16384 || !file.open(QIODevice::ReadOnly)) return false;
    const QByteArray bytes = file.readAll();
    return bytes.contains("[Desktop Entry]") && !bytes.contains("Hidden=true");
#else
    Q_UNUSED(cfg);
    return false;
#endif
}

QVariantMap setEnabled(bool enabled, const Config &cfg)
{
    const QString entryPath = startupEntryPath(cfg);
#ifdef Q_OS_MACOS
    if (enabled) {
        if (cfg.executablePath.trimmed().isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到可执行文件路径"))}};
        }
        const QByteArray plist = buildMacLaunchAgentPlist(cfg.appId, cfg.executablePath);
        if (!writeAtomicFile(entryPath, plist, kPrivatePerms)) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入 macOS 启动项文件"))}};
        }
    } else if (QFileInfo::exists(entryPath) && !QFile::remove(entryPath)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法移除 macOS 启动项文件"))}};
    }
#elif defined(Q_OS_WIN)
    QSettings reg(QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                  QSettings::NativeFormat);
    if (enabled) {
        const QString nativeExe = QDir::toNativeSeparators(cfg.executablePath.trimmed());
        if (nativeExe.isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到可执行文件路径"))}};
        }
        reg.setValue(QStringLiteral("MIPO HUB"), QStringLiteral("\"%1\"").arg(nativeExe));
        reg.remove(QStringLiteral("MIPO AI"));
    } else {
        reg.remove(QStringLiteral("MIPO HUB"));
        reg.remove(QStringLiteral("MIPO AI"));
    }
    reg.sync();
#elif defined(Q_OS_LINUX)
    if (enabled) {
        if (cfg.executablePath.trimmed().isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到可执行文件路径"))}};
        }
        const QByteArray desktop = buildLinuxDesktopEntry(cfg.displayName, cfg.executablePath);
        if (!writeAtomicFile(entryPath, desktop, kPrivatePerms | QFileDevice::ReadGroup | QFileDevice::ReadOther)) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入 Linux 自启动配置"))}};
        }
    } else if (QFileInfo::exists(entryPath) && !QFile::remove(entryPath)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法移除 Linux 自启动配置"))}};
    }
#else
    Q_UNUSED(enabled);
    return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("当前平台暂不支持开机自启"))}};
#endif

    const bool nowEnabled = isEnabled(cfg);
    if (nowEnabled != enabled) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("enabled"), nowEnabled},
            {QStringLiteral("path"), entryPath},
            {QStringLiteral("message"), mipoTr(QStringLiteral("开机自启状态保存校验失败"))},
        };
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("enabled"), nowEnabled},
        {QStringLiteral("path"), entryPath},
        {QStringLiteral("message"), nowEnabled ? mipoTr(QStringLiteral("已开启开机自启，下次登录系统时自动启动 MIPO HUB")) : mipoTr(QStringLiteral("已关闭开机自启"))},
    };
}

namespace {

QString resolveHostExecutable(const QString &explicitPath)
{
    if (!explicitPath.trimmed().isEmpty() && QFileInfo::exists(explicitPath.trimmed())) {
        return explicitPath.trimmed();
    }
    QStringList candidates;
    candidates << QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("mipo-ai-host"))
               << QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("../Resources/mipo-ai-host"));
#ifdef Q_OS_WIN
    for (QString &c : candidates) {
        if (!c.endsWith(QStringLiteral(".exe"))) c += QStringLiteral(".exe");
    }
#endif
    for (const QString &c : candidates) {
        if (QFileInfo::exists(c)) return QFileInfo(c).canonicalFilePath();
    }
    return explicitPath.trimmed();
}

QString linuxSystemdUserDir()
{
    const QString cfgRoot = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    if (!cfgRoot.isEmpty()) {
        return QDir(cfgRoot).filePath(QStringLiteral("systemd/user"));
    }
    return QDir::home().filePath(QStringLiteral(".config/systemd/user"));
}

bool hasSystemdUser()
{
#ifdef Q_OS_LINUX
    return !QStandardPaths::findExecutable(QStringLiteral("systemctl")).isEmpty();
#else
    return false;
#endif
}

} // namespace

Config defaultDaemonConfig(const QString &hostExecutablePath)
{
    return {
        QStringLiteral(MIPO_DAEMON_IDENTIFIER),
        QStringLiteral("MIPO HUB Local MCP Service"),
        resolveHostExecutable(hostExecutablePath),
        QDir::home().filePath(QStringLiteral("Library/LaunchAgents")),
        xdgAutostartDir(),
    };
}

QByteArray buildMacDaemonLaunchAgentPlist(const QString &label, const QString &hostExecutablePath)
{
    QByteArray xml;
    QXmlStreamWriter out(&xml);
    out.setAutoFormatting(true);
    out.writeStartDocument(QStringLiteral("1.0"));
    out.writeDTD(QStringLiteral("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">"));
    out.writeStartElement(QStringLiteral("plist"));
    out.writeAttribute(QStringLiteral("version"), QStringLiteral("1.0"));
    out.writeStartElement(QStringLiteral("dict"));

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("Label"));
    out.writeTextElement(QStringLiteral("string"), label);

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("ProgramArguments"));
    out.writeStartElement(QStringLiteral("array"));
    out.writeTextElement(QStringLiteral("string"), hostExecutablePath);
    out.writeTextElement(QStringLiteral("string"), QStringLiteral("--daemon"));
    out.writeEndElement(); // array

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("RunAtLoad"));
    out.writeEmptyElement(QStringLiteral("true"));

    // KeepAlive only on non-zero crash exit so graceful upgrade/stop shutdowns do NOT auto-respawn.
    out.writeTextElement(QStringLiteral("key"), QStringLiteral("KeepAlive"));
    out.writeStartElement(QStringLiteral("dict"));
    out.writeTextElement(QStringLiteral("key"), QStringLiteral("SuccessfulExit"));
    out.writeEmptyElement(QStringLiteral("false"));
    out.writeEndElement(); // dict

    out.writeTextElement(QStringLiteral("key"), QStringLiteral("LimitLoadToSessionType"));
    out.writeTextElement(QStringLiteral("string"), QStringLiteral("Aqua"));
    out.writeTextElement(QStringLiteral("key"), QStringLiteral("ProcessType"));
    out.writeTextElement(QStringLiteral("string"), QStringLiteral("Background"));

    out.writeEndElement(); // dict
    out.writeEndElement(); // plist
    out.writeEndDocument();
    return xml;
}

QByteArray buildLinuxSystemdUserUnit(const QString &hostExecutablePath)
{
    const QString escaped = QString(hostExecutablePath).replace(QLatin1Char('"'), QStringLiteral("\\\""));
    const QString unit = QStringLiteral(
        "[Unit]\n"
        "Description=MIPO HUB Local MCP & Memory Background Service\n"
        "After=graphical-session.target\n"
        "\n"
        "[Service]\n"
        "Type=simple\n"
        "ExecStart=\"%1\" --daemon\n"
        "ExecStop=\"%1\" --stop-daemon\n"
        "Restart=on-failure\n"
        "RestartSec=3\n"
        "\n"
        "[Install]\n"
        "WantedBy=default.target\n")
        .arg(escaped);
    return unit.toUtf8();
}

QByteArray buildLinuxDaemonDesktopEntry(const QString &hostExecutablePath)
{
    const QString escaped = QString(hostExecutablePath).replace(QLatin1Char('"'), QStringLiteral("\\\""));
    const QString content = QStringLiteral(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Version=1.0\n"
        "Name=MIPO HUB Local MCP Service\n"
        "Comment=Background local MCP and encrypted AI memory daemon\n"
        "Exec=\"%1\" --daemon\n"
        "Terminal=false\n"
        "NoDisplay=true\n"
        "X-GNOME-Autostart-enabled=true\n")
        .arg(escaped);
    return content.toUtf8();
}

QString daemonEntryPath(const Config &cfg)
{
#ifdef Q_OS_MACOS
    return QDir(cfg.macLaunchAgentDir).filePath(cfg.appId + QStringLiteral(".plist"));
#elif defined(Q_OS_LINUX)
    if (hasSystemdUser()) {
        return QDir(linuxSystemdUserDir()).filePath(QStringLiteral("mipo-daemon.service"));
    }
    return QDir(cfg.linuxAutostartDir).filePath(QStringLiteral("mipo-daemon.desktop"));
#else
    Q_UNUSED(cfg);
    return QStringLiteral("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\MIPO HUB Daemon");
#endif
}

bool isDaemonEnabled(const Config &cfg)
{
#ifdef Q_OS_MACOS
    const QString path = daemonEntryPath(cfg);
    QFile file(path);
    if (!file.exists() || file.size() > 16384 || !file.open(QIODevice::ReadOnly)) return false;
    return file.readAll().contains(cfg.appId.toUtf8());
#elif defined(Q_OS_WIN)
    Q_UNUSED(cfg);
    QSettings reg(QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                  QSettings::NativeFormat);
    return !reg.value(QStringLiteral("MIPO HUB Daemon")).toString().trimmed().isEmpty()
        || !reg.value(QStringLiteral("MIPO AI Daemon")).toString().trimmed().isEmpty();
#elif defined(Q_OS_LINUX)
    const QString unitPath = QDir(linuxSystemdUserDir()).filePath(QStringLiteral("mipo-daemon.service"));
    if (QFileInfo::exists(unitPath)) return true;
    QFile file(QDir(cfg.linuxAutostartDir).filePath(QStringLiteral("mipo-daemon.desktop")));
    if (!file.exists() || file.size() > 16384 || !file.open(QIODevice::ReadOnly)) return false;
    const QByteArray bytes = file.readAll();
    return bytes.contains("[Desktop Entry]") && !bytes.contains("Hidden=true");
#else
    Q_UNUSED(cfg);
    return false;
#endif
}

QVariantMap setDaemonEnabled(bool enabled, const Config &cfg)
{
    const QString entryPath = daemonEntryPath(cfg);
#ifdef Q_OS_MACOS
    if (enabled) {
        if (cfg.executablePath.trimmed().isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到后台核心服务可执行文件"))}};
        }
        const QByteArray plist = buildMacDaemonLaunchAgentPlist(cfg.appId, cfg.executablePath);
        if (!writeAtomicFile(entryPath, plist, kPrivatePerms)) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isDaemonEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入 macOS 后台服务启动项"))}};
        }
    } else if (QFileInfo::exists(entryPath) && !QFile::remove(entryPath)) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isDaemonEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法移除 macOS 后台服务启动项"))}};
    }
#elif defined(Q_OS_WIN)
    QSettings reg(QStringLiteral("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                  QSettings::NativeFormat);
    if (enabled) {
        const QString nativeExe = QDir::toNativeSeparators(cfg.executablePath.trimmed());
        if (nativeExe.isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到后台核心服务可执行文件"))}};
        }
        reg.setValue(QStringLiteral("MIPO HUB Daemon"), QStringLiteral("\"%1\" --daemon").arg(nativeExe));
        reg.remove(QStringLiteral("MIPO AI Daemon"));
    } else {
        reg.remove(QStringLiteral("MIPO HUB Daemon"));
        reg.remove(QStringLiteral("MIPO AI Daemon"));
    }
    reg.sync();
#elif defined(Q_OS_LINUX)
    const QString unitPath = QDir(linuxSystemdUserDir()).filePath(QStringLiteral("mipo-daemon.service"));
    const QString xdgPath = QDir(cfg.linuxAutostartDir).filePath(QStringLiteral("mipo-daemon.desktop"));
    if (enabled) {
        if (cfg.executablePath.trimmed().isEmpty()) {
            return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("未找到后台核心服务可执行文件"))}};
        }
        if (hasSystemdUser()) {
            const QByteArray unit = buildLinuxSystemdUserUnit(cfg.executablePath);
            if (!writeAtomicFile(unitPath, unit, kPrivatePerms | QFileDevice::ReadGroup | QFileDevice::ReadOther)) {
                return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isDaemonEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入 systemd 用户后台服务配置"))}};
            }
            QProcess::execute(QStringLiteral("systemctl"), {QStringLiteral("--user"), QStringLiteral("daemon-reload")});
            QProcess::execute(QStringLiteral("systemctl"), {QStringLiteral("--user"), QStringLiteral("enable"), QStringLiteral("mipo-daemon.service")});
        } else {
            const QByteArray desktop = buildLinuxDaemonDesktopEntry(cfg.executablePath);
            if (!writeAtomicFile(xdgPath, desktop, kPrivatePerms | QFileDevice::ReadGroup | QFileDevice::ReadOther)) {
                return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), isDaemonEnabled(cfg)}, {QStringLiteral("message"), mipoTr(QStringLiteral("无法写入 Linux 后台服务自启配置"))}};
            }
        }
    } else {
        if (hasSystemdUser()) {
            QProcess::execute(QStringLiteral("systemctl"), {QStringLiteral("--user"), QStringLiteral("disable"), QStringLiteral("mipo-daemon.service")});
        }
        if (QFileInfo::exists(unitPath)) QFile::remove(unitPath);
        if (QFileInfo::exists(xdgPath)) QFile::remove(xdgPath);
    }
#else
    Q_UNUSED(enabled);
    return {{QStringLiteral("ok"), false}, {QStringLiteral("enabled"), false}, {QStringLiteral("message"), mipoTr(QStringLiteral("当前平台暂不支持后台服务自启"))}};
#endif

    const bool nowEnabled = isDaemonEnabled(cfg);
    return {
        {QStringLiteral("ok"), nowEnabled == enabled},
        {QStringLiteral("enabled"), nowEnabled},
        {QStringLiteral("path"), entryPath},
        {QStringLiteral("message"), nowEnabled ? mipoTr(QStringLiteral("已开启本地 MCP 后台服务开机静默启动")) : mipoTr(QStringLiteral("已关闭本地 MCP 后台服务开机静默启动"))},
    };
}

void syncDaemonPathIfEnabled(const QString &hostExecutablePath)
{
    const QString resolved = resolveHostExecutable(hostExecutablePath);
    if (resolved.isEmpty() || !QFileInfo::exists(resolved)) return;
    // Skip relocating LaunchAgent/Run entry to ephemeral build/DMG/temp paths.
    if (resolved.contains(QStringLiteral("/Volumes/")) || resolved.contains(QStringLiteral("/private/tmp/")) || resolved.contains(QStringLiteral("/tmp/"))) {
        return;
    }
    const Config cfg = defaultDaemonConfig(resolved);
    QSettings settings;
    if (!settings.contains(QStringLiteral("daemon/autoStartInitialized"))) {
        // Default on for fresh installs so local MCP works immediately after reboot.
        settings.setValue(QStringLiteral("daemon/autoStartInitialized"), true);
        settings.sync();
        setDaemonEnabled(true, cfg);
        return;
    }
    if (isDaemonEnabled(cfg)) {
        // Refresh path cleanly in case user moved the app bundle to /Applications or reinstalled.
        setDaemonEnabled(true, cfg);
    }
}

} // namespace AutoStart
