#pragma once

#include <QObject>
#include <QString>

/**
 * Compile-time + build-target capability registry exposed to QML (`mipoCapabilities`).
 *
 * MIPO ships from one shared core codebase with two build targets:
 *   - "official-full": Full official build including closed commercial modules.
 *   - "opensource-core": Pure Apache-2.0 open-core build with local plugin runtime,
 *     local AI memory, tasks, MCP, skills, agent management, and branch radar.
 */
class CapabilityRegistry : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QString buildTarget READ buildTarget CONSTANT)
    Q_PROPERTY(bool isOpenSourceCore READ isOpenSourceCore CONSTANT)
    Q_PROPERTY(bool isOfficialFull READ isOfficialFull CONSTANT)
    Q_PROPERTY(bool hasOfficialMarket READ hasOfficialMarket CONSTANT)
    Q_PROPERTY(bool hasCloudSync READ hasCloudSync CONSTANT)
    Q_PROPERTY(bool hasOfficialAccount READ hasOfficialAccount CONSTANT)
    Q_PROPERTY(bool hasAdminConsole READ hasAdminConsole CONSTANT)
    Q_PROPERTY(bool hasRemoteService READ hasRemoteService CONSTANT)
    Q_PROPERTY(bool hasOfficialSkillCatalog READ hasOfficialSkillCatalog CONSTANT)
    Q_PROPERTY(bool hasLocalPluginRuntime READ hasLocalPluginRuntime CONSTANT)
    Q_PROPERTY(bool hasPluginSystem READ hasPluginSystem CONSTANT)
    Q_PROPERTY(bool hasAutomationSuite READ hasAutomationSuite CONSTANT)
    Q_PROPERTY(bool hasSelfHostDeployment READ hasSelfHostDeployment CONSTANT)
    Q_PROPERTY(bool hasTrialGate READ hasTrialGate CONSTANT)
    Q_PROPERTY(bool isLegacyOfflineAlias READ isLegacyOfflineAlias CONSTANT)
    Q_PROPERTY(QString appIdentifier READ appIdentifier CONSTANT)
    Q_PROPERTY(QString daemonIdentifier READ daemonIdentifier CONSTANT)

public:
    explicit CapabilityRegistry(QObject *parent = nullptr);

    QString buildTarget() const;
    bool isOpenSourceCore() const;
    bool isOfficialFull() const;
    bool hasOfficialMarket() const;
    bool hasCloudSync() const;
    bool hasOfficialAccount() const;
    bool hasAdminConsole() const;
    bool hasRemoteService() const;
    bool hasOfficialSkillCatalog() const;
    bool hasLocalPluginRuntime() const;
    bool hasPluginSystem() const;
    bool hasAutomationSuite() const;
    bool hasSelfHostDeployment() const;
    bool hasTrialGate() const;
    bool isLegacyOfflineAlias() const;
    QString appIdentifier() const;
    QString daemonIdentifier() const;

    Q_INVOKABLE bool hasCapability(const QString &name) const;
};
