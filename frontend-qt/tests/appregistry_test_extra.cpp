#include "appregistry_test.h"
#include "sidecarmanager.h"
#include "autostart.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHostAddress>
#include <QImage>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QSettings>
#include <QTcpServer>
#include <QTemporaryDir>
#include <QTest>
#include <QUuid>


void AppRegistryTest::enforcesPerAppAiCapabilitiesAndPermissions()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official design sub-app is excluded in opensource-core builds.");
#endif
    QTemporaryDir pkg;
    QVERIFY(pkg.isValid());
    QVERIFY(writeFile(QDir(pkg.path()).filePath(QStringLiteral("bin/helper")), "helper"));
    const QJsonObject automation{
        {QStringLiteral("protocol"), QStringLiteral("mipo-app-control-v1")},
        {QStringLiteral("actions"), QJsonArray{
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("item.read")},
                {QStringLiteral("title"), QStringLiteral("读取条目")},
                {QStringLiteral("description"), QStringLiteral("仅读取测试条目")},
                {QStringLiteral("access"), QStringLiteral("read")}
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("item.write")},
                {QStringLiteral("title"), QStringLiteral("写入条目")},
                {QStringLiteral("description"), QStringLiteral("修改测试条目")},
                {QStringLiteral("access"), QStringLiteral("write")}
            }
        }}
    };
    QVERIFY(writeManifest(pkg.path(), QStringLiteral("bin/helper"), automation, QStringLiteral("com.example.permtest")));

    AppRegistry registry;
    registry.setAccessContext(QStringLiteral("tester"), true);
    const QVariantMap instPkg = registry.installPackage(pkg.path());
    QVERIFY2(instPkg.value(QStringLiteral("ok")).toBool(),
             qPrintable(instPkg.value(QStringLiteral("errorCode")).toString() + QStringLiteral(": ") + instPkg.value(QStringLiteral("message")).toString()));
    const QVariantMap instDesign = registry.installOfficialApp(QStringLiteral("mipo.design"));
    QVERIFY2(instDesign.value(QStringLiteral("ok")).toBool(),
             qPrintable(instDesign.value(QStringLiteral("errorCode")).toString() + QStringLiteral(": ") + instDesign.value(QStringLiteral("message")).toString()));

    const QVariantList capabilities = registry.listAppAiCapabilities();
    QStringList seenIds;
    int designActions = 0;
    for (const QVariant &item : capabilities) {
        const QVariantMap map = item.toMap();
        const QString id = map.value(QStringLiteral("id")).toString();
        seenIds.append(id);
        if (id == QStringLiteral("mipo.design")) {
            designActions = map.value(QStringLiteral("actionCount")).toInt();
            QCOMPARE(map.value(QStringLiteral("installed")).toBool(), true);
            QCOMPARE(map.value(QStringLiteral("readCount")).toInt(), 1);
            QCOMPARE(map.value(QStringLiteral("writeCount")).toInt(), 4);
        }
    }
    QVERIFY(seenIds.contains(QStringLiteral("mipo.memory")));
    QVERIFY(!seenIds.contains(QStringLiteral("mipo.browser")));
    QVERIFY(seenIds.contains(QStringLiteral("mipo.design")));
    QVERIFY(seenIds.contains(QStringLiteral("mipo.devproxy")));
    QVERIFY(seenIds.contains(QStringLiteral("com.example.permtest")));
    QCOMPARE(designActions, 5);

    // Browser permission toggles filter browserMcpTools() & isBrowserToolAllowed()
    // When mipo.chromium is not installed, browserMcpTools() stays empty so agents use native tools.
    QVERIFY(registry.browserMcpTools().isEmpty());
    QTemporaryDir browserPkg;
    QVERIFY(browserPkg.isValid());
    QVERIFY(writeManifest(browserPkg.path(), QStringLiteral("main.qml"), {}, QStringLiteral("mipo.chromium")));
    QVERIFY(writeFile(QDir(browserPkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(registry.installPackage(browserPkg.path()).value(QStringLiteral("ok")).toBool());

    QCOMPARE(registry.appAiPermission(QStringLiteral("mipo.browser")), QStringLiteral("allow"));
    QVERIFY(registry.isBrowserToolAllowed(QStringLiteral("browser.navigate")));
    QVERIFY(registry.isBrowserToolAllowed(QStringLiteral("browser.list_tabs")));

    QVERIFY(registry.setAppAiPermission(QStringLiteral("mipo.browser"), QStringLiteral("read_only")));
    QVERIFY(registry.isBrowserToolAllowed(QStringLiteral("browser.list_tabs")));
    QVERIFY(!registry.isBrowserToolAllowed(QStringLiteral("browser.navigate")));
    const QVariantList roBrowserTools = registry.browserMcpTools();
    QCOMPARE(roBrowserTools.size(), 1);
    QCOMPARE(roBrowserTools.first().toMap().value(QStringLiteral("name")).toString(), QStringLiteral("browser.action"));
    const QStringList roActions = roBrowserTools.first().toMap()
        .value(QStringLiteral("inputSchema")).toMap()
        .value(QStringLiteral("properties")).toMap()
        .value(QStringLiteral("action")).toMap()
        .value(QStringLiteral("enum")).toStringList();
    QVERIFY(!roActions.isEmpty());
    QVERIFY(!roActions.contains(QStringLiteral("navigate")));
    for (const QString &act : roActions) {
        QVERIFY(registry.isBrowserToolAllowed(QStringLiteral("browser.") + act));
    }

    QVERIFY(registry.setAppAiPermission(QStringLiteral("mipo.browser"), QStringLiteral("deny")));
    QVERIFY(registry.browserMcpTools().isEmpty());
    QVERIFY(!registry.isBrowserToolAllowed(QStringLiteral("browser.list_tabs")));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.chromium")).value(QStringLiteral("ok")).toBool());

    // App-level deny / read_only enforcement in mcpTools() and invokeAppAction()
    QVERIFY(registry.setAppAiPermission(QStringLiteral("com.example.permtest"), QStringLiteral("deny")));
    const QVariantMap deniedReply = registry.invokeAppAction(QStringLiteral("com.example.permtest"), QStringLiteral("item.read"));
    QCOMPARE(deniedReply.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(deniedReply.value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_AI_DENIED"));

    const QVariantList toolsWhenDenied = registry.mcpTools();
    const QVariantList enumWhenDenied = toolsWhenDenied.first().toMap()
        .value(QStringLiteral("inputSchema")).toMap()
        .value(QStringLiteral("properties")).toMap()
        .value(QStringLiteral("app_id")).toMap()
        .value(QStringLiteral("enum")).toList();
    QVERIFY(!enumWhenDenied.contains(QStringLiteral("com.example.permtest")));
    QVERIFY(enumWhenDenied.contains(QStringLiteral("mipo.design")));

    QVERIFY(registry.setAppAiPermission(QStringLiteral("com.example.permtest"), QStringLiteral("read_only")));
    const QVariantMap roWriteReply = registry.invokeAppAction(QStringLiteral("com.example.permtest"), QStringLiteral("item.write"));
    QCOMPARE(roWriteReply.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(roWriteReply.value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_AI_READ_ONLY"));

    const QVariantMap roReadReply = registry.invokeAppAction(QStringLiteral("com.example.permtest"), QStringLiteral("item.read"));
    QCOMPARE(roReadReply.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(roReadReply.value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_CONTROL_OFFLINE"));

    // Persists across AppRegistry instances in the same user store
    AppRegistry reloaded;
    QCOMPARE(reloaded.appAiPermission(QStringLiteral("com.example.permtest")), QStringLiteral("read_only"));
    QCOMPARE(reloaded.appAiPermission(QStringLiteral("mipo.browser")), QStringLiteral("deny"));

    // Restore clean defaults & remove test apps
    QVERIFY(registry.setAppAiPermission(QStringLiteral("mipo.browser"), QStringLiteral("allow")));
    QVERIFY(registry.setAppAiPermission(QStringLiteral("com.example.permtest"), QStringLiteral("allow")));
    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.permtest"), true).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.design"), true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::workspaceHelpersWorkAndGuardTraversal()
{
    QTemporaryDir parentDir;
    QVERIFY(parentDir.isValid());
    const QString wsRoot = QDir(parentDir.path()).filePath(QStringLiteral("demo-ws"));
    const QString outsideFile = QDir(parentDir.path()).filePath(QStringLiteral("escape.txt"));
    QVERIFY(QDir().mkpath(wsRoot));
    QVERIFY(writeFile(outsideFile, "do not delete me"));
    QVERIFY(writeFile(QDir(wsRoot).filePath(QStringLiteral("Cargo.toml")),
                      "[package]\nname = \"demo-ws\"\nversion = \"0.1.0\"\n"));
    QVERIFY(writeFile(QDir(wsRoot).filePath(QStringLiteral("src/main.rs")),
                      "fn main() {\n    println!(\"hello openide\");\n}\n"));
    QVERIFY(writeFile(QDir(wsRoot).filePath(QStringLiteral("node_modules/ignored.js")),
                      "console.log('should be skipped');\n"));
    QVERIFY(writeFile(QDir(wsRoot).filePath(QStringLiteral(".git/HEAD")),
                      "ref: refs/heads/main\n"));

    AppRegistry registry;
    const QVariantMap tree = registry.listWorkspaceTree(wsRoot, 100);
    QVERIFY2(tree.value(QStringLiteral("ok")).toBool(),
             qPrintable(tree.value(QStringLiteral("message")).toString()));
    const QVariantList files = tree.value(QStringLiteral("files")).toList();
    QStringList relPaths;
    for (const QVariant &item : files) {
        relPaths.append(item.toMap().value(QStringLiteral("path")).toString());
    }
    QVERIFY(relPaths.contains(QStringLiteral("Cargo.toml")));
    QVERIFY(relPaths.contains(QStringLiteral("src/main.rs")));
    QVERIFY(!relPaths.contains(QStringLiteral("node_modules/ignored.js")));
    QVERIFY(!relPaths.contains(QStringLiteral(".git/HEAD")));
    const QStringList configs = tree.value(QStringLiteral("runConfigs")).toStringList();
    QVERIFY(configs.contains(QStringLiteral("cargo test")));

    const QVariantMap search = registry.searchInWorkspace(wsRoot, QStringLiteral("openide"), 20);
    QVERIFY(search.value(QStringLiteral("ok")).toBool());
    const QVariantList matches = search.value(QStringLiteral("matches")).toList();
    QCOMPARE(matches.size(), 1);
    QCOMPARE(matches.first().toMap().value(QStringLiteral("file")).toString(), QStringLiteral("src/main.rs"));
    QCOMPARE(matches.first().toMap().value(QStringLiteral("line")).toInt(), 2);

    // Directories list + createWorkspaceDir + renameWorkspacePath
    const QVariantList treeDirs = tree.value(QStringLiteral("dirs")).toList();
    QVERIFY(treeDirs.contains(QStringLiteral("src")));
    const QVariantMap mkdirRes = registry.createWorkspaceDir(wsRoot, QStringLiteral("src/components"));
    QVERIFY(mkdirRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(QFileInfo(QDir(wsRoot).filePath(QStringLiteral("src/components"))).isDir());
    QCOMPARE(registry.createWorkspaceDir(wsRoot, QStringLiteral("../bad_dir")).value(QStringLiteral("ok")).toBool(), false);
    const QVariantMap renRes = registry.renameWorkspacePath(wsRoot, QStringLiteral("src/main.rs"), QStringLiteral("src/lib.rs"));
    QVERIFY(renRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(QFileInfo::exists(QDir(wsRoot).filePath(QStringLiteral("src/lib.rs"))));
    const QVariantMap renBack = registry.renameWorkspacePath(wsRoot, QStringLiteral("src/lib.rs"), QStringLiteral("src/main.rs"));
    QVERIFY(renBack.value(QStringLiteral("ok")).toBool());

    // Traversal attempt must be rejected and leave outsideFile untouched
    const QVariantMap escaped = registry.deleteWorkspaceFile(wsRoot, QStringLiteral("../escape.txt"));
    QCOMPARE(escaped.value(QStringLiteral("ok")).toBool(), false);
    QVERIFY(QFileInfo::exists(outsideFile));

    // Valid relative file delete succeeds
    const QVariantMap deleted = registry.deleteWorkspaceFile(wsRoot, QStringLiteral("src/main.rs"));
    QVERIFY2(deleted.value(QStringLiteral("ok")).toBool(),
             qPrintable(deleted.value(QStringLiteral("message")).toString()));
    QVERIFY(!QFileInfo::exists(QDir(wsRoot).filePath(QStringLiteral("src/main.rs"))));

    // Command runner executes cleanly in workspace dir
    const QVariantMap cmdRes = registry.runWorkspaceCommand(wsRoot, QStringLiteral("echo OPENIDE_OK"), 5000);
    QVERIFY2(cmdRes.value(QStringLiteral("ok")).toBool(),
             qPrintable(cmdRes.value(QStringLiteral("stderr")).toString()));
    QCOMPARE(cmdRes.value(QStringLiteral("exitCode")).toInt(), 0);
    QVERIFY(cmdRes.value(QStringLiteral("stdout")).toString().contains(QStringLiteral("OPENIDE_OK")));
}

void AppRegistryTest::installedOfficialDiskEntryPrefersCompiledQrc()
{
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    const QString devProxyDir = QDir(registry.appsRootPath()).filePath(QStringLiteral("mipo.devproxy"));
    const QString diskMain = QDir(devProxyDir).filePath(QStringLiteral("main.qml"));
    QVERIFY(writeFile(
        QDir(devProxyDir).filePath(QStringLiteral("mipo-app.json")),
        R"({"schema_version":2,"id":"mipo.devproxy","name":"开发代理启动器","version":"0.9.0","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(
        diskMain,
        "import QtQuick 6.8\nItem { property string staleMarker: \"disk\" }\n"));

    // MAPS v3: official apps always execute from external disk packages (never compiled QRC)
    const QVariantMap loaded = registry.appById(QStringLiteral("mipo.devproxy"));
    QVERIFY(!loaded.isEmpty());
    QCOMPARE(loaded.value(QStringLiteral("entryUrl")).toString(),
             QUrl::fromLocalFile(QFileInfo(diskMain).canonicalFilePath()).toString());
    QVERIFY(!loaded.value(QStringLiteral("entryUrl")).toString().startsWith(QStringLiteral("qrc:")));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.devproxy"), true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::marketplaceRemoteOfficialUpdateLoadsDiskEntry()
{
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    const QString devProxyDir = QDir(registry.appsRootPath()).filePath(QStringLiteral("mipo.devproxy"));
    QVERIFY(writeFile(
        QDir(devProxyDir).filePath(QStringLiteral("mipo-app.json")),
        R"({"schema_version":2,"id":"mipo.devproxy","name":{"zh-CN":"开发代理启动器","en-US":"Dev Proxy Launcher"},"version":"9.9.0","runtime":"qml","entry":"main.qml","official":true})"));
    const QString diskMain = QDir(devProxyDir).filePath(QStringLiteral("main.qml"));
    QVERIFY(writeFile(
        diskMain,
        "import QtQuick 6.8\nItem { property string launcherVersion: \"9.9.0\" }\n"));
    QVERIFY(writeFile(
        QDir(devProxyDir).filePath(QStringLiteral(".mipo-marketplace.json")),
        R"({"appId":"mipo.devproxy","version":"9.9.0","source":"marketplace-remote","official":true,"thirdParty":false})"));

    const QVariantMap loaded = registry.appById(QStringLiteral("mipo.devproxy"));
    QVERIFY(!loaded.isEmpty());
    QCOMPARE(loaded.value(QStringLiteral("version")).toString(), QStringLiteral("9.9.0"));
    QCOMPARE(loaded.value(QStringLiteral("official")).toBool(), true);
    QCOMPARE(loaded.value(QStringLiteral("entryUrl")).toString(),
             QUrl::fromLocalFile(QFileInfo(diskMain).canonicalFilePath()).toString());
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.devproxy"), true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::staleRemoteOfficialDiskAppUpgradesToCompiledQrc()
{
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    const QString designDir = QDir(registry.appsRootPath()).filePath(QStringLiteral("mipo.design"));
    const QString diskMain = QDir(designDir).filePath(QStringLiteral("main.qml"));
    QVERIFY(writeFile(
        QDir(designDir).filePath(QStringLiteral("mipo-app.json")),
        R"({"schema_version":2,"id":"mipo.design","name":{"zh-CN":"设计","en-US":"MIPO Design"},"version":"1.0.0","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(diskMain, "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(writeFile(
        QDir(designDir).filePath(QStringLiteral(".mipo-marketplace.json")),
        QStringLiteral(R"({"appId":"mipo.design","version":"1.0.0","sha256":"%1","source":"marketplace-remote","official":true,"thirdParty":false})")
            .arg(QString(64, QLatin1Char('a')))
            .toUtf8()));

    // MAPS v3: remote official disk install remains external disk-backed (zero QRC override)
    const QVariantMap loaded = registry.appById(QStringLiteral("mipo.design"));
    QVERIFY(!loaded.isEmpty());
    QCOMPARE(loaded.value(QStringLiteral("entryUrl")).toString(),
             QUrl::fromLocalFile(QFileInfo(diskMain).canonicalFilePath()).toString());
    QVERIFY(!loaded.value(QStringLiteral("entryUrl")).toString().startsWith(QStringLiteral("qrc:")));
    QCOMPARE(loaded.value(QStringLiteral("version")).toString(), QStringLiteral("1.0.0"));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.design"), true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::appEnabledLauncherVisibilityAndOrderingPersist()
{
    AppRegistry registry;
    const QVariantMap validAutomation{
        {QStringLiteral("protocol"), QStringLiteral("mipo-app-control-v1")},
        {QStringLiteral("actions"), QVariantList{
            QVariantMap{{QStringLiteral("id"), QStringLiteral("read_state")},
                        {QStringLiteral("title"), QStringLiteral("读取状态")},
                        {QStringLiteral("access"), QStringLiteral("read")}},
            QVariantMap{{QStringLiteral("id"), QStringLiteral("apply_edit")},
                        {QStringLiteral("title"), QStringLiteral("执行修改")},
                        {QStringLiteral("access"), QStringLiteral("write")}}
        }}
    };
    const QString appADir = QDir(registry.appsRootPath()).filePath(QStringLiteral("com.example.alpha"));
    const QString appBDir = QDir(registry.appsRootPath()).filePath(QStringLiteral("com.example.beta"));
    QVERIFY(writeFile(QDir(appADir).filePath(QStringLiteral("index.html")), "<html>alpha</html>"));
    QVERIFY(writeFile(QDir(appBDir).filePath(QStringLiteral("index.html")), "<html>beta</html>"));
    QVERIFY(writeManifest(appADir, QStringLiteral("index.html"),
                          QJsonObject::fromVariantMap(validAutomation),
                          QStringLiteral("com.example.alpha")));
    QVERIFY(writeManifest(appBDir, QStringLiteral("index.html"),
                          QJsonObject::fromVariantMap(validAutomation),
                          QStringLiteral("com.example.beta")));

    QVERIFY(registry.isAppEnabled(QStringLiteral("com.example.alpha")));
    QVERIFY(registry.isAppShownInLauncher(QStringLiteral("com.example.alpha")));

    // Reorder beta to top and verify persistence across a fresh AppRegistry instance
    QVERIFY(registry.moveLauncherApp(QStringLiteral("com.example.beta"), -9999));
    AppRegistry reloaded;
    const QVariantList launcherAfterMove = reloaded.listLauncherApps();
    QVERIFY(launcherAfterMove.size() >= 2);
    QCOMPARE(launcherAfterMove.at(0).toMap().value(QStringLiteral("id")).toString(),
             QStringLiteral("com.example.beta"));
    int alphaIndexAfterBetaMove = -1;
    for (int i = 0; i < launcherAfterMove.size(); ++i) {
        if (launcherAfterMove.at(i).toMap().value(QStringLiteral("id")).toString() == QStringLiteral("com.example.alpha")) {
            alphaIndexAfterBetaMove = i;
            break;
        }
    }
    QVERIFY(alphaIndexAfterBetaMove > 0);
    // Now move alpha to index 0 and confirm deterministic multi-step ordering (alpha, beta, ...)
    QVERIFY(reloaded.moveLauncherApp(QStringLiteral("com.example.alpha"), -9999));
    const QVariantList launcherAfterAlphaMove = reloaded.listLauncherApps();
    QCOMPARE(launcherAfterAlphaMove.at(0).toMap().value(QStringLiteral("id")).toString(),
             QStringLiteral("com.example.alpha"));
    QCOMPARE(launcherAfterAlphaMove.at(1).toMap().value(QStringLiteral("id")).toString(),
             QStringLiteral("com.example.beta"));

    // Hide alpha from launcher while keeping it enabled
    QVERIFY(reloaded.setAppShownInLauncher(QStringLiteral("com.example.alpha"), false));
    const QVariantList launcherAfterHide = reloaded.listLauncherApps();
    for (const QVariant &v : launcherAfterHide) {
        QVERIFY(v.toMap().value(QStringLiteral("id")).toString() != QStringLiteral("com.example.alpha"));
    }
    QVERIFY(reloaded.isAppEnabled(QStringLiteral("com.example.alpha")));

    // Set beta as default, then disable beta -> default resets to mipo.memory & actions/MCP tools blocked
    QVERIFY(reloaded.setDefaultAppId(QStringLiteral("com.example.beta")).value(QStringLiteral("ok")).toBool());
    QCOMPARE(reloaded.defaultAppId(), QStringLiteral("com.example.beta"));
    QVERIFY(reloaded.setAppEnabled(QStringLiteral("com.example.beta"), false));
    QCOMPARE(reloaded.defaultAppId(), QStringLiteral("mipo.memory"));
    QVERIFY(!reloaded.setDefaultAppId(QStringLiteral("com.example.beta")).value(QStringLiteral("ok")).toBool());
    QVERIFY(!reloaded.isAppActionAllowedForAgent(QStringLiteral("antigravity"),
                                                 QStringLiteral("com.example.beta"),
                                                 QStringLiteral("read_state")));
    const QVariantMap invokeBlocked = reloaded.invokeAppAction(
        QStringLiteral("com.example.beta"), QStringLiteral("read_state"), {});
    QVERIFY(!invokeBlocked.value(QStringLiteral("ok")).toBool());
    QCOMPARE(invokeBlocked.value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_DISABLED"));
    for (const QVariant &v : reloaded.listLauncherApps()) {
        QVERIFY(v.toMap().value(QStringLiteral("id")).toString() != QStringLiteral("com.example.beta"));
    }
    const QVariantList toolsWhileDisabled = reloaded.mcpTools();
    if (!toolsWhileDisabled.isEmpty()) {
        const QStringList enumIds = toolsWhileDisabled.first().toMap()
            .value(QStringLiteral("inputSchema")).toMap()
            .value(QStringLiteral("properties")).toMap()
            .value(QStringLiteral("app_id")).toMap()
            .value(QStringLiteral("enum")).toStringList();
        QVERIFY(!enumIds.contains(QStringLiteral("com.example.beta")));
        QVERIFY(enumIds.contains(QStringLiteral("com.example.alpha")));
    }

    // Reset display preferences -> both re-enabled and visible in launcher
    QVERIFY(reloaded.resetAppDisplayPreferences());
    QVERIFY(reloaded.isAppEnabled(QStringLiteral("com.example.beta")));
    QVERIFY(reloaded.isAppShownInLauncher(QStringLiteral("com.example.alpha")));
    QVERIFY(reloaded.listLauncherApps().size() >= 2);

    QVERIFY(QDir(appADir).removeRecursively());
    QVERIFY(QDir(appBDir).removeRecursively());
    QVERIFY(reloaded.resetAppDisplayPreferences());
}

void AppRegistryTest::modelProvidersCrudActiveSelectionAndPersistence()
{
    AppRegistry registry;
    const QVariantList presets = registry.modelProviderPresets();
    QVERIFY(presets.size() >= 6);
    bool sawOpenAi = false;
    bool sawAnthropic = false;
    bool sawGemini = false;
    bool sawOllama = false;
    for (const QVariant &v : presets) {
        const QString preset = v.toMap().value(QStringLiteral("preset")).toString();
        if (preset == QStringLiteral("openai")) sawOpenAi = true;
        else if (preset == QStringLiteral("anthropic")) sawAnthropic = true;
        else if (preset == QStringLiteral("gemini")) sawGemini = true;
        else if (preset == QStringLiteral("ollama")) sawOllama = true;
    }
    QVERIFY(sawOpenAi && sawAnthropic && sawGemini && sawOllama);

    const QVariantMap saveOpenAi = registry.saveModelProvider({
        {QStringLiteral("name"), QStringLiteral("OpenAI Team")},
        {QStringLiteral("preset"), QStringLiteral("openai")},
        {QStringLiteral("protocol"), QStringLiteral("openai")},
        {QStringLiteral("baseUrl"), QStringLiteral("https://api.openai.com/v1/")},
        {QStringLiteral("apiKey"), QStringLiteral("sk-test-1234567890")},
        {QStringLiteral("models"), QStringLiteral("gpt-4.1, gpt-4.1-mini")},
        {QStringLiteral("defaultModel"), QStringLiteral("gpt-4.1")}
    });
    QVERIFY(saveOpenAi.value(QStringLiteral("ok")).toBool());
    const QString openAiId = saveOpenAi.value(QStringLiteral("provider")).toMap().value(QStringLiteral("id")).toString();
    QVERIFY(!openAiId.isEmpty());

    const QVariantMap saveOllama = registry.saveModelProvider({
        {QStringLiteral("name"), QStringLiteral("Local Ollama")},
        {QStringLiteral("preset"), QStringLiteral("ollama")},
        {QStringLiteral("protocol"), QStringLiteral("ollama")},
        {QStringLiteral("baseUrl"), QStringLiteral("http://127.0.0.1:11434")},
        {QStringLiteral("models"), QStringList{QStringLiteral("qwen2.5:14b"), QStringLiteral("llama3.3")}},
        {QStringLiteral("defaultModel"), QStringLiteral("qwen2.5:14b")}
    });
    QVERIFY(saveOllama.value(QStringLiteral("ok")).toBool());
    const QString ollamaId = saveOllama.value(QStringLiteral("provider")).toMap().value(QStringLiteral("id")).toString();
    QVERIFY(!ollamaId.isEmpty());

    const QVariantList listed = registry.listModelProviders();
    QCOMPARE(listed.size(), 2);
    QVariantMap openAiListed;
    for (const QVariant &v : listed) {
        const QVariantMap item = v.toMap();
        if (item.value(QStringLiteral("id")).toString() == openAiId) openAiListed = item;
        QVERIFY(!item.contains(QStringLiteral("apiKey")));
    }
    QVERIFY(openAiListed.value(QStringLiteral("hasApiKey")).toBool());
    QCOMPARE(openAiListed.value(QStringLiteral("apiKeyMasked")).toString(), QStringLiteral("sk-t••••7890"));
    QCOMPARE(openAiListed.value(QStringLiteral("baseUrl")).toString(), QStringLiteral("https://api.openai.com/v1"));

    // Edit without resending apiKey -> saved key must be preserved
    const QVariantMap updatedOpenAi = registry.saveModelProvider({
        {QStringLiteral("id"), openAiId},
        {QStringLiteral("name"), QStringLiteral("OpenAI Prod")},
        {QStringLiteral("preset"), QStringLiteral("openai")},
        {QStringLiteral("protocol"), QStringLiteral("openai")},
        {QStringLiteral("baseUrl"), QStringLiteral("https://api.openai.com/v1")},
        {QStringLiteral("models"), QStringLiteral("gpt-4.1, o4-mini")},
        {QStringLiteral("defaultModel"), QStringLiteral("o4-mini")}
    });
    QVERIFY(updatedOpenAi.value(QStringLiteral("ok")).toBool());
    QVERIFY(updatedOpenAi.value(QStringLiteral("provider")).toMap().value(QStringLiteral("hasApiKey")).toBool());
    QCOMPARE(updatedOpenAi.value(QStringLiteral("provider")).toMap().value(QStringLiteral("apiKeyMasked")).toString(),
             QStringLiteral("sk-t••••7890"));

    // Switch active selection and verify persistence in fresh instance
    const QVariantMap switched = registry.setActiveModelSelection(ollamaId, QStringLiteral("qwen2.5:14b"));
    QVERIFY(switched.value(QStringLiteral("ok")).toBool());
    AppRegistry reloaded;
    const QVariantMap active = reloaded.activeModelSelection();
    QVERIFY(active.value(QStringLiteral("configured")).toBool());
    QCOMPARE(active.value(QStringLiteral("providerId")).toString(), ollamaId);
    QCOMPARE(active.value(QStringLiteral("model")).toString(), QStringLiteral("qwen2.5:14b"));

    // Disable active Ollama -> falls back to OpenAI Prod
    QVERIFY(reloaded.setModelProviderEnabled(ollamaId, false).value(QStringLiteral("ok")).toBool());
    const QVariantMap fallbackActive = reloaded.activeModelSelection();
    QCOMPARE(fallbackActive.value(QStringLiteral("providerId")).toString(), openAiId);
    QCOMPARE(fallbackActive.value(QStringLiteral("model")).toString(), QStringLiteral("o4-mini"));

    // Delete both and verify empty clean state
    QVERIFY(reloaded.deleteModelProvider(openAiId).value(QStringLiteral("ok")).toBool());
    QVERIFY(reloaded.deleteModelProvider(ollamaId).value(QStringLiteral("ok")).toBool());
    QVERIFY(reloaded.listModelProviders().isEmpty());
    QVERIFY(!reloaded.activeModelSelection().value(QStringLiteral("configured")).toBool());
}

void AppRegistryTest::listsBuiltinAppSkillsWithValidSkillMd()
{
    AppRegistry registry;
    const QVariantList skills = registry.listBuiltinAppSkills();
    QVERIFY(skills.size() >= 6);
    bool sawRetiredSystemSkill = false;
    bool sawDesignSkill = false;
    bool sawMindmapSkill = false;
    for (const QVariant &v : skills) {
        const QVariantMap item = v.toMap();
        const QString slug = item.value(QStringLiteral("slug")).toString();
        const QString appId = item.value(QStringLiteral("appId")).toString();
        const QString body = item.value(QStringLiteral("body")).toString();
        const QString md = item.value(QStringLiteral("skillMd")).toString();
        QVERIFY(!slug.isEmpty());
        QVERIFY(!appId.isEmpty());
        QVERIFY(!body.isEmpty());
        QVERIFY(md.startsWith(QStringLiteral("---\nname: ") + slug));
        QVERIFY(item.value(QStringLiteral("isBuiltinApp")).toBool());
        if (slug == QStringLiteral("qa-web-testing")
            || slug == QStringLiteral("qa-api-check")
            || slug == QStringLiteral("qa-bug-report")
            || slug == QStringLiteral("mipo-memory-workflow")) {
            sawRetiredSystemSkill = true;
        }
        if (appId == QStringLiteral("mipo.design")) sawDesignSkill = true;
        if (appId == QStringLiteral("mipo.mindmap")) sawMindmapSkill = true;
    }
    QVERIFY(!sawRetiredSystemSkill);
    QVERIFY(sawDesignSkill && sawMindmapSkill);
}

void AppRegistryTest::registersRemoteAgentAppAndDispatchesActions()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official remote sub-app is excluded in opensource-core builds.");
#endif
    AppRegistry registry;
    const QVariantList catalog = registry.listOfficialCatalogApps();
    bool sawRemote = false;
    for (const QVariant &v : catalog) {
        if (v.toMap().value(QStringLiteral("id")).toString() == QStringLiteral("mipo.remote")) {
            sawRemote = true;
            break;
        }
    }
    QVERIFY(sawRemote);

    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    QVERIFY(registry.installOfficialApp(QStringLiteral("mipo.remote")).value(QStringLiteral("ok")).toBool());

    const QVariantMap probe = registry.remoteAgentProbe();
    QVERIFY(probe.value(QStringLiteral("ok")).toBool());
    const QVariantList agents = probe.value(QStringLiteral("agents")).toList();
    QVERIFY(agents.size() >= 4);

    const QVariantMap sync = registry.remoteAgentDispatch(QStringLiteral("sync_draft"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("projectDir"), QDir::homePath()},
        {QStringLiteral("text"), QStringLiteral("Check build status")}
    });
    QVERIFY(sync.value(QStringLiteral("ok")).toBool());
    QCOMPARE(sync.value(QStringLiteral("text")).toString(), QStringLiteral("Check build status"));

    const QVariantMap read = registry.remoteAgentDispatch(QStringLiteral("read_output"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")}
    });
    QVERIFY(read.value(QStringLiteral("ok")).toBool());
    QCOMPARE(read.value(QStringLiteral("draftMirror")).toString(), QStringLiteral("Check build status"));

    const QVariantMap dirs = registry.remoteAgentListDirs(QDir::homePath());
    QVERIFY(dirs.value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::proxyBridgeBuildsSanitizedProfilesAndLaunchAgent()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official devproxy sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    QVERIFY(registry.installOfficialApp(QStringLiteral("mipo.devproxy")).value(QStringLiteral("ok")).toBool());
    auto *sc = qobject_cast<SidecarManager *>(registry.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.devproxy")));

    const QVariantMap invalidUrl = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("proxyBridge.saveProfile"), {
        {QStringLiteral("options"), QVariantMap{{QStringLiteral("proxyUrl"), QStringLiteral("ftp://127.0.0.1:21")}}}
    }, 8000).value(QStringLiteral("result")).toMap();
    QCOMPARE(invalidUrl.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(invalidUrl.value(QStringLiteral("code")).toString(), QStringLiteral("INVALID_PROXYBRIDGE_PROFILE"));

    const QVariantMap invalidBundle = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("proxyBridge.saveProfile"), {
        {QStringLiteral("options"), QVariantMap{
            {QStringLiteral("proxyUrl"), QStringLiteral("http://127.0.0.1:8888")},
            {QStringLiteral("apps"), QVariantList{QVariantMap{
                {QStringLiteral("bundleId"), QStringLiteral("custom.not-a-bundle")},
                {QStringLiteral("name"), QStringLiteral("Custom")}
            }}}
        }}
    }, 8000).value(QStringLiteral("result")).toMap();
    QCOMPARE(invalidBundle.value(QStringLiteral("ok")).toBool(), false);

    const QVariantMap saved = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("proxyBridge.saveProfile"), {
        {QStringLiteral("options"), QVariantMap{
            {QStringLiteral("proxyUrl"), QStringLiteral("socks5h://user:secret%40pw@127.0.0.1:1080")},
            {QStringLiteral("apps"), QVariantList{QVariantMap{
                {QStringLiteral("bundleId"), QStringLiteral("com.example.one")},
                {QStringLiteral("name"), QStringLiteral("One")},
                {QStringLiteral("mode"), QStringLiteral("dev_enhanced")},
                {QStringLiteral("selected"), true}
            }}}
        }}
    }, 8000).value(QStringLiteral("result")).toMap();
    QVERIFY2(saved.value(QStringLiteral("ok")).toBool(), qPrintable(saved.value(QStringLiteral("message")).toString()));
    // 7 built-in loopback/LAN DIRECT bypass rules (so local MCP servers are never hijacked) + 1 app rule = 8.
    QCOMPARE(saved.value(QStringLiteral("ruleCount")).toInt(), 8);

    const QVariantMap status = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("proxyBridge.status"), {}, 8000)
        .value(QStringLiteral("result")).toMap();
    QVERIFY(status.value(QStringLiteral("ok")).toBool());
    QVERIFY(status.value(QStringLiteral("profileSaved")).toBool());
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.devproxy"), true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::autoStartTogglePersistsAndCleansUp()
{
    QTemporaryDir dir;
    QVERIFY(dir.isValid());

    const QString bundleExe = QStringLiteral("/Applications/MIPO HUB.app/Contents/MacOS/mipo-ai");
    QCOMPARE(AutoStart::macBundlePathForExecutable(bundleExe), QStringLiteral("/Applications/MIPO HUB.app"));
#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif
    const QByteArray plist = AutoStart::buildMacLaunchAgentPlist(QStringLiteral(MIPO_APP_IDENTIFIER ".memory"), bundleExe);
    QVERIFY(plist.contains(MIPO_APP_IDENTIFIER ".memory"));
    QVERIFY(plist.contains("<string>/usr/bin/open</string>"));
    QVERIFY(plist.contains("<string>/Applications/MIPO HUB.app</string>"));
    QVERIFY(plist.contains("<key>RunAtLoad</key>"));

    const QByteArray desktop = AutoStart::buildLinuxDesktopEntry(QStringLiteral("MIPO HUB"), QStringLiteral("/opt/mipo/mipo-ai"));
    QVERIFY(desktop.contains("[Desktop Entry]"));
    QVERIFY(desktop.contains("Name=MIPO HUB"));
    QVERIFY(desktop.contains("Exec=\"/opt/mipo/mipo-ai\""));

#if defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    AutoStart::Config cfg{
        QStringLiteral(MIPO_APP_IDENTIFIER ".memory.test"),
        QStringLiteral("MIPO HUB Test"),
        bundleExe,
        dir.filePath(QStringLiteral("LaunchAgents")),
        dir.filePath(QStringLiteral("autostart")),
    };
    QVERIFY(!AutoStart::isEnabled(cfg));
    const QVariantMap enableRes = AutoStart::setEnabled(true, cfg);
    QVERIFY2(enableRes.value(QStringLiteral("ok")).toBool(),
             qPrintable(enableRes.value(QStringLiteral("message")).toString()));
    QVERIFY(AutoStart::isEnabled(cfg));
    QVERIFY(QFileInfo::exists(AutoStart::startupEntryPath(cfg)));

    const QVariantMap disableRes = AutoStart::setEnabled(false, cfg);
    QVERIFY(disableRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(!AutoStart::isEnabled(cfg));
    QVERIFY(!QFileInfo::exists(AutoStart::startupEntryPath(cfg)));
#endif
}

void AppRegistryTest::mapsV3MultiVersionRollbackPerAccountDataAndWindowsCustomInstallDir()
{
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    qunsetenv("MIPO_TEST_CUSTOM_STORAGE_DIRS");

    AppRegistry registry;
    const QString appId = QStringLiteral("com.example.multiver");

    auto makePkg = [&](QTemporaryDir &dir, const QString &ver) {
        QVERIFY(dir.isValid());
        const QByteArray manifest = QStringLiteral(
            R"({"spec_version":"3.0","schema_version":3,"app_id":"%1","id":"%1","name":"MultiVer","version":"%2","type":"qml","runtime":{"standalone":true,"requires_mipo":false},"entry":"main.qml","permissions":["files"]})")
            .arg(appId, ver).toUtf8();
        QVERIFY(writeFile(QDir(dir.path()).filePath(QStringLiteral("manifest.json")), manifest));
        QVERIFY(writeFile(QDir(dir.path()).filePath(QStringLiteral("main.qml")),
                          QStringLiteral("import QtQuick 6.8\nItem { property string v: \"%1\" }\n").arg(ver).toUtf8()));
    };

    // 1. Multi-version upgrades (1.0.0 -> 1.2.0 -> 1.3.0 -> 1.4.0) retain <= 3 versions + atomic rollback
    QTemporaryDir p1, p2, p3, p4;
    makePkg(p1, QStringLiteral("1.0.0"));
    makePkg(p2, QStringLiteral("1.2.0"));
    makePkg(p3, QStringLiteral("1.3.0"));
    makePkg(p4, QStringLiteral("1.4.0"));

    QVERIFY2(registry.installPackage(p1.path()).value(QStringLiteral("ok")).toBool(), "install 1.0.0");
    QCOMPARE(registry.appById(appId).value(QStringLiteral("version")).toString(), QStringLiteral("1.0.0"));

    // 1a. Free sub-apps share machine-universal app-data/shared/<appId> across accounts!
    registry.setAccountContext(QStringLiteral("101"), QStringLiteral("alice"), false);
    const QString freeAliceData = registry.appDataPath(appId);
    registry.setAccountContext(QStringLiteral("202"), QStringLiteral("bob"), false);
    const QString freeBobData = registry.appDataPath(appId);
    QCOMPARE(freeAliceData, freeBobData);
    QVERIFY(freeAliceData.contains(QStringLiteral("/app-data/shared/")));
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("allowed")).toBool(), true);

    // 1b. Paid sub-apps isolate app-data per account AND strictly gate access by account!
    registry.setEntitlementContext(
        QVariantMap{{appId, QStringLiteral("buyout")}},
        QStringList{},
        false,
        false);
    // Signed out -> blocked with SUBAPP_ACCOUNT_REQUIRED
    registry.setAccountContext(QString(), QString(), false);
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("allowed")).toBool(), false);
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("reasonCode")).toString(),
             QStringLiteral("SUBAPP_ACCOUNT_REQUIRED"));
    // Account B without entitlement -> blocked with SUBAPP_PAYMENT_REQUIRED
    registry.setAccountContext(QStringLiteral("202"), QStringLiteral("bob"), false);
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("allowed")).toBool(), false);
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("reasonCode")).toString(),
             QStringLiteral("SUBAPP_PAYMENT_REQUIRED"));
    // Account A with entitlement -> allowed and isolated under acct-101
    registry.setAccountContext(QStringLiteral("101"), QStringLiteral("alice"), false);
    registry.setEntitlementContext(
        QVariantMap{{appId, QStringLiteral("buyout")}},
        QStringList{appId},
        false,
        false);
    QCOMPARE(registry.checkSubAppAccess(appId).value(QStringLiteral("allowed")).toBool(), true);
    const QString aliceData = registry.appDataPath(appId);
    QVERIFY(writeFile(QDir(aliceData).filePath(QStringLiteral("notes.txt")), "alice-secret"));

    registry.setAccountContext(QStringLiteral("202"), QStringLiteral("bob"), true);
    const QString bobData = registry.appDataPath(appId);
    QVERIFY(aliceData != bobData);
    QVERIFY(writeFile(QDir(bobData).filePath(QStringLiteral("notes.txt")), "bob-secret"));

    QVERIFY2(registry.installPackage(p2.path()).value(QStringLiteral("ok")).toBool(), "upgrade 1.2.0");
    QVERIFY2(registry.installPackage(p3.path()).value(QStringLiteral("ok")).toBool(), "upgrade 1.3.0");
    QVERIFY2(registry.installPackage(p4.path()).value(QStringLiteral("ok")).toBool(), "upgrade 1.4.0");
    QCOMPARE(registry.appById(appId).value(QStringLiteral("version")).toString(), QStringLiteral("1.4.0"));

    const QVariantList versions = registry.listAppVersions(appId);
    QVERIFY2(versions.size() <= 3 && versions.size() >= 2, qPrintable(QString::number(versions.size())));
    QVERIFY(QFileInfo::exists(QDir(aliceData).filePath(QStringLiteral("notes.txt"))));
    QVERIFY(QFileInfo::exists(QDir(bobData).filePath(QStringLiteral("notes.txt"))));

    // Atomic rollback to 1.3.0
    const QVariantMap rb = registry.rollbackAppVersion(appId, QStringLiteral("1.3.0"));
    QVERIFY2(rb.value(QStringLiteral("ok")).toBool(), qPrintable(rb.value(QStringLiteral("message")).toString()));
    QCOMPARE(registry.appById(appId).value(QStringLiteral("version")).toString(), QStringLiteral("1.3.0"));

    // Default uninstall preserves per-account app-data
    QVERIFY(registry.uninstallApp(appId, false, false).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.appById(appId).isEmpty());
    QVERIFY(QFileInfo::exists(QDir(aliceData).filePath(QStringLiteral("notes.txt"))));
    QVERIFY(QFileInfo::exists(QDir(bobData).filePath(QStringLiteral("notes.txt"))));

    // Reinstall and uninstall with purgeData=true clears current account's app-data while keeping other accounts isolated
    QVERIFY(registry.installPackage(p4.path()).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.uninstallApp(appId, false, true).value(QStringLiteral("ok")).toBool());
    QVERIFY(!QFileInfo::exists(QDir(bobData).filePath(QStringLiteral("notes.txt"))));
    QVERIFY(QFileInfo::exists(QDir(aliceData).filePath(QStringLiteral("notes.txt"))));

    // 2. Windows-only custom sub-app install directory gating
#ifndef Q_OS_WIN
    QCOMPARE(registry.supportsCustomInstallDir(), false);
    const QVariantMap rejected = registry.setCustomAppsRootPath(QDir(testDataRoot).filePath(QStringLiteral("custom-blocked")));
    QCOMPARE(rejected.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(rejected.value(QStringLiteral("errorCode")).toString(), QStringLiteral("PLATFORM_UNSUPPORTED"));
#endif

    // Enable Windows custom storage test hook to exercise full multi-root install/scan/uninstall flow
    qputenv("MIPO_TEST_CUSTOM_STORAGE_DIRS", "1");
    QCOMPARE(registry.supportsCustomInstallDir(), true);

    QTemporaryDir customDefaultRoot;
    QTemporaryDir customPerAppRoot;
    QVERIFY(customDefaultRoot.isValid() && customPerAppRoot.isValid());

    const QVariantMap setRes = registry.setCustomAppsRootPath(customDefaultRoot.path());
    QVERIFY2(setRes.value(QStringLiteral("ok")).toBool(), qPrintable(setRes.value(QStringLiteral("message")).toString()));
    QCOMPARE(QFileInfo(registry.appsRootPath()).canonicalFilePath(), QFileInfo(customDefaultRoot.path()).canonicalFilePath());

    // Install into custom default root
    const QVariantMap instDefault = registry.installPackage(p4.path());
    QVERIFY2(instDefault.value(QStringLiteral("ok")).toBool(), qPrintable(instDefault.value(QStringLiteral("message")).toString()));
    QVERIFY(instDefault.value(QStringLiteral("app")).toMap().value(QStringLiteral("installedPath")).toString()
                .startsWith(QFileInfo(customDefaultRoot.path()).canonicalFilePath()));

    // Install another app into a per-app custom directory
    const QString appId2 = QStringLiteral("com.example.perappdir");
    QTemporaryDir pkg2;
    QVERIFY(pkg2.isValid());
    QVERIFY(writeFile(QDir(pkg2.path()).filePath(QStringLiteral("manifest.json")),
                      R"({"spec_version":"3.0","schema_version":3,"app_id":"com.example.perappdir","id":"com.example.perappdir","name":"PerAppDir","version":"1.0.0","type":"qml","runtime":{"standalone":true,"requires_mipo":false},"entry":"main.qml","permissions":["files"]})"));
    QVERIFY(writeFile(QDir(pkg2.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));

    const QVariantMap instPerApp = registry.installPackage(pkg2.path(), customPerAppRoot.path());
    QVERIFY2(instPerApp.value(QStringLiteral("ok")).toBool(), qPrintable(instPerApp.value(QStringLiteral("message")).toString()));
    QVERIFY(instPerApp.value(QStringLiteral("app")).toMap().value(QStringLiteral("installedPath")).toString()
                .startsWith(QFileInfo(customPerAppRoot.path()).canonicalFilePath()));

    // Both roots are discovered cleanly
    QVERIFY(!registry.appById(appId).isEmpty());
    QVERIFY(!registry.appById(appId2).isEmpty());
    QVERIFY(registry.uninstallApp(appId, false, true).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.uninstallApp(appId2, false, true).value(QStringLiteral("ok")).toBool());

    // Reset default root back to built-in default
    const QVariantMap resetRes = registry.setCustomAppsRootPath(QString());
    QVERIFY(resetRes.value(QStringLiteral("ok")).toBool());
    QCOMPARE(QFileInfo(registry.appsRootPath()).canonicalFilePath(), QFileInfo(registry.defaultAppsRootPath()).canonicalFilePath());
    qunsetenv("MIPO_TEST_CUSTOM_STORAGE_DIRS");
}

void AppRegistryTest::mapsV4SidecarLifecycleEventsThemeAndActionRouting()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official gcompute sidecar is excluded in opensource-core builds.");
#endif
    QTemporaryDir pkg;
    QVERIFY(pkg.isValid());
    const QString appId = QStringLiteral("com.example.v4sidecar");

    const bool hasPython = !QStandardPaths::findExecutable(QStringLiteral("python3")).isEmpty()
                           || !QStandardPaths::findExecutable(QStringLiteral("python")).isEmpty();

    // Write a tiny portable JSON-RPC stdio sidecar (Python when available, POSIX /bin/sh fallback in minimal Unix containers)
    const QByteArray sidecarPy = R"PY(
import json, sys

for raw in sys.stdin:
    raw = raw.strip()
    if not raw:
        continue
    req = json.loads(raw)
    rid = req.get("id")
    method = req.get("method", "")
    params = req.get("params") or {}
    if method == "ping":
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": {"pong": params.get("value", "ok")}}) + "\n")
        sys.stdout.flush()
    elif method == "emit_event":
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "method": "progress", "params": {"pct": 75}}) + "\n")
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": {"emitted": True}}) + "\n")
        sys.stdout.flush()
    elif method == "emit_reentrant_stop":
        sys.stdout.write(
            json.dumps({"jsonrpc": "2.0", "method": "trigger_stop", "params": {}}) + "\n"
            + json.dumps({"jsonrpc": "2.0", "method": "after_stop", "params": {}}) + "\n"
            + json.dumps({"jsonrpc": "2.0", "id": rid, "result": {"ok": True}}) + "\n"
        )
        sys.stdout.flush()
    elif method == "sidecar.shutdown":
        sys.stdout.write(
            json.dumps({"jsonrpc": "2.0", "method": "stateChanged", "params": {"running": False}}) + "\n"
            + json.dumps({"jsonrpc": "2.0", "method": "logChanged", "params": {"consoleLog": "bye"}}) + "\n"
        )
        sys.stdout.flush()
        break
    elif method == "app.invoke":
        action = params.get("action", "")
        args = params.get("arguments") or {}
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": {"ok": True, "via": "sidecar", "action": action, "echo": args.get("text", "")}}) + "\n")
        sys.stdout.flush()
    else:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": method, "data": {"errorCode": "UNKNOWN_METHOD"}}}) + "\n")
        sys.stdout.flush()
)PY";

    const QByteArray sidecarSh = R"SH(#!/bin/sh
while IFS= read -r line; do
  [ -z "$line" ] && continue
  rid=$(printf '%s\n' "$line" | sed -n 's/.*"id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
  if [ -n "$rid" ]; then
    idjson="\"$rid\""
  else
    nrid=$(printf '%s\n' "$line" | sed -n 's/.*"id"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p')
    idjson="${nrid:-null}"
  fi
  case "$line" in
    *'"method":"ping"'*|*'"method": "ping"'*)
      val=$(printf '%s\n' "$line" | sed -n 's/.*"value"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
      [ -z "$val" ] && val="ok"
      printf '{"jsonrpc":"2.0","id":%s,"result":{"pong":"%s"}}\n' "$idjson" "$val"
      ;;
    *'"method":"emit_event"'*|*'"method": "emit_event"'*)
      printf '{"jsonrpc":"2.0","method":"progress","params":{"pct":75}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"emitted":true}}\n' "$idjson"
      ;;
    *'"method":"emit_reentrant_stop"'*|*'"method": "emit_reentrant_stop"'*)
      printf '{"jsonrpc":"2.0","method":"trigger_stop","params":{}}\n{"jsonrpc":"2.0","method":"after_stop","params":{}}\n{"jsonrpc":"2.0","id":%s,"result":{"ok":true}}\n' "$idjson"
      ;;
    *'"method":"sidecar.shutdown"'*|*'"method": "sidecar.shutdown"'*)
      printf '{"jsonrpc":"2.0","method":"stateChanged","params":{"running":false}}\n{"jsonrpc":"2.0","method":"logChanged","params":{"consoleLog":"bye"}}\n'
      break
      ;;
    *'"method":"app.invoke"'*|*'"method": "app.invoke"'*)
      act=$(printf '%s\n' "$line" | sed -n 's/.*"action"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
      txt=$(printf '%s\n' "$line" | sed -n 's/.*"text"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
      printf '{"jsonrpc":"2.0","id":%s,"result":{"ok":true,"via":"sidecar","action":"%s","echo":"%s"}}\n' "$idjson" "$act" "$txt"
      ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32601,"message":"unknown","data":{"errorCode":"UNKNOWN_METHOD"}}}\n' "$idjson"
      ;;
  esac
done
)SH";

    const QString sidecarEntry = hasPython ? QStringLiteral("sidecar/worker.py") : QStringLiteral("sidecar/worker.sh");
    const QString sidecarArgsJson = hasPython ? QStringLiteral("[\"-u\"]") : QStringLiteral("[]");
    const QByteArray manifest = QString::fromUtf8(R"JSON({
        "spec_version": "4.0",
        "schema_version": 4,
        "app_id": "com.example.v4sidecar",
        "id": "com.example.v4sidecar",
        "name": { "zh-CN": "V4 侧车示例", "en-US": "V4 Sidecar Demo" },
        "version": "4.0.0",
        "type": "qml",
        "entry": "main.qml",
        "runtime": { "standalone": true, "requires_mipo": false, "multi_window": true },
        "i18n": { "dir": "i18n", "default_locale": "zh-CN" },
        "theme": { "primary": "#0EA5E9", "dark_primary": "#38BDF8" },
        "sidecar": {
            "protocol": "jsonrpc-stdio-v1",
            "entry": "%1",
            "args": %2,
            "restart_policy": "on-failure"
        },
        "mcp": {
            "protocol": "jsonrpc-stdio-v1",
            "actions": [
                {
                    "id": "echo_text",
                    "title": "Echo",
                    "access": "read",
                    "input_schema": {
                        "type": "object",
                        "properties": { "text": { "type": "string" } }
                    }
                }
            ]
        },
        "permissions": ["files.app_data", "process.spawn", "mcp.register_tools"]
    })JSON").arg(sidecarEntry, sidecarArgsJson).toUtf8();

    QVERIFY(writeFile(QDir(pkg.path()).filePath(QStringLiteral("manifest.json")), manifest));
    QVERIFY(writeFile(QDir(pkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(writeFile(QDir(pkg.path()).filePath(sidecarEntry), hasPython ? sidecarPy : sidecarSh));

    AppRegistry registry;
    const QVariantMap inst = registry.installPackage(pkg.path());
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(),
             qPrintable(inst.value(QStringLiteral("errorCode")).toString() + QStringLiteral(": ") + inst.value(QStringLiteral("message")).toString()));

    // 1. MAPS v4 manifest fields parsed cleanly
    const QVariantMap app = registry.appById(appId);
    QCOMPARE(app.value(QStringLiteral("specVersion")).toInt(), 4);
    QCOMPARE(app.value(QStringLiteral("multiWindow")).toBool(), true);
    QCOMPARE(app.value(QStringLiteral("theme")).toMap().value(QStringLiteral("primary")).toString(),
             QStringLiteral("#0EA5E9"));
    QCOMPARE(app.value(QStringLiteral("i18n")).toMap().value(QStringLiteral("dir")).toString(),
             QStringLiteral("i18n"));
    const QVariantMap colors = registry.appBrandColors(appId);
    QCOMPARE(colors.value(QStringLiteral("primary")).toString(), QStringLiteral("#0EA5E9"));
    QCOMPARE(colors.value(QStringLiteral("darkPrimary")).toString(), QStringLiteral("#38BDF8"));

    // 2. SidecarManager sync call, push events, and invokeAppAction routing
    auto *sidecar = qobject_cast<SidecarManager *>(registry.sidecarManager());
    QVERIFY(sidecar != nullptr);
    QVERIFY(sidecar->hasSidecar(appId));

    // Third-party native sidecar must be blocked until user approves its SHA-256 binary digest
    const QVariantMap blockedBeforeApproval = sidecar->call(appId, QStringLiteral("ping"), {{QStringLiteral("value"), QStringLiteral("blocked")}}, 2000);
    QVERIFY(!blockedBeforeApproval.value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.approveSidecarBinary(appId).value(QStringLiteral("approved")).toBool());

    const QVariantMap pingRes = sidecar->call(appId, QStringLiteral("ping"), {{QStringLiteral("value"), QStringLiteral("v4-ok")}}, 5000);
    QVERIFY2(pingRes.value(QStringLiteral("ok")).toBool(),
             qPrintable(pingRes.value(QStringLiteral("message")).toString()));
    QCOMPARE(pingRes.value(QStringLiteral("result")).toMap().value(QStringLiteral("pong")).toString(),
             QStringLiteral("v4-ok"));
    QVERIFY(sidecar->isRunning(appId));
    QVERIFY(registry.isAppRunning(appId));

    // Push event delivery
    QString lastEvent;
    int lastPct = -1;
    QObject::connect(sidecar, &SidecarManager::eventReceived, this,
                     [&](const QString &evAppId, const QString &evName, const QVariantMap &payload) {
        if (evAppId == appId) {
            lastEvent = evName;
            lastPct = payload.value(QStringLiteral("pct")).toInt();
        }
    });
    const QVariantMap evRes = sidecar->call(appId, QStringLiteral("emit_event"), {}, 5000);
    QVERIFY(evRes.value(QStringLiteral("ok")).toBool());
    QCOMPARE(lastEvent, QStringLiteral("progress"));
    QCOMPARE(lastPct, 75);

    // invokeAppAction routes automatically to sidecar `app.invoke`
    const QVariantMap actionRes = registry.invokeAppAction(appId, QStringLiteral("echo_text"),
                                                           {{QStringLiteral("text"), QStringLiteral("from-mcp")}});
    QVERIFY2(actionRes.value(QStringLiteral("ok")).toBool(),
             qPrintable(actionRes.value(QStringLiteral("message")).toString()));
    const QVariantMap sidecarResult = actionRes.value(QStringLiteral("result")).toMap();
    QCOMPARE(sidecarResult.value(QStringLiteral("via")).toString(), QStringLiteral("sidecar"));
    QCOMPARE(sidecarResult.value(QStringLiteral("echo")).toString(), QStringLiteral("from-mcp"));

    // Live QML action handler takes precedence when registered
    registry.registerQmlActionApp(appId);
    QObject::connect(&registry, &AppRegistry::qmlAppActionRequested, this,
                     [&](const QString &reqId, const QString &reqAppId, const QString &action, const QVariantMap &) {
        if (reqAppId == appId) {
            registry.replyQmlAppAction(reqId, true, QVariantMap{
                {QStringLiteral("via"), QStringLiteral("qml")},
                {QStringLiteral("action"), action}
            });
        }
    });
    const QVariantMap qmlRes = registry.invokeAppAction(appId, QStringLiteral("echo_text"), {});
    QVERIFY(qmlRes.value(QStringLiteral("ok")).toBool());
    QCOMPARE(qmlRes.value(QStringLiteral("result")).toMap().value(QStringLiteral("via")).toString(), QStringLiteral("qml"));
    registry.unregisterQmlActionApp(appId);

    // Regression: re-entrant stopApp() inside eventReceived while handleStdout()
    // has multiple buffered frames must never invalidate QHash iterators or crash.
    bool sawTriggerStop = false;
    QObject::connect(sidecar, &SidecarManager::eventReceived, this,
                     [&](const QString &evAppId, const QString &evName, const QVariantMap &) {
        if (evAppId == appId && evName == QLatin1String("trigger_stop")) {
            sawTriggerStop = true;
            registry.stopApp(appId);
        }
    });
    const QVariantMap reentrantRes = sidecar->call(appId, QStringLiteral("emit_reentrant_stop"), {}, 5000);
    QVERIFY(sawTriggerStop);
    QVERIFY(!sidecar->isRunning(appId));
    Q_UNUSED(reentrantRes);

    // Regression: stopApp() while sidecar emits shutdown events must cleanly
    // disconnect before waitForFinished() and leave the process stopped.
    const QVariantMap restartRes = sidecar->call(appId, QStringLiteral("ping"), {{QStringLiteral("value"), QStringLiteral("again")}}, 5000);
    QVERIFY(restartRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(sidecar->isRunning(appId));
    const QVariantMap stopRes = registry.stopApp(appId);
    QVERIFY(stopRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(!sidecar->isRunning(appId));

    // Paid entitlement check blocks unauthorized sidecar start
    registry.setEntitlementContext({{appId, QStringLiteral("buyout")}}, {}, false, false);
    registry.setAccountContext(QString(), QString(), false);
    const QVariantMap blocked = sidecar->call(appId, QStringLiteral("ping"), {}, 3000);
    QCOMPARE(blocked.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(blocked.value(QStringLiteral("errorCode")).toString(), QStringLiteral("SUBAPP_ACCOUNT_REQUIRED"));

    // Cleanup
    registry.setEntitlementContext({}, {}, false, false);
    QVERIFY(registry.uninstallApp(appId, true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::syncUpgradesStalePreV4MarketplaceOfficialAppsToBundledSidecar()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official gcompute sidecar upgrade is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry seedRegistry;
    const QString appsRoot = seedRegistry.appsRootPath();

    // 1. Seed a stale pre-v4 marketplace-remote install of mipo.gcompute (v2.1.7, spec 3.0, no sidecar)
    const QString gcomputeVerDir = QDir(appsRoot).filePath(QStringLiteral("mipo.gcompute/2.1.7"));
    QVERIFY(writeFile(
        QDir(appsRoot).filePath(QStringLiteral("mipo.gcompute/current.json")),
        R"({"schema":1,"activeVersion":"2.1.7","previousVersion":"","versions":["2.1.7"]})"));
    QVERIFY(writeFile(
        QDir(gcomputeVerDir).filePath(QStringLiteral("manifest.json")),
        R"({"spec_version":"3.0","schema_version":3,"id":"mipo.gcompute","name":"谷歌算力工坊","version":"2.1.7","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(
        QDir(gcomputeVerDir).filePath(QStringLiteral("main.qml")),
        "import QtQuick 6.8\nItem { property var colab: appRegistry.colabCompute }\n"));
    QVERIFY(writeFile(
        QDir(gcomputeVerDir).filePath(QStringLiteral(".mipo-marketplace.json")),
        R"({"appId":"mipo.gcompute","version":"2.1.7","sha256":"73f8df82a6ede3e01b8152614024e1df57ea9f7b1bf67437aabbb1afebc789e9","source":"marketplace-remote","official":true,"thirdParty":false})"));

    // 2. Seed a strictly newer v4-compatible marketplace-remote install of mipo.devproxy (v9.9.0, spec 4.0 + sidecar)
    const QString devproxyVerDir = QDir(appsRoot).filePath(QStringLiteral("mipo.devproxy/9.9.0"));
    QVERIFY(writeFile(
        QDir(appsRoot).filePath(QStringLiteral("mipo.devproxy/current.json")),
        R"({"schema":1,"activeVersion":"9.9.0","previousVersion":"","versions":["9.9.0"]})"));
    QVERIFY(writeFile(
        QDir(devproxyVerDir).filePath(QStringLiteral("manifest.json")),
        R"({"spec_version":"4.0","schema_version":4,"id":"mipo.devproxy","name":"开发代理启动器","version":"9.9.0","runtime":"qml","entry":"main.qml","official":true,"sidecar":{"protocol":"jsonrpc-stdio-v1","platforms":{"macos-arm64":{"entry":"bin/macos-arm64/mipo-sidecar-devproxy"},"macos-x64":{"entry":"bin/macos-x64/mipo-sidecar-devproxy"},"windows-x64":{"entry":"bin/windows-x64/mipo-sidecar-devproxy.exe"},"linux-x64":{"entry":"bin/linux-x64/mipo-sidecar-devproxy"}}}})"));
    QVERIFY(writeFile(
        QDir(devproxyVerDir).filePath(QStringLiteral("main.qml")),
        "import QtQuick 6.8\nItem { property string futureVer: \"9.9.0\" }\n"));
    QVERIFY(writeFile(
        QDir(devproxyVerDir).filePath(QStringLiteral(".mipo-marketplace.json")),
        R"({"appId":"mipo.devproxy","version":"9.9.0","source":"marketplace-remote","official":true,"thirdParty":false})"));

    // Run startup reconciliation (constructor skips it when QStandardPaths::isTestModeEnabled() is true)
    AppRegistry syncedRegistry;
    syncedRegistry.reconcileOfficialApps();

    const QVariantMap upgradedGcompute = syncedRegistry.appById(QStringLiteral("mipo.gcompute"));
    QVERIFY(!upgradedGcompute.isEmpty());
    QCOMPARE(upgradedGcompute.value(QStringLiteral("specVersion")).toInt(), 4);
    QCOMPARE(upgradedGcompute.value(QStringLiteral("packageSource")).toString(), QStringLiteral("official-bundled"));
    const QString upgradedDir = upgradedGcompute.value(QStringLiteral("installedPath")).toString();
    QVERIFY2(QFileInfo::exists(QDir(upgradedDir).filePath(QStringLiteral("GComputeSidecarBridge.qml"))),
             qPrintable(upgradedDir));

    // Strictly newer v4-compatible remote install without sidecar mismatch is kept (not downgraded)
    const QVariantMap keptDevproxy = syncedRegistry.appById(QStringLiteral("mipo.devproxy"));
    QVERIFY(!keptDevproxy.isEmpty());
    QCOMPARE(keptDevproxy.value(QStringLiteral("version")).toString(), QStringLiteral("9.9.0"));
    QCOMPARE(keptDevproxy.value(QStringLiteral("packageSource")).toString(), QStringLiteral("marketplace-remote"));

    // Cleanup
    QVERIFY(syncedRegistry.uninstallApp(QStringLiteral("mipo.gcompute"), true, true).value(QStringLiteral("ok")).toBool());
    QVERIFY(syncedRegistry.uninstallApp(QStringLiteral("mipo.devproxy"), true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::mapsV4McpToolsExposeAppsInvokeAndBrowserFallbackWorks()
{
    AppRegistry registry;

    // 1. MAPS v4 sub-app declaring `mcp.protocol = "jsonrpc-stdio-v1"` MUST surface `apps.invoke`
    QTemporaryDir v4Pkg;
    QVERIFY(v4Pkg.isValid());
    QVERIFY(writeFile(
        QDir(v4Pkg.path()).filePath(QStringLiteral("manifest.json")),
        R"({
            "spec_version": "4.0",
            "schema_version": 4,
            "id": "com.example.v4mcp",
            "name": "V4 MCP App",
            "version": "1.0.0",
            "type": "qml",
            "entry": "main.qml",
            "mcp": {
                "protocol": "jsonrpc-stdio-v1",
                "actions": [
                    { "id": "demo.ping", "title": "Ping", "description": "Ping test", "access": "read" }
                ]
            }
        })"));
    QVERIFY(writeFile(QDir(v4Pkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(registry.installPackage(v4Pkg.path()).value(QStringLiteral("ok")).toBool());

    const QVariantList tools = registry.mcpTools();
    QVERIFY2(tools.size() == 2, "MAPS v4 jsonrpc-stdio-v1 sub-app must expose apps.invoke + apps.capabilities");
    QCOMPARE(tools.first().toMap().value(QStringLiteral("name")).toString(), QStringLiteral("apps.invoke"));
    const QStringList appEnum = tools.first().toMap()
        .value(QStringLiteral("inputSchema")).toMap()
        .value(QStringLiteral("properties")).toMap()
        .value(QStringLiteral("app_id")).toMap()
        .value(QStringLiteral("enum")).toStringList();
    QVERIFY(appEnum.contains(QStringLiteral("com.example.v4mcp")));
    bool foundDemoPing = false;
    for (const QVariant &cv : registry.listAppAiCapabilities()) {
        const QVariantMap c = cv.toMap();
        if (c.value(QStringLiteral("id")).toString() == QStringLiteral("com.example.v4mcp")) {
            for (const QVariant &av : c.value(QStringLiteral("actions")).toList()) {
                if (av.toMap().value(QStringLiteral("id")).toString() == QStringLiteral("demo.ping")) {
                    foundDemoPing = true;
                }
            }
        }
    }
    QVERIFY(foundDemoPing);

    // 2. `mipo.chromium` installed WITHOUT an explicit automation block must NOT return ACTION_NOT_DECLARED on browser.list_tabs
    QTemporaryDir browserPkg;
    QVERIFY(browserPkg.isValid());
    QVERIFY(writeFile(
        QDir(browserPkg.path()).filePath(QStringLiteral("manifest.json")),
        R"({
            "spec_version": "4.0",
            "schema_version": 4,
            "id": "mipo.chromium",
            "name": "MIPO Browser",
            "version": "2.1.4",
            "type": "qml",
            "entry": "main.qml",
            "official": true
        })"));
    QVERIFY(writeFile(QDir(browserPkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(registry.installPackage(browserPkg.path()).value(QStringLiteral("ok")).toBool());

    QVERIFY(!registry.browserMcpTools().isEmpty());
    // Without a live QML handler registered yet, it should reach offline check (NOT ACTION_NOT_DECLARED)
    const QVariantMap beforeQml = registry.invokeAppAction(QStringLiteral("mipo.chromium"), QStringLiteral("browser.list_tabs"), {});
    QVERIFY(beforeQml.value(QStringLiteral("errorCode")).toString() != QStringLiteral("ACTION_NOT_DECLARED"));

    // With QML handler registered, browser.list_tabs executes cleanly
    registry.registerQmlActionApp(QStringLiteral("mipo.chromium"));
    QObject::connect(&registry, &AppRegistry::qmlAppActionRequested, this,
                     [&](const QString &reqId, const QString &reqAppId, const QString &action, const QVariantMap &) {
        if (reqAppId == QStringLiteral("mipo.chromium")) {
            registry.replyQmlAppAction(reqId, true, QVariantMap{
                {QStringLiteral("action"), action},
                {QStringLiteral("tabs"), QVariantList{}}
            });
        }
    });
    const QVariantMap okRes = registry.invokeAppAction(QStringLiteral("mipo.chromium"), QStringLiteral("browser.list_tabs"), {});
    QVERIFY2(okRes.value(QStringLiteral("ok")).toBool(), qPrintable(okRes.value(QStringLiteral("message")).toString()));
    QCOMPARE(okRes.value(QStringLiteral("result")).toMap().value(QStringLiteral("action")).toString(), QStringLiteral("browser.list_tabs"));
    registry.unregisterQmlActionApp(QStringLiteral("mipo.chromium"));

    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.chromium"), true, true).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.v4mcp"), true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::reconcileOfficialAppsInvalidatesInstalledAppsCacheImmediately()
{
    AppRegistry registry;
    // Prime the 2-second m_installedAppsCache
    QSignalSpy appsSpy(&registry, &AppRegistry::appsChanged);
    QVERIFY(appsSpy.isValid());
    (void)registry.listInstalledApps();

    const QString appId = QStringLiteral("com.example.external-install");
    const QString containerDir = QDir(registry.appsRootPath()).filePath(appId);
    const QString verDir = QDir(containerDir).filePath(QStringLiteral("1.0.0"));
    QVERIFY(QDir().mkpath(verDir));
    QVERIFY(writeManifest(verDir, QStringLiteral("main.qml"), {}, appId));
    QVERIFY(writeFile(QDir(verDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(writeFile(
        QDir(containerDir).filePath(QStringLiteral("current.json")),
        R"({"schema":1,"activeVersion":"1.0.0","previousVersion":null,"versions":["1.0.0"]})"));

    appsSpy.clear();
    registry.reconcileOfficialApps();
    QVERIFY2(appsSpy.count() >= 1, "reconcileOfficialApps must emit appsChanged to refresh UI models");
    const QVariantMap fetched = registry.appById(appId);
    QCOMPARE(fetched.value(QStringLiteral("id")).toString(), appId);

    QVERIFY(registry.uninstallApp(appId, true, true).value(QStringLiteral("ok")).toBool());
}
