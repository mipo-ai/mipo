#include "capabilityregistry.h"

#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif

#ifndef MIPO_DAEMON_IDENTIFIER
#  define MIPO_DAEMON_IDENTIFIER MIPO_APP_IDENTIFIER ".daemon"
#endif

CapabilityRegistry::CapabilityRegistry(QObject *parent)
    : QObject(parent)
{
}

QString CapabilityRegistry::buildTarget() const
{
    return isOpenSourceCore()
        ? QStringLiteral("opensource-core")
        : QStringLiteral("official-full");
}

bool CapabilityRegistry::isOpenSourceCore() const
{
#ifdef MIPO_OPENSOURCE_CORE
    return true;
#else
    return false;
#endif
}

bool CapabilityRegistry::isOfficialFull() const
{
    return !isOpenSourceCore();
}

bool CapabilityRegistry::hasOfficialMarket() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasCloudSync() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasOfficialAccount() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasAdminConsole() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasRemoteService() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasOfficialSkillCatalog() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasLocalPluginRuntime() const
{
    return hasPluginSystem();
}

bool CapabilityRegistry::hasPluginSystem() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasAutomationSuite() const
{
    return isOfficialFull();
}

bool CapabilityRegistry::hasSelfHostDeployment() const
{
    return isOpenSourceCore() || isLegacyOfflineAlias();
}

bool CapabilityRegistry::hasTrialGate() const
{
    return isOfficialFull() && !isLegacyOfflineAlias();
}

bool CapabilityRegistry::isLegacyOfflineAlias() const
{
#ifdef MIPO_OFFLINE_EDITION
    return true;
#else
    return false;
#endif
}

QString CapabilityRegistry::appIdentifier() const
{
    return QStringLiteral(MIPO_APP_IDENTIFIER);
}

QString CapabilityRegistry::daemonIdentifier() const
{
    return QStringLiteral(MIPO_DAEMON_IDENTIFIER);
}

bool CapabilityRegistry::hasCapability(const QString &name) const
{
    const QString key = name.trimmed().toLower();
    if (key == QLatin1String("officialmarket") || key == QLatin1String("official_market")) {
        return hasOfficialMarket();
    }
    if (key == QLatin1String("cloudsync") || key == QLatin1String("cloud_sync")) {
        return hasCloudSync();
    }
    if (key == QLatin1String("officialaccount") || key == QLatin1String("official_account")) {
        return hasOfficialAccount();
    }
    if (key == QLatin1String("adminconsole") || key == QLatin1String("admin_console")) {
        return hasAdminConsole();
    }
    if (key == QLatin1String("remoteservice") || key == QLatin1String("remote_service")) {
        return hasRemoteService();
    }
    if (key == QLatin1String("officialskillcatalog") || key == QLatin1String("official_skill_catalog")) {
        return hasOfficialSkillCatalog();
    }
    if (key == QLatin1String("localpluginruntime") || key == QLatin1String("local_plugin_runtime")
        || key == QLatin1String("pluginsystem") || key == QLatin1String("plugin_system")) {
        return hasPluginSystem();
    }
    if (key == QLatin1String("automationsuite") || key == QLatin1String("automation_suite")) {
        return hasAutomationSuite();
    }
    if (key == QLatin1String("selfhostdeployment") || key == QLatin1String("self_host_deployment")) {
        return hasSelfHostDeployment();
    }
    if (key == QLatin1String("trialgate") || key == QLatin1String("trial_gate")) {
        return hasTrialGate();
    }
    return false;
}
