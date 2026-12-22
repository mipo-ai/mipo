#pragma once

#include "appregistry.h"
#include "standaloneapp.h"

#include <QJsonObject>
#include <QObject>
#include <QString>

class AppRegistryTest final : public QObject {
    Q_OBJECT

private slots:
    void initTestCase();
    void cleanupTestCase();
    void installsListsAndUninstallsLocalPackage();
    void rejectsEntryOutsidePackage();
    void installedAppsRemainVisibleToTheSignedInAccount();
    void recoversInterruptedMarketplaceUpdate();
    void rejectsInstalledAppDirectorySymlinks();
    void validatesDeclaredActionArgumentsBeforeLocalDispatch();
    void browserSubappUsesHostOwnedPipe();
    void browserRealPackageUsesHostOwnedPipe();
    void registersBuiltInQmlBrowserAndBrowserMcpTools();
    void validatesAndInstallsSpecV2OfficialAndThirdPartyQmlApps();
    void listsAndInstallsCompiledOfficialAppsWithoutDiskQml();
    void allSvgIconsUseWhiteBaseForThemeColorization();
    void createsRevealsAndRemovesStandaloneAppShortcutsAndIcons();
    void enforcesPerAppAiCapabilitiesAndPermissions();
    void workspaceHelpersWorkAndGuardTraversal();
    void proxyBridgeBuildsSanitizedProfilesAndLaunchAgent();
    void installedOfficialDiskEntryPrefersCompiledQrc();
    void marketplaceRemoteOfficialUpdateLoadsDiskEntry();
    void staleRemoteOfficialDiskAppUpgradesToCompiledQrc();
    void appEnabledLauncherVisibilityAndOrderingPersist();
    void modelProvidersCrudActiveSelectionAndPersistence();
    void listsBuiltinAppSkillsWithValidSkillMd();
    void registersRemoteAgentAppAndDispatchesActions();
    void autoStartTogglePersistsAndCleansUp();
    void detectLocalProxyBypassesApplicationSocksProxy();
    void workspaceListDirAndPhpDetection();
    void remoteMacPermissionGuideDistinguishesMacOsVersions();
    void loadTestControllerRunsRealLocalHttpBenchmark();
    void packetCaptureControllerCapturesHttpAndReplays();
    void videoEditorControllerProbesAndExportsRealClip();
    void remoteScansConversationsSwitchesAndCreatesNewChat();
    void detectsCustomPortLocalProxiesViaProtocolProbing();
    void wslPathsAndRemoteWindowDispatch();
    void officialCatalogIncludesGComputeAndBinaryHelpers();
    void mapsV3MultiVersionRollbackPerAccountDataAndWindowsCustomInstallDir();
    void appGuardControllerDetectsReadersHardensAclAndAudits();
    void colabComputeControllerParsesOutputsAndBuildsScripts();
    void managedLocalWebServerLifecycle();
    void managedLocalStaticWebServerLifecycle();
    void platformSpecificAppsHiddenOnOtherOs();
    void openIdeWindowManagerAndLoopbackBridge();
    void openIdeIndependentIdentityAndSingleInstanceMultiWindowIpc();
    void ideaProjectImporterParsesAndPreservesIdeaDir();
    void rollbackPolicyEnforcesAdminRulesAndUserChoice();
    void mapsV4SidecarLifecycleEventsThemeAndActionRouting();
    void syncUpgradesStalePreV4MarketplaceOfficialAppsToBundledSidecar();
    void mapsV4McpToolsExposeAppsInvokeAndBrowserFallbackWorks();
    void reconcileOfficialAppsInvalidatesInstalledAppsCacheImmediately();
    void officialCatalogAndPrefsCachesInvalidateOnContextAndMutators();

private:
    QString testDataRoot;
    QString officialAppsSourceDir;

    bool writeFile(const QString &path, const QByteArray &content);
    bool writeManifest(const QString &directory,
                       const QString &entry,
                       const QJsonObject &automation = {},
                       const QString &appId = QStringLiteral("com.example.local-app"));
};
