#include "appregistry.h"
#include "sidecarmanager.h"
#include "standaloneapp.h"

#include <QBuffer>
#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpSocket>
#include <QThread>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#include <limits>

#include "appregistry_internal.h"
#include "mipo_i18n.h"

namespace AppRegistryInternal {
QString targetPlatformName()
{
#ifdef Q_OS_MACOS
    return QStringLiteral("macos");
#elif defined(Q_OS_WIN)
    return QStringLiteral("windows");
#else
    return QStringLiteral("linux");
#endif
}

QString targetArchName()
{
#if defined(Q_PROCESSOR_ARM_64) || defined(__aarch64__) || defined(_M_ARM64)
    return QStringLiteral("arm64");
#else
    return QStringLiteral("x64");
#endif
}

static QString normalizePlatformToken(const QString &raw)
{
    const QString lower = raw.trimmed().toLower();
    if (lower == QStringLiteral("osx") || lower == QStringLiteral("darwin") || lower == QStringLiteral("mac") || lower == QStringLiteral("macos"))
        return QStringLiteral("macos");
    if (lower == QStringLiteral("win") || lower == QStringLiteral("win32") || lower == QStringLiteral("win64") || lower == QStringLiteral("windows"))
        return QStringLiteral("windows");
    if (lower == QStringLiteral("linux"))
        return QStringLiteral("linux");
    if (lower == QStringLiteral("any") || lower == QStringLiteral("all") || lower == QStringLiteral("*"))
        return QStringLiteral("any");
    return lower;
}

QStringList manifestDeclaredPlatforms(const QJsonObject &manifest)
{
    QStringList out;
    auto addToken = [&out](const QString &raw) {
        const QString norm = normalizePlatformToken(raw);
        if (!norm.isEmpty() && !out.contains(norm)) out.append(norm);
    };
    const QStringList keys{QStringLiteral("platforms"), QStringLiteral("os"), QStringLiteral("supported_platforms")};
    for (const QString &key : keys) {
        const QJsonValue val = manifest.value(key);
        if (val.isArray()) {
            for (const QJsonValue &item : val.toArray()) {
                if (item.isString()) addToken(item.toString());
            }
        } else if (val.isObject()) {
            const QJsonObject obj = val.toObject();
            for (auto it = obj.constBegin(); it != obj.constEnd(); ++it) addToken(it.key());
        } else if (val.isString()) {
            addToken(val.toString());
        }
    }
    return out;
}

bool manifestSupportsCurrentPlatform(const QJsonObject &manifest)
{
    const QStringList platforms = manifestDeclaredPlatforms(manifest);
    if (platforms.isEmpty()) return true;
    const QString curOs = targetPlatformName();
    const QString curOsArch = curOs + QLatin1Char('-') + targetArchName();
    for (const QString &token : platforms) {
        if (token == QStringLiteral("any") || token == curOs || token == curOsArch) return true;
    }
    return false;
}
} // namespace AppRegistryInternal

namespace {
using namespace AppRegistryInternal;

const QRegularExpression kSemVerPattern(QStringLiteral("^\\d+\\.\\d+\\.\\d+$"));

} // namespace

bool AppRegistry::copyPackage(const QString &source, const QString &destination, QString *error) const
{
#ifdef Q_OS_MACOS
    QProcess ditto;
    ditto.start(QStringLiteral("/usr/bin/ditto"), {source, destination});
    if (!ditto.waitForStarted() || !ditto.waitForFinished(120000) || ditto.exitCode() != 0) {
        if (error) *error = QString::fromUtf8(ditto.readAllStandardError()).trimmed();
        return false;
    }
    return true;
#else
    QDir().mkpath(destination);
    QDirIterator iterator(source, QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
                          QDirIterator::Subdirectories);
    const QString sourceRoot = QFileInfo(source).canonicalFilePath();
    while (iterator.hasNext()) {
        const QString path = iterator.next();
        const QFileInfo info(path);
        if (info.isSymLink()) {
            if (error) *error = mipoTr(QStringLiteral("本地应用包不能包含符号链接"));
            return false;
        }
        const QString relative = QDir(sourceRoot).relativeFilePath(path);
        const QString target = QDir(destination).filePath(relative);
        if (info.isDir()) {
            if (!QDir().mkpath(target)) {
                if (error) *error = mipoTr(QStringLiteral("无法创建应用目录"));
                return false;
            }
        } else {
            QDir().mkpath(QFileInfo(target).absolutePath());
            if (!QFile::copy(path, target) || !QFile::setPermissions(target, info.permissions())) {
                if (error) *error = mipoTr(QStringLiteral("复制应用文件失败：")) + relative;
                return false;
            }
        }
    }
    return true;
#endif
}

QString AppRegistry::officialAppsDir() const
{
    const QString envDir = qEnvironmentVariable("MIPO_OFFICIAL_APPS_DIR").trimmed();
    if (!envDir.isEmpty()) {
        const QFileInfo info(envDir);
        if (info.isDir()) return info.canonicalFilePath();
    }
    const QString appDir = QCoreApplication::applicationDirPath();
    const QStringList candidates{
        QDir(appDir).filePath(QStringLiteral("../Resources/official-apps")),
        QDir(appDir).filePath(QStringLiteral("official-apps")),
    };
    for (const QString &candidate : candidates) {
        const QFileInfo info(candidate);
        if (info.isDir()) return info.canonicalFilePath();
    }
#ifdef MIPO_OFFICIAL_APPS_SOURCE_DIR
    if (!QStandardPaths::isTestModeEnabled()) {
        const QFileInfo sourceInfo(QStringLiteral(MIPO_OFFICIAL_APPS_SOURCE_DIR));
        if (sourceInfo.isDir()) return sourceInfo.canonicalFilePath();
    }
#endif
    return {};
}

QVariantList AppRegistry::listOfficialCatalogApps() const
{
#ifdef MIPO_OFFLINE_EDITION
    return {};
#endif
    const QString rootPath = officialAppsDir();
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    if (m_officialCatalogCacheValid
        && m_officialCatalogCacheRoot == rootPath
        && (nowMs - m_officialCatalogCacheAtMs) < 60000) {
        return m_officialCatalogCache;
    }

    auto storeCache = [&](const QVariantList &list) -> QVariantList {
        m_officialCatalogCache = list;
        m_officialCatalogCacheRoot = rootPath;
        m_officialCatalogCacheAtMs = QDateTime::currentMSecsSinceEpoch();
        m_officialCatalogCacheValid = true;
        return m_officialCatalogCache;
    };

    if (rootPath.isEmpty()) {
        return storeCache(builtinOfficialCatalogApps());
    }
    QDir root(rootPath);
    QVariantList result;
    const auto directories = root.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    for (const QFileInfo &directory : directories) {
        if (directory.isSymLink()) continue;
        const QString dirName = directory.fileName();
        if (isReservedBrowserId(dirName) || dirName == QStringLiteral("whiteboard") || dirName == QStringLiteral("mipo.commerce")) continue;
        const QString canonicalDir = directory.canonicalFilePath();
        const QVariantMap manifest = readManifest(canonicalDir);
        if (manifest.isEmpty() || manifest.value(QStringLiteral("id")).toString() != dirName) continue;
        if (!manifest.value(QStringLiteral("platformSupported"), true).toBool()) continue;
        QString sha256;
        int fileCount = 0;
        qint64 totalBytes = 0;
        bool hasSymlink = false;
        if (!computePackageStats(canonicalDir, &sha256, &fileCount, &totalBytes, &hasSymlink, nullptr) || hasSymlink)
            continue;
        result.append(QVariantMap{
            {QStringLiteral("id"), manifest.value(QStringLiteral("id"))},
            {QStringLiteral("name"), manifest.value(QStringLiteral("name"))},
            {QStringLiteral("description"), manifest.value(QStringLiteral("description"))},
            {QStringLiteral("version"), manifest.value(QStringLiteral("version"))},
            {QStringLiteral("author"), manifest.value(QStringLiteral("author")).toString().isEmpty()
                                           ? QStringLiteral("MIPO Official")
                                           : manifest.value(QStringLiteral("author"))},
            {QStringLiteral("category"), manifest.value(QStringLiteral("category"))},
            {QStringLiteral("icon"), manifest.value(QStringLiteral("icon"))},
            {QStringLiteral("runtime"), manifest.value(QStringLiteral("runtime"))},
            {QStringLiteral("displayMode"), manifest.value(QStringLiteral("displayMode"))},
            {QStringLiteral("permissions"), manifest.value(QStringLiteral("permissions"))},
            {QStringLiteral("specVersion"), manifest.value(QStringLiteral("specVersion"))},
            {QStringLiteral("platform"), targetPlatformName()},
            {QStringLiteral("architecture"), targetArchName()},
            {QStringLiteral("available"), true},
            {QStringLiteral("official"), true},
            {QStringLiteral("beta"), manifest.value(QStringLiteral("beta")).toBool()},
            {QStringLiteral("storeVisible"), true},
            {QStringLiteral("source"), QStringLiteral("official-bundled")},
            {QStringLiteral("size"), totalBytes},
            {QStringLiteral("fileCount"), fileCount},
            {QStringLiteral("sha256"), sha256},
        });
    }
    return storeCache(result);
}

QVariantMap AppRegistry::installValidatedDirectory(const QString &source, const QVariantMap &manifest,
                                                   const QString &sourceType, const QString &sha256,
                                                   bool allowUpgrade, const QString &customRoot)
{
    const QString appId = manifest.value(QStringLiteral("id")).toString();
    const QString version = manifest.value(QStringLiteral("version")).toString().trimmed();
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")))
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    if (!validVersionSegment(version))
        return failure(QStringLiteral("INVALID_VERSION"), mipoTr(QStringLiteral("应用版本号无效")));
    if (isReservedBrowserId(appId))
        return failure(QStringLiteral("BUILTIN_APP_RESERVED"), mipoTr(QStringLiteral("内置浏览器由平台直接管理，不能通过应用目录覆盖安装")));

    QString checksumErr;
    if (!verifyPackageChecksums(source, &checksumErr)) {
        return failure(QStringLiteral("PACKAGE_HASH_MISMATCH"), checksumErr);
    }

    QString targetRoot = resolveInstallRootForApp(appId);
    const QString requestedRoot = urlToLocalPath(customRoot).trimmed();
    if (!requestedRoot.isEmpty() && supportsCustomInstallDir()) {
        if (!QDir::isAbsolutePath(requestedRoot))
            return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("安装目录必须是有效的绝对路径")));
        targetRoot = QDir::cleanPath(requestedRoot);
    }

    QDir root(targetRoot);
    if (!root.exists() && !QDir().mkpath(root.absolutePath()))
        return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("无法创建受管应用目录")));
    QDir staging(stagingRoot());
    if (!staging.exists() && !QDir().mkpath(staging.absolutePath()))
        return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("无法创建暂存目录")));

    const QString containerPath = root.filePath(appId);
    const QFileInfo containerInfo(containerPath);
    if (containerInfo.isSymLink())
        return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("受管应用目录不能是符号链接")));
    if (containerInfo.exists() && !allowUpgrade) {
        QString existingActiveVersion;
        if (QFileInfo::exists(QDir(containerPath).filePath(QStringLiteral("current.json")))) {
            existingActiveVersion = readAppCurrentState(containerPath).value(QStringLiteral("activeVersion")).toString().trimmed();
        } else {
            existingActiveVersion = readManifest(containerPath).value(QStringLiteral("version")).toString().trimmed();
        }
        // Reject duplicate installs of the same version, while allowing multi-version upgrades into applications/<id>/<ver>/
        if (existingActiveVersion.isEmpty() || existingActiveVersion == version || QFileInfo::exists(QDir(containerPath).filePath(version)))
            return failure(QStringLiteral("ALREADY_INSTALLED"), mipoTr(QStringLiteral("该应用目录已经存在")));
    }

    const QString opId = QUuid::createUuid().toString(QUuid::Id128);
    const QString stageName = QStringLiteral(".mipo-stage-") + opId;
    const QString stagePath = staging.filePath(stageName);
    QString error;
    if (!copyPackage(source, stagePath, &error)) {
        QDir(stagePath).removeRecursively();
        return failure(QStringLiteral("INSTALL_FAILED"), error.isEmpty() ? mipoTr(QStringLiteral("复制应用包失败")) : error);
    }

    if (!sha256.isEmpty() || !sourceType.isEmpty()) {
        const QString markerPath = QDir(stagePath).filePath(QStringLiteral(".mipo-marketplace.json"));
        QFile marker(markerPath);
        QJsonObject meta{
            {QStringLiteral("appId"), appId},
            {QStringLiteral("version"), version},
            {QStringLiteral("sha256"), sha256},
            {QStringLiteral("source"), sourceType},
            {QStringLiteral("official"), sourceType == QStringLiteral("official-bundled") || manifest.value(QStringLiteral("official")).toBool()},
            {QStringLiteral("thirdParty"), sourceType == QStringLiteral("third-party-local")}
        };
        if (!marker.open(QIODevice::WriteOnly | QIODevice::Truncate) ||
            marker.write(QJsonDocument(meta).toJson(QJsonDocument::Compact)) < 0) {
            QDir(stagePath).removeRecursively();
            return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("写入应用包元数据失败")));
        }
    }

    if (readManifest(stagePath).isEmpty()) {
        QDir(stagePath).removeRecursively();
        return failure(QStringLiteral("INVALID_PACKAGE"), mipoTr(QStringLiteral("复制后的应用清单校验失败")));
    }

    // Read existing multi-version state (or migrate legacy flat container on upgrade)
    QString previousVersion;
    QStringList retainedVersions;
    if (containerInfo.isDir()) {
        if (!QFileInfo::exists(QDir(containerPath).filePath(QStringLiteral("current.json")))) {
            const QVariantMap legacyManifest = readManifest(containerPath);
            const QString legacyVer = legacyManifest.value(QStringLiteral("version")).toString().trimmed();
            if (validVersionSegment(legacyVer) && legacyVer != version) {
                const QString migrateTmp = root.filePath(QStringLiteral(".mipo-migrate-") + opId);
                if (root.rename(appId, QFileInfo(migrateTmp).fileName())) {
                    QDir().mkpath(containerPath);
                    if (QDir().rename(migrateTmp, QDir(containerPath).filePath(legacyVer))) {
                        previousVersion = legacyVer;
                        retainedVersions.append(legacyVer);
                    } else {
                        QDir().rename(migrateTmp, containerPath);
                    }
                }
            }
        } else {
            const QVariantMap existingState = readAppCurrentState(containerPath);
            const QString active = existingState.value(QStringLiteral("activeVersion")).toString().trimmed();
            const QString prev = existingState.value(QStringLiteral("previousVersion")).toString().trimmed();
            if (validVersionSegment(active) && active != version) previousVersion = active;
            else if (validVersionSegment(prev) && prev != version) previousVersion = prev;
            for (const QVariant &v : existingState.value(QStringLiteral("versions")).toList()) {
                const QString vs = v.toString().trimmed();
                if (validVersionSegment(vs) && !retainedVersions.contains(vs)) retainedVersions.append(vs);
            }
        }
    }

    if (!QDir().mkpath(containerPath)) {
        QDir(stagePath).removeRecursively();
        return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("无法创建应用版本容器目录")));
    }

    const QString targetVersionDir = QDir(containerPath).filePath(version);
    const QString sameVerBackup = QDir(containerPath).filePath(QStringLiteral(".mipo-ver-backup-") + version + QLatin1Char('-') + opId);
    bool movedSameVersion = false;
    if (QFileInfo::exists(targetVersionDir)) {
        if (!QDir().rename(targetVersionDir, sameVerBackup)) {
            QDir(stagePath).removeRecursively();
            return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("无法替换已有同版本目录")));
        }
        movedSameVersion = true;
    }

    if (!QDir().rename(stagePath, targetVersionDir)) {
        // Cross-device fallback if staging and applications live on different mounts
        if (!copyPackage(stagePath, targetVersionDir, &error)) {
            if (movedSameVersion) QDir().rename(sameVerBackup, targetVersionDir);
            QDir(stagePath).removeRecursively();
            return failure(QStringLiteral("INSTALL_FAILED"), mipoTr(QStringLiteral("无法激活新安装的应用版本目录")));
        }
        QDir(stagePath).removeRecursively();
    }
    if (movedSameVersion) {
        QDir(sameVerBackup).removeRecursively();
    }

    // Update retained version list (keep at most 3 versions, preserving active & previous)
    QStringList cleanedVersions;
    for (const QString &v : retainedVersions) {
        if (v != version && QFileInfo(QDir(containerPath).filePath(v)).isDir()) {
            cleanedVersions.append(v);
        }
    }
    cleanedVersions.append(version);
    while (cleanedVersions.size() > 3) {
        int dropIdx = -1;
        for (int i = 0; i < cleanedVersions.size(); ++i) {
            if (cleanedVersions[i] != version && cleanedVersions[i] != previousVersion) {
                dropIdx = i;
                break;
            }
        }
        if (dropIdx < 0) break;
        const QString dropped = cleanedVersions.takeAt(dropIdx);
        QDir(QDir(containerPath).filePath(dropped)).removeRecursively();
    }

    QString stateErr;
    if (!writeAppCurrentState(containerPath, version, previousVersion, cleanedVersions, &stateErr)) {
        return failure(QStringLiteral("INSTALL_FAILED"), stateErr);
    }

    // Record per-app custom install root on Windows so multi-root discovery persists across restarts
    if (supportsCustomInstallDir() && QDir::cleanPath(targetRoot) != QDir::cleanPath(defaultAppsRoot())) {
        setAppInstallRoot(appId, targetRoot);
    }

    // Ensure isolated app-data dir and default-deny SDK grant token exist
    (void)appDataPath(appId);
    (void)ensureAppSdkToken(appId);

    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("app"), appSummary(targetVersionDir, containerPath)}};
}

QVariantMap AppRegistry::installOfficialApp(const QString &appId, const QString &customRoot)
{
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")))
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    if (isReservedBrowserId(appId))
        return failure(QStringLiteral("BUILTIN_APP_RESERVED"), mipoTr(QStringLiteral("内置浏览器已预装在平台中")));

    const QString officialRoot = officialAppsDir();
    if (officialRoot.isEmpty())
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("未找到官方应用包目录，请通过应用市场下载安装")));

    const QFileInfo sourceInfo(QDir(officialRoot).filePath(appId));
    if (sourceInfo.isSymLink() || !sourceInfo.isDir())
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("官方目录中未找到该应用")));

    const QString canonicalSource = sourceInfo.canonicalFilePath();
    QString error;
    const QVariantMap manifest = readManifest(canonicalSource, &error);
    if (manifest.isEmpty() || manifest.value(QStringLiteral("id")).toString() != appId)
        return failure(QStringLiteral("INVALID_PACKAGE"), error.isEmpty() ? mipoTr(QStringLiteral("官方应用清单无效")) : error);

    QString sha256;
    if (!computePackageStats(canonicalSource, &sha256, nullptr, nullptr, nullptr, &error))
        return failure(QStringLiteral("INVALID_PACKAGE"), error);

    return installValidatedDirectory(canonicalSource, manifest, QStringLiteral("official-bundled"), sha256, true, customRoot);
}

QVariantMap AppRegistry::validatePackage(const QString &sourceDirectory) const
{
    const QString localPath = urlToLocalPath(sourceDirectory);
    const QFileInfo sourceInfo(localPath);
    QStringList errors;
    QStringList warnings;
    if (localPath.isEmpty() || !sourceInfo.exists() || !sourceInfo.isDir() || sourceInfo.isSymLink()) {
        errors.append(mipoTr(QStringLiteral("请选择有效的本地应用包文件夹")));
        return {{QStringLiteral("ok"), false}, {QStringLiteral("valid"), false},
                {QStringLiteral("errors"), errors}, {QStringLiteral("warnings"), warnings}};
    }

    const QString source = sourceInfo.canonicalFilePath();
    if (QFileInfo::exists(QDir(source).filePath(QStringLiteral(".mipo-marketplace.json")))) {
        errors.append(mipoTr(QStringLiteral("应用包不能包含保留文件 .mipo-marketplace.json")));
    }

    QString manifestFileName = QStringLiteral("manifest.json");
    if (!QFileInfo::exists(QDir(source).filePath(manifestFileName))) {
        manifestFileName = QStringLiteral("mipo-app.json");
    }
    QFile manifestFile(QDir(source).filePath(manifestFileName));
    QJsonObject rawManifest;
    if (!manifestFile.open(QIODevice::ReadOnly)) {
        errors.append(mipoTr(QStringLiteral("缺少清单文件 manifest.json 或 mipo-app.json")));
    } else if (manifestFile.size() > 1024 * 1024) {
        errors.append(manifestFileName + mipoTr(QStringLiteral(" 大小超过 1 MB 限制")));
    } else {
        QJsonParseError parseError{};
        const QJsonDocument doc = QJsonDocument::fromJson(manifestFile.readAll(), &parseError);
        if (parseError.error != QJsonParseError::NoError || !doc.isObject()) {
            errors.append(manifestFileName + mipoTr(QStringLiteral(" 不是有效的 JSON 对象")));
        } else {
            rawManifest = doc.object();
        }
    }

    const QString specStr = rawManifest.value(QStringLiteral("spec_version")).toString().trimmed();
    int specVersion = rawManifest.value(QStringLiteral("schema_version")).toInt();
    if (specStr == QStringLiteral("4.0") || specStr == QStringLiteral("4")) specVersion = 4;
    else if (specStr == QStringLiteral("3.0") || specStr == QStringLiteral("3")) specVersion = 3;
    if (specVersion != 1 && specVersion != 2 && specVersion != 3 && specVersion != 4) {
        errors.append(mipoTr(QStringLiteral("spec_version 必须为 3.0 或 4.0（兼容 schema_version 1/2/3/4）")));
    } else if (specVersion < 3) {
        warnings.append(mipoTr(QStringLiteral("当前使用旧版清单，建议升级至 MAPS v3（spec_version: 3.0）")));
    }

    QString appId = rawManifest.value(QStringLiteral("app_id")).toString().trimmed();
    if (appId.isEmpty()) appId = rawManifest.value(QStringLiteral("id")).toString().trimmed();
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral(".."))) {
        errors.append(mipoTr(QStringLiteral("app_id/id 格式无效：仅允许字母、数字、点、下划线和连字符（最长 64 字符）")));
    } else if (isReservedBuiltInId(appId)) {
        errors.append(mipoTr(QStringLiteral("id 不能使用系统保留标识 mipo.memory / mipo.browser / com.mipo.browser")));
    }

    const QString version = rawManifest.value(QStringLiteral("version")).toString().trimmed();
    if (!kSemVerPattern.match(version).hasMatch()) {
        errors.append(mipoTr(QStringLiteral("version 必须遵循 SemVer 三段式版本号，例如 1.0.0")));
    }

    const QString name = localizedManifestText(rawManifest.value(QStringLiteral("name")));
    if (name.isEmpty()) {
        errors.append(mipoTr(QStringLiteral("缺少应用名称 name")));
    }

    const QString description = localizedManifestText(rawManifest.value(QStringLiteral("description")));
    if (description.isEmpty()) {
        warnings.append(mipoTr(QStringLiteral("建议填写应用简介 description")));
    }

    const QJsonValue authorVal = rawManifest.contains(QStringLiteral("publisher"))
        ? rawManifest.value(QStringLiteral("publisher"))
        : rawManifest.value(QStringLiteral("author"));
    const QString authorStr = authorVal.isString()
        ? authorVal.toString().trimmed()
        : authorVal.toObject().value(QStringLiteral("name")).toString().trimmed();
    if (authorStr.isEmpty()) {
        warnings.append(mipoTr(QStringLiteral("建议填写开发者署名 publisher / author")));
    }

    if (rawManifest.contains(QStringLiteral("automation"))) {
        if (!rawManifest.value(QStringLiteral("automation")).isObject() ||
            !validAutomation(rawManifest.value(QStringLiteral("automation")).toObject().toVariantMap())) {
            errors.append(mipoTr(QStringLiteral("automation 声明不符合 mipo-app-control-v1 规范")));
        }
    }

    QString checksumErr;
    if (!verifyPackageChecksums(source, &checksumErr)) {
        errors.append(checksumErr);
    }

    QString manifestError;
    const QVariantMap parsed = readManifest(source, &manifestError);
    if (parsed.isEmpty() && !manifestError.isEmpty() && !errors.contains(manifestError)) {
        errors.append(manifestError);
    }

    QString sha256;
    int fileCount = 0;
    qint64 totalBytes = 0;
    bool hasSymlink = false;
    QString statsError;
    if (!computePackageStats(source, &sha256, &fileCount, &totalBytes, &hasSymlink, &statsError)) {
        errors.append(statsError);
    } else {
        if (hasSymlink) errors.append(mipoTr(QStringLiteral("应用包内不允许包含符号链接（Symlink）")));
        if (fileCount == 0) errors.append(mipoTr(QStringLiteral("应用包目录不能为空")));
        if (fileCount > 5000) errors.append(mipoTr(QStringLiteral("应用包文件数量超过 5000 上限")));
        if (totalBytes > 100LL * 1024 * 1024) errors.append(mipoTr(QStringLiteral("应用包总大小超过 100 MB 上限")));
    }

    const bool valid = errors.isEmpty() && !parsed.isEmpty();
    return {{QStringLiteral("ok"), valid},
            {QStringLiteral("valid"), valid},
            {QStringLiteral("path"), source},
            {QStringLiteral("errors"), errors},
            {QStringLiteral("warnings"), warnings},
            {QStringLiteral("manifest"), parsed},
            {QStringLiteral("fileCount"), fileCount},
            {QStringLiteral("totalBytes"), totalBytes},
            {QStringLiteral("sha256"), sha256}};
}

QVariantMap AppRegistry::installThirdPartyPackage(const QString &sourceDirectory, const QString &customRoot)
{
    const QVariantMap check = validatePackage(sourceDirectory);
    if (!check.value(QStringLiteral("valid")).toBool()) {
        const QStringList errs = check.value(QStringLiteral("errors")).toStringList();
        return failure(QStringLiteral("INVALID_PACKAGE"),
                       errs.isEmpty() ? mipoTr(QStringLiteral("第三方应用包校验未通过")) : errs.join(QStringLiteral("；")));
    }
    const QString source = check.value(QStringLiteral("path")).toString();
    const QVariantMap manifest = check.value(QStringLiteral("manifest")).toMap();
    const QString sha256 = check.value(QStringLiteral("sha256")).toString();
    QVariantMap installed = installValidatedDirectory(
        source, manifest, QStringLiteral("third-party-local"), sha256, true, customRoot);
    if (installed.value(QStringLiteral("ok")).toBool()) {
        installed.insert(QStringLiteral("validation"), check);
    }
    return installed;
}

QString AppRegistry::urlToLocalPath(const QString &urlOrPath) const
{
    const QString trimmed = urlOrPath.trimmed();
    if (trimmed.isEmpty()) return {};
    if (trimmed.startsWith(QStringLiteral("file:"), Qt::CaseInsensitive)) {
        QString normalizedUrl = trimmed;
        normalizedUrl.replace(QLatin1Char('\\'), QLatin1Char('/'));
        const QUrl url(normalizedUrl);
        const QString local = url.toLocalFile();
        if (!local.isEmpty()) return local;
        if (!url.host().isEmpty()) {
            const QString host = QUrl::fromPercentEncoding(url.host().toUtf8());
            const QString decodedPath = url.path(QUrl::FullyDecoded);
#ifdef Q_OS_WIN
            return QDir::toNativeSeparators(QStringLiteral("//") + host + decodedPath);
#else
            return QStringLiteral("//") + host + decodedPath;
#endif
        }
        const QString decodedPath = url.path(QUrl::FullyDecoded);
        if (!decodedPath.isEmpty()) return decodedPath;
    }
    const QUrl url(trimmed);
    if (url.isLocalFile()) {
        const QString local = url.toLocalFile();
        if (!local.isEmpty()) return local;
    }
    return trimmed;
}

QVariantMap AppRegistry::readTextFile(const QString &urlOrPath) const
{
    const QString path = urlToLocalPath(urlOrPath);
    if (path.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("文件路径为空")));
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return failure(QStringLiteral("FILE_OPEN_FAILED"), mipoTr(QStringLiteral("无法读取文件：")) + file.errorString());
    if (file.size() > 10LL * 1024 * 1024)
        return failure(QStringLiteral("FILE_TOO_LARGE"), mipoTr(QStringLiteral("文件大小超过 10 MB 限制")));
    const QByteArray bytes = file.readAll();
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("path"), path},
            {QStringLiteral("content"), QString::fromUtf8(bytes)},
            {QStringLiteral("bytes"), bytes.size()}};
}

QVariantMap AppRegistry::writeTextFile(const QString &urlOrPath, const QString &content) const
{
    const QString path = urlToLocalPath(urlOrPath);
    if (path.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("文件路径为空")));
    const QByteArray bytes = content.toUtf8();
    if (bytes.size() > 10LL * 1024 * 1024)
        return failure(QStringLiteral("FILE_TOO_LARGE"), mipoTr(QStringLiteral("内容超过 10 MB 限制")));
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("无法写入文件：")) + file.errorString());
    if (file.write(bytes) != bytes.size())
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("写入文件内容不完整")));
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("path"), path},
            {QStringLiteral("bytes"), bytes.size()}};
}

QVariantMap AppRegistry::saveDataUrlImage(const QString &urlOrPath, const QString &dataUrl) const
{
    const QString path = urlToLocalPath(urlOrPath);
    if (path.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("输出路径为空")));
    const qsizetype commaIdx = dataUrl.indexOf(QLatin1Char(','));
    if (commaIdx <= 0 || !dataUrl.left(commaIdx).contains(QStringLiteral(";base64"), Qt::CaseInsensitive))
        return failure(QStringLiteral("INVALID_IMAGE_DATA"), mipoTr(QStringLiteral("图像数据格式无效")));
    const QByteArray raw = QByteArray::fromBase64(dataUrl.mid(commaIdx + 1).toLatin1());
    if (raw.isEmpty() || raw.size() > 50 * 1024 * 1024)
        return failure(QStringLiteral("INVALID_IMAGE_DATA"), mipoTr(QStringLiteral("图像解码失败或超过 50 MB 限制")));
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("无法保存图片：")) + file.errorString());
    if (file.write(raw) != raw.size())
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("保存图片不完整")));
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("path"), path},
            {QStringLiteral("bytes"), raw.size()}};
}

QVariantMap AppRegistry::readImageDataUrl(const QString &urlOrPath, int maxDim) const
{
    const QString path = urlToLocalPath(urlOrPath);
    if (path.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("图片路径为空")));
    const QFileInfo info(path);
    if (!info.exists() || !info.isFile())
        return failure(QStringLiteral("FILE_NOT_FOUND"), mipoTr(QStringLiteral("找不到所选图片文件")));
    if (info.size() <= 0 || info.size() > 15 * 1024 * 1024)
        return failure(QStringLiteral("IMAGE_TOO_LARGE"), mipoTr(QStringLiteral("图片文件大小需在 15 MB 以内")));

    QImage img(path);
    if (img.isNull())
        return failure(QStringLiteral("INVALID_IMAGE"), mipoTr(QStringLiteral("无法解码该图片，请选择 PNG / JPG / WebP 格式")));

    const int bound = qBound(128, maxDim, 1600);
    if (img.width() > bound || img.height() > bound) {
        img = img.scaled(bound, bound, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }

    QByteArray encoded;
    QString mime = QStringLiteral("image/png");
    {
        QBuffer buf(&encoded);
        buf.open(QIODevice::WriteOnly);
        img.save(&buf, "PNG");
    }
    if (encoded.isEmpty() || encoded.size() > 450 * 1024) {
        QByteArray jpg;
        QBuffer buf(&jpg);
        buf.open(QIODevice::WriteOnly);
        if (img.save(&buf, "JPEG", 88) && !jpg.isEmpty() && jpg.size() < encoded.size()) {
            encoded = jpg;
            mime = QStringLiteral("image/jpeg");
        }
    }
    if (encoded.isEmpty() || encoded.size() > 950 * 1024) {
        return failure(QStringLiteral("IMAGE_TOO_LARGE"), mipoTr(QStringLiteral("压缩后图片仍超过 1 MB 限制，请更换更清晰的小图")));
    }

    const QString dataUrl = QStringLiteral("data:") + mime + QStringLiteral(";base64,") + QString::fromLatin1(encoded.toBase64());
    return {{QStringLiteral("ok"), true},
            {QStringLiteral("dataUrl"), dataUrl},
            {QStringLiteral("width"), img.width()},
            {QStringLiteral("height"), img.height()},
            {QStringLiteral("bytes"), encoded.size()}};
}

QVariantMap AppRegistry::installPackage(const QString &sourceDirectory, const QString &customRoot)
{
    if (accessContextSet_ && !adminMode_)
        return failure(QStringLiteral("ADMIN_REQUIRED"), mipoTr(QStringLiteral("只有管理员可以安装平台应用包")));
    const QUrl sourceUrl(sourceDirectory);
    const QString localPath = sourceUrl.isLocalFile() ? sourceUrl.toLocalFile() : sourceDirectory;
    const QFileInfo sourceInfo(localPath);
    if (!sourceInfo.isDir()) return failure(QStringLiteral("INVALID_PACKAGE"), mipoTr(QStringLiteral("请选择包含 manifest.json 或 mipo-app.json 的本地应用包文件夹")));
    const QString source = sourceInfo.canonicalFilePath();
    QString error;
    const QVariantMap manifest = readManifest(source, &error);
    if (manifest.isEmpty()) return failure(QStringLiteral("INVALID_PACKAGE"), error);
    if (isReservedBuiltInId(manifest.value(QStringLiteral("id")).toString()))
        return failure(QStringLiteral("BUILTIN_APP_RESERVED"), mipoTr(QStringLiteral("系统核心内置应用由平台直接管理，不能通过应用目录覆盖安装")));

    QString sha256;
    computePackageStats(source, &sha256, nullptr, nullptr, nullptr, nullptr);
    return installValidatedDirectory(source, manifest, QString(), sha256, false, customRoot);
}

QVariantMap AppRegistry::uninstallApp(const QString &appId, bool serverAuthorized, bool removeUserData)
{
    if (!kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")))
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    if (isReservedBuiltInId(appId))
        return failure(QStringLiteral("BUILTIN_APP_PROTECTED"), mipoTr(QStringLiteral("系统核心内置应用不能卸载")));
    QString activeDir;
    QString containerDir;
    if (!locateInstalledApp(appId, &activeDir, &containerDir))
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("没有找到已安装的本地应用")));
    const QVariantMap summary = appSummary(activeDir, containerDir);
    if (summary.isEmpty() || summary.value(QStringLiteral("id")).toString() != appId)
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("应用不属于 MIPO 管理的本地应用目录")));
    const QString packageSource = summary.value(QStringLiteral("packageSource")).toString();
    const bool selfManaged = (packageSource == QStringLiteral("official-bundled") ||
                              packageSource == QStringLiteral("third-party-local") ||
                              summary.value(QStringLiteral("official")).toBool());
    if (accessContextSet_ && !adminMode_ && !serverAuthorized && !selfManaged)
        return failure(QStringLiteral("APP_AUTHORIZATION_REQUIRED"), mipoTr(QStringLiteral("请先验证账号对此应用的卸载权限")));

    if (sidecarManager_ && sidecarManager_->isRunning(appId)) {
        sidecarManager_->stop(appId);
    }
    if (localWebServers_.contains(appId)) {
        cleanupLocalWebServer(appId, true);
    }

    if (QProcess *proc = runningProcesses_.value(appId, nullptr)) {
        if (proc->state() != QProcess::NotRunning) {
            proc->closeWriteChannel();
            if (!proc->waitForFinished(3000))
                return failure(QStringLiteral("APP_STILL_RUNNING"), mipoTr(QStringLiteral("请先关闭正在运行的应用，再卸载")));
        }
        runningProcesses_.remove(appId);
        stdioControlApps_.remove(appId);
        proc->deleteLater();
    }

    if (!QDir(containerDir).removeRecursively())
        return failure(QStringLiteral("UNINSTALL_FAILED"), mipoTr(QStringLiteral("卸载失败，应用目录无法移除")));
    if (supportsCustomInstallDir()) {
        setAppInstallRoot(appId, QString());
    }
    if (removeUserData) {
        const QString dataDir = appDataPath(appId);
        if (!dataDir.isEmpty()) QDir(dataDir).removeRecursively();
    }
    StandaloneApp::removeShortcut(appId);
    QSettings settings;
    if (settings.value(QStringLiteral("apps/defaultAppId")).toString() == appId)
        settings.setValue(QStringLiteral("apps/defaultAppId"), kBuiltInMemoryId);
    settings.sync();
    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), appId}, {QStringLiteral("userDataPreserved"), !removeUserData}};
}

