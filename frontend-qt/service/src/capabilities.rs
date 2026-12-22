//! Compile-time and runtime Capability Registry separating the Apache-2.0
//! Open Core base from optional commercial extensions (`official-full`).

use crate::error::HostError;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildTarget {
    OfficialFull,
    OpenSourceCore,
}

impl BuildTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            BuildTarget::OfficialFull => "official-full",
            BuildTarget::OpenSourceCore => "opensource-core",
        }
    }
}

pub const fn has_official_market() -> bool {
    cfg!(feature = "commercial-market")
}

pub const fn has_cloud_sync() -> bool {
    cfg!(feature = "commercial-sync")
}

pub const fn has_official_account() -> bool {
    cfg!(feature = "commercial-sync")
}

pub const fn has_admin_console() -> bool {
    cfg!(feature = "commercial-admin")
}

pub const fn has_remote_service() -> bool {
    cfg!(feature = "commercial-remote")
}

pub const fn has_official_skill_catalog() -> bool {
    cfg!(feature = "commercial-market")
}

pub const fn has_plugin_system() -> bool {
    cfg!(feature = "official-full") || cfg!(feature = "commercial-market")
}

pub const fn has_automation_suite() -> bool {
    cfg!(feature = "official-full") || cfg!(feature = "commercial-sync")
}

pub const fn has_self_host_deployment() -> bool {
    matches!(current_build_target(), BuildTarget::OpenSourceCore)
}

pub const fn has_trial_gate() -> bool {
    matches!(current_build_target(), BuildTarget::OfficialFull) && !cfg!(feature = "offline-edition")
}

pub const fn current_build_target() -> BuildTarget {
    if cfg!(feature = "opensource-core")
        || (!has_official_market() && !has_cloud_sync() && !has_admin_console() && !has_remote_service())
    {
        BuildTarget::OpenSourceCore
    } else {
        BuildTarget::OfficialFull
    }
}

pub fn capability_unavailable(capability: &str) -> HostError {
    HostError::new(
        "CAPABILITY_NOT_AVAILABLE",
        format!("Capability '{capability}' is not enabled in this build target ({})", current_build_target().as_str()),
    )
}

pub fn capabilities_json() -> Value {
    let target = current_build_target();
    json!({
        "buildTarget": target.as_str(),
        "isOpenSourceCore": target == BuildTarget::OpenSourceCore,
        "isOfficialFull": target == BuildTarget::OfficialFull,
        "capabilities": {
            "localMemory": true,
            "memoryGraph": true,
            "automationTasks": true,
            "taskWatcher": true,
            "localMcp": true,
            "agentManagement": true,
            "hookGuard": true,
            "localSkills": true,
            "branchRadar": true,
            "localPluginRuntime": has_plugin_system(),
            "pluginSystem": has_plugin_system(),
            "automationSuite": has_automation_suite(),
            "selfHostDeployment": has_self_host_deployment(),
            "trialGate": has_trial_gate(),
            "aiOperationZone": true,
            "memoryIntelligenceApi": true,
            "memoryIntelligenceProtocol": crate::memory_intelligence::protocol::PROTOCOL_VERSION,
            "memoryIntelligenceBasic": true,
            "memoryIntelligencePro": false,
            "officialMarket": has_official_market(),
            "cloudSync": has_cloud_sync(),
            "officialAccount": has_official_account(),
            "adminConsole": has_admin_console(),
            "remoteService": has_remote_service(),
            "officialSkillCatalog": has_official_skill_catalog(),
            "thirdPartyMarketPublish": false,
        }
    })
}

/// Local no-op replacement for `mcp_device::DeviceRelay` when `commercial-remote`
/// is disabled in `opensource-core`. Stores local UI-visible tool metadata with
/// zero cloud WebSocket connections.
#[cfg(not(feature = "commercial-remote"))]
pub mod local_device_stub {
    use crate::api::MemoryClient;
    use crate::desktop_hub::DesktopHub;
    use crate::vault::SharedVault;
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct RelayConfig {
        device_id: String,
        device_name: String,
    }

    impl RelayConfig {
        #[allow(dead_code)]
        pub fn new(device_id: String, device_name: String) -> Self {
            Self { device_id, device_name }
        }

        pub fn device_id(&self) -> &str {
            &self.device_id
        }

        pub fn name(&self) -> &str {
            &self.device_name
        }
    }

    pub struct DeviceRelay {
        tools: Mutex<Value>,
        local_memory: Mutex<bool>,
    }

    impl DeviceRelay {
        pub fn new(
            _hub: Arc<DesktopHub>,
            _vault: SharedVault,
            _client: Arc<Mutex<MemoryClient>>,
        ) -> Self {
            Self {
                tools: Mutex::new(json!([])),
                local_memory: Mutex::new(true),
            }
        }

        pub fn configure(&self, _cfg: Option<RelayConfig>) {}

        pub fn set_local_memory(&self, enabled: bool) {
            if let Ok(mut g) = self.local_memory.lock() {
                *g = enabled;
            }
        }

        pub fn set_tools(&self, tools: Value) {
            if let Ok(mut g) = self.tools.lock() {
                *g = tools;
            }
        }

        pub fn current_tools_snapshot(&self) -> Value {
            self.tools.lock().map(|g| g.clone()).unwrap_or_else(|_| json!([]))
        }

        pub fn reply(&self, _id: u64, _reply: Value) {}

        pub fn stop(&self) {}
    }
}
