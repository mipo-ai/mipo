#include "appregistry.h"
#include "standaloneapp.h"

#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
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
#include <QRandomGenerator>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpServer>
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
#include "sidecarmanager.h"

namespace {
using namespace AppRegistryInternal;

QString appPreferencesFilePath()
{
    const QString platformCfg = QDir(platformDataRoot()).filePath(QStringLiteral("platform/platform-config/app-preferences.ini"));
    const QString legacyCfg = QDir(platformDataRoot()).filePath(QStringLiteral("app-preferences.ini"));
    if (!QFileInfo::exists(platformCfg) && QFileInfo::exists(legacyCfg)) {
        QDir().mkpath(QFileInfo(platformCfg).absolutePath());
        QFile::copy(legacyCfg, platformCfg);
    }
    return platformCfg;
}

QString grantsFilePath()
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("platform/app-grants.json"));
}

QString storagePathsFilePath()
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("platform/storage-paths.json"));
}

QString installLocationsFilePath()
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("platform/install-locations.json"));
}

QJsonObject loadJsonObjectFile(const QString &path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly) || file.size() > 1024 * 1024) return {};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    return doc.isObject() ? doc.object() : QJsonObject{};
}

bool saveJsonObjectFile(const QString &path, const QJsonObject &obj)
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSaveFile save(path);
    const QByteArray bytes = QJsonDocument(obj).toJson(QJsonDocument::Indented);
    if (!save.open(QIODevice::WriteOnly) || save.write(bytes) != bytes.size() || !save.commit()) {
        return false;
    }
    QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
    return true;
}

QJsonObject loadGrantsDocument()
{
    QFile file(grantsFilePath());
    if (!file.open(QIODevice::ReadOnly) || file.size() > 4 * 1024 * 1024) {
        return QJsonObject{{QStringLiteral("schema"), 1}, {QStringLiteral("apps"), QJsonObject{}}};
    }
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    if (!doc.isObject()) {
        return QJsonObject{{QStringLiteral("schema"), 1}, {QStringLiteral("apps"), QJsonObject{}}};
    }
    QJsonObject obj = doc.object();
    if (!obj.value(QStringLiteral("apps")).isObject()) {
        obj.insert(QStringLiteral("apps"), QJsonObject{});
    }
    return obj;
}

bool saveGrantsDocument(const QJsonObject &doc)
{
    const QString path = grantsFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSaveFile save(path);
    const QByteArray bytes = QJsonDocument(doc).toJson(QJsonDocument::Indented);
    if (!save.open(QIODevice::WriteOnly) || save.write(bytes) != bytes.size() || !save.commit()) {
        return false;
    }
    QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
    return true;
}

QString generateRandomHexToken()
{
    QByteArray raw(32, Qt::Uninitialized);
    QRandomGenerator *rng = QRandomGenerator::system();
    for (int i = 0; i < raw.size(); i += 4) {
        const quint32 v = rng->generate();
        raw[i] = static_cast<char>((v >> 24) & 0xff);
        raw[i + 1] = static_cast<char>((v >> 16) & 0xff);
        raw[i + 2] = static_cast<char>((v >> 8) & 0xff);
        raw[i + 3] = static_cast<char>(v & 0xff);
    }
    return QString::fromLatin1(raw.toHex());
}

void enrichStandaloneMetadata(QVariantMap &app)
{
    const QString id = app.value(QStringLiteral("id")).toString();
    const auto palette = StandaloneApp::appBrandPalette(id, app.value(QStringLiteral("category")).toString());
    const QVariantMap shortcut = StandaloneApp::shortcutStatus(id);
    const QVariantMap runtimeCfg = app.value(QStringLiteral("runtimeConfig")).toMap();
    const bool supportsStandalone = id != kBuiltInMemoryId && runtimeCfg.value(QStringLiteral("standalone"), true).toBool();
    if (app.value(QStringLiteral("brandColor")).toString().trimmed().isEmpty()) {
        app.insert(QStringLiteral("brandColor"), palette.primary);
    }
    if (app.value(QStringLiteral("brandColorDark")).toString().trimmed().isEmpty()) {
        app.insert(QStringLiteral("brandColorDark"), palette.darkPrimary);
    }
    app.insert(QStringLiteral("supportsStandalone"), supportsStandalone);
    app.insert(QStringLiteral("standaloneShortcutCreated"), shortcut.value(QStringLiteral("exists")).toBool());
    app.insert(QStringLiteral("standaloneShortcutPath"), shortcut.value(QStringLiteral("bundlePath")).toString());
    app.insert(QStringLiteral("standaloneDesktopPath"), shortcut.value(QStringLiteral("desktopPath")).toString());
}

} // namespace

AppRegistry::~AppRegistry()
{
    if (sidecarManager_) {
        sidecarManager_->stopAll();
    }
    const QStringList webAppIds = localWebServers_.keys();
    for (const QString &webAppId : webAppIds) {
        cleanupLocalWebServer(webAppId, true);
    }
    const QList<QProcess *> procs = runningProcesses_.values();
    runningProcesses_.clear();
    stdioControlApps_.clear();
    for (QProcess *proc : procs) {
        if (proc) {
            proc->disconnect(this);
            if (proc->state() != QProcess::NotRunning) {
                proc->closeWriteChannel();
                if (!proc->waitForFinished(1500)) {
                    proc->terminate();
                    proc->waitForFinished(1000);
                }
            }
        }
    }
    if (nativeBridgeServer_) {
        nativeBridgeServer_->close();
        nativeBridgeServer_->deleteLater();
        nativeBridgeServer_ = nullptr;
    }
}

void AppRegistry::setAccessContext(const QString &username, bool admin)
{
    const QString cleaned = username.trimmed();
    const QString nextAccountKey = cleaned.isEmpty() ? QStringLiteral("local") : sanitizeAccountKey(cleaned);
    adminMode_ = admin && !cleaned.isEmpty();
    accessContextSet_ = true;
    activeAccountId_.clear();
    accountKey_ = nextAccountKey;
    invalidateAppCaches();
    emit appsChanged();
}

void AppRegistry::setAccountContext(const QString &accountId, const QString &username, bool admin)
{
    const QString cleanedId = accountId.trimmed();
    const QString cleanedUser = username.trimmed();
    const QString keySource = !cleanedId.isEmpty() ? cleanedId : cleanedUser;
    const QString nextAccountKey = keySource.isEmpty() ? QStringLiteral("local") : sanitizeAccountKey(keySource);
    adminMode_ = admin && (!cleanedUser.isEmpty() || !cleanedId.isEmpty());
    accessContextSet_ = true;
    activeAccountId_ = cleanedId;
    accountKey_ = nextAccountKey;
    invalidateAppCaches();
    emit appsChanged();
}

void AppRegistry::setEntitlementContext(const QVariantMap &billingModes,
                                        const QStringList &unlockedSubapps,
                                        bool proIncludesPaidSubapps,
                                        bool proLicensed)
{
    billingModes_.clear();
    for (auto it = billingModes.constBegin(); it != billingModes.constEnd(); ++it) {
        const QString id = it.key().trimmed().toLower();
        const QString mode = it.value().toString().trimmed().toLower();
        if (!id.isEmpty() && (mode == QLatin1String("free")
                              || mode == QLatin1String("one_time")
                              || mode == QLatin1String("buyout"))) {
            billingModes_.insert(id, mode);
        }
    }
    unlockedSubapps_.clear();
    for (const QString &raw : unlockedSubapps) {
        const QString id = raw.trimmed().toLower();
        if (!id.isEmpty()) unlockedSubapps_.insert(id);
    }
    proIncludesPaidSubapps_ = proIncludesPaidSubapps;
    proLicensed_ = proLicensed;
    emit appsChanged();
}

bool AppRegistry::isAppPaid(const QString &appId) const
{
    const QString mode = billingModes_.value(appId.trimmed().toLower(), QStringLiteral("free"));
    return mode == QLatin1String("one_time") || mode == QLatin1String("buyout");
}

QVariantMap AppRegistry::checkSubAppAccess(const QString &appId) const
{
    const QString lower = appId.trimmed().toLower();
    const QString mode = billingModes_.value(lower, QStringLiteral("free"));
    if (lower.isEmpty() || lower == QLatin1String("mipo.memory") || mode == QLatin1String("free")) {
        return {
            {QStringLiteral("allowed"), true},
            {QStringLiteral("appId"), lower},
            {QStringLiteral("billingMode"), QStringLiteral("free")},
            {QStringLiteral("accountBound"), false},
            {QStringLiteral("requiresSignIn"), false},
            {QStringLiteral("reasonCode"), QString()},
            {QStringLiteral("message"), QString()},
        };
    }
    if (adminMode_) {
        return {
            {QStringLiteral("allowed"), true},
            {QStringLiteral("appId"), lower},
            {QStringLiteral("billingMode"), mode},
            {QStringLiteral("accountBound"), true},
            {QStringLiteral("requiresSignIn"), false},
            {QStringLiteral("reasonCode"), QString()},
            {QStringLiteral("message"), QString()},
        };
    }
    const bool hasAccount = !activeAccountId_.isEmpty()
        || (accessContextSet_ && accountKey_ != QLatin1String("local"));
    if (!hasAccount) {
        return {
            {QStringLiteral("allowed"), false},
            {QStringLiteral("appId"), lower},
            {QStringLiteral("billingMode"), mode},
            {QStringLiteral("accountBound"), true},
            {QStringLiteral("requiresSignIn"), true},
            {QStringLiteral("reasonCode"), QStringLiteral("SUBAPP_ACCOUNT_REQUIRED")},
            {QStringLiteral("message"), mipoTr(QStringLiteral("该付费子应用与账号绑定，请先登录已购买的 MIPO 账号"))},
        };
    }
    if (unlockedSubapps_.contains(lower) || (proLicensed_ && proIncludesPaidSubapps_)) {
        return {
            {QStringLiteral("allowed"), true},
            {QStringLiteral("appId"), lower},
            {QStringLiteral("billingMode"), mode},
            {QStringLiteral("accountBound"), true},
            {QStringLiteral("requiresSignIn"), false},
            {QStringLiteral("reasonCode"), QString()},
            {QStringLiteral("message"), QString()},
        };
    }
    return {
        {QStringLiteral("allowed"), false},
        {QStringLiteral("appId"), lower},
        {QStringLiteral("billingMode"), mode},
        {QStringLiteral("accountBound"), true},
        {QStringLiteral("requiresSignIn"), false},
        {QStringLiteral("reasonCode"), QStringLiteral("SUBAPP_PAYMENT_REQUIRED")},
        {QStringLiteral("message"), mipoTr(QStringLiteral("当前账号尚未购买该付费子应用，请先购买或切换至已购账号"))},
    };
}

QString AppRegistry::platformDataRootPath() const
{
    return platformDataRoot();
}

bool AppRegistry::supportsCustomInstallDir() const
{
#ifdef Q_OS_WIN
    return true;
#else
    const QString flag = qEnvironmentVariable("MIPO_TEST_CUSTOM_STORAGE_DIRS").trimmed().toLower();
    return flag == QStringLiteral("1") || flag == QStringLiteral("true");
#endif
}

QString AppRegistry::defaultAppsRoot() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("applications"));
}

QString AppRegistry::defaultAppsRootPath() const
{
    return defaultAppsRoot();
}

QString AppRegistry::appsRoot() const
{
    if (supportsCustomInstallDir()) {
        const QJsonObject cfg = loadJsonObjectFile(storagePathsFilePath());
        const QString custom = cfg.value(QStringLiteral("applicationsDir")).toString().trimmed();
        if (!custom.isEmpty() && QDir::isAbsolutePath(custom)) {
            return QDir::cleanPath(custom);
        }
    }
    return defaultAppsRoot();
}

QVariantMap AppRegistry::setCustomAppsRootPath(const QString &dirPath)
{
    if (!supportsCustomInstallDir()) {
        return failure(QStringLiteral("PLATFORM_UNSUPPORTED"), mipoTr(QStringLiteral("自定义子应用安装目录仅支持 Windows 平台")));
    }
    const QString localPath = urlToLocalPath(dirPath).trimmed();
    QJsonObject cfg = loadJsonObjectFile(storagePathsFilePath());
    if (localPath.isEmpty()) {
        cfg.remove(QStringLiteral("applicationsDir"));
        if (!saveJsonObjectFile(storagePathsFilePath(), cfg)) {
            return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法恢复默认安装目录配置")));
        }
        emit appsChanged();
        return {{QStringLiteral("ok"), true}, {QStringLiteral("path"), defaultAppsRoot()}, {QStringLiteral("isCustom"), false}};
    }
    if (!QDir::isAbsolutePath(localPath)) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("请选择有效的绝对目录路径")));
    }
    if (!QDir().mkpath(localPath)) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("无法创建或访问所选安装目录")));
    }
    const QFileInfo info(localPath);
    if (!info.isDir() || info.isSymLink()) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("安装目录必须是有效的本地文件夹")));
    }
    const QString clean = info.canonicalFilePath().isEmpty() ? QDir::cleanPath(localPath) : info.canonicalFilePath();
    if (QDir::cleanPath(clean) == QDir::cleanPath(defaultAppsRoot())) {
        cfg.remove(QStringLiteral("applicationsDir"));
    } else {
        cfg.insert(QStringLiteral("applicationsDir"), clean);
    }
    if (!saveJsonObjectFile(storagePathsFilePath(), cfg)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法保存自定义安装目录配置")));
    }
    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("path"), clean}, {QStringLiteral("isCustom"), cfg.contains(QStringLiteral("applicationsDir"))}};
}

QString AppRegistry::resolveInstallRootForApp(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (supportsCustomInstallDir() && kAppIdPattern.match(trimmed).hasMatch()) {
        const QJsonObject locations = loadJsonObjectFile(installLocationsFilePath());
        const QString custom = locations.value(trimmed).toString().trimmed();
        if (!custom.isEmpty() && QDir::isAbsolutePath(custom)) {
            return QDir::cleanPath(custom);
        }
    }
    return appsRoot();
}

QVariantMap AppRegistry::setAppInstallRoot(const QString &appId, const QString &dirPath)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    if (!supportsCustomInstallDir()) {
        return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("installRoot"), defaultAppsRoot()}};
    }
    const QString localPath = urlToLocalPath(dirPath).trimmed();
    QJsonObject locations = loadJsonObjectFile(installLocationsFilePath());
    if (localPath.isEmpty()) {
        locations.remove(trimmed);
        saveJsonObjectFile(installLocationsFilePath(), locations);
        return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("installRoot"), appsRoot()}};
    }
    if (!QDir::isAbsolutePath(localPath) || !QDir().mkpath(localPath)) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("无法创建或访问所选安装目录")));
    }
    const QFileInfo info(localPath);
    if (!info.isDir() || info.isSymLink()) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("安装目录必须是有效的本地文件夹")));
    }
    const QString clean = info.canonicalFilePath().isEmpty() ? QDir::cleanPath(localPath) : info.canonicalFilePath();
    locations.insert(trimmed, clean);
    if (!saveJsonObjectFile(installLocationsFilePath(), locations)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法保存应用安装位置记录")));
    }
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("installRoot"), clean}};
}

QStringList AppRegistry::allSearchAppsRoots() const
{
    QStringList roots;
    auto addUnique = [&roots](const QString &candidate) {
        const QString clean = QDir::cleanPath(candidate.trimmed());
        if (clean.isEmpty()) return;
        for (const QString &existing : roots) {
            if (QDir::cleanPath(existing).compare(clean, Qt::CaseInsensitive) == 0) return;
        }
        roots.append(clean);
    };
    addUnique(appsRoot());
    addUnique(defaultAppsRoot());
    if (supportsCustomInstallDir()) {
        const QJsonObject locations = loadJsonObjectFile(installLocationsFilePath());
        for (auto it = locations.constBegin(); it != locations.constEnd(); ++it) {
            const QString p = it.value().toString().trimmed();
            if (!p.isEmpty() && QDir::isAbsolutePath(p)) addUnique(p);
        }
    }
    return roots;
}

bool AppRegistry::locateInstalledApp(const QString &appId, QString *activeDirOut,
                                     QString *containerDirOut, QString *rootDirOut) const
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) return false;
    QStringList orderedRoots;
    const QString preferred = resolveInstallRootForApp(trimmed);
    if (!preferred.isEmpty()) orderedRoots.append(preferred);
    for (const QString &r : allSearchAppsRoots()) {
        if (!orderedRoots.contains(r)) orderedRoots.append(r);
    }
    for (const QString &rootPath : orderedRoots) {
        QString container;
        QString active;
        if (managedAppContainerDirectory(rootPath, trimmed, &container)
            && managedAppDirectory(rootPath, trimmed, &active)) {
            if (activeDirOut) *activeDirOut = active;
            if (containerDirOut) *containerDirOut = container;
            if (rootDirOut) *rootDirOut = rootPath;
            return true;
        }
    }
    return false;
}

QString AppRegistry::legacyAppsRoot() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("apps"));
}

QString AppRegistry::stagingRoot() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("staging"));
}

QString AppRegistry::downloadsRoot() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("downloads"));
}

QString AppRegistry::logsRoot() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("logs"));
}

QString AppRegistry::platformDir() const
{
    return QDir(platformDataRoot()).filePath(QStringLiteral("platform"));
}

QString AppRegistry::appDataPath(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch() || trimmed.contains(QStringLiteral(".."))) return {};
    bool isolateByAccount = isAppPaid(trimmed);
    if (!isolateByAccount) {
        QString activeDir;
        if (locateInstalledApp(trimmed, &activeDir)) {
            const QVariantMap manifest = readManifest(activeDir);
            if (manifest.value(QStringLiteral("accountIsolated"), false).toBool()) {
                isolateByAccount = true;
            }
        }
    }
    const QString scopeSegment = isolateByAccount
        ? (accountKey_ == QLatin1String("local")
            ? QStringLiteral("local")
            : (accountKey_.startsWith(QStringLiteral("acct-"))
                ? accountKey_
                : (QStringLiteral("acct-") + accountKey_)))
        : QStringLiteral("shared");
    const QString base = QDir(platformDataRoot())
        .filePath(QStringLiteral("app-data/") + scopeSegment + QLatin1Char('/') + trimmed);
    // One-time seamless migration for free sub-apps from legacy `app-data/local/<appId>` -> `app-data/shared/<appId>`.
    if (scopeSegment == QLatin1String("shared") && !QDir(base).exists()) {
        const QString legacyLocal = QDir(platformDataRoot())
            .filePath(QStringLiteral("app-data/local/") + trimmed);
        if (QDir(legacyLocal).exists()) {
            QDir().mkpath(QFileInfo(base).absolutePath());
            QDir().rename(legacyLocal, base);
        }
    }
    QDir().mkpath(QDir(base).filePath(QStringLiteral("files")));
#ifndef Q_OS_WIN
    QFile::setPermissions(base, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
#endif
    return QFileInfo(base).canonicalFilePath().isEmpty() ? QDir::cleanPath(base) : QFileInfo(base).canonicalFilePath();
}

QString AppRegistry::appsRootPath() const
{
    return appsRoot();
}

QVariantMap AppRegistry::builtInBrowserApp() const
{
    return {};
}

void AppRegistry::recoverInterruptedMarketplaceOperations() const
{
    const auto recoverInRoot = [this](const QString &rootPath) {
        QDir root(rootPath);
        if (!root.exists()) return;
        const QRegularExpression scratchPattern(QStringLiteral("^\\.mipo-(download|stage|migrate)-[a-f0-9]{32}$"));
        const QRegularExpression backupPattern(QStringLiteral("^\\.mipo-backup-[A-Za-z0-9][A-Za-z0-9._-]{0,63}-[a-f0-9]{32}$"));
        const QFileInfoList entries = root.entryInfoList(
            QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System, QDir::Name);
        for (const QFileInfo &entry : entries) {
            const QString name = entry.fileName();
            if (scratchPattern.match(name).hasMatch()) {
                if (entry.isSymLink()) QFile::remove(entry.absoluteFilePath());
                else if (entry.isDir()) QDir(entry.absoluteFilePath()).removeRecursively();
                else QFile::remove(entry.absoluteFilePath());
                continue;
            }
            if (!backupPattern.match(name).hasMatch() || entry.isSymLink() || !entry.isDir()) continue;
            const QVariantMap backupManifest = readManifest(entry.absoluteFilePath());
            const QString appId = backupManifest.value(QStringLiteral("id")).toString();
            if (appId.isEmpty() || !name.startsWith(QStringLiteral(".mipo-backup-") + appId + QLatin1Char('-'))) continue;
            const QString destination = root.filePath(appId);
            const QFileInfo destinationInfo(destination);
            if (!destinationInfo.exists() && !destinationInfo.isSymLink()) {
                root.rename(name, appId);
                continue;
            }
            QString canonicalDestination;
            if (managedAppDirectory(root.absolutePath(), appId, &canonicalDestination) &&
                readManifest(canonicalDestination).value(QStringLiteral("id")).toString() == appId)
                QDir(entry.absoluteFilePath()).removeRecursively();
        }
    };
    for (const QString &r : allSearchAppsRoots()) {
        recoverInRoot(r);
    }
    recoverInRoot(legacyAppsRoot());
    recoverInRoot(stagingRoot());
}

void AppRegistry::migrateLegacyAppsDirectory()
{
    QDir legacyDir(legacyAppsRoot());
    if (!legacyDir.exists()) return;
    QDir appsDir(appsRoot());
    QDir().mkpath(appsDir.absolutePath());

    const auto entries = legacyDir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    for (const QFileInfo &entry : entries) {
        if (entry.isSymLink()) continue;
        const QString appId = entry.fileName();
        if (!kAppIdPattern.match(appId).hasMatch() || isReservedBuiltInId(appId)) continue;
        const QString container = appsDir.filePath(appId);
        if (QFileInfo::exists(container)) continue;

        const QVariantMap manifest = readManifest(entry.canonicalFilePath());
        if (manifest.isEmpty() || manifest.value(QStringLiteral("id")).toString() != appId) continue;
        const QString version = manifest.value(QStringLiteral("version")).toString().trimmed();
        if (!validVersionSegment(version)) continue;

        if (!QDir().mkpath(container)) continue;
        const QString targetVerDir = QDir(container).filePath(version);
        if (QDir().rename(entry.canonicalFilePath(), targetVerDir)) {
            writeAppCurrentState(container, version, QString(), {version});
            ensureAppSdkToken(appId);
        }
    }
}

void AppRegistry::reconcileOfficialApps()
{
    m_installedAppsCacheValid = false;
    invalidateAppCaches();
    syncInstalledOfficialApps();
    m_installedAppsCacheValid = false;
    invalidateAppCaches();
    emit appsChanged();
}

QVariantMap AppRegistry::sidecarConfigForApp(const QString &appId) const
{
    const QString id = appId.trimmed();
    if (id.isEmpty()) return {};
    const QVariantMap installed = appById(id);
    const QVariantMap installedSc = installed.value(QStringLiteral("sidecar")).toMap();
    if (!installedSc.value(QStringLiteral("entryPath")).toString().trimmed().isEmpty()) {
        return installedSc;
    }
    const QString envAppDir = qEnvironmentVariable("MIPO_APP_DIR").trimmed();
    if (!envAppDir.isEmpty() && QFileInfo(envAppDir).isDir()) {
        const QVariantMap envManifest = readManifest(QFileInfo(envAppDir).canonicalFilePath());
        if (envManifest.value(QStringLiteral("id")).toString().trimmed() == id) {
            const QVariantMap envSc = envManifest.value(QStringLiteral("sidecar")).toMap();
            if (!envSc.value(QStringLiteral("entryPath")).toString().trimmed().isEmpty()) {
                return envSc;
            }
        }
    }
    // Fallback for official sub-apps (e.g. web-dist bundles or legacy installs) whose host bundle ships the matching MAPS v4 sidecar
    if (installed.value(QStringLiteral("official")).toBool() && id.startsWith(QStringLiteral("mipo."))) {
        const QString suffix = id.mid(5);
        if (!suffix.isEmpty()) {
#ifdef Q_OS_WIN
            const QString binName = QStringLiteral("mipo-sidecar-") + suffix + QStringLiteral(".exe");
#else
            const QString binName = QStringLiteral("mipo-sidecar-") + suffix;
#endif
            QStringList searchDirs;
            const QString envScDir = qEnvironmentVariable("MIPO_SIDECARS_DIR").trimmed();
            if (!envScDir.isEmpty()) searchDirs << envScDir;
            const QString appBinDir = QCoreApplication::applicationDirPath();
            if (!appBinDir.isEmpty()) {
                searchDirs << QDir(appBinDir).filePath(QStringLiteral("sidecars"))
                           << QDir(appBinDir).filePath(QStringLiteral("../Resources/sidecars"));
            }
            const QString officialRoot = officialAppsDir();
            if (!officialRoot.isEmpty()) {
                searchDirs << QDir(officialRoot).filePath(QStringLiteral("../sidecars"));
            }
#ifdef MIPO_SIDECARS_BUILD_DIR
            searchDirs << QStringLiteral(MIPO_SIDECARS_BUILD_DIR);
#endif
            for (const QString &dir : searchDirs) {
                if (dir.isEmpty()) continue;
                const QString candidate = QDir(dir).filePath(binName);
                if (QFileInfo::exists(candidate) && QFileInfo(candidate).isFile()) {
                    return {
                        {QStringLiteral("protocol"), QStringLiteral("jsonrpc-stdio-v1")},
                        {QStringLiteral("restartPolicy"), QStringLiteral("on-failure")},
                        {QStringLiteral("entryPath"), QFileInfo(candidate).canonicalFilePath()}
                    };
                }
            }
        }
    }
    return {};
}

void AppRegistry::syncInstalledOfficialApps()
{
    const QString officialRoot = officialAppsDir();
    if (officialRoot.isEmpty()) return;

    QSet<QString> syncedIds;
    for (const QString &rootPath : allSearchAppsRoots()) {
        QDir root(rootPath);
        if (!root.exists()) continue;
        const auto entries = root.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
        for (const QFileInfo &entry : entries) {
            if (entry.isSymLink()) continue;
            const QString appId = entry.fileName();
            if (syncedIds.contains(appId)) continue;
            QString activeDir;
            if (!managedAppDirectory(root.absolutePath(), appId, &activeDir)) continue;
            const QVariantMap installed = appSummary(activeDir, entry.canonicalFilePath());
            if (installed.isEmpty() || !installed.value(QStringLiteral("official")).toBool()) continue;
            syncedIds.insert(appId);
            const QString pkgSource = installed.value(QStringLiteral("packageSource")).toString().trimmed();
            if (installed.value(QStringLiteral("thirdParty")).toBool()
                || pkgSource == QStringLiteral("third-party-local")) {
                continue;
            }

            const QFileInfo sourceInfo(QDir(officialRoot).filePath(appId));
            if (sourceInfo.isSymLink() || !sourceInfo.isDir()) continue;
            const QString sourceDir = sourceInfo.canonicalFilePath();
            const QVariantMap sourceManifest = readManifest(sourceDir);
            if (sourceManifest.isEmpty() || sourceManifest.value(QStringLiteral("id")).toString() != appId) continue;

            QString sourceSha256;
            if (!computePackageStats(sourceDir, &sourceSha256, nullptr, nullptr, nullptr, nullptr) || sourceSha256.isEmpty()) {
                continue;
            }
            const bool sourceHasSidecar = sourceManifest.value(QStringLiteral("hasSidecar")).toBool();
            const bool installedHasSidecar = installed.value(QStringLiteral("hasSidecar")).toBool();
            const int sourceSpec = sourceManifest.value(QStringLiteral("specVersion")).toInt();
            const int installedSpec = installed.value(QStringLiteral("specVersion")).toInt();
            const QString sourceVer = sourceManifest.value(QStringLiteral("version")).toString().trimmed();
            const QString installedVer = installed.value(QStringLiteral("version")).toString().trimmed();
            const int verCmp = compareSemVer(sourceVer, installedVer);

            // Mandatory v4 ABI migration: upgrade stale pre-v4 official packages (including
            // marketplace-remote installs) whose bundled replacement uses Rust sidecars or MAPS v4,
            // as well as newer or updated same-version official bundles, while keeping strictly
            // newer v4-compatible remote marketplace releases intact.
            const bool needsAbiUpgrade = (sourceHasSidecar && !installedHasSidecar)
                || (sourceSpec >= 4 && installedSpec < 4);
            if (!needsAbiUpgrade) {
                if (verCmp < 0) continue;
                if (verCmp == 0 && sourceSha256 == installed.value(QStringLiteral("marketplaceSha256")).toString()) {
                    continue;
                }
            }
            installValidatedDirectory(sourceDir, sourceManifest, QStringLiteral("official-bundled"), sourceSha256, true, rootPath);
        }
    }
}

QVariantMap AppRegistry::readManifest(const QString &directory, QString *error) const
{
    QString manifestPath = QDir(directory).filePath(QStringLiteral("manifest.json"));
    if (!QFileInfo::exists(manifestPath)) {
        manifestPath = QDir(directory).filePath(QStringLiteral("mipo-app.json"));
    }
    QFile file(manifestPath);
    if (!file.open(QIODevice::ReadOnly)) {
        if (error) *error = mipoTr(QStringLiteral("找不到 manifest.json 或 mipo-app.json"));
        return {};
    }
    if (file.size() > 1024 * 1024) {
        if (error) *error = mipoTr(QStringLiteral("应用清单超过 1 MB 限制"));
        return {};
    }
    QJsonParseError parseError{};
    const QJsonDocument document = QJsonDocument::fromJson(file.readAll(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
        if (error) *error = mipoTr(QStringLiteral("应用清单不是有效 JSON"));
        return {};
    }
    const QJsonObject manifest = document.object();
    const QString specVersionStr = manifest.value(QStringLiteral("spec_version")).toString().trimmed();
    int specVersion = manifest.value(QStringLiteral("schema_version")).toInt();
    if (specVersionStr == QStringLiteral("4.0") || specVersionStr == QStringLiteral("4")) {
        specVersion = 4;
    } else if (specVersionStr == QStringLiteral("3.0") || specVersionStr == QStringLiteral("3")) {
        specVersion = 3;
    }

    QString appId = manifest.value(QStringLiteral("app_id")).toString().trimmed();
    if (appId.isEmpty()) appId = manifest.value(QStringLiteral("id")).toString().trimmed();
    const QString name = localizedManifestText(manifest.value(QStringLiteral("name")));
    const QString version = manifest.value(QStringLiteral("version")).toString().trimmed();
    const QString description = localizedManifestText(manifest.value(QStringLiteral("description")));

    // Parse runtime config object (MAPS v3/v4) AND execution type (native / web / background / qml)
    QVariantMap runtimeConfig{
        {QStringLiteral("standalone"), true},
        {QStringLiteral("requiresMipo"), false},
        {QStringLiteral("singleInstance"), true},
        {QStringLiteral("isolatedProcess"), true},
        {QStringLiteral("sandboxRequired"), false},
        {QStringLiteral("multiWindow"), false},
        {QStringLiteral("accountIsolated"), false}
    };
    QString declaredType = manifest.value(QStringLiteral("type")).toString().trimmed().toLower();
    const QJsonValue runtimeVal = manifest.value(QStringLiteral("runtime"));
    if (runtimeVal.isObject()) {
        const QJsonObject rtObj = runtimeVal.toObject();
        if (rtObj.contains(QStringLiteral("standalone")))
            runtimeConfig.insert(QStringLiteral("standalone"), rtObj.value(QStringLiteral("standalone")).toBool(true));
        if (rtObj.contains(QStringLiteral("requires_mipo")))
            runtimeConfig.insert(QStringLiteral("requiresMipo"), rtObj.value(QStringLiteral("requires_mipo")).toBool(false));
        if (rtObj.contains(QStringLiteral("single_instance")))
            runtimeConfig.insert(QStringLiteral("singleInstance"), rtObj.value(QStringLiteral("single_instance")).toBool(true));
        if (rtObj.contains(QStringLiteral("isolated_process")))
            runtimeConfig.insert(QStringLiteral("isolatedProcess"), rtObj.value(QStringLiteral("isolated_process")).toBool(true));
        if (rtObj.contains(QStringLiteral("sandbox_required")))
            runtimeConfig.insert(QStringLiteral("sandboxRequired"), rtObj.value(QStringLiteral("sandbox_required")).toBool(false));
        if (rtObj.contains(QStringLiteral("multi_window")))
            runtimeConfig.insert(QStringLiteral("multiWindow"), rtObj.value(QStringLiteral("multi_window")).toBool(false));
        if (rtObj.contains(QStringLiteral("account_isolated")))
            runtimeConfig.insert(QStringLiteral("accountIsolated"), rtObj.value(QStringLiteral("account_isolated")).toBool(false));
    } else if (runtimeVal.isString() && declaredType.isEmpty()) {
        declaredType = runtimeVal.toString().trimmed().toLower();
    }

    if (!declaredType.isEmpty()
        && declaredType != QStringLiteral("qml")
        && declaredType != QStringLiteral("web")
        && declaredType != QStringLiteral("native")
        && declaredType != QStringLiteral("background")) {
        if (error) *error = mipoTr(QStringLiteral("不支持的应用类型（仅支持 native / web / background / qml）"));
        return {};
    }

    // Parse permissions (both MAPS v3 map and legacy v2 string array)
    QStringList permissions;
    QVariantMap permissionSpec;
    if (manifest.contains(QStringLiteral("permissions"))) {
        const QJsonValue permsVal = manifest.value(QStringLiteral("permissions"));
        const QStringList allowed = allowedAppPermissions();
        if (permsVal.isArray()) {
            for (const QJsonValue &perm : permsVal.toArray()) {
                const QString p = perm.toString().trimmed();
                if (!allowed.contains(p)) {
                    if (error) *error = mipoTr(QStringLiteral("包含未授权的权限声明：")) + p;
                    return {};
                }
                if (!permissions.contains(p)) permissions.append(p);
                permissionSpec.insert(p, QStringLiteral("optional"));
            }
        } else if (permsVal.isObject()) {
            const QJsonObject permsObj = permsVal.toObject();
            for (auto it = permsObj.constBegin(); it != permsObj.constEnd(); ++it) {
                const QString key = it.key().trimmed();
                const QString level = it.value().toString().trimmed().toLower();
                if (!allowed.contains(key) || (level != QStringLiteral("required") && level != QStringLiteral("optional"))) {
                    if (error) *error = mipoTr(QStringLiteral("权限声明无效：")) + key;
                    return {};
                }
                if (!permissions.contains(key)) permissions.append(key);
                permissionSpec.insert(key, level);
            }
        } else {
            if (error) *error = mipoTr(QStringLiteral("permissions 字段必须是对象或字符串数组"));
            return {};
        }
    }

    // Resolve platform-specific entry & managed local web_server (MAPS v3 platforms.<os>-<arch> -> <os> -> any -> top-level)
    QString entry = manifest.value(QStringLiteral("entry")).toString().trimmed();
    QStringList entryArgs;
    QJsonObject webServerObj = manifest.value(QStringLiteral("web_server")).toObject();
    const QJsonValue platformsVal = manifest.value(QStringLiteral("platforms"));
    if (platformsVal.isObject()) {
        const QJsonObject platformsObj = platformsVal.toObject();
        const QString osArchKey = targetPlatformName() + QLatin1Char('-') + targetArchName();
        const QStringList candidates{osArchKey, targetPlatformName(), QStringLiteral("any")};
        bool matchedEntry = false;
        bool matchedWebServer = false;
        for (const QString &key : candidates) {
            if (!platformsObj.contains(key) || !platformsObj.value(key).isObject()) continue;
            const QJsonObject pObj = platformsObj.value(key).toObject();
            if (!matchedEntry) {
                const QString candidateEntry = pObj.value(QStringLiteral("entry")).toString().trimmed();
                if (!candidateEntry.isEmpty()) {
                    entry = candidateEntry;
                    entryArgs.clear();
                    if (pObj.value(QStringLiteral("args")).isArray()) {
                        for (const QJsonValue &arg : pObj.value(QStringLiteral("args")).toArray()) {
                            if (arg.isString()) entryArgs.append(arg.toString());
                        }
                    }
                    matchedEntry = true;
                }
            }
            if (!matchedWebServer && pObj.contains(QStringLiteral("web_server"))) {
                if (pObj.value(QStringLiteral("web_server")).isObject()) {
                    webServerObj = pObj.value(QStringLiteral("web_server")).toObject();
                } else if (pObj.value(QStringLiteral("web_server")).isNull()) {
                    webServerObj = QJsonObject{};
                }
                matchedWebServer = true;
            }
        }
    }

    QString webServerEntryPath;
    QString webServerStaticRoot;
    QStringList webServerArgs;
    bool hasValidWebServer = false;
    bool webServerCoopCoep = false;
    bool hideWebNavBar = false;
    if (!webServerObj.isEmpty()) {
        const QString wsStaticRoot = webServerObj.value(QStringLiteral("static_root")).toString().trimmed();
        const QString wsEntry = webServerObj.value(QStringLiteral("entry")).toString().trimmed();
        QString resolvedStaticDir;
        if (!wsStaticRoot.isEmpty() && validEntry(directory, wsStaticRoot, &resolvedStaticDir)
            && QFileInfo(resolvedStaticDir).isDir()) {
            hasValidWebServer = true;
            webServerStaticRoot = resolvedStaticDir;
            webServerCoopCoep = webServerObj.value(QStringLiteral("coop_coep")).toBool(false);
            hideWebNavBar = webServerObj.value(QStringLiteral("hide_nav_bar")).toBool(true);
        } else if (!wsEntry.isEmpty() && validEntry(directory, wsEntry, &webServerEntryPath)) {
            hasValidWebServer = true;
            if (webServerObj.value(QStringLiteral("args")).isArray()) {
                for (const QJsonValue &arg : webServerObj.value(QStringLiteral("args")).toArray()) {
                    if (arg.isString()) webServerArgs.append(arg.toString());
                }
            }
            hideWebNavBar = webServerObj.value(QStringLiteral("hide_nav_bar")).toBool(true);
        }
    }

    // Compatibility block
    const QJsonObject compatObj = manifest.value(QStringLiteral("compatibility")).toObject();
    QString minPlatformVersion = compatObj.value(QStringLiteral("min_platform_version")).toString().trimmed();
    if (minPlatformVersion.isEmpty()) {
        minPlatformVersion = manifest.value(QStringLiteral("min_platform_version")).toString().trimmed();
    }
    const QString apiVersion = compatObj.value(QStringLiteral("api_version")).toString(QStringLiteral("1")).trimmed();

    // Storage block
    const QJsonObject storageObj = manifest.value(QStringLiteral("storage")).toObject();
    const QVariantMap storageConfig{
        {QStringLiteral("isolated"), storageObj.value(QStringLiteral("isolated")).toBool(true)},
        {QStringLiteral("encryption"), storageObj.value(QStringLiteral("encryption")).toString(QStringLiteral("optional"))},
        {QStringLiteral("sync"), storageObj.value(QStringLiteral("sync")).toString(QStringLiteral("optional"))}
    };

    const QString webEntry = manifest.value(QStringLiteral("web_entry")).toString().trimmed();
    const QString webUrl = manifest.value(QStringLiteral("web_url")).toString().trimmed();
    const QString fallbackUrl = manifest.value(QStringLiteral("url")).toString().trimmed();
    const QString remoteCandidate = !webUrl.isEmpty() ? webUrl : fallbackUrl;
    const QUrl parsedRemote(remoteCandidate);
    const bool hasRemoteWebUrl = parsedRemote.isValid()
        && (parsedRemote.scheme() == QStringLiteral("https") || parsedRemote.scheme() == QStringLiteral("http"));

    QString entryPath;
    const bool hasValidLocalEntry = !entry.isEmpty() && validEntry(directory, entry, &entryPath);
    if ((specVersion != 1 && specVersion != 2 && specVersion != 3 && specVersion != 4) ||
        !kAppIdPattern.match(appId).hasMatch() || appId.contains(QStringLiteral("..")) ||
        name.isEmpty() || version.isEmpty() ||
        (!hasValidLocalEntry && !hasValidWebServer && !(declaredType == QStringLiteral("web") && hasRemoteWebUrl))) {
        if (error) *error = mipoTr(QStringLiteral("应用清单字段无效，或启动文件越过应用目录"));
        return {};
    }

    // MAPS v4 Sidecar block (`sidecar`: packaged jsonrpc-stdio-v1 binary/script confined inside app dir)
    QVariantMap sidecarConfig;
    const QJsonObject sidecarObj = manifest.value(QStringLiteral("sidecar")).toObject();
    if (!sidecarObj.isEmpty()) {
        QString scEntry = sidecarObj.value(QStringLiteral("entry")).toString().trimmed();
        QStringList scArgs;
        if (sidecarObj.value(QStringLiteral("args")).isArray()) {
            for (const QJsonValue &arg : sidecarObj.value(QStringLiteral("args")).toArray()) {
                if (arg.isString()) scArgs.append(arg.toString());
            }
        }
        if (sidecarObj.value(QStringLiteral("platforms")).isObject()) {
            const QJsonObject scPlatforms = sidecarObj.value(QStringLiteral("platforms")).toObject();
            const QString osArchKey = targetPlatformName() + QLatin1Char('-') + targetArchName();
            for (const QString &k : {osArchKey, targetPlatformName(), QStringLiteral("any")}) {
                if (!scPlatforms.value(k).isObject()) continue;
                const QJsonObject pObj = scPlatforms.value(k).toObject();
                const QString cand = pObj.value(QStringLiteral("entry")).toString().trimmed();
                if (!cand.isEmpty()) {
                    scEntry = cand;
                    scArgs.clear();
                    if (pObj.value(QStringLiteral("args")).isArray()) {
                        for (const QJsonValue &arg : pObj.value(QStringLiteral("args")).toArray()) {
                            if (arg.isString()) scArgs.append(arg.toString());
                        }
                    }
                    break;
                }
            }
        }
        QString resolvedSidecarPath;
        if (!scEntry.isEmpty() && !validEntry(directory, scEntry, &resolvedSidecarPath)) {
            const QString baseName = QFileInfo(scEntry).fileName();
            if (!baseName.isEmpty() && !baseName.contains(QStringLiteral(".."))) {
                QStringList searchDirs;
                const QString envDir = qEnvironmentVariable("MIPO_SIDECARS_DIR").trimmed();
                if (!envDir.isEmpty()) searchDirs << envDir;
                const QString appBinDir = QCoreApplication::applicationDirPath();
                if (!appBinDir.isEmpty()) {
                    searchDirs << QDir(appBinDir).filePath(QStringLiteral("sidecars"))
                               << QDir(appBinDir).filePath(QStringLiteral("../Resources/sidecars"));
                }
                const QString officialRootDir = officialAppsDir();
                if (!officialRootDir.isEmpty()) {
                    searchDirs << QDir(officialRootDir).filePath(QStringLiteral("../sidecars"));
                }
#ifdef MIPO_SIDECARS_BUILD_DIR
                searchDirs << QStringLiteral(MIPO_SIDECARS_BUILD_DIR);
#endif
                for (const QString &dir : searchDirs) {
                    const QString cand = QDir(dir).filePath(baseName);
                    if (QFileInfo::exists(cand) && QFileInfo(cand).isFile()) {
                        resolvedSidecarPath = QFileInfo(cand).canonicalFilePath();
                        break;
                    }
                }
            }
        }
        if (!resolvedSidecarPath.isEmpty()) {
            QVariantMap scEnv;
            const QJsonObject envObj = sidecarObj.value(QStringLiteral("env")).toObject();
            for (auto it = envObj.constBegin(); it != envObj.constEnd(); ++it) {
                if (it.value().isString()) scEnv.insert(it.key(), it.value().toString());
            }
            sidecarConfig = {
                {QStringLiteral("protocol"), sidecarObj.value(QStringLiteral("protocol")).toString(QStringLiteral("jsonrpc-stdio-v1"))},
                {QStringLiteral("entry"), scEntry},
                {QStringLiteral("entryPath"), resolvedSidecarPath},
                {QStringLiteral("args"), scArgs},
                {QStringLiteral("restartPolicy"), sidecarObj.value(QStringLiteral("restart_policy")).toString(QStringLiteral("on-failure"))},
                {QStringLiteral("env"), scEnv}
            };
        }
    }

    // MAPS v4 Per-package i18n block
    QVariantMap i18nConfig;
    const QJsonObject i18nObj = manifest.value(QStringLiteral("i18n")).toObject();
    if (!i18nObj.isEmpty()) {
        const QString relDir = i18nObj.value(QStringLiteral("dir")).toString(QStringLiteral("i18n")).trimmed();
        if (!relDir.isEmpty() && !relDir.contains(QStringLiteral("..")) && !QDir::isAbsolutePath(relDir)) {
            i18nConfig.insert(QStringLiteral("dir"), relDir);
            i18nConfig.insert(QStringLiteral("defaultLocale"), i18nObj.value(QStringLiteral("default_locale")).toString(QStringLiteral("zh-CN")));
            QStringList sup;
            for (const QJsonValue &v : i18nObj.value(QStringLiteral("supported")).toArray()) {
                if (v.isString()) sup.append(v.toString());
            }
            i18nConfig.insert(QStringLiteral("supported"), sup);
        }
    }

    // MAPS v4 Theme palette block
    QVariantMap themeConfig;
    const QJsonObject themeObj = manifest.value(QStringLiteral("theme")).toObject();
    if (!themeObj.isEmpty()) {
        auto copyColor = [&](const QString &srcKey, const QString &dstKey) {
            const QString val = themeObj.value(srcKey).toString().trimmed();
            if (!val.isEmpty()) themeConfig.insert(dstKey, val);
        };
        copyColor(QStringLiteral("primary"), QStringLiteral("primary"));
        copyColor(QStringLiteral("dark_primary"), QStringLiteral("darkPrimary"));
        copyColor(QStringLiteral("gradient_start"), QStringLiteral("gradientStart"));
        copyColor(QStringLiteral("gradient_mid"), QStringLiteral("gradientMid"));
        copyColor(QStringLiteral("gradient_end"), QStringLiteral("gradientEnd"));
        copyColor(QStringLiteral("glow"), QStringLiteral("glow"));
    }

    // MAPS v4 Declarative MCP block
    QVariantMap mcpConfig;
    const QJsonObject mcpObj = manifest.value(QStringLiteral("mcp")).toObject();
    if (!mcpObj.isEmpty()) {
        QVariantList localizedActions;
        for (const QJsonValue &actVal : mcpObj.value(QStringLiteral("actions")).toArray()) {
            if (!actVal.isObject()) continue;
            const QJsonObject aObj = actVal.toObject();
            const QString id = aObj.value(QStringLiteral("id")).toString().trimmed();
            if (id.isEmpty()) continue;
            QVariantMap entryMap = aObj.toVariantMap();
            entryMap.insert(QStringLiteral("id"), id);
            entryMap.insert(QStringLiteral("title"), localizedManifestText(aObj.value(QStringLiteral("title"))));
            entryMap.insert(QStringLiteral("description"), localizedManifestText(aObj.value(QStringLiteral("description"))));
            localizedActions.append(entryMap);
        }
        mcpConfig = {
            {QStringLiteral("namespace"), mcpObj.value(QStringLiteral("namespace")).toString().trimmed()},
            {QStringLiteral("protocol"), mcpObj.value(QStringLiteral("protocol")).toString(QStringLiteral("mipo-app-control-v1"))},
            {QStringLiteral("actions"), localizedActions},
            {QStringLiteral("tools"), mcpObj.value(QStringLiteral("tools")).toArray().toVariantList()}
        };
    }

    QString embedUrl;
    QString resolvedWebEntry;
    if (!webEntry.isEmpty() && validEntry(directory, webEntry, &resolvedWebEntry)) {
        embedUrl = QUrl::fromLocalFile(resolvedWebEntry).toString();
    } else if (hasValidLocalEntry && (entryPath.endsWith(QStringLiteral(".html"), Qt::CaseInsensitive) ||
               entryPath.endsWith(QStringLiteral(".htm"), Qt::CaseInsensitive))) {
        embedUrl = QUrl::fromLocalFile(entryPath).toString();
    } else if (hasRemoteWebUrl) {
        embedUrl = parsedRemote.toString();
    }

    const bool isQmlEntry = hasValidLocalEntry && entryPath.endsWith(QStringLiteral(".qml"), Qt::CaseInsensitive);
    if (declaredType == QStringLiteral("qml") && !isQmlEntry) {
        if (error) *error = mipoTr(QStringLiteral("type/runtime 为 qml 时，entry 必须指向包内 .qml 文件"));
        return {};
    }
    if (declaredType == QStringLiteral("web") && embedUrl.isEmpty() && !hasValidWebServer) {
        if (error) *error = mipoTr(QStringLiteral("type/runtime 为 web 时，必须提供有效 .html 入口、web_url 或 web_server"));
        return {};
    }

    QString displayMode;
    QString entryUrl;
    QString resolvedRuntime = declaredType;
    if (declaredType == QStringLiteral("qml") || (declaredType.isEmpty() && isQmlEntry)) {
        displayMode = QStringLiteral("qml");
        resolvedRuntime = QStringLiteral("qml");
        entryUrl = QUrl::fromLocalFile(entryPath).toString();
        embedUrl.clear();
    } else if (declaredType == QStringLiteral("background")) {
        displayMode = QStringLiteral("background");
        resolvedRuntime = QStringLiteral("background");
        embedUrl.clear();
    } else if (hasValidWebServer || !embedUrl.isEmpty() || declaredType == QStringLiteral("web")) {
        displayMode = QStringLiteral("webview");
        resolvedRuntime = QStringLiteral("web");
    } else {
        displayMode = QStringLiteral("native");
        resolvedRuntime = QStringLiteral("native");
    }

    QString authorName;
    const QJsonValue publisherValue = manifest.contains(QStringLiteral("publisher"))
        ? manifest.value(QStringLiteral("publisher"))
        : manifest.value(QStringLiteral("author"));
    if (publisherValue.isString()) authorName = publisherValue.toString().trimmed();
    else if (publisherValue.isObject()) authorName = publisherValue.toObject().value(QStringLiteral("name")).toString().trimmed();

    QString iconName = manifest.value(QStringLiteral("icon")).toString().trimmed();
    static const QRegularExpression iconPattern(QStringLiteral("^[A-Za-z0-9_-]{1,32}$"));
    if (!iconPattern.match(iconName).hasMatch()) iconName = QStringLiteral("layers");

    const QStringList declaredPlatforms = manifestDeclaredPlatforms(manifest);
    const bool platformSupported = manifestSupportsCurrentPlatform(manifest);
    QVariantMap automation = manifest.value(QStringLiteral("automation")).toObject().toVariantMap();
    if (!automation.isEmpty() && !validAutomation(automation)) automation.clear();
    const QString accountRequirement = manifest.value(QStringLiteral("account_requirement")).toString().trimmed().toLower();
    const bool hasOfflineCapable = manifest.contains(QStringLiteral("offline_capable"));
    const bool offlineCapable = hasOfflineCapable
        ? manifest.value(QStringLiteral("offline_capable")).toBool(true)
        : (accountRequirement != QStringLiteral("mipo_account") && accountRequirement != QStringLiteral("cloud_account"));
    const bool isBeta = manifest.value(QStringLiteral("beta")).toBool(false);
    QVariantMap result{{QStringLiteral("id"), appId},
                       {QStringLiteral("appId"), appId},
                       {QStringLiteral("specVersion"), specVersion},
                       {QStringLiteral("name"), name},
                       {QStringLiteral("version"), version},
                       {QStringLiteral("description"), description},
                       {QStringLiteral("author"), authorName},
                       {QStringLiteral("publisher"), authorName},
                       {QStringLiteral("category"), manifest.value(QStringLiteral("category")).toString().trimmed()},
                       {QStringLiteral("icon"), iconName},
                       {QStringLiteral("type"), resolvedRuntime},
                       {QStringLiteral("runtime"), resolvedRuntime},
                       {QStringLiteral("runtimeConfig"), runtimeConfig},
                       {QStringLiteral("storageConfig"), storageConfig},
                       {QStringLiteral("permissions"), permissions},
                       {QStringLiteral("permissionSpec"), permissionSpec},
                       {QStringLiteral("minPlatformVersion"), minPlatformVersion},
                       {QStringLiteral("apiVersion"), apiVersion},
                       {QStringLiteral("official"), manifest.value(QStringLiteral("official")).toBool(false)},
                       {QStringLiteral("beta"), isBeta},
                       {QStringLiteral("accountRequirement"), accountRequirement},
                       {QStringLiteral("offlineCapable"), offlineCapable},
                       {QStringLiteral("platforms"), declaredPlatforms},
                       {QStringLiteral("platformSupported"), platformSupported},
                       {QStringLiteral("entry"), entry},
                       {QStringLiteral("entryArgs"), entryArgs},
                       {QStringLiteral("entryPath"), entryPath},
                       {QStringLiteral("entryUrl"), entryUrl},
                       {QStringLiteral("displayMode"), displayMode},
                       {QStringLiteral("embedUrl"), embedUrl},
                       {QStringLiteral("hasLocalWebServer"), hasValidWebServer},
                       {QStringLiteral("webServerEntryPath"), webServerEntryPath},
                       {QStringLiteral("webServerStaticRoot"), webServerStaticRoot},
                       {QStringLiteral("webServerCoopCoep"), webServerCoopCoep},
                       {QStringLiteral("webServerArgs"), webServerArgs},
                       {QStringLiteral("hideWebNavBar"), hideWebNavBar},
                       {QStringLiteral("hasExternalApp"), !entryPath.isEmpty() && (displayMode == QStringLiteral("native") || displayMode == QStringLiteral("background"))},
                       {QStringLiteral("automation"), automation},
                       {QStringLiteral("sidecar"), sidecarConfig},
                       {QStringLiteral("hasSidecar"), !sidecarConfig.isEmpty()},
                       {QStringLiteral("i18n"), i18nConfig},
                       {QStringLiteral("theme"), themeConfig},
                       {QStringLiteral("brandColor"), themeConfig.value(QStringLiteral("primary")).toString()},
                       {QStringLiteral("brandColorDark"), themeConfig.value(QStringLiteral("darkPrimary")).toString()},
                       {QStringLiteral("mcp"), mcpConfig},
                       {QStringLiteral("multiWindow"), runtimeConfig.value(QStringLiteral("multiWindow"), false).toBool()},
                       {QStringLiteral("accountIsolated"), runtimeConfig.value(QStringLiteral("accountIsolated"), false).toBool()}};
    return result;
}

bool AppRegistry::canAccessApp(const QVariantMap &app) const
{
    if (app.isEmpty()) return false;
    const QString appId = app.value(QStringLiteral("id")).toString().trimmed();
    if (appId.isEmpty()) return false;
    return checkSubAppAccess(appId).value(QStringLiteral("allowed"), true).toBool();
}

QVariantMap AppRegistry::appSummary(const QString &directory, const QString &containerDir) const
{
    const QVariantMap manifest = readManifest(directory);
    if (manifest.isEmpty()) return {};
    QVariantMap result = manifest;
    const QString appId = result.value(QStringLiteral("id")).toString();
    result.insert(QStringLiteral("installedPath"), QFileInfo(directory).canonicalFilePath());

    QFile marketplaceMetadata(QDir(directory).filePath(QStringLiteral(".mipo-marketplace.json")));
    if (marketplaceMetadata.open(QIODevice::ReadOnly) && marketplaceMetadata.size() <= 16384) {
        const QJsonDocument metadata = QJsonDocument::fromJson(marketplaceMetadata.readAll());
        const QJsonObject metaObj = metadata.object();
        const QString packageSource = metaObj.value(QStringLiteral("source")).toString().trimmed();
        const QString digest = metaObj.value(QStringLiteral("sha256")).toString().toLower();
        static const QRegularExpression digestPattern(QStringLiteral("^[a-f0-9]{64}$"));
        if (digestPattern.match(digest).hasMatch())
            result.insert(QStringLiteral("marketplaceSha256"), digest);
        if (!packageSource.isEmpty())
            result.insert(QStringLiteral("packageSource"), packageSource);
        if (metaObj.contains(QStringLiteral("official")))
            result.insert(QStringLiteral("official"), metaObj.value(QStringLiteral("official")).toBool());
        if (metaObj.contains(QStringLiteral("thirdParty")))
            result.insert(QStringLiteral("thirdParty"), metaObj.value(QStringLiteral("thirdParty")).toBool());
    }

    // Attach MAPS v3 multi-version state & rollback info
    const QString container = !containerDir.isEmpty()
        ? containerDir
        : QDir(appsRoot()).filePath(appId);
    const QVariantMap curState = readAppCurrentState(container);
    const QString activeVer = curState.value(QStringLiteral("activeVersion")).toString().trimmed();
    const QString prevVer = curState.value(QStringLiteral("previousVersion")).toString().trimmed();
    QStringList retainedVersions;
    for (const QVariant &v : curState.value(QStringLiteral("versions")).toList()) {
        const QString vs = v.toString().trimmed();
        if (validVersionSegment(vs) && QFileInfo(QDir(container).filePath(vs)).isDir() && !retainedVersions.contains(vs)) {
            retainedVersions.append(vs);
        }
    }
    for (const QFileInfo &sub : QDir(container).entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
        const QString vs = sub.fileName();
        if (validVersionSegment(vs) && !sub.isSymLink() && !retainedVersions.contains(vs)) {
            retainedVersions.append(vs);
        }
    }
    const bool prevValid = !prevVer.isEmpty() && prevVer != activeVer
        && validVersionSegment(prevVer) && QFileInfo(QDir(container).filePath(prevVer)).isDir();
    bool hasAnyOtherRetained = prevValid;
    if (!hasAnyOtherRetained) {
        for (const QString &rv : retainedVersions) {
            if (rv != activeVer) {
                hasAnyOtherRetained = true;
                break;
            }
        }
    }
    const bool canRollback = hasAnyOtherRetained;
    result.insert(QStringLiteral("activeVersion"), activeVer.isEmpty() ? result.value(QStringLiteral("version")).toString() : activeVer);
    result.insert(QStringLiteral("previousVersion"), prevValid ? prevVer : QString());
    result.insert(QStringLiteral("installedVersions"), retainedVersions);
    result.insert(QStringLiteral("canRollback"), canRollback);
    result.insert(QStringLiteral("appDataDir"), appDataPath(appId));
    result.insert(QStringLiteral("installRoot"), QFileInfo(container).absolutePath());

    // Attach live independent-process / managed local web-server running status
    QProcess *proc = runningProcesses_.value(appId, nullptr);
    bool running = proc && proc->state() != QProcess::NotRunning;
    bool localWebServerRunning = false;
    qint64 runningPid = running ? static_cast<qint64>(proc->processId()) : 0;
    if (!running && localWebServers_.contains(appId)) {
        const auto &ws = localWebServers_.value(appId);
        if (ws.process && ws.process->state() != QProcess::NotRunning) {
            running = true;
            localWebServerRunning = true;
            runningPid = static_cast<qint64>(ws.process->processId());
        } else if (ws.staticServer && ws.staticServer->isListening()) {
            running = true;
            localWebServerRunning = true;
            runningPid = static_cast<qint64>(QCoreApplication::applicationPid());
        }
    }
    result.insert(QStringLiteral("running"), running);
    result.insert(QStringLiteral("localWebServerRunning"), localWebServerRunning);
    result.insert(QStringLiteral("runningPid"), runningPid);

    const QVariantMap automation = resolvedAppAutomation(result);
    if (!automation.isEmpty() && result.value(QStringLiteral("automation")).toMap().isEmpty())
        result.insert(QStringLiteral("automation"), automation);
    result.insert(QStringLiteral("automatable"), !automation.isEmpty());
    result.insert(QStringLiteral("accessGranted"), true);
    enrichStandaloneMetadata(result);
    const QString tier = classifyPluginTrustTier(result);
    result.insert(QStringLiteral("trustTier"), tier);
    result.insert(QStringLiteral("requiresSidecarApproval"),
                  tier == QLatin1String("third_party_native_sidecar")
                      || tier == QLatin1String("untrusted_unknown"));
    return result;
}

void AppRegistry::invalidateAppCaches() const
{
    m_installedAppsCacheValid = false;
    m_officialCatalogCacheValid = false;
    m_appVersionsCacheValid = false;
    m_appVersionsCache.clear();
}

void AppRegistry::invalidatePrefsCache() const
{
    m_prefsCacheValid = false;
}

void AppRegistry::ensurePrefsCache() const
{
    const QString path = appPreferencesFilePath();
    const QFileInfo fi(path);
    const bool exists = fi.exists();
    const qint64 mtimeMs = exists ? fi.lastModified().toMSecsSinceEpoch() : -1;
    const qint64 size = exists ? fi.size() : -1;
    if (m_prefsCacheValid
        && m_prefsCachePath == path
        && m_prefsCacheExists == exists
        && m_prefsCacheMtimeMs == mtimeMs
        && m_prefsCacheSize == size) {
        return;
    }

    m_prefsEnabled.clear();
    m_prefsLauncherVisible.clear();
    m_prefsLauncherOrder.clear();

    if (exists) {
        QSettings settings(path, QSettings::IniFormat);
        settings.beginGroup(QStringLiteral("enabled"));
        for (const QString &key : settings.childKeys()) {
            m_prefsEnabled.insert(key, settings.value(key, true).toBool());
        }
        settings.endGroup();

        settings.beginGroup(QStringLiteral("launcher_visible"));
        for (const QString &key : settings.childKeys()) {
            m_prefsLauncherVisible.insert(key, settings.value(key, true).toBool());
        }
        settings.endGroup();

        const QString rawOrder = settings.value(QStringLiteral("launcher/order")).toString();
        if (!rawOrder.trimmed().isEmpty()) {
            for (const QString &part : rawOrder.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
                const QString cleaned = part.trimmed();
                if (!cleaned.isEmpty() && kAppIdPattern.match(cleaned).hasMatch() && !m_prefsLauncherOrder.contains(cleaned)) {
                    m_prefsLauncherOrder.append(cleaned);
                }
            }
        }
    }

    m_prefsCachePath = path;
    m_prefsCacheExists = exists;
    m_prefsCacheMtimeMs = mtimeMs;
    m_prefsCacheSize = size;
    m_prefsCacheValid = true;
}

QVariantList AppRegistry::listAppVersions(const QString &appId) const
{
    const QString trimmedId = appId.trimmed();
    if (trimmedId.isEmpty()) return {};
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    if (m_appVersionsCacheValid && (nowMs - m_appVersionsCacheAtMs) < 15000 && m_appVersionsCache.contains(trimmedId)) {
        return m_appVersionsCache.value(trimmedId);
    }
    if (!m_appVersionsCacheValid || (nowMs - m_appVersionsCacheAtMs) >= 15000) {
        m_appVersionsCache.clear();
        m_appVersionsCacheAtMs = nowMs;
        m_appVersionsCacheValid = true;
    }

    QString container;
    if (!locateInstalledApp(trimmedId, nullptr, &container)) {
        m_appVersionsCache.insert(trimmedId, {});
        return {};
    }
    const QVariantMap state = readAppCurrentState(container);
    const QString activeVer = state.value(QStringLiteral("activeVersion")).toString().trimmed();
    const QString prevVer = state.value(QStringLiteral("previousVersion")).toString().trimmed();

    QVariantList out;
    QSet<QString> seen;
    auto appendVersion = [&](const QString &ver) {
        if (!validVersionSegment(ver) || seen.contains(ver)) return;
        const QFileInfo verInfo(QDir(container).filePath(ver));
        if (verInfo.isSymLink() || !verInfo.isDir()) return;
        const QVariantMap manifest = readManifest(verInfo.canonicalFilePath());
        if (manifest.isEmpty()) return;
        seen.insert(ver);
        out.append(QVariantMap{
            {QStringLiteral("version"), ver},
            {QStringLiteral("active"), ver == activeVer},
            {QStringLiteral("previous"), ver == prevVer},
            {QStringLiteral("installedPath"), verInfo.canonicalFilePath()},
            {QStringLiteral("type"), manifest.value(QStringLiteral("type"))},
        });
    };
    for (const QVariant &v : state.value(QStringLiteral("versions")).toList()) {
        appendVersion(v.toString().trimmed());
    }
    const auto subdirs = QDir(container).entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    for (const QFileInfo &sub : subdirs) {
        appendVersion(sub.fileName());
    }
    m_appVersionsCache.insert(trimmedId, out);
    return out;
}

namespace {

bool parseSemVerTuple(const QString &raw, qulonglong &maj, qulonglong &min, qulonglong &pat, QString *normalizedOut = nullptr)
{
    QString s = raw.trimmed();
    if (s.startsWith(QLatin1Char('v')) || s.startsWith(QLatin1Char('V'))) {
        s = s.mid(1);
    }
    const QStringList parts = s.split(QLatin1Char('.'));
    if (parts.size() != 3) return false;
    bool ok0 = false, ok1 = false, ok2 = false;
    const qulonglong v0 = parts.at(0).toULongLong(&ok0);
    const qulonglong v1 = parts.at(1).toULongLong(&ok1);
    const qulonglong v2 = parts.at(2).toULongLong(&ok2);
    if (!ok0 || !ok1 || !ok2) return false;
    maj = v0;
    min = v1;
    pat = v2;
    if (normalizedOut) *normalizedOut = QStringLiteral("%1.%2.%3").arg(v0).arg(v1).arg(v2);
    return true;
}

int compareSemVerStrings(const QString &a, const QString &b)
{
    qulonglong a0 = 0, a1 = 0, a2 = 0, b0 = 0, b1 = 0, b2 = 0;
    const bool aOk = parseSemVerTuple(a, a0, a1, a2);
    const bool bOk = parseSemVerTuple(b, b0, b1, b2);
    if (aOk && bOk) {
        if (a0 != b0) return a0 < b0 ? -1 : 1;
        if (a1 != b1) return a1 < b1 ? -1 : 1;
        if (a2 != b2) return a2 < b2 ? -1 : 1;
        return 0;
    }
    return QString::compare(a, b, Qt::CaseInsensitive);
}

} // namespace

QVariantMap AppRegistry::evaluateRollbackPolicy(const QString &targetVersion, const QVariantMap &policy) const
{
    const bool rollbackEnabled = policy.contains(QStringLiteral("rollbackEnabled"))
        ? policy.value(QStringLiteral("rollbackEnabled"), false).toBool()
        : (policy.contains(QStringLiteral("rollback_enabled"))
            ? policy.value(QStringLiteral("rollback_enabled"), false).toBool()
            : false);
    if (!rollbackEnabled) {
        return {
            {QStringLiteral("allowed"), false},
            {QStringLiteral("code"), QStringLiteral("ROLLBACK_DISABLED")},
            {QStringLiteral("message"), mipoTr(QStringLiteral("管理员已禁止此应用回滚版本"))}
        };
    }

    QString targetNorm = targetVersion.trimmed();
    qulonglong t0 = 0, t1 = 0, t2 = 0;
    parseSemVerTuple(targetNorm, t0, t1, t2, &targetNorm);

    const QString rawMin = policy.contains(QStringLiteral("rollbackMinVersion"))
        ? policy.value(QStringLiteral("rollbackMinVersion")).toString().trimmed()
        : policy.value(QStringLiteral("rollback_min_version")).toString().trimmed();
    if (!rawMin.isEmpty()) {
        QString minNorm = rawMin;
        qulonglong m0 = 0, m1 = 0, m2 = 0;
        if (parseSemVerTuple(rawMin, m0, m1, m2, &minNorm)) {
            if (compareSemVerStrings(targetNorm, minNorm) < 0) {
                return {
                    {QStringLiteral("allowed"), false},
                    {QStringLiteral("code"), QStringLiteral("ROLLBACK_VERSION_RESTRICTED")},
                    {QStringLiteral("message"), mipoTr(QStringLiteral("低于管理员允许的最低回滚版本 v%1")).arg(minNorm)}
                };
            }
        }
    }

    const QVariantList rawAllowed = policy.contains(QStringLiteral("rollbackAllowedVersions"))
        ? policy.value(QStringLiteral("rollbackAllowedVersions")).toList()
        : policy.value(QStringLiteral("rollback_allowed_versions")).toList();
    QStringList allowedVersions;
    for (const QVariant &item : rawAllowed) {
        QString v = item.toString().trimmed();
        if (v.isEmpty()) continue;
        QString vNorm = v;
        qulonglong x0 = 0, x1 = 0, x2 = 0;
        if (parseSemVerTuple(v, x0, x1, x2, &vNorm) && !allowedVersions.contains(vNorm)) {
            allowedVersions.append(vNorm);
        }
    }
    if (!allowedVersions.isEmpty() && !allowedVersions.contains(targetNorm)) {
        return {
            {QStringLiteral("allowed"), false},
            {QStringLiteral("code"), QStringLiteral("ROLLBACK_VERSION_RESTRICTED")},
            {QStringLiteral("message"), mipoTr(QStringLiteral("管理员仅允许回滚到指定版本：%1")).arg(allowedVersions.join(QStringLiteral(", ")))}
        };
    }

    return {
        {QStringLiteral("allowed"), true},
        {QStringLiteral("code"), QString()},
        {QStringLiteral("message"), QString()}
    };
}

QVariantList AppRegistry::listRollbackCandidates(const QString &appId, const QVariantMap &policy) const
{
    QVariantList items = listAppVersions(appId);
    std::sort(items.begin(), items.end(), [](const QVariant &lhs, const QVariant &rhs) {
        const QVariantMap a = lhs.toMap();
        const QVariantMap b = rhs.toMap();
        if (a.value(QStringLiteral("active")).toBool() != b.value(QStringLiteral("active")).toBool()) {
            return a.value(QStringLiteral("active")).toBool();
        }
        return compareSemVerStrings(a.value(QStringLiteral("version")).toString(),
                                    b.value(QStringLiteral("version")).toString()) > 0;
    });
    for (QVariant &entry : items) {
        QVariantMap map = entry.toMap();
        const bool active = map.value(QStringLiteral("active")).toBool();
        if (active) {
            map.insert(QStringLiteral("allowed"), false);
            map.insert(QStringLiteral("blockedCode"), QString());
            map.insert(QStringLiteral("blockedReason"), QString());
        } else {
            const QVariantMap eval = evaluateRollbackPolicy(map.value(QStringLiteral("version")).toString(), policy);
            map.insert(QStringLiteral("allowed"), eval.value(QStringLiteral("allowed")).toBool());
            map.insert(QStringLiteral("blockedCode"), eval.value(QStringLiteral("code")).toString());
            map.insert(QStringLiteral("blockedReason"), eval.value(QStringLiteral("message")).toString());
        }
        entry = map;
    }
    return items;
}

QVariantMap AppRegistry::rollbackAppVersionWithPolicy(const QString &appId,
                                                      const QString &targetVersion,
                                                      const QVariantMap &policy)
{
    const QString trimmedId = appId.trimmed();
    QString container;
    if (!locateInstalledApp(trimmedId, nullptr, &container)) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("未找到该应用目录")));
    }
    QString target = targetVersion.trimmed();
    if (target.isEmpty()) {
        const QVariantMap state = readAppCurrentState(container);
        target = state.value(QStringLiteral("previousVersion")).toString().trimmed();
    }
    const QVariantMap eval = evaluateRollbackPolicy(target, policy);
    if (!eval.value(QStringLiteral("allowed")).toBool()) {
        return failure(eval.value(QStringLiteral("code")).toString(),
                       eval.value(QStringLiteral("message")).toString());
    }
    return rollbackAppVersion(trimmedId, target);
}

QVariantMap AppRegistry::rollbackAppVersion(const QString &appId, const QString &targetVersion)
{
    const QString trimmedId = appId.trimmed();
    QString container;
    if (!locateInstalledApp(trimmedId, nullptr, &container)) {
        return failure(QStringLiteral("APP_NOT_FOUND"), mipoTr(QStringLiteral("未找到该应用目录")));
    }
    const QVariantMap state = readAppCurrentState(container);
    const QString currentVer = state.value(QStringLiteral("activeVersion")).toString().trimmed();
    QString target = targetVersion.trimmed();
    if (target.isEmpty()) {
        target = state.value(QStringLiteral("previousVersion")).toString().trimmed();
    }
    if (!validVersionSegment(target) || target == currentVer) {
        return failure(QStringLiteral("ROLLBACK_UNAVAILABLE"), mipoTr(QStringLiteral("没有可回滚的历史版本")));
    }
    if (localWebServers_.contains(trimmedId)) {
        cleanupLocalWebServer(trimmedId, true);
    }
    const QFileInfo targetInfo(QDir(container).filePath(target));
    if (targetInfo.isSymLink() || !targetInfo.isDir()) {
        return failure(QStringLiteral("ROLLBACK_UNAVAILABLE"), mipoTr(QStringLiteral("目标历史版本目录已缺失")));
    }
    const QVariantMap manifest = readManifest(targetInfo.canonicalFilePath());
    if (manifest.isEmpty() || manifest.value(QStringLiteral("id")).toString() != trimmedId) {
        return failure(QStringLiteral("ROLLBACK_UNAVAILABLE"), mipoTr(QStringLiteral("目标历史版本清单校验失败")));
    }

    QStringList versions;
    for (const QVariant &v : state.value(QStringLiteral("versions")).toList()) {
        const QString vs = v.toString().trimmed();
        if (validVersionSegment(vs) && QFileInfo(QDir(container).filePath(vs)).isDir() && !versions.contains(vs)) {
            versions.append(vs);
        }
    }
    if (!versions.contains(target)) versions.append(target);

    QString writeErr;
    const QString newPrev = (!currentVer.isEmpty() && QFileInfo(QDir(container).filePath(currentVer)).isDir())
        ? currentVer
        : QString();
    if (!writeAppCurrentState(container, target, newPrev, versions, &writeErr)) {
        return failure(QStringLiteral("ROLLBACK_FAILED"), writeErr);
    }
    emit appsChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), trimmedId},
        {QStringLiteral("activeVersion"), target},
        {QStringLiteral("previousVersion"), newPrev},
        {QStringLiteral("app"), appSummary(targetInfo.canonicalFilePath(), container)}
    };
}

QString AppRegistry::ensureAppSdkToken(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch()) return {};
    QJsonObject doc = loadGrantsDocument();
    QJsonObject apps = doc.value(QStringLiteral("apps")).toObject();
    if (apps.contains(trimmed) && apps.value(trimmed).isObject()) {
        const QString existingToken = apps.value(trimmed).toObject().value(QStringLiteral("token")).toString();
        if (existingToken.size() >= 32) return existingToken;
    }
    QJsonObject perms;
    for (const QString &key : allowedSdkPermissions()) {
        const bool safeLocalDefault = (key == QStringLiteral("storage.local")
            || key == QStringLiteral("files.app_data")
            || key == QStringLiteral("events.subscribe"));
        perms.insert(key, safeLocalDefault);
    }
    const QString token = generateRandomHexToken();
    QJsonObject record{
        {QStringLiteral("token"), token},
        {QStringLiteral("permissions"), perms},
        {QStringLiteral("memory_scopes"), QJsonObject{
            {QStringLiteral("projects"), QJsonArray{}},
            {QStringLiteral("kinds"), QJsonArray{}}
        }},
        {QStringLiteral("updated_at"), QDateTime::currentMSecsSinceEpoch()}
    };
    apps.insert(trimmed, record);
    doc.insert(QStringLiteral("apps"), apps);
    saveGrantsDocument(doc);
    return token;
}

QVariantMap AppRegistry::appSdkPermissions(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch()) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    ensureAppSdkToken(trimmed);
    const QJsonObject doc = loadGrantsDocument();
    const QJsonObject record = doc.value(QStringLiteral("apps")).toObject().value(trimmed).toObject();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), trimmed},
        {QStringLiteral("permissions"), record.value(QStringLiteral("permissions")).toObject().toVariantMap()},
        {QStringLiteral("memoryScopes"), record.value(QStringLiteral("memory_scopes")).toObject().toVariantMap()},
        {QStringLiteral("availablePermissions"), allowedSdkPermissions()}
    };
}

QVariantMap AppRegistry::setAppSdkPermission(const QString &appId, const QString &permission, bool granted)
{
    const QString trimmed = appId.trimmed();
    const QString perm = permission.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch()) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    if (!allowedSdkPermissions().contains(perm)) {
        return failure(QStringLiteral("INVALID_PERMISSION"), mipoTr(QStringLiteral("不支持的 SDK 权限项：")) + perm);
    }
    ensureAppSdkToken(trimmed);
    QJsonObject doc = loadGrantsDocument();
    QJsonObject apps = doc.value(QStringLiteral("apps")).toObject();
    QJsonObject record = apps.value(trimmed).toObject();
    QJsonObject perms = record.value(QStringLiteral("permissions")).toObject();
    perms.insert(perm, granted);
    record.insert(QStringLiteral("permissions"), perms);
    record.insert(QStringLiteral("updated_at"), QDateTime::currentMSecsSinceEpoch());
    apps.insert(trimmed, record);
    doc.insert(QStringLiteral("apps"), apps);
    if (!saveGrantsDocument(doc)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法保存应用 SDK 权限授权")));
    }
    emit appsChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("appId"), trimmed},
        {QStringLiteral("permission"), perm},
        {QStringLiteral("granted"), granted},
        {QStringLiteral("permissions"), perms.toVariantMap()}
    };
}

QVariantMap AppRegistry::setAppMemoryScopes(const QString &appId, const QStringList &projects, const QStringList &kinds)
{
    const QString trimmed = appId.trimmed();
    if (!kAppIdPattern.match(trimmed).hasMatch()) {
        return failure(QStringLiteral("INVALID_APP_ID"), mipoTr(QStringLiteral("应用 ID 无效")));
    }
    ensureAppSdkToken(trimmed);
    QJsonObject doc = loadGrantsDocument();
    QJsonObject apps = doc.value(QStringLiteral("apps")).toObject();
    QJsonObject record = apps.value(trimmed).toObject();
    QJsonObject scopes{
        {QStringLiteral("projects"), QJsonArray::fromStringList(projects)},
        {QStringLiteral("kinds"), QJsonArray::fromStringList(kinds)}
    };
    record.insert(QStringLiteral("memory_scopes"), scopes);
    record.insert(QStringLiteral("updated_at"), QDateTime::currentMSecsSinceEpoch());
    apps.insert(trimmed, record);
    doc.insert(QStringLiteral("apps"), apps);
    if (!saveGrantsDocument(doc)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法保存记忆访问范围")));
    }
    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), trimmed}, {QStringLiteral("memoryScopes"), scopes.toVariantMap()}};
}

QVariantList AppRegistry::listInstalledApps() const
{
#ifdef MIPO_OFFLINE_EDITION
    return {};
#endif
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    if (m_installedAppsCacheValid && (nowMs - m_installedAppsCacheAtMs) < 15000) {
        return m_installedAppsCache;
    }
    auto withDisplayPrefs = [this](QVariantMap app) {
        const QString id = app.value(QStringLiteral("id")).toString();
        const bool enabled = isAppEnabled(id);
        const bool showInLauncher = isAppShownInLauncher(id);
        app.insert(QStringLiteral("enabled"), enabled);
        app.insert(QStringLiteral("showInLauncher"), showInLauncher);
        app.insert(QStringLiteral("launcherVisible"), enabled && showInLauncher);
        return app;
    };

    QVariantList apps;
    const QVariantMap browser = builtInBrowserApp();
    if (!browser.isEmpty()) apps.append(withDisplayPrefs(browser));
    QSet<QString> seenAppIds;
    for (const QString &rootPath : allSearchAppsRoots()) {
        QDir root(rootPath);
        if (!root.exists()) continue;
        const auto directories = root.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
        for (const QFileInfo &directory : directories) {
            if (directory.isSymLink()) continue;
            const QString appId = directory.fileName();
            if (seenAppIds.contains(appId) || isReservedBrowserId(appId)) continue;
            QString canonicalDirectory;
            if (!managedAppDirectory(root.absolutePath(), appId, &canonicalDirectory)) continue;
            const QVariantMap app = appSummary(canonicalDirectory, directory.canonicalFilePath());
            if (!app.isEmpty() && app.value(QStringLiteral("id")).toString() == appId
                && app.value(QStringLiteral("platformSupported"), true).toBool()) {
                seenAppIds.insert(appId);
                apps.append(withDisplayPrefs(app));
            }
        }
    }
    const QStringList order = launcherAppOrder();
    if (!order.isEmpty() && apps.size() > 1) {
        std::stable_sort(apps.begin(), apps.end(), [&order](const QVariant &a, const QVariant &b) {
            const QString idA = a.toMap().value(QStringLiteral("id")).toString();
            const QString idB = b.toMap().value(QStringLiteral("id")).toString();
            const int idxA = order.indexOf(idA);
            const int idxB = order.indexOf(idB);
            if (idxA >= 0 && idxB >= 0) return idxA < idxB;
            if (idxA >= 0) return true;
            if (idxB >= 0) return false;
            return false;
        });
    }
    m_installedAppsCache = apps;
    m_installedAppsCacheAtMs = QDateTime::currentMSecsSinceEpoch();
    m_installedAppsCacheValid = true;
    return apps;
}

QVariantList AppRegistry::listLauncherApps() const
{
    QVariantList visible;
    for (const QVariant &item : listInstalledApps()) {
        const QVariantMap app = item.toMap();
        if (app.value(QStringLiteral("enabled"), true).toBool() &&
            app.value(QStringLiteral("showInLauncher"), true).toBool()) {
            visible.append(app);
        }
    }
    return visible;
}

bool AppRegistry::isAppEnabled(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return false;
    if (trimmed == kBuiltInMemoryId) return true;
    ensurePrefsCache();
    return m_prefsEnabled.value(trimmed, true);
}

bool AppRegistry::setAppEnabled(const QString &appId, bool enabled)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch() || trimmed == kBuiltInMemoryId)
        return false;
    const QString path = appPreferencesFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    settings.setValue(QStringLiteral("enabled/") + trimmed, enabled);
    settings.sync();
    if (!enabled) {
        QSettings globalSettings;
        if (globalSettings.value(QStringLiteral("apps/defaultAppId")).toString() == trimmed) {
            globalSettings.setValue(QStringLiteral("apps/defaultAppId"), kBuiltInMemoryId);
            globalSettings.sync();
        }
    }
    invalidatePrefsCache();
    invalidateAppCaches();
    emit appsChanged();
    return true;
}

bool AppRegistry::isAppShownInLauncher(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return false;
    ensurePrefsCache();
    return m_prefsLauncherVisible.value(trimmed, true);
}

bool AppRegistry::setAppShownInLauncher(const QString &appId, bool visible)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch() || trimmed == kBuiltInMemoryId)
        return false;
    const QString path = appPreferencesFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    settings.setValue(QStringLiteral("launcher_visible/") + trimmed, visible);
    settings.sync();
    invalidatePrefsCache();
    invalidateAppCaches();
    emit appsChanged();
    return true;
}

QStringList AppRegistry::launcherAppOrder() const
{
    ensurePrefsCache();
    return m_prefsLauncherOrder;
}

bool AppRegistry::setLauncherAppOrder(const QStringList &orderedIds)
{
    QStringList cleaned;
    cleaned.reserve(orderedIds.size());
    for (const QString &rawId : orderedIds) {
        const QString id = rawId.trimmed();
        if (id.isEmpty() || !kAppIdPattern.match(id).hasMatch() || cleaned.contains(id)) continue;
        cleaned.append(id);
    }
    const QString path = appPreferencesFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    settings.setValue(QStringLiteral("launcher/order"), cleaned.join(QLatin1Char(',')));
    settings.sync();
    invalidatePrefsCache();
    invalidateAppCaches();
    emit appsChanged();
    return true;
}

bool AppRegistry::moveLauncherApp(const QString &appId, int delta)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || !kAppIdPattern.match(trimmed).hasMatch()) return false;
    const QVariantList current = listInstalledApps();
    if (current.size() < 2) return false;
    QStringList ids;
    ids.reserve(current.size());
    for (const QVariant &item : current) {
        const QString id = item.toMap().value(QStringLiteral("id")).toString();
        if (!id.isEmpty() && !ids.contains(id)) ids.append(id);
    }
    const int idx = ids.indexOf(trimmed);
    if (idx < 0 || ids.size() < 2) return false;
    const int targetIdx = (delta <= -9999) ? 0 : qBound(0, idx + delta, static_cast<int>(ids.size()) - 1);
    if (targetIdx == idx) return false;
    ids.move(idx, targetIdx);
    return setLauncherAppOrder(ids);
}

bool AppRegistry::resetAppDisplayPreferences()
{
    const QString path = appPreferencesFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QSettings settings(path, QSettings::IniFormat);
    settings.remove(QStringLiteral("enabled"));
    settings.remove(QStringLiteral("launcher_visible"));
    settings.remove(QStringLiteral("launcher"));
    settings.sync();
    invalidatePrefsCache();
    invalidateAppCaches();
    emit appsChanged();
    return true;
}

QVariantMap AppRegistry::appById(const QString &appId) const
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty()) {
        return {};
    }
    for (const QVariant &item : listInstalledApps()) {
        const QVariantMap map = item.toMap();
        if (map.value(QStringLiteral("id")).toString() == trimmed) return map;
    }
    return {};
}

QString AppRegistry::defaultAppId() const
{
    const QString appId = QSettings().value(QStringLiteral("apps/defaultAppId")).toString();
    if (appId.isEmpty() || appId == kBuiltInMemoryId) return kBuiltInMemoryId;
    if (isReservedBrowserId(appId)) {
        return (!builtInBrowserApp().isEmpty() && isAppEnabled(kBuiltInBrowserId))
            ? kBuiltInBrowserId
            : kBuiltInMemoryId;
    }
    QString canonicalDirectory;
    if (!locateInstalledApp(appId, &canonicalDirectory)) return kBuiltInMemoryId;
    if (!isAppEnabled(appId)) return kBuiltInMemoryId;
    if (!accessContextSet_) return appId;
    const QVariantMap app = readManifest(canonicalDirectory);
    return canAccessApp(app) ? appId : kBuiltInMemoryId;
}

QVariantMap AppRegistry::setDefaultAppId(const QString &appId)
{
    QSettings settings;
    QString storedAppId = appId;
    if (appId.isEmpty() || appId == kBuiltInMemoryId) {
        storedAppId = kBuiltInMemoryId;
        settings.setValue(QStringLiteral("apps/defaultAppId"), storedAppId);
    } else if (isReservedBrowserId(appId)) {
        if (builtInBrowserApp().isEmpty())
            return failure(QStringLiteral("APP_NOT_AVAILABLE"), mipoTr(QStringLiteral("默认应用必须已安装且当前账号已获授权")));
        storedAppId = kBuiltInBrowserId;
        if (!isAppEnabled(storedAppId))
            return failure(QStringLiteral("APP_DISABLED"), mipoTr(QStringLiteral("该应用已停用，请先在「设置 → 应用管理」中启用")));
        settings.setValue(QStringLiteral("apps/defaultAppId"), storedAppId);
    } else {
        QString directory;
        if (!locateInstalledApp(appId, &directory))
            return failure(QStringLiteral("APP_NOT_AVAILABLE"), mipoTr(QStringLiteral("默认应用必须已安装且当前账号已获授权")));
        const QVariantMap app = readManifest(directory);
        if (app.isEmpty() || app.value(QStringLiteral("id")).toString() != appId || !canAccessApp(app))
            return failure(QStringLiteral("APP_NOT_AVAILABLE"), mipoTr(QStringLiteral("默认应用必须已安装且当前账号已获授权")));
        if (!isAppEnabled(storedAppId))
            return failure(QStringLiteral("APP_DISABLED"), mipoTr(QStringLiteral("该应用已停用，请先在「设置 → 应用管理」中启用")));
        settings.setValue(QStringLiteral("apps/defaultAppId"), storedAppId);
    }
    settings.sync();
    if (settings.status() != QSettings::NoError)
        return failure(QStringLiteral("DEFAULT_APP_SAVE_FAILED"), mipoTr(QStringLiteral("保存默认应用失败")));
    emit appsChanged();
    return {{QStringLiteral("ok"), true}, {QStringLiteral("appId"), storedAppId}};
}

