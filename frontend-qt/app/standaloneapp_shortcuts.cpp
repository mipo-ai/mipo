#include "standaloneapp.h"

#include <QBuffer>
#include <QColor>
#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QFontMetricsF>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLinearGradient>
#include <QLocalSocket>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPointF>
#include <QProcess>
#include <QRadialGradient>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QThread>
#include <QTransform>
#include <QtMath>

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objbase.h>
#include <shobjidl.h>
#include <propsys.h>
#endif

#include "standaloneapp_internal.h"
#include "mipo_i18n.h"

namespace {
using StandaloneAppInternal::makeError;

QString resolveHostExecutable(const QString &hostExecutablePath)
{
    auto resolveDirect = [](const QString &raw) -> QString {
        const QString trimmed = raw.trimmed();
        if (trimmed.isEmpty() || !QFileInfo::exists(trimmed)) return {};
        const QVariantMap meta = StandaloneApp::readBundleMetadata(trimmed);
        const QString parentHost = meta.value(QStringLiteral("hostExecutable")).toString().trimmed();
        if (!parentHost.isEmpty() && parentHost != trimmed && QFileInfo::exists(parentHost)) {
            return QFileInfo(parentHost).canonicalFilePath();
        }
        return QFileInfo(trimmed).canonicalFilePath();
    };

    const QString direct = resolveDirect(hostExecutablePath);
    if (!direct.isEmpty()) return direct;

    const QString appDirect = resolveDirect(QCoreApplication::applicationFilePath());
    if (!appDirect.isEmpty()) return appDirect;

#ifdef Q_OS_MACOS
    const QStringList fallbacks{
        QStringLiteral("/Applications/MIPO HUB.app/Contents/MacOS/mipo-ai"),
        QDir::homePath() + QStringLiteral("/Applications/MIPO HUB.app/Contents/MacOS/mipo-ai"),
        QStringLiteral("/Applications/MIPO AI.app/Contents/MacOS/mipo-ai"),
        QDir::homePath() + QStringLiteral("/Applications/MIPO AI.app/Contents/MacOS/mipo-ai")
    };
    for (const QString &candidate : fallbacks) {
        if (QFileInfo::exists(candidate)) return candidate;
    }
#endif
    return hostExecutablePath.trimmed();
}

QJsonObject readIndex()
{
    QFile file(StandaloneApp::standaloneIndexPath());
    if (!file.open(QIODevice::ReadOnly)) return {};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    return doc.isObject() ? doc.object() : QJsonObject{};
}

bool writeIndex(const QJsonObject &index, QString *errorOut = nullptr)
{
    const QString path = StandaloneApp::standaloneIndexPath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly)) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法写入独立应用快捷方式索引：%1")).arg(file.errorString());
        return false;
    }
    const QByteArray bytes = QJsonDocument(index).toJson(QJsonDocument::Indented);
    if (file.write(bytes) != bytes.size() || !file.commit()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("保存独立应用快捷方式索引失败"));
        return false;
    }
    return true;
}

#ifdef Q_OS_MACOS
bool ensureMacAppBundle(const QVariantMap &app,
                        const QString &resolvedHost,
                        const QString &bundlePath,
                        QString *errorOut)
{
    static constexpr int kIconSchemaVersion = 8;

    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    const QString displayName = app.value(QStringLiteral("name")).toString().trimmed().isEmpty()
        ? appId
        : app.value(QStringLiteral("name")).toString().trimmed();
    const QString version = app.value(QStringLiteral("version")).toString().trimmed().isEmpty()
        ? QStringLiteral("1.0.0")
        : app.value(QStringLiteral("version")).toString().trimmed();
    const QString iconName = app.value(QStringLiteral("icon")).toString().trimmed();
    const QString category = app.value(QStringLiteral("category")).toString().trimmed();
    const QString slug = StandaloneApp::sanitizedBundleSlug(appId);
    const QString title = StandaloneApp::shortcutDisplayTitle(displayName, slug);

    const QFileInfo hostInfo(resolvedHost);
    if (!hostInfo.exists()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("找不到 MIPO 主程序可执行文件"));
        return false;
    }
    const qint64 hostSize = hostInfo.size();
    const qint64 hostMtime = hostInfo.lastModified().toMSecsSinceEpoch();

    const QString contentsDir = QDir(bundlePath).filePath(QStringLiteral("Contents"));
    const QString macOsDir = QDir(contentsDir).filePath(QStringLiteral("MacOS"));
    const QString resourcesDir = QDir(contentsDir).filePath(QStringLiteral("Resources"));
    const QString bundledExe = QDir(macOsDir).filePath(QStringLiteral("mipo-ai"));
    const QString plistPath = QDir(contentsDir).filePath(QStringLiteral("Info.plist"));
    const QString icnsPath = QDir(resourcesDir).filePath(QStringLiteral("app.icns"));
    const QString metaPath = QDir(resourcesDir).filePath(QStringLiteral("mipo-standalone.json"));

    const QDir hostMacDir = hostInfo.absoluteDir();
    const QString mainContents = QDir::cleanPath(hostMacDir.filePath(QStringLiteral("..")));
    const QDir hostContentsDir(mainContents);
    const bool hostIsAppBundle = (hostMacDir.dirName() == QStringLiteral("MacOS") &&
                                  hostContentsDir.dirName() == QStringLiteral("Contents") &&
                                  QFileInfo::exists(hostContentsDir.filePath(QStringLiteral("Frameworks"))));

    if (QFileInfo::exists(bundledExe) && QFileInfo(bundledExe).isExecutable() &&
        QFileInfo::exists(plistPath) && QFileInfo::exists(icnsPath) && QFileInfo::exists(metaPath) &&
        (!hostIsAppBundle || QFileInfo::exists(QDir(contentsDir).filePath(QStringLiteral("Frameworks"))))) {
        QFile mf(metaPath);
        if (mf.open(QIODevice::ReadOnly)) {
            const QJsonObject meta = QJsonDocument::fromJson(mf.readAll()).object();
            if (meta.value(QStringLiteral("iconSchemaVersion")).toInt() == kIconSchemaVersion &&
                meta.value(QStringLiteral("appId")).toString() == appId &&
                meta.value(QStringLiteral("title")).toString() == title &&
                meta.value(QStringLiteral("version")).toString() == version &&
                meta.value(QStringLiteral("hostExecutable")).toString() == resolvedHost &&
                meta.value(QStringLiteral("hostBinarySize")).toVariant().toLongLong() == hostSize &&
                meta.value(QStringLiteral("hostBinaryMtime")).toVariant().toLongLong() == hostMtime) {
                return true;
            }
        }
    }

    if (QFileInfo::exists(bundlePath) && !QDir(bundlePath).removeRecursively()) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法清理旧的独立应用包"));
        return false;
    }
    if (!QDir().mkpath(macOsDir) || !QDir().mkpath(resourcesDir)) {
        if (errorOut) *errorOut = mipoTr(QStringLiteral("无法创建 .app 目录结构"));
        return false;
    }

    // APFS copy-on-write clone of the desktop executable so LaunchServices treats it as its own native app bundle
    bool cloned = false;
    if (QFileInfo::exists(QStringLiteral("/bin/cp"))) {
        QProcess cp;
        cp.start(QStringLiteral("/bin/cp"), {QStringLiteral("-c"), resolvedHost, bundledExe});
        cloned = cp.waitForFinished(15000) && cp.exitCode() == 0 && QFileInfo::exists(bundledExe);
    }
    if (!cloned) {
        cloned = QFile::copy(resolvedHost, bundledExe);
    }
    if (!cloned) {
        QDir(bundlePath).removeRecursively();
        if (errorOut) *errorOut = mipoTr(QStringLiteral("复制独立应用启动器失败"));
        return false;
    }
    QFile::setPermissions(bundledExe,
                          QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner |
                              QFileDevice::ReadGroup | QFileDevice::ExeGroup |
                              QFileDevice::ReadOther | QFileDevice::ExeOther);

    // Symlink Frameworks, PlugIns, qml, qt.conf, and host binary from main MIPO HUB.app without duplicating them
    if (hostMacDir.dirName() == QStringLiteral("MacOS") && hostContentsDir.dirName() == QStringLiteral("Contents")) {
        const QString canonicalContents = hostContentsDir.canonicalPath();
        auto linkEntry = [&](const QString &relSrc, const QString &dst) {
            const QString src = QDir(canonicalContents).filePath(relSrc);
            if (QFileInfo::exists(src)) QFile::link(src, dst);
        };
        linkEntry(QStringLiteral("Frameworks"), QDir(contentsDir).filePath(QStringLiteral("Frameworks")));
        linkEntry(QStringLiteral("PlugIns"), QDir(contentsDir).filePath(QStringLiteral("PlugIns")));
        linkEntry(QStringLiteral("Resources/qml"), QDir(resourcesDir).filePath(QStringLiteral("qml")));
        linkEntry(QStringLiteral("Resources/qt.conf"), QDir(resourcesDir).filePath(QStringLiteral("qt.conf")));
        linkEntry(QStringLiteral("Resources/mipo-ai-host"), QDir(resourcesDir).filePath(QStringLiteral("mipo-ai-host")));
        linkEntry(QStringLiteral("Resources/official-apps"), QDir(resourcesDir).filePath(QStringLiteral("official-apps")));
        linkEntry(QStringLiteral("Resources/sidecars"), QDir(resourcesDir).filePath(QStringLiteral("sidecars")));
        linkEntry(QStringLiteral("MacOS/mipo-app-runtime"), QDir(macOsDir).filePath(QStringLiteral("mipo-app-runtime")));
    }

    // Generate multi-resolution app.icns via iconutil
    QTemporaryDir tempDir;
    if (tempDir.isValid()) {
        const QString iconsetPath = QDir(tempDir.path()).filePath(QStringLiteral("app.iconset"));
        if (QDir().mkpath(iconsetPath)) {
            struct IconSpec {
                const char *filename;
                int size;
            };
            static const IconSpec kSpecs[] = {
                {"icon_16x16.png", 16},
                {"icon_16x16@2x.png", 32},
                {"icon_32x32.png", 32},
                {"icon_32x32@2x.png", 64},
                {"icon_128x128.png", 128},
                {"icon_128x128@2x.png", 256},
                {"icon_256x256.png", 256},
                {"icon_256x256@2x.png", 512},
                {"icon_512x512.png", 512},
                {"icon_512x512@2x.png", 1024}
            };
            bool allPngOk = true;
            for (const IconSpec &spec : kSpecs) {
                const QByteArray bytes = StandaloneApp::renderAppIconPng(appId, iconName, category, displayName, spec.size);
                QDir().mkpath(QFileInfo(QDir(iconsetPath).filePath(QString::fromLatin1(spec.filename))).absolutePath());
                QSaveFile pf(QDir(iconsetPath).filePath(QString::fromLatin1(spec.filename)));
                if (!pf.open(QIODevice::WriteOnly) || pf.write(bytes) != bytes.size() || !pf.commit()) {
                    allPngOk = false;
                    break;
                }
            }
            if (allPngOk && QFileInfo::exists(QStringLiteral("/usr/bin/iconutil"))) {
                QProcess iconutil;
                iconutil.start(QStringLiteral("/usr/bin/iconutil"),
                               {QStringLiteral("-c"), QStringLiteral("icns"), iconsetPath, QStringLiteral("-o"), icnsPath});
                iconutil.waitForFinished(30000);
            }
        }
    }

    const QString escapedTitle = title.toHtmlEscaped();
    const QString escapedIdent = StandaloneApp::bundleIdentifierForApp(appId).toHtmlEscaped();
    const QString escapedVersion = version.toHtmlEscaped();
    const QString infoPlist = QStringLiteral(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n"
        "<plist version=\"1.0\">\n"
        "<dict>\n"
        "\t<key>CFBundleInfoDictionaryVersion</key>\n"
        "\t<string>6.0</string>\n"
        "\t<key>CFBundlePackageType</key>\n"
        "\t<string>APPL</string>\n"
        "\t<key>CFBundleName</key>\n"
        "\t<string>%1</string>\n"
        "\t<key>CFBundleDisplayName</key>\n"
        "\t<string>%1</string>\n"
        "\t<key>CFBundleIdentifier</key>\n"
        "\t<string>%2</string>\n"
        "\t<key>CFBundleExecutable</key>\n"
        "\t<string>mipo-ai</string>\n"
        "\t<key>CFBundleVersion</key>\n"
        "\t<string>%3</string>\n"
        "\t<key>CFBundleShortVersionString</key>\n"
        "\t<string>%3</string>\n"
        "\t<key>CFBundleIconFile</key>\n"
        "\t<string>app.icns</string>\n"
        "\t<key>LSMinimumSystemVersion</key>\n"
        "\t<string>13.0</string>\n"
        "\t<key>CFBundleDevelopmentRegion</key>\n"
        "\t<string>zh_CN</string>\n"
        "\t<key>CFBundleLocalizations</key>\n"
        "\t<array>\n"
        "\t\t<string>zh_CN</string>\n"
        "\t\t<string>zh_TW</string>\n"
        "\t\t<string>en</string>\n"
        "\t</array>\n"
        "\t<key>CFBundleAllowMixedLocalizations</key>\n"
        "\t<true/>\n"
        "\t<key>NSHighResolutionCapable</key>\n"
        "\t<true/>\n"
        "\t<key>NSPrincipalClass</key>\n"
        "\t<string>NSApplication</string>\n"
        "\t<key>NSAppTransportSecurity</key>\n"
        "\t<dict>\n"
        "\t\t<key>NSAllowsLocalNetworking</key>\n"
        "\t\t<true/>\n"
        "\t\t<key>NSAllowsArbitraryLoadsInWebContent</key>\n"
        "\t\t<true/>\n"
        "\t</dict>\n"
        "</dict>\n"
        "</plist>\n")
        .arg(escapedTitle, escapedIdent, escapedVersion);

    auto writeBundleFile = [](const QString &path, const QByteArray &data) -> bool {
        QSaveFile f(path);
        return f.open(QIODevice::WriteOnly) && f.write(data) == data.size() && f.commit();
    };
    if (!writeBundleFile(plistPath, infoPlist.toUtf8()) ||
        !writeBundleFile(QDir(contentsDir).filePath(QStringLiteral("PkgInfo")), QByteArrayLiteral("APPL????"))) {
        QDir(bundlePath).removeRecursively();
        if (errorOut) *errorOut = mipoTr(QStringLiteral("写入 .app 清单失败"));
        return false;
    }

    const QJsonObject meta{
        {QStringLiteral("appId"), appId},
        {QStringLiteral("name"), displayName},
        {QStringLiteral("title"), title},
        {QStringLiteral("version"), version},
        {QStringLiteral("hostExecutable"), resolvedHost},
        {QStringLiteral("hostBinarySize"), hostSize},
        {QStringLiteral("hostBinaryMtime"), hostMtime},
        {QStringLiteral("iconSchemaVersion"), kIconSchemaVersion},
        {QStringLiteral("createdAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate)}
    };
    if (!writeBundleFile(metaPath, QJsonDocument(meta).toJson(QJsonDocument::Indented))) {
        QDir(bundlePath).removeRecursively();
        if (errorOut) *errorOut = mipoTr(QStringLiteral("写入独立应用元数据失败"));
        return false;
    }

    if (QFileInfo::exists(QStringLiteral("/usr/bin/codesign"))) {
        QProcess cs;
        cs.start(QStringLiteral("/usr/bin/codesign"),
                 {QStringLiteral("--force"), QStringLiteral("--sign"), QStringLiteral("-"),
                  QStringLiteral("--timestamp=none"), bundlePath});
        cs.waitForFinished(15000);
    }

    if (!QStandardPaths::isTestModeEnabled()) {
        const QString lsregister = QStringLiteral(
            "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister");
        if (QFileInfo::exists(lsregister)) {
            QProcess lsr;
            lsr.start(lsregister, {QStringLiteral("-f"), bundlePath});
            lsr.waitForFinished(3000);
        }
    }
    return true;
}
#endif

bool writeTextBytes(const QString &path, const QByteArray &bytes, QFileDevice::Permissions extraPerms = {})
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly)) return false;
    if (file.write(bytes) != bytes.size() || !file.commit()) return false;
    if (extraPerms != QFileDevice::Permissions{}) {
        QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner | extraPerms);
    }
    return true;
}

#ifdef Q_OS_WIN
bool writeMultiSizeIco(const QString &icoPath,
                       const QString &appId,
                       const QString &iconName,
                       const QString &category,
                       const QString &displayName)
{
    const QList<int> sizes{256, 128, 64, 48, 32, 24, 16};
    QList<QByteArray> pngPayloads;
    pngPayloads.reserve(sizes.size());
    for (int sz : sizes) {
        pngPayloads.append(StandaloneApp::renderAppIconPng(appId, iconName, category, displayName, sz));
    }

    QByteArray out;
    auto appendLe16 = [&out](quint16 v) {
        out.append(static_cast<char>(v & 0xFF));
        out.append(static_cast<char>((v >> 8) & 0xFF));
    };
    auto appendLe32 = [&out](quint32 v) {
        out.append(static_cast<char>(v & 0xFF));
        out.append(static_cast<char>((v >> 8) & 0xFF));
        out.append(static_cast<char>((v >> 16) & 0xFF));
        out.append(static_cast<char>((v >> 24) & 0xFF));
    };

    appendLe16(0); // reserved
    appendLe16(1); // icon type
    appendLe16(static_cast<quint16>(sizes.size()));

    quint32 offset = 6 + static_cast<quint32>(sizes.size()) * 16;
    for (int i = 0; i < sizes.size(); ++i) {
        const quint8 dim = sizes[i] >= 256 ? 0 : static_cast<quint8>(sizes[i]);
        const quint32 len = static_cast<quint32>(pngPayloads[i].size());
        out.append(static_cast<char>(dim));
        out.append(static_cast<char>(dim));
        out.append(static_cast<char>(0));
        out.append(static_cast<char>(0));
        appendLe16(1);  // planes
        appendLe16(32); // bpp
        appendLe32(len);
        appendLe32(offset);
        offset += len;
    }
    for (const QByteArray &png : pngPayloads) {
        out.append(png);
    }
    return writeTextBytes(icoPath, out);
}

QString psSingleQuoted(const QString &value)
{
    QString copy = value;
    copy.replace(QLatin1Char('\''), QStringLiteral("''"));
    return QLatin1Char('\'') + copy + QLatin1Char('\'');
}

bool createWindowsLnkWithAumid(const QString &lnkPath,
                               const QString &targetExe,
                               const QString &arguments,
                               const QString &workingDir,
                               const QString &iconPath,
                               const QString &description,
                               const QString &aumid)
{
    const HRESULT initHr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    const bool didInit = SUCCEEDED(initHr);
    bool saved = false;

    IShellLinkW *shellLink = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER,
                                   IID_IShellLinkW, reinterpret_cast<void **>(&shellLink)))
        && shellLink) {
        const QString nativeTarget = QDir::toNativeSeparators(targetExe);
        const QString nativeWorkDir = QDir::toNativeSeparators(workingDir);
        const QString nativeIcon = QDir::toNativeSeparators(iconPath);
        shellLink->SetPath(reinterpret_cast<LPCWSTR>(nativeTarget.utf16()));
        shellLink->SetArguments(reinterpret_cast<LPCWSTR>(arguments.utf16()));
        shellLink->SetWorkingDirectory(reinterpret_cast<LPCWSTR>(nativeWorkDir.utf16()));
        shellLink->SetIconLocation(reinterpret_cast<LPCWSTR>(nativeIcon.utf16()), 0);
        shellLink->SetDescription(reinterpret_cast<LPCWSTR>(description.utf16()));

        if (!aumid.isEmpty()) {
            IPropertyStore *propStore = nullptr;
            if (SUCCEEDED(shellLink->QueryInterface(IID_IPropertyStore, reinterpret_cast<void **>(&propStore)))
                && propStore) {
                static const PROPERTYKEY kPkeyAppUserModelId = {
                    {0x9F4C2855, 0x9F79, 0x4B39, {0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3}}, 5
                };
                PROPVARIANT pv;
                PropVariantInit(&pv);
                const size_t chars = static_cast<size_t>(aumid.size()) + 1;
                pv.vt = VT_LPWSTR;
                pv.pwszVal = static_cast<LPWSTR>(CoTaskMemAlloc(chars * sizeof(wchar_t)));
                if (pv.pwszVal) {
                    memcpy(pv.pwszVal, aumid.utf16(), chars * sizeof(wchar_t));
                    propStore->SetValue(kPkeyAppUserModelId, pv);
                    propStore->Commit();
                    PropVariantClear(&pv);
                }
                propStore->Release();
            }
        }

        IPersistFile *persistFile = nullptr;
        if (SUCCEEDED(shellLink->QueryInterface(IID_IPersistFile, reinterpret_cast<void **>(&persistFile)))
            && persistFile) {
            const QString nativeLnk = QDir::toNativeSeparators(lnkPath);
            saved = SUCCEEDED(persistFile->Save(reinterpret_cast<LPCWSTR>(nativeLnk.utf16()), TRUE))
                && QFileInfo::exists(lnkPath);
            persistFile->Release();
        }
        shellLink->Release();
    }

    if (didInit) {
        CoUninitialize();
    }
    return saved;
}
#endif

QString buildLinuxDesktopEntryContent(const QString &title,
                                      const QString &displayName,
                                      const QString &resolvedHost,
                                      const QString &appId,
                                      const QString &iconPath,
                                      const QString &category,
                                      bool noDisplay)
{
    const QString desktopId = StandaloneApp::linuxDesktopId(appId);
    const bool isOpenIde = (appId == QLatin1String("mipo.openide"));
    const QString categories = (isOpenIde || category.compare(QStringLiteral("developer"), Qt::CaseInsensitive) == 0)
        ? QStringLiteral("Development;IDE;")
        : QStringLiteral("Utility;");
    const QString execSuffix = isOpenIde ? QStringLiteral(" %F") : QString();

    QString content = QStringLiteral(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Version=1.0\n"
        "Name=%1\n"
        "Comment=%2\n"
        "Exec=\"%3\" --standalone-app %4%5\n"
        "Icon=%6\n"
        "Terminal=false\n"
        "Categories=%7\n"
        "StartupNotify=true\n"
        "StartupWMClass=%8\n")
        .arg(title, displayName, resolvedHost, appId, execSuffix, iconPath, categories, desktopId);

    if (noDisplay) {
        content += QStringLiteral("NoDisplay=true\n");
    }
    if (isOpenIde) {
        content += QStringLiteral(
            "Actions=new-window;\n\n"
            "[Desktop Action new-window]\n"
            "Name=New Window\n"
            "Name[zh_CN]=新建窗口\n"
            "Name[zh_TW]=新增視窗\n"
            "Name[ja]=新しいウィンドウ\n"
            "Name[ko]=새 창\n"
            "Name[fr]=Nouvelle fenêtre\n"
            "Name[de]=Neues Fenster\n"
            "Name[es]=Nueva ventana\n"
            "Name[pt_BR]=Nova janela\n"
            "Name[ru]=Новое окно\n"
            "Exec=\"%1\" --standalone-app %2 --new-window\n")
            .arg(resolvedHost, appId);
    }
    return content;
}

} // namespace

namespace StandaloneApp {

QString ensureAppIconFile(const QVariantMap &app)
{
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty()) return {};
    const QString displayName = app.value(QStringLiteral("name")).toString().trimmed().isEmpty()
        ? appId
        : app.value(QStringLiteral("name")).toString().trimmed();
    const QString iconName = app.value(QStringLiteral("icon")).toString().trimmed();
    const QString category = app.value(QStringLiteral("category")).toString().trimmed();
    const QString slug = sanitizedBundleSlug(appId);

    const QString iconsDir = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("standalone-icons"));
    QDir().mkpath(iconsDir);

#ifdef Q_OS_WIN
    const QString iconPath = QDir(iconsDir).filePath(slug + QStringLiteral(".ico"));
    writeMultiSizeIco(iconPath, appId, iconName, category, displayName);
    const QString trayPngPath = QDir(iconsDir).filePath(slug + QStringLiteral(".png"));
    writeTextBytes(trayPngPath, renderAppIconPng(appId, iconName, category, displayName, 256));
    return iconPath;
#elif defined(Q_OS_MACOS)
    const QString iconPath = QDir(iconsDir).filePath(slug + QStringLiteral(".png"));
    writeTextBytes(iconPath, renderAppIconPng(appId, iconName, category, displayName, 512));
    return iconPath;
#else
    const QString iconPath = QDir(iconsDir).filePath(slug + QStringLiteral(".png"));
    writeTextBytes(iconPath, renderAppIconPng(appId, iconName, category, displayName, 256));
    return iconPath;
#endif
}

QString ensureAppTrayIconPng(const QVariantMap &app)
{
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty()) return {};
    const QString displayName = app.value(QStringLiteral("name")).toString().trimmed().isEmpty()
        ? appId
        : app.value(QStringLiteral("name")).toString().trimmed();
    const QString iconName = app.value(QStringLiteral("icon")).toString().trimmed();
    const QString category = app.value(QStringLiteral("category")).toString().trimmed();
    const QString slug = sanitizedBundleSlug(appId);

    const QString iconsDir = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("standalone-icons"));
    QDir().mkpath(iconsDir);
    const QString pngPath = QDir(iconsDir).filePath(slug + QStringLiteral(".png"));
#ifdef Q_OS_MACOS
    const int renderSize = 512;
#else
    const int renderSize = 256;
#endif
    writeTextBytes(pngPath, renderAppIconPng(appId, iconName, category, displayName, renderSize));
    return pngPath;
}

QString ensureRuntimeDesktopIdentity(const QVariantMap &app,
                                     const QString &hostExecutablePath)
{
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty() || appId == QLatin1String("mipo.memory")) return {};

    const QString resolvedHost = resolveHostExecutable(hostExecutablePath);
    const QString displayName = app.value(QStringLiteral("name")).toString().trimmed().isEmpty()
        ? appId
        : app.value(QStringLiteral("name")).toString().trimmed();
    const QString category = app.value(QStringLiteral("category")).toString().trimmed();
    const QString slug = sanitizedBundleSlug(appId);
    const QString title = shortcutDisplayTitle(displayName, slug);
    const QString iconPath = ensureAppIconFile(app);

#ifdef Q_OS_MACOS
    if (resolvedHost.isEmpty() || !QFileInfo::exists(resolvedHost)) return {};
    const QVariantMap status = shortcutStatus(appId);
    const QString existingBundle = status.value(QStringLiteral("bundlePath")).toString();
    if (status.value(QStringLiteral("exists")).toBool() && !existingBundle.isEmpty()) {
        if (ensureMacAppBundle(app, resolvedHost, existingBundle, nullptr)) {
            return existingBundle;
        }
    }
    const QString runtimeDir = standaloneRuntimeDir();
    if (!runtimeDir.isEmpty()) {
        const QString runtimeBundle = QDir(runtimeDir).filePath(title + QStringLiteral(".app"));
        if (ensureMacAppBundle(app, resolvedHost, runtimeBundle, nullptr)) {
            return runtimeBundle;
        }
    }
    return {};
#elif defined(Q_OS_WIN)
    Q_UNUSED(resolvedHost);
    Q_UNUSED(displayName);
    Q_UNUSED(category);
    Q_UNUSED(slug);
    Q_UNUSED(title);
    return iconPath;
#else
    if (resolvedHost.isEmpty() || !QFileInfo::exists(resolvedHost)) return iconPath;
    const QString appsDir = standaloneAppsDir();
    if (!QDir().mkpath(appsDir)) return iconPath;
    const QVariantMap status = shortcutStatus(appId);
    const bool hasUserShortcut = status.value(QStringLiteral("exists")).toBool();
    const QString desktopPath = QDir(appsDir).filePath(linuxDesktopId(appId) + QStringLiteral(".desktop"));
    const QString content = buildLinuxDesktopEntryContent(
        title, displayName, resolvedHost, appId, iconPath, category, !hasUserShortcut);
    writeTextBytes(desktopPath, content.toUtf8(),
                   QFileDevice::ExeOwner | QFileDevice::ReadGroup | QFileDevice::ReadOther);
    return desktopPath;
#endif
}

bool sendCommandToRunningInstance(const QString &appId,
                                  const QJsonObject &command,
                                  int maxAttempts)
{
    const QString serverName = instanceServerNameForApp(appId);
    if (serverName.isEmpty()) return false;

#ifdef Q_OS_WIN
    AllowSetForegroundWindow(ASFW_ANY);
#endif
    const QByteArray payload = QJsonDocument(command).toJson(QJsonDocument::Compact) + '\n';
    const int attempts = qBound(1, maxAttempts, 10);
    for (int i = 0; i < attempts; ++i) {
        QLocalSocket socket;
        socket.connectToServer(serverName, QIODevice::ReadWrite);
        if (socket.waitForConnected(220)) {
            socket.write(payload);
            socket.flush();
            socket.waitForBytesWritten(300);
            socket.waitForDisconnected(150);
            socket.disconnectFromServer();
            return true;
        }
        if (i + 1 < attempts) {
            QThread::msleep(60);
        }
    }
    return false;
}

QVariantMap shortcutStatus(const QString &appId)
{
    const QJsonObject index = readIndex();
    const QJsonObject entry = index.value(appId).toObject();
    if (entry.isEmpty()) {
        return {
            {QStringLiteral("exists"), false},
            {QStringLiteral("appId"), appId},
            {QStringLiteral("bundlePath"), QString()},
            {QStringLiteral("desktopPath"), QString()},
            {QStringLiteral("iconPath"), QString()},
            {QStringLiteral("title"), QString()}
        };
    }

    const QString bundlePath = entry.value(QStringLiteral("bundlePath")).toString();
    const QString desktopPath = entry.value(QStringLiteral("desktopPath")).toString();
    const QString iconPath = entry.value(QStringLiteral("iconPath")).toString();
    const QString hostExecutable = entry.value(QStringLiteral("hostExecutable")).toString();
    const QFileInfo bundleInfo(bundlePath);
    const bool bundleExists = !bundlePath.isEmpty() && (bundleInfo.exists() || bundleInfo.isSymLink());
#ifdef Q_OS_MACOS
    // Avoid probing ~/Desktop during routine startup/app-list status queries on macOS,
    // which otherwise triggers a TCC "Access Desktop Folder" system prompt on launch.
    const bool desktopExists = !desktopPath.isEmpty()
        && (QStandardPaths::isTestModeEnabled()
                ? (QFileInfo(desktopPath).exists() || QFileInfo(desktopPath).isSymLink())
                : bundleExists);
#else
    const QFileInfo desktopInfo(desktopPath);
    const bool desktopExists = !desktopPath.isEmpty() && (desktopInfo.exists() || desktopInfo.isSymLink());
#endif

    return {
        {QStringLiteral("exists"), bundleExists},
        {QStringLiteral("appId"), appId},
        {QStringLiteral("title"), entry.value(QStringLiteral("title")).toString()},
        {QStringLiteral("bundlePath"), bundleExists ? bundlePath : QString()},
        {QStringLiteral("desktopPath"), desktopExists ? desktopPath : QString()},
        {QStringLiteral("iconPath"), iconPath},
        {QStringLiteral("hostExecutable"), hostExecutable}
    };
}

QVariantMap createShortcut(const QVariantMap &app,
                           const QString &hostExecutablePath,
                           bool includeDesktop)
{
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty() || appId == QStringLiteral("mipo.memory")) {
        return makeError(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("该应用不支持创建独立快捷图标")));
    }

    const QString resolvedHost = resolveHostExecutable(hostExecutablePath);
    if (resolvedHost.isEmpty() || !QFileInfo::exists(resolvedHost)) {
        return makeError(QStringLiteral("HOST_BINARY_MISSING"), mipoTr(QStringLiteral("找不到 MIPO 主程序可执行文件")));
    }

    const QString displayName = app.value(QStringLiteral("name")).toString().trimmed().isEmpty()
        ? appId
        : app.value(QStringLiteral("name")).toString().trimmed();
    const QString version = app.value(QStringLiteral("version")).toString().trimmed().isEmpty()
        ? QStringLiteral("1.0.0")
        : app.value(QStringLiteral("version")).toString().trimmed();
    const QString iconName = app.value(QStringLiteral("icon")).toString().trimmed();
    const QString category = app.value(QStringLiteral("category")).toString().trimmed();
    const QString slug = sanitizedBundleSlug(appId);
    const QString title = shortcutDisplayTitle(displayName, slug);

    // Recreate cleanly when app title or bundle location changes
    const QJsonObject oldIndex = readIndex();
    const QJsonObject oldEntry = oldIndex.value(appId).toObject();
#ifdef Q_OS_MACOS
    const QString expectedBundlePath = QDir(standaloneAppsDir()).filePath(title + QStringLiteral(".app"));
#elif defined(Q_OS_WIN)
    const QString expectedBundlePath = QDir(standaloneAppsDir()).filePath(title + QStringLiteral(".lnk"));
#else
    const QString expectedBundlePath = QDir(standaloneAppsDir()).filePath(linuxDesktopId(appId) + QStringLiteral(".desktop"));
#endif
    if (!oldEntry.isEmpty() && oldEntry.value(QStringLiteral("bundlePath")).toString() != expectedBundlePath) {
        removeShortcut(appId);
    }

    const QString appsDir = standaloneAppsDir();
    const QString desktopDir = standaloneDesktopDir();
    if (!QDir().mkpath(appsDir)) {
        return makeError(QStringLiteral("DIR_CREATE_FAILED"), mipoTr(QStringLiteral("无法创建独立应用目录：%1")).arg(appsDir));
    }

    QString bundlePath;
    QString desktopPath;
    QString iconPath = ensureAppIconFile(app);

#ifdef Q_OS_MACOS
    bundlePath = QDir(appsDir).filePath(title + QStringLiteral(".app"));

    QString bundleErr;
    if (!ensureMacAppBundle(app, resolvedHost, bundlePath, &bundleErr)) {
        return makeError(QStringLiteral("BUNDLE_CREATE_FAILED"), bundleErr);
    }

    if (includeDesktop && !desktopDir.isEmpty()) {
        if (QDir().mkpath(desktopDir)) {
            const QString candidateDesktop = QDir(desktopDir).filePath(title + QStringLiteral(".app"));
            const QFileInfo existing(candidateDesktop);
            if (existing.isSymLink()) {
                QFile::remove(candidateDesktop);
            }
            if (ensureMacAppBundle(app, resolvedHost, candidateDesktop, nullptr)) {
                desktopPath = candidateDesktop;
            }
        }
    }
#elif defined(Q_OS_WIN)
    bundlePath = QDir(appsDir).filePath(title + QStringLiteral(".lnk"));
    const QString args = QStringLiteral("--standalone-app %1").arg(appId);
    const QString aumid = windowsAppUserModelId(appId);
    const QString workDir = QFileInfo(resolvedHost).absolutePath();
    auto createLnk = [&](const QString &lnkPath) -> bool {
        if (createWindowsLnkWithAumid(lnkPath, resolvedHost, args, workDir, iconPath, displayName, aumid)) {
            return true;
        }
        const QString ps = QStringLiteral(
            "$w = New-Object -ComObject WScript.Shell; "
            "$s = $w.CreateShortcut(%1); "
            "$s.TargetPath = %2; "
            "$s.Arguments = %3; "
            "$s.WorkingDirectory = %4; "
            "$s.IconLocation = %5; "
            "$s.Description = %6; "
            "$s.Save()")
            .arg(psSingleQuoted(QDir::toNativeSeparators(lnkPath)),
                 psSingleQuoted(QDir::toNativeSeparators(resolvedHost)),
                 psSingleQuoted(args),
                 psSingleQuoted(QDir::toNativeSeparators(workDir)),
                 psSingleQuoted(QDir::toNativeSeparators(iconPath)),
                 psSingleQuoted(displayName));
        QProcess p;
        p.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
            cpArgs->flags |= CREATE_NO_WINDOW;
        });
        p.start(QStringLiteral("powershell.exe"),
                {QStringLiteral("-NoProfile"), QStringLiteral("-NonInteractive"), QStringLiteral("-Command"), ps});
        return p.waitForFinished(15000) && p.exitCode() == 0 && QFileInfo::exists(lnkPath);
    };
    if (!createLnk(bundlePath)) {
        return makeError(QStringLiteral("SHORTCUT_CREATE_FAILED"), mipoTr(QStringLiteral("创建 Windows 独立快捷方式失败")));
    }
    if (includeDesktop && !desktopDir.isEmpty() && QDir().mkpath(desktopDir)) {
        const QString candidateDesktop = QDir(desktopDir).filePath(title + QStringLiteral(".lnk"));
        if (createLnk(candidateDesktop)) desktopPath = candidateDesktop;
    }
#else
    const QString desktopEntry = buildLinuxDesktopEntryContent(
        title, displayName, resolvedHost, appId, iconPath, category, false);
    bundlePath = QDir(appsDir).filePath(linuxDesktopId(appId) + QStringLiteral(".desktop"));
    if (!writeTextBytes(bundlePath, desktopEntry.toUtf8(),
                        QFileDevice::ExeOwner | QFileDevice::ReadGroup | QFileDevice::ReadOther)) {
        return makeError(QStringLiteral("DESKTOP_ENTRY_FAILED"), mipoTr(QStringLiteral("写入独立桌面入口失败")));
    }
    if (includeDesktop && !desktopDir.isEmpty() && QDir().mkpath(desktopDir)) {
        const QString candidateDesktop = QDir(desktopDir).filePath(linuxDesktopId(appId) + QStringLiteral(".desktop"));
        if (writeTextBytes(candidateDesktop, desktopEntry.toUtf8(),
                           QFileDevice::ExeOwner | QFileDevice::ReadGroup | QFileDevice::ReadOther)) {
            desktopPath = candidateDesktop;
        }
    }
#endif

    QJsonObject index = readIndex();
    index.insert(appId, QJsonObject{
        {QStringLiteral("appId"), appId},
        {QStringLiteral("name"), displayName},
        {QStringLiteral("title"), title},
        {QStringLiteral("bundlePath"), bundlePath},
        {QStringLiteral("desktopPath"), desktopPath},
        {QStringLiteral("iconPath"), iconPath},
        {QStringLiteral("hostExecutable"), resolvedHost},
        {QStringLiteral("createdAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate)}
    });
    QString idxErr;
    if (!writeIndex(index, &idxErr)) {
        return makeError(QStringLiteral("INDEX_WRITE_FAILED"), idxErr);
    }

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), appId},
        {QStringLiteral("title"), title},
        {QStringLiteral("bundlePath"), bundlePath},
        {QStringLiteral("desktopPath"), desktopPath},
        {QStringLiteral("iconPath"), iconPath}
    };
}

QVariantMap removeShortcut(const QString &appId)
{
    QJsonObject index = readIndex();
    const QJsonObject entry = index.value(appId).toObject();
    if (!entry.isEmpty()) {
        const QString desktopPath = entry.value(QStringLiteral("desktopPath")).toString();
        if (!desktopPath.isEmpty()) {
            const QFileInfo di(desktopPath);
            if (di.isSymLink() || di.isFile()) {
                QFile::remove(desktopPath);
            } else if (di.isDir() && desktopPath.endsWith(QStringLiteral(".app"))) {
                QDir(desktopPath).removeRecursively();
            }
        }
        const QString bundlePath = entry.value(QStringLiteral("bundlePath")).toString();
        if (!bundlePath.isEmpty()) {
            const QFileInfo bi(bundlePath);
            if (bi.isSymLink() || bi.isFile()) {
                QFile::remove(bundlePath);
            } else if (bi.isDir()) {
                QDir(bundlePath).removeRecursively();
            }
        }
        const QString iconPath = entry.value(QStringLiteral("iconPath")).toString();
        if (!iconPath.isEmpty() && QFileInfo::exists(iconPath)) {
            QFile::remove(iconPath);
        }
        index.remove(appId);
        writeIndex(index);
    }
    removeRuntimeBundle(appId);
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), appId}};
}

void removeRuntimeBundle(const QString &appId)
{
    const QString runtimeDir = standaloneRuntimeDir();
    if (!runtimeDir.isEmpty() && QFileInfo::exists(runtimeDir)) {
        const QFileInfoList entries = QDir(runtimeDir).entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot);
        for (const QFileInfo &entry : entries) {
            const QString metaPath = QDir(entry.absoluteFilePath())
                .filePath(QStringLiteral("Contents/Resources/mipo-standalone.json"));
            QFile mf(metaPath);
            if (!mf.open(QIODevice::ReadOnly)) continue;
            const QJsonObject meta = QJsonDocument::fromJson(mf.readAll()).object();
            if (meta.value(QStringLiteral("appId")).toString() == appId) {
                QDir(entry.absoluteFilePath()).removeRecursively();
            }
        }
    }
#if !defined(Q_OS_MACOS) && !defined(Q_OS_WIN)
    if (!shortcutStatus(appId).value(QStringLiteral("exists")).toBool()) {
        const QString runtimeDesktop = QDir(standaloneAppsDir()).filePath(linuxDesktopId(appId) + QStringLiteral(".desktop"));
        if (QFileInfo::exists(runtimeDesktop)) {
            QFile::remove(runtimeDesktop);
        }
    }
#endif
}

QVariantMap revealShortcut(const QString &appId)
{
    const QVariantMap status = shortcutStatus(appId);
    if (!status.value(QStringLiteral("exists")).toBool()) {
        return makeError(QStringLiteral("SHORTCUT_NOT_FOUND"), mipoTr(QStringLiteral("尚未为该应用创建独立图标")));
    }
    const QString desktopPath = status.value(QStringLiteral("desktopPath")).toString();
    const QString bundlePath = status.value(QStringLiteral("bundlePath")).toString();
    const QString target = !desktopPath.isEmpty() ? desktopPath : bundlePath;
#ifdef Q_OS_MACOS
    const bool ok = QProcess::startDetached(QStringLiteral("/usr/bin/open"), {QStringLiteral("-R"), target});
#elif defined(Q_OS_WIN)
    const bool ok = QProcess::startDetached(
        QStringLiteral("explorer.exe"),
        {QStringLiteral("/select,") + QDir::toNativeSeparators(target)});
#else
    const bool ok = QProcess::startDetached(QStringLiteral("xdg-open"), {QFileInfo(target).absolutePath()});
#endif
    if (!ok) {
        return makeError(QStringLiteral("REVEAL_FAILED"), mipoTr(QStringLiteral("无法在文件管理器中显示独立图标")));
    }
    return {{QStringLiteral("ok"), true}, {QStringLiteral("path"), target}};
}

QVariantMap launchStandaloneProcess(const QVariantMap &app,
                                    const QString &hostExecutablePath,
                                    const QVariantMap &launchOptions)
{
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty() || appId == QStringLiteral("mipo.memory")) {
        return makeError(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("不支持单独进程打开此应用")));
    }

    const QString resolvedHost = resolveHostExecutable(hostExecutablePath);
    if (resolvedHost.isEmpty() || !QFileInfo::exists(resolvedHost)) {
        return makeError(QStringLiteral("HOST_BINARY_MISSING"), mipoTr(QStringLiteral("找不到 MIPO 主程序可执行文件")));
    }

    const bool newWindow = launchOptions.value(QStringLiteral("newWindow"), false).toBool();
    const bool blank = launchOptions.value(QStringLiteral("blank"), false).toBool();
    const QString project = launchOptions.value(QStringLiteral("project")).toString().trimmed();
    QStringList files;
    for (const QVariant &v : launchOptions.value(QStringLiteral("files")).toList()) {
        const QString f = v.toString().trimmed();
        if (!f.isEmpty()) files.append(f);
    }

    // 1. If the single-instance standalone app is already running, forward directly over IPC.
    // This guarantees ONE app icon / ONE process and multiple native windows with zero duplicate bounce.
    QJsonObject ipcCmd;
    if (newWindow || blank || !project.isEmpty() || !files.isEmpty()) {
        ipcCmd.insert(QStringLiteral("cmd"), QStringLiteral("open_window"));
        ipcCmd.insert(QStringLiteral("newWindow"), true);
        ipcCmd.insert(QStringLiteral("blank"), blank && project.isEmpty() && files.isEmpty());
        if (!project.isEmpty()) ipcCmd.insert(QStringLiteral("project"), project);
        if (!files.isEmpty()) ipcCmd.insert(QStringLiteral("files"), QJsonArray::fromStringList(files));
    } else {
        ipcCmd.insert(QStringLiteral("cmd"), QStringLiteral("activate"));
    }
    if (sendCommandToRunningInstance(appId, ipcCmd, 2)) {
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("appId"), appId},
            {QStringLiteral("subApp"), true},
            {QStringLiteral("alreadyRunning"), true},
            {QStringLiteral("reusedInstance"), true}
        };
    }

    QStringList cliArgs{QStringLiteral("--standalone-app"), appId};
    if (newWindow) cliArgs << QStringLiteral("--new-window");
    if (!project.isEmpty()) cliArgs << QStringLiteral("--project") << project;
    for (const QString &f : files) {
        cliArgs << QStringLiteral("--open-file") << f;
    }

    bool started = false;
    bool launchedAsSubApp = false;
#ifdef Q_OS_MACOS
    const QString bundlePath = ensureRuntimeDesktopIdentity(app, resolvedHost);
    if (!bundlePath.isEmpty() && QFileInfo::exists(bundlePath)) {
        QStringList openArgs{QStringLiteral("-a"), bundlePath, QStringLiteral("--args")};
        openArgs.append(cliArgs);
        started = QProcess::startDetached(QStringLiteral("/usr/bin/open"), openArgs);
        launchedAsSubApp = started;
    }
    if (!started) {
        started = QProcess::startDetached(resolvedHost, cliArgs);
    }
#else
    const QString identityArtifact = ensureRuntimeDesktopIdentity(app, resolvedHost);
    launchedAsSubApp = !identityArtifact.isEmpty() || shortcutStatus(appId).value(QStringLiteral("exists")).toBool();
    started = QProcess::startDetached(resolvedHost, cliArgs);
#endif

    if (!started) {
        return makeError(QStringLiteral("LAUNCH_FAILED"), mipoTr(QStringLiteral("无法启动外部展示窗口")));
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), appId},
        {QStringLiteral("subApp"), launchedAsSubApp}
    };
}

QVariantMap launchMainPlatformProcess(const QString &hostExecutablePath,
                                      bool focusMemoryHome)
{
    const QString resolvedHost = resolveHostExecutable(hostExecutablePath);
    if (resolvedHost.isEmpty() || !QFileInfo::exists(resolvedHost)) {
        return makeError(QStringLiteral("HOST_BINARY_MISSING"), mipoTr(QStringLiteral("找不到 MIPO 主程序可执行文件")));
    }
    QJsonObject ipcCmd{
        {QStringLiteral("cmd"), focusMemoryHome ? QStringLiteral("activate_home") : QStringLiteral("activate")}
    };
    if (sendCommandToRunningInstance(QString(), ipcCmd, 2)) {
        return {{QStringLiteral("ok"), true}, {QStringLiteral("alreadyRunning"), true}};
    }
    QStringList args;
    if (focusMemoryHome) {
        args.append(QStringLiteral("--memory-home"));
    }
#ifdef Q_OS_MACOS
    const QFileInfo hostInfo(resolvedHost);
    const QDir hostMacDir = hostInfo.absoluteDir();
    const QDir hostContentsDir(QDir::cleanPath(hostMacDir.filePath(QStringLiteral(".."))));
    const QString mainBundle = QDir::cleanPath(hostContentsDir.filePath(QStringLiteral("..")));
    if (hostMacDir.dirName() == QLatin1String("MacOS")
        && hostContentsDir.dirName() == QLatin1String("Contents")
        && mainBundle.endsWith(QStringLiteral(".app"), Qt::CaseInsensitive)
        && QFileInfo::exists(mainBundle)) {
        QStringList openArgs{QStringLiteral("-a"), mainBundle};
        if (!args.isEmpty()) {
            openArgs << QStringLiteral("--args");
            openArgs.append(args);
        }
        if (QProcess::startDetached(QStringLiteral("/usr/bin/open"), openArgs)) {
            return {{QStringLiteral("ok"), true}};
        }
    }
#endif
    if (!QProcess::startDetached(resolvedHost, args)) {
        return makeError(QStringLiteral("LAUNCH_FAILED"), mipoTr(QStringLiteral("无法启动 MIPO HUB 主应用")));
    }
    return {{QStringLiteral("ok"), true}};
}

} // namespace StandaloneApp
