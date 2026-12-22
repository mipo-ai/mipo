#pragma once

#include <QByteArray>
#include <QJsonValue>
#include <QMap>
#include <QProcessEnvironment>
#include <QRegularExpression>
#include <QString>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>

namespace AppRegistryInternal {

inline const QRegularExpression kAppIdPattern(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"));
inline const QRegularExpression kActionPattern(QStringLiteral("^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"));
inline const QString kBuiltInMemoryId = QStringLiteral("mipo.memory");
inline const QString kBuiltInBrowserId = QStringLiteral("mipo.browser");
inline const QString kLegacyBrowserId = QStringLiteral("com.mipo.browser");

inline bool isReservedBrowserId(const QString &appId)
{
    return appId == kBuiltInBrowserId || appId == kLegacyBrowserId;
}

inline bool isReservedBuiltInId(const QString &appId)
{
    return appId == kBuiltInMemoryId || isReservedBrowserId(appId);
}

struct HttpResponseData {
    bool ok = false;
    int statusCode = 0;
    QString reasonPhrase;
    QVariantMap headers;
    QByteArray bodyBytes;
    QString error;
    qint64 durationMs = 0;
};

QVariantMap makeAiAction(const QString &id,
                         const QString &title,
                         const QString &description,
                         const QString &access);
QString normalizeActionAccess(const QVariantMap &action);
QVariantMap builtinAutomationForApp(const QString &appId);
QString localizedManifestText(const QJsonValue &value);
QStringList allowedAppPermissions();
QStringList allowedSdkPermissions();
QString platformDataRoot();
QString sanitizeAccountKey(const QString &raw);
bool validVersionSegment(const QString &version);
QString targetPlatformName();
QString targetArchName();
QStringList manifestDeclaredPlatforms(const QJsonObject &manifest);
bool manifestSupportsCurrentPlatform(const QJsonObject &manifest);
QVariantMap resolvedAppAutomation(const QVariantMap &app);
QString bundledOfficialAppVersion(const QString &appId);
int compareSemVer(const QString &a, const QString &b);
QVariantList builtinOfficialCatalogApps();
bool computePackageStats(const QString &directory,
                         QString *sha256Out,
                         int *fileCountOut,
                         qint64 *totalBytesOut,
                         bool *hasSymlinkOut,
                         QString *errorOut);
bool verifyPackageChecksums(const QString &directory, QString *errorOut);
QVariantMap failure(const QString &code, const QString &message);
bool validAutomation(const QVariantMap &automation);
bool validEntry(const QString &root, const QString &entry, QString *absolutePath);
bool managedAppContainerDirectory(const QString &root, const QString &appId, QString *canonicalPath = nullptr);
bool managedAppDirectory(const QString &root, const QString &appId, QString *canonicalPath = nullptr, QString *activeVersionOut = nullptr);
QVariantMap readAppCurrentState(const QString &containerDir);
bool writeAppCurrentState(const QString &containerDir,
                          const QString &activeVersion,
                          const QString &previousVersion,
                          const QStringList &versions,
                          QString *errorOut = nullptr);

HttpResponseData performHttpRequest(const QString &method,
                                    const QUrl &parsedUrl,
                                    const QVariantMap &customHeaders,
                                    const QByteArray &payload,
                                    int timeoutMs,
                                    const QString &userAgent,
                                    const QString &proxyHost = QString(),
                                    int proxyPort = 0);

QProcessEnvironment buildSanitizedSubprocessEnv(const QMap<QString, QString> &overrides = {},
                                                  const QVariantMap &extraEnv = {},
                                                  const QString &trustTier = QString());
QString classifyPluginTrustTier(const QVariantMap &manifest);
QString computeFileSha256(const QString &filePath);
bool isPathContainedInDir(const QString &baseDir, const QString &candidatePath, QString *canonicalOut = nullptr);

} // namespace AppRegistryInternal
