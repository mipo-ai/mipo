.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function _isListLike(value) {
    if (!value || typeof value !== "object") return false;
    var len = Number(value.length);
    return isFinite(len) && len >= 0 && Math.floor(len) === len;
}
function _copyList(value) {
    if (!_isListLike(value)) return [];
    var len = Number(value.length);
    var out = [];
    for (var i = 0; i < len; i++) out.push(value[i]);
    return out;
}
function _setRegistryAccountContext(ctx, accountId, username, isAdmin) {
    if (!ctx || !ctx.appRegistry) return;
    if (typeof ctx.appRegistry.setAccountContext === "function") {
        ctx.appRegistry.setAccountContext(String(accountId || ""), String(username || ""), isAdmin === true);
    } else if (typeof ctx.appRegistry.setAccessContext === "function") {
        ctx.appRegistry.setAccessContext(String(username || ""), isAdmin === true);
    }
}
function _evictLockedEmbeddedApp(window, ctx) {
    if (!window || !window.activeEmbeddedApp || !window.activeEmbeddedApp.id) return;
    if (typeof window.isSubAppUnlocked === "function" && !window.isSubAppUnlocked(window.activeEmbeddedApp.id)) {
        var lockedId = String(window.activeEmbeddedApp.id);
        if (ctx && ctx.appRegistry && typeof ctx.appRegistry.stopLocalWebApp === "function") {
            ctx.appRegistry.stopLocalWebApp(lockedId);
        }
        if (typeof window.closeEmbeddedApp === "function") {
            window.closeEmbeddedApp();
        } else {
            window.activeEmbeddedApp = null;
        }
    }
}
function handleUpdateFailure(window, method, code, message) {
    if (method.indexOf("app.update.") !== 0) return;
    window.updateRestartPending = false;
    if (method === "app.update.restart") {
        window.lastIdleAutoRestartFailAt = Date.now();
    }
    if (window.updateExitStarted) return;
    if (method === "app.update.restart" && window.exitPendingAfterUpdate === true) {
        window.exitPendingAfterUpdate = false;
        if (typeof window.finishExitApplication === "function") {
            window.finishExitApplication();
            return;
        }
    }
    var previous = (window.hostResults && window.hostResults["app.update.status"]) || ({});
    var canRetry = method === "app.update.restart" && code === "UPDATE_LAUNCH_FAILED"
        && previous.state === "ready_to_restart";
    var rawFailed = String(message || code || "");
    var localizedFailed = (window && window.localeManager && typeof window.localeManager.translateMessage === "function")
        ? window.localeManager.translateMessage(String(code || ""), rawFailed)
        : rawFailed;
    var failed = Object.assign({}, previous, {
        state: canRetry ? previous.state : "failed",
        verified: canRetry && previous.verified === true,
        message: localizedFailed, errorCode: String(code || "UPDATE_FAILED"), updatedAt: Date.now()
    });
    var results = Object.assign({}, window.hostResults);
    results[method] = failed;
    results["app.update.status"] = failed;
    window.lastHostMethod = method;
    window.hostResults = results;
    window.notificationHostRevision = (window.notificationHostRevision || 0) + 1;
    window.notify(failed.message);
}

function handleReply(window, ctx, requestId, method, result) {
    result = result || ({});
    var isBackgroundPoll = method === "mcp.activity.read"
        || method === "mcp.activity.control"
        || method === "mcp.activity.record"
        || method === "admin.console"
        || method === "admin.releases"
        || method === "mcp.device.tools"
        || method === "mcp.device.reply"
        || method === "apps.marketplace.catalog"
        || method === "apps.marketplace.status"
        || method === "apps.marketplace.install.start"
        || method === "apps.marketplace.cancel"
        || method === "vault.status"
        || method === "vault.disk_encryption"
        || method === "vault.location.get"
        || method === "sync.status"
        || method === "sync.via.config.get"
        || method === "sync.via.detect"
        || method === "sync.devices"
        || method === "sync.conflicts"
        || method === "sync.policies"
        || method === "site.policy"
        || method === "license.status"
        || method === "license.refresh"
        || method === "server.config.get"
        || method === "memory.info"
        || method === "memory.intel.capabilities"
        || method === "memory.intel.dashboard"
        || method === "memory.intel.recall.history"
        || method === "feedback.mine"
        || method === "plugins.list"
        || method === "plugins.policies.sync"
        || method === "plugins.profile.list"
        || method === "plugins.hooks.traces"
        || method === "plugins.tool.invoke"
        || method === "memory.agent_token_telemetry"
        || method === "memory.agentTokenTelemetry"
        || method.indexOf("remote.agent.") === 0;
    if (!isBackgroundPoll) window.busy = false;

    if (method === "site.policy") {
        window.lastHostMethod = method;
        var nextPolicyResults = Object.assign({}, window.hostResults);
        nextPolicyResults[method] = result;
        window.hostResults = nextPolicyResults;
        if (result && result.showAppMarketAll !== undefined) {
            window.showAppMarketAll = result.showAppMarketAll === true;
        }
        if (window.activePage === "apps.market" && !window.appMarketOpen) {
            window.selectRoute(window.memoryRoute);
        }
        return;
    }

    if (method === "account.status" || method === "account.restore") {
        handleAccountStatus(window, ctx, result);
        if (window.signedIn && !window.standaloneMode) {
            ctx.memoryBridge.call("plugins.policies.sync", {});
        }
        return;
    }
    if (method === "account.sign_in" || method === "account.create_local") {
        handleAccountSignIn(window, ctx, result);
        if (window.signedIn && !window.standaloneMode) {
            ctx.memoryBridge.call("plugins.policies.sync", {});
        }
        return;
    }
    if (method === "account.sign_out_online") {
        applyOfflineStatusFields(window, result);
        window.notify(_tr("已退出在线账号，本地工作空间与加密数据已保留"));
        ctx.memoryBridge.call("server.config.get", {});
        ctx.memoryBridge.call("sync.status", {});
        return;
    }
    if (method === "workspace.lock_local") {
        applyOfflineStatusFields(window, result);
        window.localLocked = true;
        ctx.identityEntry.clearSecrets();
        ctx.identityEntry.emailValue = window.email || window.username || "";
        ctx.identityEntry.mode = "unlockLocal";
        ctx.identityEntry.noticeText = "";
        window.notify(_tr("本地工作空间已锁定"));
        return;
    }
    if (method === "local_auth.unlock") {
        applyOfflineStatusFields(window, result);
        window.localLocked = false;
        window.identityPageOpen = false;
        ctx.identityEntry.clearSecrets();
        ctx.identityEntry.mode = "signIn";
        window.notify(_tr("本地工作空间已解锁"));
        ctx.memoryBridge.call("sync.status", {});
        window.refreshMemory();
        return;
    }
    if (method === "local_auth.set_passcode") {
        window.notify(_tr("本机解锁密码已安全保存"));
        return;
    }
    if (method === "account.delete_local_data") {
        window.initialRestorePending = false;
        window.signedIn = false;
        window.localLocked = false;
        window.platformEntered = true;
        window.guestMode = false;
        window.networkState = "signed_out";
        window.clearSessionData();
        ctx.identityEntry.clearSecrets();
        ctx.identityEntry.mode = "signIn";
        window.notify(_tr("当前服务器作用域下的本地账号数据已永久删除"));
        return;
    }
    if (method.indexOf("server.") === 0 || method.indexOf("license.") === 0) {
        window.lastHostMethod = method;
        var nextCfgResults = Object.assign({}, window.hostResults);
        nextCfgResults[method] = result;
        if (method === "server.config.get" || method === "server.config.set") {
            nextCfgResults["server.config.get"] = result;
            if (result.mode) window.serverMode = String(result.mode);
            if (result.networkState) window.networkState = String(result.networkState);
            if (result.offlineMode !== undefined) window.offlineMode = result.offlineMode === true;
            if (result.allowAppMarket !== undefined) window.allowAppMarket = result.allowAppMarket === true;
            if (result.showAppMarketAll !== undefined) window.showAppMarketAll = result.showAppMarketAll === true;
            if (result.unlockedSubApps !== undefined && _isListLike(result.unlockedSubApps)) {
                window.unlockedSubApps = _copyList(result.unlockedSubApps);
            }
            if (result.allowCustomServer !== undefined) window.allowCustomServer = result.allowCustomServer === true;
            if (result.allowSkillMarket !== undefined) window.allowSkillMarket = result.allowSkillMarket === true;
            if (result.allowMajorUpgrade !== undefined) window.allowMajorUpgrade = result.allowMajorUpgrade === true;
            if (result.offlineGraceUnlimited !== undefined) window.offlineGraceUnlimited = result.offlineGraceUnlimited === true;
            if (result.offlineGraceExpired !== undefined) window.offlineGraceExpired = result.offlineGraceExpired === true;
            if (result.offlineGraceDaysRemaining !== undefined) window.offlineGraceDaysRemaining = Number(result.offlineGraceDaysRemaining);
        }
        if (method === "license.status" || method === "license.activate" || method === "license.deactivate" || method === "license.refresh" || method === "license.import") {
            var licPayload = (result && result.status && typeof result.status === "object") ? result.status : result;
            if (licPayload && typeof licPayload === "object") {
                nextCfgResults["license.status"] = licPayload;
                if (licPayload.proLicensed !== undefined) window.proLicensed = licPayload.proLicensed === true;
                if (licPayload.proIncludesPaidSubapps !== undefined) {
                    window.proIncludesPaidSubapps = licPayload.proIncludesPaidSubapps === true;
                }
                if (licPayload.unlockedSubApps !== undefined && _isListLike(licPayload.unlockedSubApps)) {
                    window.unlockedSubApps = _copyList(licPayload.unlockedSubApps);
                }
                if (licPayload.appMarketLicensed === true || licPayload.proLicensed === true) {
                    window.allowAppMarket = true;
                } else if (method === "license.deactivate") {
                    window.allowAppMarket = window.superAdmin === true || window.userAllowAppMarket === true || window.showAppMarketAll === true;
                }
                var canSelfHost = typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.hasSelfHostDeployment === true;
                if (!canSelfHost) {
                    window.allowCustomServer = false;
                } else if (licPayload.customServerLicensed === true || licPayload.proLicensed === true) {
                    window.allowCustomServer = true;
                } else if (method === "license.deactivate") {
                    window.allowCustomServer = window.superAdmin === true;
                }
                applyTrialStatusFields(window, licPayload);
            }
        }
        window.hostResults = nextCfgResults;
        if (method === "server.config.set") {
            window.notify(_tr("服务器配置已保存并生效"));
            ctx.memoryBridge.call("account.status", {});
            ctx.memoryBridge.call("sync.status", {});
            if (result.requiresSignIn === true) {
                window.signedIn = false;
                window.platformEntered = true;
                window.notify(_tr("已切换自建服务器，可按需登录该服务器账号同步数据"));
            }
        } else if (method === "license.activate") {
            window.notify(_tr("MIPO 统一永久授权已激活并生效"));
            ctx.memoryBridge.call("license.status", {});
            ctx.memoryBridge.call("server.config.get", {});
            ctx.memoryBridge.call("account.status", {});
            ctx.memoryBridge.call("memory.intel.capabilities", {});
            ctx.memoryBridge.call("memory.intel.dashboard", {});
        } else if (method === "license.deactivate") {
            window.notify(_tr("已释放本机授权，可凭授权码在新设备激活"));
            ctx.memoryBridge.call("license.status", {});
            ctx.memoryBridge.call("server.config.get", {});
            ctx.memoryBridge.call("account.status", {});
            ctx.memoryBridge.call("memory.intel.capabilities", {});
            ctx.memoryBridge.call("memory.intel.dashboard", {});
        } else if (method === "license.import") {
            window.notify(_tr("离线授权证书已导入并生效"));
            ctx.memoryBridge.call("license.status", {});
            ctx.memoryBridge.call("server.config.get", {});
            ctx.memoryBridge.call("account.status", {});
            ctx.memoryBridge.call("memory.intel.capabilities", {});
            ctx.memoryBridge.call("memory.intel.dashboard", {});
        } else if (method === "license.refresh") {
            window.notify(_tr("授权状态已刷新"));
            ctx.memoryBridge.call("license.status", {});
            ctx.memoryBridge.call("server.config.get", {});
            ctx.memoryBridge.call("memory.intel.capabilities", {});
        }
        return;
    }
    if (method === "memory.sync_configured_agents" || method === "memory.syncConfiguredAgents") {
        handleSyncConfiguredAgents(window, ctx, method, result);
        return;
    }
    if (method === "memory.optimize_agents_quota" || method === "memory.optimizeAgentsQuota") {
        var nextOptHost = Object.assign({}, window.hostResults);
        nextOptHost[method] = result;
        window.lastHostMethod = method;
        window.hostResults = nextOptHost;
        ctx.memoryBridge.call("memory.detect_agents", {});
        ctx.memoryBridge.call("memory.agent_token_telemetry", {});
        var optCnt = Number(result.optimizedCount || 0);
        var guideCnt = Number(result.guidesRefreshed || 0);
        if (result.ok === true && (optCnt > 0 || guideCnt > 0)) {
            window.notify(_tr("已优化 ") + optCnt + _tr(" 个 AI 工具配置并刷新 ") + guideCnt + _tr(" 份动态推理规则"));
        } else if (result.ok === false) {
            window.notify(_tr("动态推理与配置优化失败：") + String(result.error || _tr("失败")));
        } else {
            window.notify(_tr("所有已检测 AI 工具均已处于动态推理与省流最佳状态"));
        }
        return;
    }
    if (method === "account.register") {
        window.onboardingGuideActive = true;
        window.onboardingAgentInstalled = false;
        window.onboardingInstallSummary = "";
        var autoLoginEmail = window.registrationEmail.trim();
        var autoLoginSecret = window.pendingRegistrationPassword;
        window.pendingRegistrationPassword = "";
        ctx.identityEntry.clearSecrets();
        window.errorText = "";
        if (autoLoginEmail.length > 0 && autoLoginSecret.length > 0) {
            ctx.identityEntry.noticeText = _tr("账号注册成功，正在自动登录并打开 MCP 连接与导入指引…");
            window.signIn(autoLoginEmail, autoLoginSecret);
        } else {
            var bindingGuest = window.guestMode && window.identityPageOpen;
            ctx.identityEntry.mode = bindingGuest ? "bindEmail" : "signIn";
            ctx.identityEntry.emailValue = window.registrationEmail;
            ctx.identityEntry.noticeText = bindingGuest
                ? ctx.identityEntry.tr("entry.bindRegistrationSuccess", "邮箱已注册，请登录以完成此设备绑定。")
                : ctx.identityEntry.tr("entry.registrationSuccess", "邮箱已注册。使用邮箱登录后，会自动进入 MCP 连接与导入指引。");
        }
        return;
    }
    if (method === "account.send_email_code") {
        ctx.identityEntry.noticeText = ctx.identityEntry.tr("entry.verificationSent", "如果该邮箱可注册，验证码已发送，请查收邮件。");
        return;
    }
    if (method === "account.send_reset_code") {
        ctx.identityEntry.noticeText = _tr("如果该邮箱已注册，重置密码验证码已发送，请查收邮件。");
        return;
    }
    if (method === "account.reset_password") {
        ctx.identityEntry.clearSecrets();
        ctx.identityEntry.resendCooldown = 0;
        ctx.identityEntry.mode = (window.guestMode && window.identityPageOpen) ? "bindEmail" : "signIn";
        ctx.identityEntry.noticeText = (ctx.localeManager && typeof ctx.localeManager.translateMessage === "function")
            ? ctx.localeManager.translateMessage("", "密码已重置，请使用新密码登录。")
            : _tr("密码已重置，请使用新密码登录。");
        return;
    }
    if (method === "account.update_profile") {
        window.displayName = result.username || window.displayName;
        window.avatar = result.avatar || window.avatar;
        window.accountRole = result.role || window.accountRole;
        window.superAdmin = result.super_admin === true || window.superAdmin;
        ctx.accountMenu.cancelProfileEdit();
        window.notify(_tr("个人资料已保存"));
        return;
    }
    if (method === "account.sign_out") {
        window.initialRestorePending = false;
        window.signedIn = false;
        window.onlineAuthenticated = false;
        window.platformEntered = true;
        window.guestMode = false;
        window.networkState = "signed_out";
        window.accountId = "";
        window.username = "";
        window.email = "";
        window.displayName = "";
        window.accountRole = "";
        window.superAdmin = false;
        window.userAllowAppMarket = false;
        window.unlockedSubApps = [];
        window.proIncludesPaidSubapps = true;
        window.deviceBound = false;
        window.tokens = [];
        window.newToken = "";
        _setRegistryAccountContext(ctx, "", "", false);
        if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
        _evictLockedEmbeddedApp(window, ctx);
        ctx.identityEntry.mode = "signIn";
        window.errorText = "";
        ctx.identityEntry.noticeText = "";
        window.notify(_tr("已退出云同步，本地工作空间与加密记忆已完整保留"));
        window.syncDiffDetected = false;
        window.lastSyncDetectNoticeKey = "";
        ctx.memoryBridge.call("license.status", {});
        ctx.memoryBridge.call("server.config.get", {});
        ctx.memoryBridge.call("memory.info", {});
        ctx.memoryBridge.call("mcp.local.info", {});
        ctx.memoryBridge.call("sync.status", {});
        ctx.memoryBridge.call("sync.via.config.get", {});
        if (typeof window.loadAgents === "function") window.loadAgents();
        window.refreshMemory();
        return;
    }
    if (method === "memory.installAgent" || method === "memory.install_agent") {
        window.onboardingAgentInstalled = true;
        window.onboardingInstallSummary = _tr("已写入配置：") + (result.path || _tr("本地配置"))
            + (result.guide ? (_tr("\n已写入规则：") + result.guide) : _tr("\n请将下方「Agent 使用说明」复制到 Cursor Rules"));
        window.notify(_tr("已写入 ") + (result.path || _tr("Agent 配置")) + (result.guide ? _tr("，并更新使用说明 ") + result.guide : ""));
        ctx.memoryBridge.call("memory.detect_agents", {});
        return;
    }
    if (method === "memory.detect_agents" || method === "memory.detectAgents") {
        window.lastHostMethod = method;
        var nextDetectHostResults = Object.assign({}, window.hostResults);
        nextDetectHostResults[method] = result;
        if (result && result.tokenTelemetry) {
            nextDetectHostResults["memory.agent_token_telemetry"] = result.tokenTelemetry;
        }
        window.hostResults = nextDetectHostResults;
        return;
    }
    if (method === "memory.agent_token_telemetry" || method === "memory.agentTokenTelemetry") {
        window.lastHostMethod = method;
        var nextTelemetryResults = Object.assign({}, window.hostResults);
        nextTelemetryResults["memory.agent_token_telemetry"] = result;
        window.hostResults = nextTelemetryResults;
        return;
    }
    if (method === "memory.install_agents_batch" || method === "memory.installAgentsBatch") {
        window.lastHostMethod = method;
        var nextBatchHostResults = Object.assign({}, window.hostResults);
        nextBatchHostResults[method] = result;
        window.hostResults = nextBatchHostResults;
        var batchOkCount = Number(result.installedCount || 0);
        if (batchOkCount > 0) {
            window.onboardingAgentInstalled = true;
            var summaryParts = [];
            var items = result.results || [];
            for (var bi = 0; bi < items.length; bi++) {
                if (items[bi] && items[bi].ok) summaryParts.push(items[bi].platform + " (" + (items[bi].path || _tr("已写入")) + ")");
            }
            window.onboardingInstallSummary = _tr("已成功导入 ") + batchOkCount + _tr(" 个本机 Agent：\n") + summaryParts.join("\n");
            window.notify(_tr("已批量导入 ") + batchOkCount + _tr(" 个本机 Agent 配置与规则文件"));
            window.call("memory.detect_agents", {});
        } else {
            window.notify(_tr("未成功写入任何本机 Agent 配置，请改用「复制文案让 Agent 自己导入」"));
        }
        return;
    }
    if (method === "mcp.activity.read" || method === "mcp.activity.control") {
        if (result && result.paused !== undefined) window.aiControlPaused = result.paused === true;
        if (result && result.stopped !== undefined) window.aiControlStopped = result.stopped === true;
        return;
    }
    if (method.indexOf("vault.") === 0 || method.indexOf("sync.") === 0) {
        window.lastHostMethod = method;
        var nextVaultResults = Object.assign({}, window.hostResults);
        nextVaultResults[method] = result;
        if (result && result.vault) nextVaultResults["vault.status"] = result.vault;
        window.hostResults = nextVaultResults;
        if (method === "sync.status" && result) {
            if (result.networkState) window.networkState = String(result.networkState);
            if (result.offlineMode !== undefined) window.offlineMode = result.offlineMode === true;
        }
        if (method === "vault.unlock" || method === "vault.unlock_passphrase") {
            window.notify(_tr("本地加密库已解锁"));
            ctx.memoryBridge.call("sync.status", {});
        } else if (method === "vault.lock") {
            window.notify(_tr("本地加密库已锁定，外部 MCP 将自动回退云端记忆"));
            ctx.memoryBridge.call("sync.status", {});
        } else if (method === "vault.setup_passphrase") {
            window.notify(_tr("恢复密码已保存"));
            ctx.memoryBridge.call("vault.status", {});
        } else if (method === "vault.rotate_key") {
            window.notify(_tr("本地主密钥已轮换至版本 v") + Number(result.keyVersion || 2));
            ctx.memoryBridge.call("sync.status", {});
        } else if (method === "vault.location.set") {
            window.notify(_tr("AI 记忆保存目录已更新：") + String(result.currentDir || ""));
            ctx.memoryBridge.call("vault.location.get", {});
            ctx.memoryBridge.call("sync.status", {});
            if (typeof window.refreshMemory === "function") window.refreshMemory(true);
        } else if (method === "vault.backup") {
            window.notify(_tr("本地加密备份已保存：") + String(result.path || ""));
        } else if (method === "vault.restore") {
            window.notify(_tr("已从本地加密备份恢复记忆库"));
            ctx.memoryBridge.call("sync.status", {});
            window.refreshMemory();
        } else if (method === "sync.enable") {
            window.notify(_tr("已开启本地强加密与双向同步（本地优先，未开启时回退云端）"));
            ctx.memoryBridge.call("sync.status", {});
            ctx.memoryBridge.call("sync.trigger", {});
        } else if (method === "sync.disable") {
            window.notify(_tr("已暂停本地同步，当前使用云端记忆"));
            ctx.memoryBridge.call("sync.status", {});
        } else if (method === "sync.via.config.get") {
            // Reactive config snapshot stored in hostResults["sync.via.config.get"]
        } else if (method === "sync.via.config.set") {
            nextVaultResults["sync.via.config.get"] = result;
            window.hostResults = nextVaultResults;
            window.notify(_tr("同步设置已保存"));
            ctx.memoryBridge.call("sync.status", {});
        } else if (method === "sync.via.detect") {
            window.syncDiffDetected = result && result.hasDiff === true;
        } else if (method === "sync.via.webdav.test") {
            nextVaultResults["sync.via.webdav.test"] = Object.assign({}, result, {testedAt: Date.now()});
            window.hostResults = nextVaultResults;
            window.notify(_tr("WebDAV 连接测试成功") + (result && result.remoteExists === true ? _tr("（云端已有同步备份）") : _tr("（目录可用，尚无备份文件）")));
        } else if (method === "sync.via.backup") {
            window.syncingCloud = false;
            var backupMode = (result && result.strategy === "overwrite") ? _tr("覆盖模式") : _tr("合并模式");
            var backupMsg = _tr("已备份到云端（") + backupMode + "）";
            nextVaultResults["sync.via.lastEvent"] = {ok: true, method: method, message: backupMsg, result: result, at: Date.now()};
            window.hostResults = nextVaultResults;
            window.notify(backupMsg);
            ctx.memoryBridge.call("sync.via.config.get", {});
            ctx.memoryBridge.call("sync.via.detect", {channel: String((result && result.channel) || "")});
        } else if (method === "sync.via.restore") {
            window.syncingCloud = false;
            var restoreMsg = _tr("已从云端恢复 ") + Number((result && result.applied) || 0) + _tr(" 条本地记录");
            nextVaultResults["sync.via.lastEvent"] = {ok: true, method: method, message: restoreMsg, result: result, at: Date.now()};
            window.hostResults = nextVaultResults;
            window.notify(restoreMsg);
            ctx.memoryBridge.call("sync.via.config.get", {});
            ctx.memoryBridge.call("sync.via.detect", {channel: String((result && result.channel) || "")});
            if (typeof window.refreshMemory === "function") window.refreshMemory(true);
            if (typeof window.refreshTodayTraySummary === "function") window.refreshTodayTraySummary(true);
            if (typeof window.loadSkills === "function") window.loadSkills(true);
            if (typeof window.loadTasks === "function") window.loadTasks(true);
        } else if (method === "sync.via.merge") {
            window.syncingCloud = false;
            var mergeMsg = _tr("双向合并同步完成：拉取 ") + Number((result && result.pulled) || 0) + _tr(" 条，上传 ") + Number((result && result.pushed) || 0) + _tr(" 条");
            nextVaultResults["sync.via.lastEvent"] = {ok: true, method: method, message: mergeMsg, result: result, at: Date.now()};
            window.hostResults = nextVaultResults;
            window.notify(mergeMsg);
            ctx.memoryBridge.call("sync.via.config.get", {});
            ctx.memoryBridge.call("sync.via.detect", {channel: String((result && result.channel) || "")});
            if (typeof window.refreshMemory === "function") window.refreshMemory(true);
            if (typeof window.refreshTodayTraySummary === "function") window.refreshTodayTraySummary(true);
            if (typeof window.loadSkills === "function") window.loadSkills(true);
            if (typeof window.loadTasks === "function") window.loadTasks(true);
        } else if (method === "sync.via.export_file") {
            var exportMsg = _tr("本地备份已导出：") + String((result && result.path) || "");
            nextVaultResults["sync.via.lastEvent"] = {ok: true, method: method, message: exportMsg, result: result, at: Date.now()};
            window.hostResults = nextVaultResults;
            window.notify(exportMsg);
        } else if (method === "sync.via.import_file") {
            var importMsg = _tr("已从本地备份导入 ") + Number((result && result.applied) || 0) + _tr(" 条记录");
            nextVaultResults["sync.via.lastEvent"] = {ok: true, method: method, message: importMsg, result: result, at: Date.now()};
            window.hostResults = nextVaultResults;
            window.notify(importMsg);
            ctx.memoryBridge.call("sync.via.config.get", {});
            if (typeof window.refreshMemory === "function") window.refreshMemory(true);
            if (typeof window.refreshTodayTraySummary === "function") window.refreshTodayTraySummary(true);
            if (typeof window.loadSkills === "function") window.loadSkills(true);
            if (typeof window.loadTasks === "function") window.loadTasks(true);
        } else if (method === "sync.trigger") {
            window.syncingCloud = false;
            if (result && result.already_in_progress === true) {
                window.notify(_tr("后台正在同步云端记忆，完成后将自动更新"));
                ctx.memoryBridge.call("sync.status", {});
            } else {
                var pulledCnt = Number(result.pulled || 0) + Number((result.parity && result.parity.deltaFetched) || 0);
                window.notify(_tr("云同步完成：拉取 ") + pulledCnt + _tr(" 条，上传 ") + Number(result.pushed || 0) + _tr(" 条"));
                ctx.memoryBridge.call("sync.status", {});
                ctx.memoryBridge.call("sync.conflicts", {});
                window.refreshMemory();
                if (Number(result.skillsSynced || 0) > 0 && typeof window.loadSkills === "function") {
                    window.loadSkills(true);
                }
                if (Number(result.tasksMigrated || 0) > 0 && typeof window.loadTasks === "function") {
                    window.loadTasks(true);
                }
            }
        } else if (method === "sync.parity") {
            if (result && result.inSync === true) {
                window.notify(_tr("一致性校验通过：本地与线上完全一致（") + Number(result.localCount || 0) + _tr(" 条，SHA-256 指纹匹配）"));
            } else {
                window.notify(_tr("已执行对账：本地 ") + Number((result && result.localCount) || 0) + _tr(" 条 / 线上 ") + Number((result && result.remoteCount) || 0) + _tr(" 条"));
            }
            ctx.memoryBridge.call("sync.status", {});
            if (result && result.reconciled === true) window.refreshMemory();
        } else if (method === "sync.snapshot_restore") {
            if (result && result.already_in_progress === true) {
                window.notify(_tr("后台正在同步云端记忆，完成后将自动更新"));
                ctx.memoryBridge.call("sync.status", {});
            } else {
                window.notify(_tr("已从云端快照恢复 ") + Number(result.objects || 0) + _tr(" 条本地加密数据"));
                ctx.memoryBridge.call("sync.status", {});
                window.refreshMemory();
            }
        } else if (method === "sync.set_policy") {
            window.notify(_tr("同步策略已更新：") + String(result.category || "") + " → " + String(result.mode || ""));
            ctx.memoryBridge.call("sync.policies", {});
        } else if (method === "sync.resolve_conflict") {
            window.notify(_tr("冲突已通过语义合并解决并同步"));
            ctx.memoryBridge.call("sync.conflicts", {});
            ctx.memoryBridge.call("sync.status", {});
            window.refreshMemory();
        } else if (method === "sync.revoke_device") {
            window.notify(_tr("已远程撤销目标设备同步权限"));
            ctx.memoryBridge.call("sync.devices", {});
        }
        return;
    }
    if (method.indexOf("dev.") === 0) {
        window.lastHostMethod = method;
        var nextDevResults = Object.assign({}, window.hostResults);
        nextDevResults[method] = result;
        window.hostResults = nextDevResults;
        return;
    }
    if (method.indexOf("feedback.") === 0) {
        window.lastHostMethod = method;
        var nextFeedbackResults = Object.assign({}, window.hostResults);
        nextFeedbackResults[method] = result;
        window.hostResults = nextFeedbackResults;
        if (method === "feedback.submit" && result && result.ok === true) {
            window.notify(_tr("问题反馈已提交，感谢你的反馈"));
        } else if (method === "feedback.reply" && result && result.ok === true) {
            window.notify(_tr("补充回复已发送"));
        }
        return;
    }
    if (method.indexOf("plugins.") === 0) {
        window.lastHostMethod = method;
        var nextPluginRes = Object.assign({}, window.hostResults);
        nextPluginRes[method] = result;
        if (result && result.plugins !== undefined) {
            nextPluginRes["plugins.list"] = result;
            window.pluginRegistryState = result;
            if (ctx && ctx.themeManager && typeof ctx.themeManager.registerPluginThemes === "function") {
                ctx.themeManager.registerPluginThemes(result.activeThemes || []);
            }
            if (method === "plugins.profile.apply" && result.appliedProfile && result.appliedProfile.homeLayoutHint) {
                var hintLayout = String(result.appliedProfile.homeLayoutHint || "").trim();
                if (hintLayout.length > 0 && ctx && ctx.themeManager) {
                    ctx.themeManager.homeLayout = hintLayout;
                }
            }
        }
        if (method === "plugins.hooks.traces" && result && _isListLike(result.traces) && nextPluginRes["plugins.list"]) {
            nextPluginRes["plugins.list"] = Object.assign({}, nextPluginRes["plugins.list"], {
                hookTraces: _copyList(result.traces)
            });
            window.pluginRegistryState = nextPluginRes["plugins.list"];
        }
        window.hostResults = nextPluginRes;
        if (method === "plugins.tool.invoke" && window.pendingPluginToolCallbacks) {
            var cbKey = String(requestId || "");
            var cbFn = window.pendingPluginToolCallbacks[cbKey];
            if (typeof cbFn === "function") {
                var remCbs = Object.assign({}, window.pendingPluginToolCallbacks);
                delete remCbs[cbKey];
                window.pendingPluginToolCallbacks = remCbs;
                cbFn(result);
            }
        }
        if (method === "plugins.scaffold" && result && result.createdId) {
            window.notify(_tr("已现场生成并挂载插件：") + String(result.createdId));
        } else if (method === "plugins.uninstall") {
            window.notify(_tr("扩展插件已卸载并清理作用域"));
        } else if (method === "plugins.profile.apply" && result && result.appliedProfile) {
            window.notify(_tr("已切换至场景 Profile：") + String(result.appliedProfile.name || result.appliedProfile.id));
        } else if (method === "plugins.profile.import") {
            window.notify(_tr("已导入工作台 Profile 配置方案"));
        } else if (method === "plugins.reload") {
            window.notify(_tr("插件总线已重载"));
        }
        return;
    }
    if (method.indexOf("admin.") === 0 || method.indexOf("apps.") === 0 || method.indexOf("skills.market.") === 0 || method.indexOf("app.update.") === 0) {
        window.lastHostMethod = method;
        var nextAdminHostResults = Object.assign({}, window.hostResults);
        if (method.indexOf("app.update.") === 0) {
            var prevUpdate = nextAdminHostResults["app.update.status"] || ({});
            // Restart is an acknowledgement, not a timestamped status snapshot.
            if (method === "app.update.restart") {
                window.updateRestartPending = false;
                if (result.restarting === true) {
                    nextAdminHostResults[method] = result;
                    nextAdminHostResults["app.update.status"] = Object.assign({}, prevUpdate, {
                        state: "restarting", updatedAt: Date.now()
                    });
                    window.hostResults = nextAdminHostResults;
        if (method === "app.update.status" || method === "app.update.check" || method === "apps.marketplace.catalog") {
            window.notificationHostRevision = (window.notificationHostRevision || 0) + 1;
        }
                    if (!window.updateExitStarted) {
                        window.updateExitStarted = true;
                        window.exitApplication();
                    }
                    return;
                }
            }
            if (window.updateExitStarted) return;
            var prevSt = String(prevUpdate.state || "");
            var nextSt = String((result && result.state) || "");
            var activePrev = prevSt === "downloading" || prevSt === "paused" || prevSt === "verifying" || prevSt === "restarting";
            var activeNext = nextSt === "downloading" || nextSt === "paused" || nextSt === "verifying" || nextSt === "restarting";
            var staleTimestamp = Number(prevUpdate.updatedAt || 0) > Number((result && result.updatedAt) || 0) && !activeNext;
            if ((method === "app.update.check" && activePrev && !activeNext) || staleTimestamp) {
                return;
            }
            nextAdminHostResults["app.update.status"] = result;
            if (method === "app.update.pause") {
                window.notify(_tr("更新下载已暂停，可随时断点续传"));
            } else if (method === "app.update.resume") {
                window.notify(_tr("正在继续下载更新包（支持断点续传）…"));
            } else if (method === "app.update.check"
                && nextSt === "available"
                && result.updateAvailable === true
                && !window.standaloneMode
                && !window.isOfflineEdition
                && ctx && ctx.memoryBridge && typeof ctx.memoryBridge.call === "function") {
                ctx.memoryBridge.call("app.update.install", {});
            }
        }
        nextAdminHostResults[method] = result;
        window.hostResults = nextAdminHostResults;
        if (method === "app.update.status" || method === "app.update.check" || method === "apps.marketplace.catalog") {
            window.notificationHostRevision = (window.notificationHostRevision || 0) + 1;
        }
        if (method === "apps.marketplace.catalog") {
            var catList = (result && _isListLike(result.apps)) ? _copyList(result.apps) : [];
            var nextBilling = ({});
            for (var ci = 0; ci < catList.length; ci++) {
                var catItem = catList[ci];
                if (catItem && catItem.id) {
                    nextBilling[String(catItem.id).trim().toLowerCase()] = {
                        billingMode: String(catItem.billingMode || catItem.billing_mode || "free"),
                        priceCents: Number(catItem.priceCents !== undefined ? catItem.priceCents : (catItem.price_cents || 0)),
                        currency: String(catItem.currency || "CNY")
                    };
                }
            }
            window.catalogBillingById = nextBilling;
        }
        if (method === "apps.marketplace.catalog" && ctx && ctx.MainHelpers && ctx.appRegistry) {
            var subUpdates = ctx.MainHelpers.collectUpdatableSubApps(
                nextAdminHostResults,
                ctx.appRegistry.listInstalledApps(),
                ctx.appRegistry.listOfficialCatalogApps()
            );
            if (subUpdates.length > 0) {
                var sig = subUpdates.map(function(it) { return it.id + "@" + it.latestVersion; }).join(",");
                if (sig !== window.lastSubAppUpdateNoticeKey) {
                    window.lastSubAppUpdateNoticeKey = sig;
                }
            }
        }
        return;
    }
    if (method === "memory.info" || method === "mcp.local.info" || method === "memory.tokens" || method === "memory.revoke_token" || method === "memory.revokeToken" || method === "memory.export" || method === "memory.import" || method.indexOf("memory.import.") === 0 || method.indexOf("memory.intel.") === 0 || method === "memory.source.preview" || method === "memory.skill.read" || method === "memory.skill.write" || method === "memory.offline_rejected") {
        window.lastHostMethod = method;
        var nextHostResults = Object.assign({}, window.hostResults);
        nextHostResults[method] = result;
        if (method.indexOf("memory.intel.") === 0) {
            delete nextHostResults["memory.intel.lastError"];
        }
        window.hostResults = nextHostResults;
        if (method === "memory.info") {
            window.notificationHostRevision = (window.notificationHostRevision || 0) + 1;
        }
        if (method === "memory.tokens") {
            window.tokens = result.tokens || result.items || (result && typeof result === "object" && typeof result.length === "number" ? result : []);
        }
        if (method === "memory.revoke_token" || method === "memory.revokeToken") {
            window.notify(result.memory_token_recreated ? _tr("Token 已撤销，当前设备已重新建立记忆连接") : _tr("Token 已撤销"));
            window.loadAgents();
        }
        if (method === "memory.export") window.notify(result.path ? _tr("记忆已导出：") + result.path : _tr("记忆导出已准备完成"));
        if (method === "memory.skill.write") window.notify(result.path ? _tr("技能已导出：") + result.path : _tr("技能导出已完成"));
        if (method === "memory.import.apply" || (method === "memory.import" && result.report)) {
            window.notify(_tr("记忆导入完成，正在刷新"));
            window.refreshMemory();
        }
        if (method === "memory.intel.analyze") {
            var count = result && result.proposals ? result.proposals.length : 0;
            window.notify(_tr("记忆智能分析完成，生成 ") + count + _tr(" 条建议"));
            window.call("memory.intel.proposals", {});
            window.call("memory.intel.dashboard", {});
        }
        if (method === "memory.intel.proposal.apply") {
            window.notify(_tr("已应用记忆智能提案并保存修订快照"));
            window.call("memory.intel.proposals", {});
            window.call("memory.intel.snapshots", {});
            window.call("memory.intel.dashboard", {});
            window.refreshMemory();
        }
        if (method === "memory.intel.proposal.keep_both") {
            window.notify(_tr("已确认保留多个版本并记录冲突处理快照"));
            window.call("memory.intel.proposals", {});
            window.call("memory.intel.snapshots", {});
            window.call("memory.intel.dashboard", {});
            window.refreshMemory();
        }
        if (method === "memory.intel.proposal.dismiss") {
            window.notify(_tr("已拒绝该记忆智能提案"));
            window.call("memory.intel.proposals", {});
            window.call("memory.intel.dashboard", {});
        }
        if (method === "memory.intel.snapshot.revert") {
            window.notify(_tr("已撤销变更并从快照恢复原始记忆"));
            window.call("memory.intel.proposals", {});
            window.call("memory.intel.snapshots", {});
            window.call("memory.intel.dashboard", {});
            window.refreshMemory();
            if (window.selectedRecord && window.selectedRecord.id && typeof window.openRecord === "function") {
                window.openRecord(window.selectedRecord, true);
            }
        }
        if (method === "memory.intel.feedback") {
            window.notify(_tr("已记录召回反馈，将用于优化后续相关性排序"));
            window.call("memory.intel.recall.history", { limit: 20 });
            window.call("memory.intel.dashboard", {});
        }
        return;
    }
    if (method === "apps.billing.snapshot") {
        var modesMap = (result && result.billingModes && typeof result.billingModes === "object")
            ? result.billingModes : ({});
        var mergedBilling = Object.assign({}, window.catalogBillingById || ({}));
        var mKeys = Object.keys(modesMap);
        for (var mi = 0; mi < mKeys.length; mi++) {
            var mk = String(mKeys[mi]).trim().toLowerCase();
            var mv = String(modesMap[mKeys[mi]] || "free").trim().toLowerCase();
            if (!mergedBilling[mk]) {
                mergedBilling[mk] = { billingMode: mv, priceCents: 0, currency: "CNY" };
            } else if (typeof mergedBilling[mk] === "object") {
                mergedBilling[mk] = Object.assign({}, mergedBilling[mk], { billingMode: mv });
            }
        }
        window.catalogBillingById = mergedBilling;
        if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
        _evictLockedEmbeddedApp(window, ctx);
        return;
    }
    if (method.indexOf("memory.call:") === 0) {
        handleMemoryToolReply(window, ctx, requestId, method.substring("memory.call:".length), result);
    }
}

function applyTrialStatusFields(window, result) {
    if (!window || !result) return;
    var trialObj = (result.trial && typeof result.trial === "object") ? result.trial : null;
    if (result.softwareLicensed !== undefined) window.softwareLicensed = result.softwareLicensed === true;
    else if (result.software_licensed !== undefined) window.softwareLicensed = result.software_licensed === true;

    var st = result.trialState !== undefined ? result.trialState
        : (result.trial_state !== undefined ? result.trial_state
        : (trialObj && trialObj.state !== undefined ? trialObj.state : undefined));
    if (st !== undefined && st !== null && String(st).length > 0) window.trialState = String(st);

    var daysTotal = result.trialDaysTotal !== undefined ? result.trialDaysTotal
        : (result.trial_days_total !== undefined ? result.trial_days_total
        : (trialObj && trialObj.trialDaysTotal !== undefined ? trialObj.trialDaysTotal : undefined));
    if (daysTotal !== undefined) window.trialDaysTotal = Math.max(1, Number(daysTotal || 90));

    var daysRem = result.trialDaysRemaining !== undefined ? result.trialDaysRemaining
        : (result.trial_days_remaining !== undefined ? result.trial_days_remaining
        : (trialObj && trialObj.trialDaysRemaining !== undefined ? trialObj.trialDaysRemaining : undefined));
    if (daysRem !== undefined) window.trialDaysRemaining = Math.max(0, Number(daysRem || 0));

    var expAt = result.trialExpiresAtMs !== undefined ? result.trialExpiresAtMs
        : (result.trial_expires_at_ms !== undefined ? result.trial_expires_at_ms
        : (trialObj && trialObj.expiresAtMs !== undefined ? trialObj.expiresAtMs : undefined));
    if (expAt !== undefined) window.trialExpiresAtMs = Number(expAt || 0);

    var hasTrialGate = (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false);
    if (!hasTrialGate && !window.softwareLicensed) {
        window.trialState = "free_core";
    }
    var expFlag = result.trialExpired !== undefined ? result.trialExpired
        : (result.trial_expired !== undefined ? result.trial_expired
        : (trialObj && trialObj.expired !== undefined ? trialObj.expired : undefined));
    if (expFlag !== undefined) window.trialExpired = hasTrialGate && (expFlag === true);
    else if (!hasTrialGate) window.trialExpired = false;

    var reqLic = result.requiresLicense !== undefined ? result.requiresLicense
        : (result.requires_license !== undefined ? result.requires_license
        : (trialObj && trialObj.requiresLicense !== undefined ? trialObj.requiresLicense : undefined));
    if (reqLic !== undefined) window.requiresLicense = hasTrialGate && (reqLic === true);
    else if (!hasTrialGate) window.requiresLicense = false;

    var rollback = result.trialClockRollback !== undefined ? result.trialClockRollback
        : (result.trial_clock_rollback !== undefined ? result.trial_clock_rollback
        : (trialObj && trialObj.clockRollback !== undefined ? trialObj.clockRollback : undefined));
    if (rollback !== undefined) window.trialClockRollback = rollback === true;

    var msg = result.trialMessage !== undefined ? result.trialMessage
        : (result.trial_message !== undefined ? result.trial_message
        : (trialObj && trialObj.message !== undefined ? trialObj.message : undefined));
    if (msg !== undefined && msg !== null) window.trialMessage = String(msg);
}

function applyOfflineStatusFields(window, result) {
    if (!result) return;
    applyTrialStatusFields(window, result);
    if (result.local_locked !== undefined) window.localLocked = result.local_locked === true;
    if (result.offline_mode !== undefined) window.offlineMode = result.offline_mode === true;
    if (result.online_authenticated !== undefined) window.onlineAuthenticated = result.online_authenticated === true;
    if (result.needs_online_reauth !== undefined) window.needsOnlineReauth = result.needs_online_reauth === true;
    if (result.is_local_only_account !== undefined) window.isLocalOnlyAccount = result.is_local_only_account === true;
    if (result.allow_app_market !== undefined) window.allowAppMarket = result.allow_app_market === true;
    if (result.show_app_market_all !== undefined) window.showAppMarketAll = result.show_app_market_all === true;
    if (result.user_allow_app_market !== undefined) window.userAllowAppMarket = result.user_allow_app_market === true;
    if (result.account_id !== undefined && result.account_id !== null) window.accountId = String(result.account_id);
    else if (result.signed_in === false) window.accountId = "";
    if (result.unlocked_subapps !== undefined && _isListLike(result.unlocked_subapps)) window.unlockedSubApps = _copyList(result.unlocked_subapps);
    if (result.pro_includes_paid_subapps !== undefined) window.proIncludesPaidSubapps = result.pro_includes_paid_subapps === true;
    if (result.allow_custom_server !== undefined) window.allowCustomServer = result.allow_custom_server === true;
    if (result.allow_skill_market !== undefined) window.allowSkillMarket = result.allow_skill_market === true;
    if (result.allow_major_upgrade !== undefined) window.allowMajorUpgrade = result.allow_major_upgrade === true;
    if (result.storage_used !== undefined) window.storageUsedBytes = Math.max(0, Number(result.storage_used || 0));
    if (result.storage_quota !== undefined && Number(result.storage_quota) > 0) window.storageQuotaBytes = Number(result.storage_quota);
    if (result.storage_upgrade_enabled !== undefined) window.storageUpgradeEnabled = result.storage_upgrade_enabled === true;
    if (result.offline_grace_unlimited !== undefined) window.offlineGraceUnlimited = result.offline_grace_unlimited === true;
    if (result.offline_grace_expired !== undefined) window.offlineGraceExpired = result.offline_grace_expired === true;
    if (result.offline_grace_days_remaining !== undefined) window.offlineGraceDaysRemaining = Number(result.offline_grace_days_remaining);
    if (result.network_state) window.networkState = String(result.network_state);
    if (result.server_mode) window.serverMode = String(result.server_mode);
    if (typeof window.checkFeatureLaunchAnnouncements === "function") {
        window.checkFeatureLaunchAnnouncements();
    }
}

function handleAccountStatus(window, ctx, result) {
    window.initialRestorePending = false;
    var wasSignedIn = window.signedIn;
    var prevAccountSig = wasSignedIn ? (window.server + "|" + (window.email || window.username)) : "";
    window.signedIn = result.signed_in === true;
    applyOfflineStatusFields(window, result);
    window.deviceId = result.device_id || window.deviceId;
    window.deviceName = result.device_name || window.deviceName;
    window.deviceBound = result.device_bound === true;
    window.platformEntered = true;
    if (window.standaloneMode) {
        if (window.signedIn) {
            window.sessionExpiresAt = Number(result.expires_at || 0);
            window.username = result.username || "";
            window.email = result.email || "";
            window.avatar = result.avatar || "person";
            window.displayName = result.display_name || "";
            window.accountRole = result.role || "";
            window.superAdmin = result.super_admin === true;
            window.server = result.server || "";
            _setRegistryAccountContext(ctx, window.accountId, window.username, window.signedIn && window.superAdmin);
        } else {
            _setRegistryAccountContext(ctx, "", "", false);
        }
        if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
        _evictLockedEmbeddedApp(window, ctx);
        return;
    }
    ctx.memoryBridge.call("license.status", {});
    ctx.memoryBridge.call("server.config.get", {});
    ctx.memoryBridge.call("memory.info", {});
    ctx.memoryBridge.call("mcp.local.info", {});
    if (window.signedIn) {
        var nextAccountSig = (result.server || window.server) + "|" + (result.email || result.username || "");
        if (wasSignedIn && prevAccountSig.length > 1 && nextAccountSig.length > 1 && prevAccountSig !== nextAccountSig) {
            if (typeof window.clearAccountOnlyData === "function") window.clearAccountOnlyData();
            else window.clearSessionData();
            window.signedIn = result.signed_in === true;
            window.deviceId = result.device_id || window.deviceId;
            window.deviceName = result.device_name || window.deviceName;
            window.deviceBound = result.device_bound === true;
        }
        window.sessionExpiresAt = Number(result.expires_at || 0);
        window.appsMcpDeviceId = result.apps_mcp_device_id || "";
        window.appsMcpDeviceName = result.apps_mcp_device_name || "";
        window.platformEntered = true;
        window.guestMode = false;
        window.accountId = (result.account_id !== undefined && result.account_id !== null) ? String(result.account_id) : "";
        window.username = result.username || "";
        window.email = result.email || "";
        window.avatar = result.avatar || "person";
        window.displayName = result.display_name || "";
        window.accountRole = result.role || "";
        window.superAdmin = result.super_admin === true;
        _setRegistryAccountContext(ctx, window.accountId, window.username, window.signedIn && window.superAdmin);
        if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
        _evictLockedEmbeddedApp(window, ctx);
        window.server = result.server || "";
        window.syncAppsMcpTools();
        ctx.memoryBridge.call("mcp.activity.read", {});
        ctx.memoryBridge.call("sync.status", {});
        ctx.memoryBridge.call("sync.via.config.get", {});
        if (result.agent_sync && result.agent_sync.attempted === true) {
            if (window.route === "agents.mcp") {
                ctx.memoryBridge.call("memory.detect_agents", {});
            }
            var restoredOk = Number(result.agent_sync.updatedCount || 0);
            var restoredFail = Number(result.agent_sync.failedCount || 0);
            if (result.agent_sync.ok === true && restoredOk > 0) {
                window.notify(_tr("已自动将 ") + restoredOk + _tr(" 个本机 Agent 配置同步为当前账号"));
                window.loadAgents();
            } else if (restoredFail > 0 || result.agent_sync.ok === false) {
                window.notify(_tr("提示：") + (result.agent_sync.error || (_tr("有 ") + restoredFail + _tr(" 个本机 Agent 配置未能自动同步"))) + _tr("，请在「Agent 管理 → MCP 服务」点击「立即同步为当前账号」"));
            }
        }
        if (!wasSignedIn || !window.initialSessionLoaded) {
            window.initialSessionLoaded = true;
            window.applyStartupDefaultApp();
        }
        window.refreshTodayTraySummary(true);
    } else {
        window.sessionExpiresAt = 0;
        window.guestMode = false;
        window.platformEntered = true;
        window.accountId = "";
        _setRegistryAccountContext(ctx, "", "", false);
        if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
        _evictLockedEmbeddedApp(window, ctx);
        ctx.memoryBridge.call("mcp.activity.read", {});
        ctx.memoryBridge.call("vault.status", {});
        ctx.memoryBridge.call("sync.status", {});
        ctx.memoryBridge.call("sync.via.config.get", {});
        if (result.session_expired === true) {
            window.forceReLogin(_tr("云同步登录已过期，本地工作空间与加密记忆已完整保留，可随时重新登录恢复同步。"));
        }
        if (!window.initialSessionLoaded) {
            window.initialSessionLoaded = true;
            window.applyStartupDefaultApp();
        }
        window.refreshTodayTraySummary(true);
    }
    if (window.guestEntryPending) {
        window.guestEntryPending = false;
    }
}

function handleAccountSignIn(window, ctx, result) {
    if (result.signed_in !== true) {
        window.signedIn = false;
        return;
    }
    var keepOnboarding = window.onboardingGuideActive;
    if (typeof window.clearAccountOnlyData === "function") window.clearAccountOnlyData();
    else window.clearSessionData();
    window.onboardingGuideActive = keepOnboarding;
    window.signedIn = true;
    applyOfflineStatusFields(window, result);
    window.localLocked = false;
    window.sessionExpiresAt = Number(result.expires_at || 0);
    window.appsMcpDeviceId = result.apps_mcp_device_id || "";
    window.appsMcpDeviceName = result.apps_mcp_device_name || "";
    window.platformEntered = true;
    window.identityPageOpen = false;
    window.guestEntryPending = false;
    window.guestMode = false;
    window.accountId = (result.account_id !== undefined && result.account_id !== null) ? String(result.account_id) : "";
    window.username = result.username || "";
    window.email = result.email || ctx.identityEntry.emailValue.trim();
    window.avatar = result.avatar || "person";
    window.displayName = result.display_name || "";
    window.accountRole = result.role || "";
    window.superAdmin = result.super_admin === true;
    _setRegistryAccountContext(ctx, window.accountId, window.username, window.superAdmin);
    if (typeof window.syncAppRegistryEntitlements === "function") window.syncAppRegistryEntitlements();
    window.server = result.server || "";
    window.errorText = "";
    window.deviceId = result.device_id || window.deviceId;
    window.deviceName = result.device_name || window.deviceName;
    window.deviceBound = result.device_bound === true;
    ctx.identityEntry.clearSecrets();
    ctx.identityEntry.mode = "signIn";
    window.errorText = "";
    window.initialSessionLoaded = true;
    window.syncAppsMcpTools();
    window.refreshTodayTraySummary(true);
    ctx.memoryBridge.call("license.status", {});
    ctx.memoryBridge.call("server.config.get", {});
    ctx.memoryBridge.call("memory.info", {});
    ctx.memoryBridge.call("mcp.local.info", {});
    ctx.memoryBridge.call("sync.status", {});
    ctx.memoryBridge.call("sync.via.config.get", {});
    ctx.memoryBridge.call("mcp.activity.read", {});
    if (window.onboardingGuideActive || window.route === "agents.mcp") {
        ctx.memoryBridge.call("memory.detect_agents", {});
    }
    var syncAutoOk = false;
    if (result.agent_sync && result.agent_sync.attempted === true) {
        var syncCnt = Number(result.agent_sync.updatedCount || 0);
        var syncFail = Number(result.agent_sync.failedCount || 0);
        if (result.agent_sync.ok === true && syncCnt > 0) {
            syncAutoOk = true;
            window.loadAgents();
        } else if (syncFail > 0 || result.agent_sync.ok === false) {
            window.notify(_tr("提示：") + (result.agent_sync.error || (_tr("有 ") + syncFail + _tr(" 个本机 Agent 配置未能自动同步"))) + _tr("，请在「Agent 管理 → MCP 服务」点击「立即同步为当前账号」"));
        }
    }
    if (window.onboardingGuideActive) {
        window.selectRoute("agents.mcp");
        window.notify(_tr("注册成功！云同步已开启，可按下方指引连接本机或云端 AI Agent"));
        window.refreshMemory();
    } else {
        if (syncAutoOk) {
            window.notify(_tr("已登录账号，同时更新了 ") + Number(result.agent_sync.updatedCount || 0) + _tr(" 个本机 Agent 配置；点击「同步」可手动选择合并、备份或恢复"));
        } else {
            window.notify(window.deviceBound ? _tr("已登录账号，本地数据已完整保留；正在自动检测云端差异，点击「同步」可选择合并、备份或恢复") : _tr("已登录账号；本地数据已完整保留，联网后可随时手动同步"));
        }
        window.refreshMemory();
    }
}

function handleSyncConfiguredAgents(window, ctx, method, result) {
    var nextSyncHost = Object.assign({}, window.hostResults);
    nextSyncHost[method] = result;
    window.lastHostMethod = method;
    window.hostResults = nextSyncHost;
    ctx.memoryBridge.call("memory.detect_agents", {});
    var manualSyncOk = Number(result.updatedCount || 0);
    var manualSyncFail = Number(result.failedCount || 0);
    if (result.ok === true && manualSyncOk > 0) {
        window.notify(_tr("已将 ") + manualSyncOk + _tr(" 个本机 Agent 配置同步为当前账号"));
        window.loadAgents();
    } else if (manualSyncFail > 0 || result.ok === false) {
        window.notify(_tr("同步失败：") + (result.error || (_tr("有 ") + manualSyncFail + _tr(" 个配置写入失败"))));
    } else {
        window.notify(_tr("本机所有已配置 Agent 均已指向当前账号"));
    }
}

function handleMemoryToolReply(window, ctx, requestId, tool, result) {
    var graphHandled = ctx.GraphLoad.consume(window, requestId, result, tool);
    var pagedHandled = ctx.PagedRequests.consume(window, requestId, result);
    if (tool === "memory.list" && pagedHandled && requestId === window.pendingTranslationRequestId) {
        window.pendingTranslationLoadedKey = window.pendingTranslationRequestKey;
        var nextTranslationCache = Object.assign({}, window.pendingTranslationPageCache);
        nextTranslationCache[window.pendingTranslationLoadedKey] = {
            records: window.pendingTranslation,
            total: window.pendingTranslationTotal,
            loadedAt: Date.now()
        };
        window.pendingTranslationPageCache = nextTranslationCache;
        var translationCacheKeys = Object.keys(window.pendingTranslationPageCache);
        if (translationCacheKeys.length > 8) {
            translationCacheKeys.sort(function(a, b) { return window.pendingTranslationPageCache[a].loadedAt - window.pendingTranslationPageCache[b].loadedAt; });
            for (var translationCacheIndex = 0; translationCacheIndex < translationCacheKeys.length - 8; translationCacheIndex++) {
                delete window.pendingTranslationPageCache[translationCacheKeys[translationCacheIndex]];
            }
        }
        window.pendingTranslationRequestId = null;
    }
    if (tool === "center.tasks" && pagedHandled) {
        window.untrackedRepoAlerts = _copyList(result.untracked_repo_alerts);
        window.tasksLoadedKey = window.tasksRequestKey;
        var nextTaskCache = Object.assign({}, window.taskPageCache);
        nextTaskCache[window.tasksLoadedKey] = {tasks: window.tasks, total: window.tasksTotal, loadedAt: Date.now()};
        window.taskPageCache = nextTaskCache;
        var taskCacheKeys = Object.keys(window.taskPageCache);
        if (taskCacheKeys.length > 24) {
            taskCacheKeys.sort(function(a, b) { return window.taskPageCache[a].loadedAt - window.taskPageCache[b].loadedAt; });
            for (var cacheIndex = 0; cacheIndex < taskCacheKeys.length - 24; cacheIndex++) {
                delete window.taskPageCache[taskCacheKeys[cacheIndex]];
            }
        }
    }
    if (tool === "center.usage") window.usage = result.usage || {};
    if (tool === "center.overview") window.overview = result;
    if (tool === "center.day") {
        var isTrayDayReq = window.todayTrayRequestId && String(requestId) === String(window.todayTrayRequestId);
        if (isTrayDayReq) {
            window.todayTrayData = result || ({});
            window.todayTrayLoadedAt = Date.now();
            window.todayTrayRequestId = "";
            if (window.activePage !== "memory.day") {
                window.dayData = result || ({});
            }
        } else {
            window.dayData = result || ({});
            var todayStart = new Date();
            todayStart.setHours(0, 0, 0, 0);
            if (!window.todayTrayLoadedAt || window.activePage === "memory.day") {
                var rFrom = Number((result && result.from) || 0);
                if (!rFrom || Math.abs(rFrom - todayStart.getTime()) < 3600000) {
                    window.todayTrayData = result || ({});
                    window.todayTrayLoadedAt = Date.now();
                }
            }
        }
    }
    if (tool === "center.active_days") {
        if (requestId === window.graphTrendRequestId) {
            window.graphTrendDays = result.days || ({});
            window.graphTrendLoaded = true;
        } else {
            window.activeDays = result.days || ({});
        }
    }
    if (tool === "memory.list" || tool === "memory.search") {
        var incoming = result.records || result.results || [];
        var searchRequest = window.graphSearchRequests[String(requestId)];
        if (searchRequest !== undefined) {
            var remainingSearches = Object.assign({}, window.graphSearchRequests);
            delete remainingSearches[String(requestId)];
            window.graphSearchRequests = remainingSearches;
            if (searchRequest.generation === window.graphSearchGeneration) {
                window.graphSearchResults = incoming;
                window.graphSearchLoading = false;
                window.graphSearchDone = true;
            }
        }
        if (!graphHandled && requestId === window.recordsRequestId) {
            window.records = incoming;
            window.recordsTotal = Number(result.total === undefined ? window.records.length : result.total);
            window.recordsPartial = false;
            window.recordsLoading = false;
        }
        ctx.RecordQueries.consume(window, requestId, result);
    }
    if (tool === "memory.projects") window.projects = result.projects || [];
    if (tool === "center.agents") window.agents = result.agents || [];
    if (tool === "center.mcp_connections") {
        window.connections = result.connections || [];
        window.devices = result.devices || [];
    }
    if (tool === "memory.get" && requestId === window.selectedRecordRequestId) {
        var exactIdResult = requestId === window.exactIdRequestId;
        var exactRecordMatches = exactIdResult && ctx.RecordQueries.exactIdMatches(window, result.record);
        window.selectedRecord = exactIdResult ? (exactRecordMatches ? result.record : null) : (result.record || null);
        window.selectedHistory = window.selectedRecord ? (result.history || []) : [];
        window.selectedRecordRequestId = "";
        if (!exactIdResult && window.graphMode === "single" && window.selectedRecord && window.selectedRecord.id) {
            window.graphRecords = [window.selectedRecord];
            window.rebuildGraph();
        }
        if (exactIdResult) {
            window.exactIdRequestId = "";
            window.records = exactRecordMatches ? [result.record] : [];
            window.recordsTotal = window.records.length;
            window.recordsPartial = false;
            window.recordsLoading = false;
            window.graphSelectionId = exactRecordMatches ? "record:" + result.record.id : "";
        }
    }
    if (tool === "skill.get") {
        var loadedSkill = result.skill || null;
        var skillName = "";
        var pendingSkillRequests = Object.assign({}, window.skillDetailRequests);
        for (var pendingName in pendingSkillRequests) {
            if (pendingSkillRequests[pendingName] === requestId) {
                skillName = pendingName;
                delete pendingSkillRequests[pendingName];
                break;
            }
        }
        window.skillDetailRequests = pendingSkillRequests;
        if (skillName.length > 0 && loadedSkill) {
            var nextSkillCache = Object.assign({}, window.skillDetailsCache);
            nextSkillCache[skillName] = loadedSkill;
            window.skillDetailsCache = nextSkillCache;
            if (window.selectedSkillName === skillName) {
                window.skillDetail = loadedSkill;
                window.skillDetailLoading = false;
            }
        } else if (skillName.length > 0 && window.selectedSkillName === skillName) {
            window.skillDetailLoading = false;
        }
    }
    if (tool === "center.create_mcp_token") {
        window.notify(_tr("连接 token 已创建，仅在本次显示"));
        window.newToken = result.token || "";
        window.loadAgents();
    }
    if (tool === "center.set_agent") {
        window.notify(_tr("Agent 权限已更新"));
        window.loadAgents();
    }
    if (tool === "center.revoke_mcp_connection") {
        window.notify(_tr("MCP 连接已撤销"));
        window.loadAgents();
    }
    if (tool === "memory.save") {
        if (result.record) {
            window.records = [result.record].concat(window.records.filter(function(item) { return item.id !== result.record.id; }));
            window.selectedRecord = result.record;
            window.graphSelectionId = "record:" + result.record.id;
            window.memoryDuplicateCandidates = [];
            window.errorText = "";
            ctx.memoryEditor.open = false;
            window.memoryTranslationMode = false;
            window.notify(result.result === "reinforced" ? _tr("已强化已有记忆") : (result.result === "corrected" ? _tr("已提交更正记忆") : _tr("记忆已保存")));
            window.loadGraphRecords(true);
            window.refreshTodayTraySummary(true);
        } else if (result.result === "possible_duplicate") {
            window.memoryDuplicateCandidates = result.candidates || [];
            var dupRaw = (result.error && result.error.message) ? result.error.message : _tr("发现可能重复的记忆，请在下方选择处理方式");
            window.errorText = (typeof window.translateRuntimeMessage === "function") ? window.translateRuntimeMessage(dupRaw) : dupRaw;
            window.notify(_tr("发现可能重复的记忆，请确认处理方式"));
        }
    }
    if (tool === "memory.update") {
        ctx.MemoryState.replaceRecord(window, result.record);
        window.memoryDuplicateCandidates = [];
        window.errorText = "";
        ctx.memoryEditor.open = false;
        window.memoryTranslationMode = false;
        window.notify(_tr("记忆已更新，旧版本已保留"));
    }
    if (tool === "memory.correct") {
        if (result.record) ctx.MemoryState.replaceRecord(window, result.record);
        window.memoryDuplicateCandidates = [];
        window.errorText = "";
        ctx.memoryEditor.open = false;
        window.notify(_tr("记忆更正已提交"));
    }
    if (tool === "memory.delete") {
        window.selectedRecord = null;
        window.graphSelectionId = "";
        window.notify(_tr("记忆已删除，可在回收站中恢复"));
        window.loadRecords(undefined, true);
        window.loadGraphRecords(true);
    }
    if (tool === "center.restore") {
        if (result.record) window.selectedRecord = result.record;
        window.showTrash = false;
        window.notify(_tr("记忆已恢复"));
        window.loadRecords(undefined, true);
        window.loadGraphRecords(true);
    }
    if (tool === "center.history") {
        window.selectedHistory = result.history || [];
        ctx.historyDialog.loading = false;
        ctx.historyDialog.open = true;
    }
    if (tool === "memory.feedback") {
        if (result.record) ctx.MemoryState.replaceRecord(window, result.record);
        window.notify(_tr("反馈已记录"));
    }
    if (tool === "memory.review") {
        if (result.reviews) window.reviews = result.reviews;
        if (result.resolved) {
            window.notify(_tr("审查结果已处理"));
            window.loadReviews();
        }
    }
    if (tool === "memory.pending_translation") window.pendingTranslation = result.records || [];
    if (tool === "memory.submit_translation") {
        if (result.record) ctx.MemoryState.replaceRecord(window, result.record);
        ctx.memoryEditor.open = false;
        window.memoryTranslationMode = false;
        window.notify(_tr("英文翻译已提交"));
        window.loadReviews();
        window.loadRecords();
    }
    if (tool === "task.begin") {
        var draftTask = {
            task_id: result.task_id,
            project: ctx.taskEditor ? ctx.taskEditor.projectDraft : "",
            title: ctx.taskEditor ? (ctx.taskEditor.titleDraft || ctx.taskEditor.goalDraft) : "",
            goal: ctx.taskEditor ? ctx.taskEditor.goalDraft : "",
            details: ctx.taskEditor ? ctx.taskEditor.detailsDraft : "",
            steps: result.steps || [],
            current_step: result.current_step || "",
            progress_percent: typeof result.progress_percent === "number" ? result.progress_percent : 0,
            task_kind: ctx.taskEditor ? ctx.taskEditor.kindDraft : "",
            stage: result.stage || "implementation",
            state: result.state || "pending",
            source_agent: result.caller_agent || "mipo",
            blocked_reason: null,
            receipt: null
        };
        var begunTask = result.task ? Object.assign({}, result.task) : draftTask;
        window.selectedTask = begunTask;
        if (ctx.MemoryState && ctx.MemoryState.putTask) ctx.MemoryState.putTask(window, begunTask);
        if (ctx.taskEditor) ctx.taskEditor.open = false;
        window.notify(_tr("任务已开始：") + result.task_id);
        if (window.invalidateTaskPages) window.invalidateTaskPages();
        if (window.activePage === "memory.tasks" || (window.activePage && window.activePage.indexOf("tasks.") === 0)) window.loadTasks(true, 0);
    }
    if (tool === "task.record") {
        var recordedTask = result.task || result;
        ctx.MemoryState.putTask(window, recordedTask);
        window.taskMode = "record";
        ctx.taskEditor.open = false;
        window.errorText = "";
        window.notify(_tr("任务进度已记录"));
        window.invalidateTaskPages();
        if (window.activePage === "memory.tasks" || window.activePage.indexOf("tasks.") === 0) window.loadTasks(true, window.tasksPage, true);
    }
    if (tool === "task.status") {
        var statusTask = result.task || result;
        ctx.MemoryState.putTask(window, statusTask);
        window.taskMode = "record";
        if (requestId === window.silentTaskStatusId) {
            window.silentTaskStatusId = "";
        } else {
            window.notify(_tr("任务状态已刷新"));
            window.invalidateTaskPages();
            if (window.activePage === "memory.tasks" || window.activePage.indexOf("tasks.") === 0) window.loadTasks(true, window.tasksPage, true);
        }
    }
    if (tool === "task.finish") {
        var finishedTaskId = String((result.task && result.task.task_id) || result.task_id || (window.selectedTask && window.selectedTask.task_id) || "");
        var removesFromFilteredView = result.result === "finished" && (window.activePage === "tasks.running" || window.activePage === "tasks.waiting");
        if (removesFromFilteredView && finishedTaskId && ctx.MemoryState && ctx.MemoryState.removeTask) {
            ctx.MemoryState.removeTask(window, finishedTaskId);
        } else if (result.task) {
            var baseTask = (window.selectedTask && window.selectedTask.task_id === result.task.task_id) ? window.selectedTask : {};
            var finishedFull = Object.assign({}, baseTask, result.task);
            ctx.MemoryState.putTask(window, finishedFull);
        } else if (window.selectedTask && (!finishedTaskId || window.selectedTask.task_id === finishedTaskId)) {
            var finished = Object.assign({}, window.selectedTask);
            finished.state = result.result === "finished" ? "sedimented" : (result.result || "blocked");
            finished.stage = result.receipt && result.receipt.stage ? result.receipt.stage : "remote_verified";
            finished.receipt = result.receipt || null;
            if (result.result === "finished") finished.progress_percent = 100;
            ctx.MemoryState.putTask(window, finished);
        }
        if (ctx.taskEditor) ctx.taskEditor.open = false;
        window.notify(result.result === "finished" ? _tr("任务已完成并生成回执") : _tr("任务未完成：") + (result.error ? result.error.message : result.result));
        window.invalidateTaskPages();
        if (window.activePage === "memory.tasks" || window.activePage.indexOf("tasks.") === 0) window.loadTasks(true, window.tasksPage, true);
        window.loadRecords();
        window.refreshTodayTraySummary(true);
    }
    if (tool === "task.watch" || tool === "task.watch_cancel" || tool === "task.watch_check") {
        var watchedTask = result.task || result;
        if (watchedTask && watchedTask.task_id && ctx.MemoryState && ctx.MemoryState.putTask) {
            ctx.MemoryState.putTask(window, watchedTask);
        }
        var watchMsg = tool === "task.watch_cancel"
            ? _tr("已取消后台巡检")
            : (tool === "task.watch_check" ? _tr("已完成一次即时巡检") : _tr("后台巡检已开启"));
        window.notify(watchMsg);
        window.invalidateTaskPages();
        if (window.activePage === "memory.tasks" || (window.activePage && window.activePage.indexOf("tasks.") === 0)) {
            window.loadTasks(true, window.tasksPage, true);
        }
    }
    if (tool === "center.skill_save" || tool === "skill.save" || tool === "skill.promote" || tool === "center.skill_status") {
        if (result.skill) {
            ctx.MemoryState.putSkill(window, result.skill);
            var nextSaveSkillCache = Object.assign({}, window.skillDetailsCache);
            nextSaveSkillCache[result.skill.name] = result.skill;
            window.skillDetailsCache = nextSaveSkillCache;
            if (window.selectedSkillName === result.skill.name) window.skillDetail = result.skill;
        }
        ctx.skillEditor.open = false;
        window.notify(_tr("技能已保存"));
        window.loadSkills(true, window.skillsPage);
        window.refreshTodayTraySummary(true);
    }
    if (tool === "center.skill_delete") {
        if (window.skillDetail && window.skillDetail.name) {
            var nextDelSkillCache = Object.assign({}, window.skillDetailsCache);
            delete nextDelSkillCache[window.skillDetail.name];
            window.skillDetailsCache = nextDelSkillCache;
        }
        window.skillDetail = null;
        window.selectedSkillName = "";
        window.skillDetailLoading = false;
        window.notify(_tr("技能已删除"));
        window.loadSkills(true, window.skillsPage);
    }
    if (tool === "center.store_skills") {
        window.storeSkills = result.skills || [];
    }
    if (tool === "center.store_install") {
        if (result.skill) {
            ctx.MemoryState.putSkill(window, result.skill);
            var nextStoreCache = Object.assign({}, window.skillDetailsCache);
            nextStoreCache[result.skill.name] = result.skill;
            window.skillDetailsCache = nextStoreCache;
        }
        window.notify(_tr("系统技能已安装到我的技能库"));
        window.loadSkills(true, window.skillsPage);
        window.callTool("center.store_skills", {}, true);
    }
    window.rebuildGraph();
}
