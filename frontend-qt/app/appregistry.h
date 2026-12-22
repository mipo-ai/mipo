#pragma once

#include <QHash>
#include <QObject>
#include <QSet>
#include <QVariantList>
#include <QVariantMap>

class OpenIdeWindowManager;
class SidecarManager;
class QProcess;
class QTcpServer;
class QTimer;

class AppRegistry final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool hasAutomatableApps READ hasAutomatableApps NOTIFY appsChanged)
    Q_PROPERTY(QObject *openIdeWindowManager READ openIdeWindowManager CONSTANT)
    Q_PROPERTY(QObject *sidecarManager READ sidecarManager CONSTANT)

public:
    explicit AppRegistry(QObject *parent = nullptr);
    ~AppRegistry() override;
    QObject *openIdeWindowManager() const;
    QObject *sidecarManager() const;
    OpenIdeWindowManager *openIdeWindows() const { return openIdeWindowManager_; }
    SidecarManager *sidecars() const { return sidecarManager_; }

    Q_INVOKABLE void setAccessContext(const QString &username, bool admin);
    Q_INVOKABLE void setAccountContext(const QString &accountId, const QString &username, bool admin);
    Q_INVOKABLE void setEntitlementContext(const QVariantMap &billingModes,
                                           const QStringList &unlockedSubapps,
                                           bool proIncludesPaidSubapps = false,
                                           bool proLicensed = false);
    Q_INVOKABLE QVariantMap checkSubAppAccess(const QString &appId) const;
    Q_INVOKABLE QString pluginTrustTier(const QString &appId) const;
    Q_INVOKABLE QVariantMap sidecarApprovalStatus(const QString &appId) const;
    Q_INVOKABLE QVariantMap approveSidecarBinary(const QString &appId, const QString &expectedSha256 = QString());
    Q_INVOKABLE void revokeSidecarApproval(const QString &appId);
    Q_INVOKABLE bool isAppDataSubpathSafe(const QString &appId, const QString &relativeOrAbsolutePath) const;
    Q_INVOKABLE QVariantList listInstalledApps() const;
    Q_INVOKABLE QVariantList listBuiltinAppSkills() const;
    Q_INVOKABLE QVariantList listInstalledLocalSkills() const;
    Q_INVOKABLE QString defaultSkillsRootPath() const;
    Q_INVOKABLE QString skillsRootPath() const;
    Q_INVOKABLE QVariantMap setSkillsRootPath(const QString &dirPath);
    Q_INVOKABLE QVariantMap installLocalSkill(const QVariantMap &skill);
    Q_INVOKABLE QVariantMap uninstallLocalSkill(const QString &slug, const QString &localPath = QString());
    Q_INVOKABLE QVariantMap revealLocalDirectory(const QString &dirPath) const;
    Q_INVOKABLE QString pickNativeDirectory(const QString &title = QString(), const QString &initialDir = QString()) const;
    Q_INVOKABLE QVariantMap pickNativePath(const QVariantMap &options = {}) const;
    Q_INVOKABLE QVariantList listWindowsWslDistros() const;
    Q_INVOKABLE QVariantMap nativeWebBridgeInfo();
    Q_INVOKABLE QVariantMap importIdeaProject(const QString &projectDir, bool forceReimport = false) const;
    Q_INVOKABLE QVariantList listLauncherApps() const;
    Q_INVOKABLE bool isAppEnabled(const QString &appId) const;
    Q_INVOKABLE bool setAppEnabled(const QString &appId, bool enabled);
    Q_INVOKABLE bool isAppShownInLauncher(const QString &appId) const;
    Q_INVOKABLE bool setAppShownInLauncher(const QString &appId, bool visible);
    Q_INVOKABLE QStringList launcherAppOrder() const;
    Q_INVOKABLE bool setLauncherAppOrder(const QStringList &orderedIds);
    Q_INVOKABLE bool moveLauncherApp(const QString &appId, int delta);
    Q_INVOKABLE bool resetAppDisplayPreferences();
    Q_INVOKABLE QVariantMap appById(const QString &appId) const;
    Q_INVOKABLE bool supportsCustomInstallDir() const;
    Q_INVOKABLE QString defaultAppsRootPath() const;
    Q_INVOKABLE QString appsRootPath() const;
    Q_INVOKABLE QVariantMap setCustomAppsRootPath(const QString &dirPath);
    Q_INVOKABLE QString resolveInstallRootForApp(const QString &appId) const;
    Q_INVOKABLE QVariantMap setAppInstallRoot(const QString &appId, const QString &dirPath);
    Q_INVOKABLE QString platformDataRootPath() const;
    Q_INVOKABLE QString appDataPath(const QString &appId) const;
    Q_INVOKABLE QVariantList listAppVersions(const QString &appId) const;
    Q_INVOKABLE QVariantMap evaluateRollbackPolicy(const QString &targetVersion, const QVariantMap &policy) const;
    Q_INVOKABLE QVariantList listRollbackCandidates(const QString &appId, const QVariantMap &policy = {}) const;
    Q_INVOKABLE QVariantMap rollbackAppVersion(const QString &appId, const QString &targetVersion = QString());
    Q_INVOKABLE QVariantMap rollbackAppVersionWithPolicy(const QString &appId,
                                                         const QString &targetVersion,
                                                         const QVariantMap &policy = {});
    Q_INVOKABLE QVariantMap installPackage(const QString &sourceDirectory, const QString &customRoot = QString());
    Q_INVOKABLE QVariantList listOfficialCatalogApps() const;
    Q_INVOKABLE QVariantMap installOfficialApp(const QString &appId, const QString &customRoot = QString());
    Q_INVOKABLE void reconcileOfficialApps();
    QVariantMap sidecarConfigForApp(const QString &appId) const;
    Q_INVOKABLE QVariantMap validatePackage(const QString &sourceDirectory) const;
    Q_INVOKABLE QVariantMap installThirdPartyPackage(const QString &sourceDirectory, const QString &customRoot = QString());
    Q_INVOKABLE QString urlToLocalPath(const QString &urlOrPath) const;
    Q_INVOKABLE QVariantMap readTextFile(const QString &urlOrPath) const;
    Q_INVOKABLE QVariantMap writeTextFile(const QString &urlOrPath, const QString &content) const;
    Q_INVOKABLE QVariantMap saveDataUrlImage(const QString &urlOrPath, const QString &dataUrl) const;
    Q_INVOKABLE QVariantMap readImageDataUrl(const QString &urlOrPath, int maxDim = 768) const;
    Q_INVOKABLE QVariantMap listWorkspaceTree(const QString &rootPath, int maxFiles = 4000) const;
    Q_INVOKABLE QVariantMap listWorkspaceDir(const QString &rootPath, const QString &relativeDir = QString()) const;
    Q_INVOKABLE QVariantMap createWorkspaceDir(const QString &rootPath, const QString &relativePath) const;
    Q_INVOKABLE QVariantMap renameWorkspacePath(const QString &rootPath, const QString &oldRelativePath, const QString &newRelativePath) const;
    Q_INVOKABLE QVariantMap deleteWorkspaceFile(const QString &rootPath, const QString &relativePath) const;
    Q_INVOKABLE QVariantMap searchInWorkspace(const QString &rootPath, const QString &query, int maxMatches = 120) const;
    Q_INVOKABLE QVariantMap runWorkspaceCommand(const QString &workingDir, const QString &command, int timeoutMs = 15000) const;
    Q_INVOKABLE QVariantMap sendHttpRequest(const QString &method, const QString &url,
                                            const QString &headersJson = QString(),
                                            const QString &body = QString(),
                                            int timeoutMs = 10000) const;
    Q_INVOKABLE QVariantMap sendHttpRequestEx(const QString &method, const QString &url,
                                              const QString &headersJson = QString(),
                                              const QString &body = QString(),
                                              int timeoutMs = 60000,
                                              const QString &proxyHost = QString(),
                                              int proxyPort = 0) const;
    Q_INVOKABLE QVariantMap downloadFileToPath(const QString &url,
                                               const QString &savePath,
                                               const QString &headersJson = QString(),
                                               int timeoutMs = 120000,
                                               const QString &proxyHost = QString(),
                                               int proxyPort = 0) const;
    Q_INVOKABLE QVariantMap readFileAsBase64(const QString &urlOrPath,
                                             int maxBytes = 20971520) const;
    Q_INVOKABLE QVariantMap saveBase64ToFile(const QString &urlOrPath,
                                             const QString &base64Data) const;
    Q_INVOKABLE QVariantMap uninstallApp(const QString &appId, bool serverAuthorized = false, bool removeUserData = false);
    Q_INVOKABLE QString defaultAppId() const;
    Q_INVOKABLE QVariantMap setDefaultAppId(const QString &appId);
    Q_INVOKABLE QVariantMap launchApp(const QString &appId);
    Q_INVOKABLE QVariantMap ensureLocalWebApp(const QString &appId);
    Q_INVOKABLE QVariantMap stopLocalWebApp(const QString &appId);
    Q_INVOKABLE QVariantMap stopApp(const QString &appId);
    Q_INVOKABLE bool isAppRunning(const QString &appId) const;
    Q_INVOKABLE QVariantList listRunningApps() const;
    Q_INVOKABLE QString appLogTail(const QString &appId, int maxBytes = 16384) const;
    Q_INVOKABLE QVariantMap launchStandaloneApp(const QString &appId);
    Q_INVOKABLE QVariantMap launchStandaloneAppWithOptions(const QString &appId, const QVariantMap &options);
    Q_INVOKABLE QVariantMap appPlatformIdentity(const QString &appId) const;
    Q_INVOKABLE QVariantMap launchMainPlatform(bool focusMemory = true);
    Q_INVOKABLE QVariantMap createStandaloneShortcut(const QString &appId, bool includeDesktop = true);
    Q_INVOKABLE QVariantMap removeStandaloneShortcut(const QString &appId);
    Q_INVOKABLE QVariantMap standaloneShortcutStatus(const QString &appId) const;
    Q_INVOKABLE QVariantMap revealStandaloneShortcut(const QString &appId) const;
    Q_INVOKABLE QVariantMap appBrandColors(const QString &appId, const QString &category = QString()) const;
    Q_INVOKABLE QVariantMap appSdkPermissions(const QString &appId) const;
    Q_INVOKABLE QVariantMap setAppSdkPermission(const QString &appId, const QString &permission, bool granted);
    Q_INVOKABLE QVariantMap setAppMemoryScopes(const QString &appId, const QStringList &projects, const QStringList &kinds);
    Q_INVOKABLE QVariantList mcpTools() const;
    Q_INVOKABLE QVariantList browserMcpTools() const;
    Q_INVOKABLE QVariantList listAppAiCapabilities() const;
    Q_INVOKABLE QVariantList listAppAiCapabilitiesForAgent(const QString &agentName) const;
    Q_INVOKABLE QString appAiPermission(const QString &appId) const;
    Q_INVOKABLE QString appAiPermissionForAgent(const QString &agentName, const QString &appId) const;
    Q_INVOKABLE bool hasAgentAppAiPermissionOverride(const QString &agentName, const QString &appId) const;
    Q_INVOKABLE bool setAppAiPermission(const QString &appId, const QString &level);
    Q_INVOKABLE bool setAppAiPermissionForAgent(const QString &agentName, const QString &appId, const QString &level);
    Q_INVOKABLE bool clearAgentAppAiPermissions(const QString &agentName);
    Q_INVOKABLE bool isBrowserToolAllowed(const QString &toolName) const;
    Q_INVOKABLE bool isBrowserToolAllowedForAgent(const QString &agentName, const QString &toolName) const;
    Q_INVOKABLE bool isAppActionAllowedForAgent(const QString &agentName, const QString &appId, const QString &action) const;
    bool hasAutomatableApps() const { return !mcpTools().isEmpty(); }
    Q_INVOKABLE QVariantMap invokeAppAction(const QString &appId,
                                             const QString &action,
                                             const QVariantMap &arguments = {});
    Q_INVOKABLE void registerQmlActionApp(const QString &appId);
    Q_INVOKABLE void unregisterQmlActionApp(const QString &appId);
    Q_INVOKABLE bool isQmlActionAppReady(const QString &appId) const;
    Q_INVOKABLE void replyQmlAppAction(const QString &requestId,
                                       bool ok,
                                       const QVariant &result = QVariant(),
                                       const QString &errorMessage = QString());
    Q_INVOKABLE QVariantList modelProviderPresets() const;
    Q_INVOKABLE QVariantList listModelProviders() const;
    Q_INVOKABLE QVariantMap saveModelProvider(const QVariantMap &provider);
    Q_INVOKABLE QVariantMap deleteModelProvider(const QString &providerId);
    Q_INVOKABLE QVariantMap setModelProviderEnabled(const QString &providerId, bool enabled);
    Q_INVOKABLE QVariantMap activeModelSelection() const;
    Q_INVOKABLE QVariantMap setActiveModelSelection(const QString &providerId, const QString &model);
    Q_INVOKABLE QVariantMap testModelProvider(const QString &providerId);
    Q_INVOKABLE QVariantMap remoteAgentProbe() const;
    Q_INVOKABLE QVariantMap remoteAgentListDirs(const QString &basePath = QString(), const QString &envId = QString()) const;
    Q_INVOKABLE QVariantMap remoteAgentDispatch(const QString &action, const QVariantMap &payload = {}) const;
    Q_INVOKABLE bool isMultiWindowApp(const QString &appId) const;
    Q_INVOKABLE void refreshLocale() { emit appsChanged(); emit skillsChanged(); }

signals:
    void appsChanged();
    void skillsChanged();
    void modelProvidersChanged();
    void localWebAppReady(const QString &appId, const QString &url);
    void localWebAppFailed(const QString &appId, const QString &message);
    void qmlAppActionRequested(const QString &requestId,
                               const QString &appId,
                               const QString &action,
                               const QVariantMap &arguments);
    void qmlAppActionReplied(const QString &requestId,
                             bool ok,
                             const QVariant &result,
                             const QString &errorMessage);

private:
    QString defaultAppsRoot() const;
    QString appsRoot() const;
    QStringList allSearchAppsRoots() const;
    bool locateInstalledApp(const QString &appId, QString *activeDirOut,
                            QString *containerDirOut = nullptr, QString *rootDirOut = nullptr) const;
    QString legacyAppsRoot() const;
    QString stagingRoot() const;
    QString downloadsRoot() const;
    QString logsRoot() const;
    QString platformDir() const;
    QString officialAppsDir() const;
    QString runtimeExecutablePath() const;
    QString ensureAppSdkToken(const QString &appId) const;
    QVariantMap builtInBrowserApp() const;
    void recoverInterruptedMarketplaceOperations() const;
    void migrateLegacyAppsDirectory();
    void syncInstalledOfficialApps();
    QVariantMap readManifest(const QString &directory, QString *error = nullptr) const;
    QVariantMap appSummary(const QString &directory, const QString &containerDir = QString()) const;
    QVariantMap installValidatedDirectory(const QString &source, const QVariantMap &manifest,
                                          const QString &sourceType, const QString &sha256,
                                          bool allowUpgrade, const QString &customRoot = QString());
    bool copyPackage(const QString &source, const QString &destination, QString *error) const;
    bool isAppPaid(const QString &appId) const;
    bool canAccessApp(const QVariantMap &app) const;
    bool adminMode_ = false;
    bool accessContextSet_ = false;
    QString activeAccountId_;
    QString accountKey_ = QStringLiteral("local");
    QHash<QString, QString> billingModes_;
    QSet<QString> unlockedSubapps_;
    bool proIncludesPaidSubapps_ = false;
    bool proLicensed_ = false;
    OpenIdeWindowManager *openIdeWindowManager_ = nullptr;
    SidecarManager *sidecarManager_ = nullptr;
    QSet<QString> qmlActionApps_;
    struct LocalWebServerEntry {
        QProcess *process = nullptr;
        QTcpServer *staticServer = nullptr;
        QTimer *timeoutTimer = nullptr;
        QString url;
        QString token;
        QString outputBuffer;
        QString logFilePath;
        bool ready = false;
        bool usesToken = false;
        bool isStatic = false;
    };
    void cleanupLocalWebServer(const QString &appId, bool terminateProcess);
    QHash<QString, QProcess *> runningProcesses_;
    QHash<QString, LocalWebServerEntry> localWebServers_;
    QSet<QString> stdioControlApps_;
    QTcpServer *nativeBridgeServer_ = nullptr;
    QString nativeBridgeToken_;
    void invalidateAppCaches() const;
    void ensurePrefsCache() const;
    void invalidatePrefsCache() const;
    mutable bool nativeDialogOpen_ = false;
    mutable QVariantList m_installedAppsCache;
    mutable qint64 m_installedAppsCacheAtMs = 0;
    mutable bool m_installedAppsCacheValid = false;
    mutable QVariantList m_officialCatalogCache;
    mutable QString m_officialCatalogCacheRoot;
    mutable qint64 m_officialCatalogCacheAtMs = 0;
    mutable bool m_officialCatalogCacheValid = false;
    mutable QHash<QString, QVariantList> m_appVersionsCache;
    mutable qint64 m_appVersionsCacheAtMs = 0;
    mutable bool m_appVersionsCacheValid = false;
    mutable QString m_prefsCachePath;
    mutable qint64 m_prefsCacheMtimeMs = -1;
    mutable qint64 m_prefsCacheSize = -1;
    mutable bool m_prefsCacheExists = false;
    mutable bool m_prefsCacheValid = false;
    mutable QHash<QString, bool> m_prefsEnabled;
    mutable QHash<QString, bool> m_prefsLauncherVisible;
    mutable QStringList m_prefsLauncherOrder;
};
