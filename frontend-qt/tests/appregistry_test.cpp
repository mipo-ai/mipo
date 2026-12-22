#include "appregistry_test.h"
#include "sidecarmanager.h"

#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QHostAddress>
#include <QImage>
#include <QJsonDocument>
#include <QJsonArray>
#include <QJsonObject>
#include <QNetworkProxy>
#include <QSet>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QSettings>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTemporaryDir>
#include <QTest>
#include <QUuid>


void AppRegistryTest::initTestCase()
{
    qunsetenv("MIPO_DATA_ROOT");
    qunsetenv("MIPO_MEMORY_HOME");
    QStandardPaths::setTestModeEnabled(true);
    QCoreApplication::setOrganizationName(QStringLiteral("MIPO"));
    QCoreApplication::setApplicationName(QStringLiteral("MIPO-AppRegistry-Test-") +
                                          QUuid::createUuid().toString(QUuid::WithoutBraces));
    testDataRoot = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    officialAppsSourceDir = QDir(QFileInfo(QString::fromUtf8(__FILE__)).absoluteDir().filePath(QStringLiteral("../apps"))).canonicalPath();
    QVERIFY2(!officialAppsSourceDir.isEmpty() && QDir(officialAppsSourceDir).exists(), qPrintable(officialAppsSourceDir));
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
}

void AppRegistryTest::cleanupTestCase()
{
    qunsetenv("MIPO_OFFICIAL_APPS_DIR");
    qunsetenv("MIPO_TEST_CUSTOM_STORAGE_DIRS");
    QDir(testDataRoot).removeRecursively();
}

void AppRegistryTest::installsListsAndUninstallsLocalPackage()
{
    QTemporaryDir package;
    QVERIFY(package.isValid());
    QVERIFY(writeManifest(package.path(), QStringLiteral("bin/local-app")));
    QVERIFY(writeFile(QDir(package.path()).filePath(QStringLiteral("bin/local-app")), "local"));

    AppRegistry registry;
    QCOMPARE(registry.defaultAppId(), QStringLiteral("mipo.memory"));
    const QVariantMap installed = registry.installPackage(package.path());
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(), qPrintable(installed.value(QStringLiteral("message")).toString()));
    QCOMPARE(registry.listInstalledApps().size(), 1);
    QCOMPARE(registry.listInstalledApps().first().toMap().value(QStringLiteral("id")).toString(), QStringLiteral("com.example.local-app"));
    QVERIFY(registry.mcpTools().isEmpty());
    QCOMPARE(registry.installPackage(package.path()).value(QStringLiteral("errorCode")).toString(), QStringLiteral("ALREADY_INSTALLED"));

    QVERIFY(registry.setDefaultAppId(QStringLiteral("com.example.local-app")).value(QStringLiteral("ok")).toBool());
    QCOMPARE(registry.defaultAppId(), QStringLiteral("com.example.local-app"));
    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.local-app")).value(QStringLiteral("ok")).toBool());
    QCOMPARE(registry.defaultAppId(), QStringLiteral("mipo.memory"));
    QVERIFY(registry.listInstalledApps().isEmpty());
}

void AppRegistryTest::rejectsEntryOutsidePackage()
{
    QTemporaryDir package;
    QVERIFY(package.isValid());
    QVERIFY(writeManifest(package.path(), QStringLiteral("../outside")));

    AppRegistry registry;
    const QVariantMap result = registry.installPackage(package.path());
    QVERIFY(!result.value(QStringLiteral("ok")).toBool());
    QCOMPARE(result.value(QStringLiteral("errorCode")).toString(), QStringLiteral("INVALID_PACKAGE"));
    QVERIFY(registry.listInstalledApps().isEmpty());
}

void AppRegistryTest::browserSubappUsesHostOwnedPipe()
{
#ifdef Q_OS_WIN
    QSKIP("The fixture executable uses a Unix interpreter");
#else
    QTemporaryDir package;
    QVERIFY(package.isValid());
    const QJsonObject schema{{QStringLiteral("type"), QStringLiteral("object")},
                             {QStringLiteral("properties"), QJsonObject{}},
                             {QStringLiteral("additionalProperties"), false}};
    const QJsonObject automation{
        {QStringLiteral("protocol"), QStringLiteral("mipo-app-control-v1")},
        {QStringLiteral("actions"), QJsonArray{QJsonObject{
            {QStringLiteral("id"), QStringLiteral("browser.list_tabs")},
            {QStringLiteral("title"), QStringLiteral("List")},
            {QStringLiteral("description"), QStringLiteral("List tabs")},
            {QStringLiteral("access"), QStringLiteral("read")},
            {QStringLiteral("input_schema"), schema}}, QJsonObject{
            {QStringLiteral("id"), QStringLiteral("browser.click")},
            {QStringLiteral("title"), QStringLiteral("Click")},
            {QStringLiteral("description"), QStringLiteral("Click page")},
            {QStringLiteral("access"), QStringLiteral("write")},
            {QStringLiteral("input_schema"), schema}}}}};
    const QString id = QStringLiteral("mipo.chromium");
    QVERIFY(writeManifest(package.path(), QStringLiteral("browser"), automation, id));
    const QString executable = QDir(package.path()).filePath(QStringLiteral("browser"));
    QVERIFY(writeFile(executable, QByteArrayLiteral(
        "#!/bin/sh\nwhile IFS= read -r line; do\n"
        " id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n"
        " printf '{\"id\":\"%s\",\"ok\":true,\"result\":{\"source\":\"pipe\"}}\\n' \"$id\"\n"
        "done\n")));
    QVERIFY(QFile::setPermissions(executable, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
    AppRegistry registry;
    QVERIFY(registry.installPackage(package.path()).value(QStringLiteral("ok")).toBool());
    const QVariantList pipeTools = registry.mcpTools();
    QCOMPARE(pipeTools.size(), 2);
    const QStringList pipeEnum = pipeTools.first().toMap()
        .value(QStringLiteral("inputSchema")).toMap()
        .value(QStringLiteral("properties")).toMap()
        .value(QStringLiteral("app_id")).toMap()
        .value(QStringLiteral("enum")).toStringList();
    QVERIFY(pipeEnum.contains(id));
    bool hasPipeListTabs = false, hasPipeClick = false;
    for (const QVariant &cv : registry.listAppAiCapabilities()) {
        const QVariantMap c = cv.toMap();
        if (c.value(QStringLiteral("id")).toString() == id) {
            for (const QVariant &av : c.value(QStringLiteral("actions")).toList()) {
                const QString aid = av.toMap().value(QStringLiteral("id")).toString();
                if (aid == QStringLiteral("browser.list_tabs")) hasPipeListTabs = true;
                if (aid == QStringLiteral("browser.click")) hasPipeClick = true;
            }
        }
    }
    QVERIFY(hasPipeListTabs && hasPipeClick);
    const QVariantMap offline = registry.invokeAppAction(id, QStringLiteral("browser.list_tabs"));
    QCOMPARE(offline.value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_CONTROL_OFFLINE"));
    const QVariantMap blockedBeforeApproval = registry.launchApp(id);
    QVERIFY(!blockedBeforeApproval.value(QStringLiteral("ok")).toBool());
    QCOMPARE(blockedBeforeApproval.value(QStringLiteral("errorCode")).toString(), QStringLiteral("SIDECAR_APPROVAL_REQUIRED"));
    QVERIFY(registry.approveSidecarBinary(id).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.launchApp(id).value(QStringLiteral("ok")).toBool());
    const QVariantMap result = registry.invokeAppAction(id, QStringLiteral("browser.list_tabs"));
    QVERIFY2(result.value(QStringLiteral("ok")).toBool(), qPrintable(result.value(QStringLiteral("message")).toString()));
    QCOMPARE(result.value(QStringLiteral("result")).toMap().value(QStringLiteral("source")).toString(), QStringLiteral("pipe"));
    QVERIFY(registry.setAppAiPermission(id, QStringLiteral("read_only")));
    QCOMPARE(registry.invokeAppAction(id, QStringLiteral("browser.click")).value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_AI_READ_ONLY"));
    QVERIFY(registry.setAppAiPermission(id, QStringLiteral("deny")));
    QCOMPARE(registry.invokeAppAction(id, QStringLiteral("browser.list_tabs")).value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_AI_DENIED"));
    QVERIFY(registry.setAppAiPermission(id, QStringLiteral("allow")));
    QVERIFY(registry.uninstallApp(id).value(QStringLiteral("ok")).toBool());
#endif
}

void AppRegistryTest::browserRealPackageUsesHostOwnedPipe()
{
    const QString source = qEnvironmentVariable("MIPO_BROWSER_PACKAGE_TEST_DIR");
    if (source.isEmpty()) QSKIP("Set MIPO_BROWSER_PACKAGE_TEST_DIR to exercise the real browser package");
    AppRegistry registry;
    const QString id = QStringLiteral("mipo.chromium");
    const QVariantMap installed = registry.installPackage(source);
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(), qPrintable(installed.value(QStringLiteral("message")).toString()));
    const QVariantMap launched = registry.launchApp(id);
    QVERIFY2(launched.value(QStringLiteral("ok")).toBool(), qPrintable(launched.value(QStringLiteral("message")).toString()));
    const QVariantMap reply = registry.invokeAppAction(id, QStringLiteral("browser.list_tabs"));
    QVERIFY2(reply.value(QStringLiteral("ok")).toBool(), qPrintable(reply.value(QStringLiteral("message")).toString()));
    QCOMPARE(reply.value(QStringLiteral("result")).toMap().value(QStringLiteral("tabs")).toList().size(), 1);
    const QVariantMap invalid = registry.invokeAppAction(id, QStringLiteral("browser.open_tab"), {{QStringLiteral("url"), QStringLiteral("file:///etc/passwd")}});
    QVERIFY(!invalid.value(QStringLiteral("ok")).toBool());
    const QString url = qEnvironmentVariable("MIPO_BROWSER_TEST_URL");
    if (!url.isEmpty()) {
        const QVariantMap opened = registry.invokeAppAction(id, QStringLiteral("browser.open_tab"), {{QStringLiteral("url"), url}});
        QVERIFY2(opened.value(QStringLiteral("ok")).toBool(), qPrintable(opened.value(QStringLiteral("message")).toString()));
        const QVariantMap page = registry.invokeAppAction(id, QStringLiteral("browser.read_page"));
        QVERIFY2(page.value(QStringLiteral("ok")).toBool(), qPrintable(page.value(QStringLiteral("message")).toString()));
        QVERIFY(page.value(QStringLiteral("result")).toMap().value(QStringLiteral("text")).toString().contains(QStringLiteral("MIPO browser fixture")));
        const QVariantMap snapshot = registry.invokeAppAction(id, QStringLiteral("browser.snapshot"));
        QVERIFY2(snapshot.value(QStringLiteral("ok")).toBool(), qPrintable(snapshot.value(QStringLiteral("message")).toString()));
        const QVariantList elements = snapshot.value(QStringLiteral("result")).toMap().value(QStringLiteral("elements")).toList();
        QVERIFY(!elements.isEmpty());
        const QVariantMap button = elements.first().toMap();
        QCOMPARE(button.value(QStringLiteral("tag")).toString(), QStringLiteral("button"));
        const QVariantMap clicked = registry.invokeAppAction(id, QStringLiteral("browser.click"), {{QStringLiteral("x"), button.value(QStringLiteral("x"))}, {QStringLiteral("y"), button.value(QStringLiteral("y"))}});
        QVERIFY2(clicked.value(QStringLiteral("ok")).toBool(), qPrintable(clicked.value(QStringLiteral("message")).toString()));
        QTest::qWait(200);
        const QVariantMap afterClick = registry.invokeAppAction(id, QStringLiteral("browser.read_page"));
        QVERIFY(afterClick.value(QStringLiteral("result")).toMap().value(QStringLiteral("text")).toString().contains(QStringLiteral("Clicked")));
        if (qEnvironmentVariableIsSet("MIPO_BROWSER_TEST_INPUT")) {
            QVERIFY(elements.size() >= 2);
            const QVariantMap input = elements.at(1).toMap();
            QCOMPARE(input.value(QStringLiteral("tag")).toString(), QStringLiteral("input"));
            QVERIFY(registry.invokeAppAction(id, QStringLiteral("browser.click"), {{QStringLiteral("x"), input.value(QStringLiteral("x"))}, {QStringLiteral("y"), input.value(QStringLiteral("y"))}}).value(QStringLiteral("ok")).toBool());
            const QVariantMap typed = registry.invokeAppAction(id, QStringLiteral("browser.type"), {{QStringLiteral("text"), QStringLiteral("中文 test")}});
            QVERIFY2(typed.value(QStringLiteral("ok")).toBool(), qPrintable(typed.value(QStringLiteral("message")).toString()));
            QTest::qWait(100);
            QVERIFY(registry.invokeAppAction(id, QStringLiteral("browser.read_page")).value(QStringLiteral("result")).toMap().value(QStringLiteral("text")).toString().contains(QStringLiteral("中文 test")));
        }
    }
    QVERIFY(registry.uninstallApp(id).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::installedAppsRemainVisibleToTheSignedInAccount()
{
    QTemporaryDir package;
    QVERIFY(package.isValid());
    QVERIFY(writeManifest(package.path(), QStringLiteral("bin/local-app")));
    QVERIFY(writeFile(QDir(package.path()).filePath(QStringLiteral("bin/local-app")), "local"));

    AppRegistry registry;
    QVERIFY(registry.installPackage(package.path()).value(QStringLiteral("ok")).toBool());
    registry.setAccessContext(QStringLiteral("reader"), false);
    const QVariantList installed = registry.listInstalledApps();
    QCOMPARE(installed.size(), 1);
    const QVariantMap app = installed.first().toMap();
    QCOMPARE(app.value(QStringLiteral("accessGranted")).toBool(), true);
    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.local-app"), true)
                .value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::recoversInterruptedMarketplaceUpdate()
{
    const QString appsRoot = QDir(testDataRoot).filePath(QStringLiteral("apps"));
    const QString appId = QStringLiteral("com.example.recovery");
    const QString backupName = QStringLiteral(".mipo-backup-") + appId + QLatin1Char('-') + QString(32, QLatin1Char('a'));
    const QString backupPath = QDir(appsRoot).filePath(backupName);
    QVERIFY(QDir().mkpath(backupPath));
    QVERIFY(writeManifest(backupPath, QStringLiteral("bin/local-app"), {}, appId));
    QVERIFY(writeFile(QDir(backupPath).filePath(QStringLiteral("bin/local-app")), "previous-version"));

    const QString staleStage = QDir(appsRoot).filePath(QStringLiteral(".mipo-stage-") + QString(32, QLatin1Char('b')));
    QVERIFY(QDir().mkpath(staleStage));
    QVERIFY(writeFile(QDir(staleStage).filePath(QStringLiteral("partial")), "partial"));

    AppRegistry registry;
    QCOMPARE(registry.listInstalledApps().size(), 1);
    QCOMPARE(registry.listInstalledApps().first().toMap().value(QStringLiteral("id")).toString(), appId);
    // MAPS v3 auto-migrates recovered legacy apps/ entries into applications/<appId>/<version>/
    QVERIFY(QFileInfo::exists(QDir(registry.appsRootPath()).filePath(appId)));
    QVERIFY(!QFileInfo::exists(backupPath));
    QVERIFY(!QFileInfo::exists(staleStage));

    QVERIFY(registry.uninstallApp(appId).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::rejectsInstalledAppDirectorySymlinks()
{
    QTemporaryDir externalApp;
    QVERIFY(externalApp.isValid());
    const QString appId = QStringLiteral("com.example.external-app");
    QVERIFY(writeManifest(externalApp.path(), QStringLiteral("bin/local-app"), {}, appId));
    QVERIFY(writeFile(QDir(externalApp.path()).filePath(QStringLiteral("bin/local-app")), "external"));

    const QString appsRoot = QDir(testDataRoot).filePath(QStringLiteral("apps"));
    QVERIFY(QDir().mkpath(appsRoot));
    const QString installedPath = QDir(appsRoot).filePath(appId);
    if (!QFile::link(externalApp.path(), installedPath))
        QSKIP("The current platform does not allow creating directory symlinks in this test environment");

    AppRegistry registry;
    QVERIFY(registry.listInstalledApps().isEmpty());
    QCOMPARE(registry.launchApp(appId).value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_NOT_FOUND"));
    QCOMPARE(registry.uninstallApp(appId).value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_NOT_FOUND"));
    QVERIFY(QFileInfo::exists(QDir(externalApp.path()).filePath(QStringLiteral("mipo-app.json"))));
    QFile::remove(installedPath);
}

void AppRegistryTest::validatesDeclaredActionArgumentsBeforeLocalDispatch()
{
    QTemporaryDir package;
    QVERIFY(package.isValid());
    const QJsonObject inputSchema{
        {QStringLiteral("type"), QStringLiteral("object")},
        {QStringLiteral("properties"), QJsonObject{
            {QStringLiteral("document_id"), QJsonObject{
                {QStringLiteral("type"), QStringLiteral("string")},
                {QStringLiteral("minLength"), 1},
                {QStringLiteral("maxLength"), 80}}},
            {QStringLiteral("open_after"), QJsonObject{
                {QStringLiteral("type"), QStringLiteral("boolean")}}}}},
        {QStringLiteral("required"), QJsonArray{QStringLiteral("document_id")}},
        {QStringLiteral("additionalProperties"), false}};
    const QJsonObject action{
        {QStringLiteral("id"), QStringLiteral("open_document")},
        {QStringLiteral("title"), QStringLiteral("Open document")},
        {QStringLiteral("input_schema"), inputSchema}};
    const QJsonObject automation{
        {QStringLiteral("protocol"), QStringLiteral("mipo-app-control-v1")},
        {QStringLiteral("actions"), QJsonArray{action}}};
    const QString appId = QStringLiteral("com.example.action-app");
    QVERIFY(writeManifest(package.path(), QStringLiteral("bin/local-app"), automation, appId));
    QVERIFY(writeFile(QDir(package.path()).filePath(QStringLiteral("bin/local-app")), "local"));

    AppRegistry registry;
    const QVariantMap installed = registry.installPackage(package.path());
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(), qPrintable(installed.value(QStringLiteral("message")).toString()));
    const QVariantList tools = registry.mcpTools();
    QCOMPARE(tools.size(), 2);
    const QVariantMap tool = tools.first().toMap();
    QCOMPARE(tool.value(QStringLiteral("name")).toString(), QStringLiteral("apps.invoke"));
    QCOMPARE(tools.at(1).toMap().value(QStringLiteral("name")).toString(), QStringLiteral("apps.capabilities"));
    QCOMPARE(tool.value(QStringLiteral("_meta")).toMap().value(QStringLiteral("mipo/scope")).toString(),
             QStringLiteral("apps"));
    QVERIFY(tool.value(QStringLiteral("inputSchema")).toMap()
                .value(QStringLiteral("properties")).toMap()
                .value(QStringLiteral("app_id")).toMap()
                .value(QStringLiteral("enum")).toList().contains(appId));
    QCOMPARE(registry.invokeAppAction(appId, QStringLiteral("open_document"),
                                       {{QStringLiteral("other"), true}})
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("INVALID_ACTION_ARGUMENTS"));
    QCOMPARE(registry.invokeAppAction(appId, QStringLiteral("open_document"),
                                       {{QStringLiteral("document_id"), 42}})
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("INVALID_ACTION_ARGUMENTS"));
    QCOMPARE(registry.invokeAppAction(appId, QStringLiteral("open_document"), {})
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("INVALID_ACTION_ARGUMENTS"));
    QCOMPARE(registry.invokeAppAction(appId, QStringLiteral("open_document"),
                                       {{QStringLiteral("document_id"), QStringLiteral("doc-1")},
                                        {QStringLiteral("open_after"), true}})
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("APP_CONTROL_OFFLINE"));
}

void AppRegistryTest::registersBuiltInQmlBrowserAndBrowserMcpTools()
{
    qputenv("MIPO_ENABLE_BUILTIN_BROWSER_IN_TESTS", "1");

    AppRegistry registry;
    const QVariantList apps = registry.listInstalledApps();
    QVariantMap browserApp;
    for (const QVariant &value : apps) {
        if (value.toMap().value(QStringLiteral("id")).toString() == QStringLiteral("mipo.browser"))
            browserApp = value.toMap();
    }
    QVERIFY(browserApp.isEmpty());
    QSettings().setValue(QStringLiteral("apps/defaultAppId"), QStringLiteral("mipo.browser"));
    QCOMPARE(registry.defaultAppId(), QStringLiteral("mipo.memory"));
    QCOMPARE(registry.setDefaultAppId(QStringLiteral("mipo.browser"))
                 .value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(registry.setDefaultAppId(QStringLiteral("mipo.memory"))
                 .value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(registry.defaultAppId(), QStringLiteral("mipo.memory"));
    QCOMPARE(registry.setDefaultAppId(QString())
                 .value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(registry.defaultAppId(), QStringLiteral("mipo.memory"));
    QCOMPARE(registry.uninstallApp(QStringLiteral("mipo.memory"))
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("BUILTIN_APP_PROTECTED"));
    QCOMPARE(registry.uninstallApp(QStringLiteral("mipo.browser"))
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("BUILTIN_APP_PROTECTED"));

    // Browser MCP tools MUST remain empty when mipo.chromium is not installed
    // so AI agents fall back directly to their native browser/web tools.
    QVERIFY(registry.browserMcpTools().isEmpty());

    QTemporaryDir browserPkg;
    QVERIFY(browserPkg.isValid());
    QVERIFY(writeManifest(browserPkg.path(), QStringLiteral("main.qml"), {},
                          QStringLiteral("mipo.chromium")));
    QVERIFY(writeFile(QDir(browserPkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(registry.installPackage(browserPkg.path()).value(QStringLiteral("ok")).toBool());

    const QVariantList bTools = registry.browserMcpTools();
    QCOMPARE(bTools.size(), 1);
    QCOMPARE(bTools.first().toMap().value(QStringLiteral("name")).toString(), QStringLiteral("browser.action"));
    const QStringList toolNames = bTools.first().toMap()
        .value(QStringLiteral("inputSchema")).toMap()
        .value(QStringLiteral("properties")).toMap()
        .value(QStringLiteral("action")).toMap()
        .value(QStringLiteral("enum")).toStringList();
    QVERIFY(toolNames.size() >= 20);
    QVERIFY(toolNames.contains(QStringLiteral("open_tab")));
    QVERIFY(toolNames.contains(QStringLiteral("get_page_snapshot")));
    QVERIFY(toolNames.contains(QStringLiteral("element_click")));
    QVERIFY(toolNames.contains(QStringLiteral("element_fill")));
    QVERIFY(toolNames.contains(QStringLiteral("capture_screenshot")));
    QVERIFY(toolNames.contains(QStringLiteral("read_console")));
    QVERIFY(toolNames.contains(QStringLiteral("read_network")));
    QVERIFY(toolNames.contains(QStringLiteral("execute_script")));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.chromium")).value(QStringLiteral("ok")).toBool());
    QVERIFY(registry.browserMcpTools().isEmpty());

    QTemporaryDir package;
    QVERIFY(package.isValid());
    QVERIFY(writeManifest(package.path(), QStringLiteral("main.qml"), {},
                          QStringLiteral("mipo.browser")));
    QVERIFY(writeFile(QDir(package.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QCOMPARE(registry.installPackage(package.path())
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("BUILTIN_APP_RESERVED"));

    QTemporaryDir memPackage;
    QVERIFY(memPackage.isValid());
    QVERIFY(writeManifest(memPackage.path(), QStringLiteral("main.qml"), {},
                          QStringLiteral("mipo.memory")));
    QVERIFY(writeFile(QDir(memPackage.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QCOMPARE(registry.installPackage(memPackage.path())
                 .value(QStringLiteral("errorCode")).toString(), QStringLiteral("BUILTIN_APP_RESERVED"));

    QSettings settings;
    settings.remove(QStringLiteral("apps/defaultAppId"));
    settings.sync();
    qunsetenv("MIPO_ENABLE_BUILTIN_BROWSER_IN_TESTS");
}

void AppRegistryTest::validatesAndInstallsSpecV2OfficialAndThirdPartyQmlApps()
{
    QTemporaryDir officialRoot;
    QVERIFY(officialRoot.isValid());
    const QString officialAppDir = QDir(officialRoot.path()).filePath(QStringLiteral("mipo.demo"));
    QVERIFY(QDir().mkpath(officialAppDir));
    const QByteArray officialManifest = R"({
        "schema_version": 2,
        "id": "mipo.demo",
        "name": {"zh-CN": "示例设计", "en-US": "Demo Design"},
        "description": {"zh-CN": "官方 QML 应用测试"},
        "version": "1.2.0",
        "author": "MIPO Official",
        "category": "design",
        "icon": "layers",
        "runtime": "qml",
        "entry": "main.qml",
        "permissions": ["files", "clipboard"],
        "official": true
    })";
    QVERIFY(writeFile(QDir(officialAppDir).filePath(QStringLiteral("mipo-app.json")), officialManifest));
    QVERIFY(writeFile(QDir(officialAppDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));

    qputenv("MIPO_OFFICIAL_APPS_DIR", QFile::encodeName(officialRoot.path()));
    AppRegistry registry;
    registry.setAccessContext(QStringLiteral("reader"), false);

    const QVariantList catalog = registry.listOfficialCatalogApps();
    QCOMPARE(catalog.size(), 1);
    const QVariantMap catalogEntry = catalog.first().toMap();
    QCOMPARE(catalogEntry.value(QStringLiteral("id")).toString(), QStringLiteral("mipo.demo"));
    QCOMPARE(catalogEntry.value(QStringLiteral("available")).toBool(), true);
    QCOMPARE(catalogEntry.value(QStringLiteral("runtime")).toString(), QStringLiteral("qml"));

    const QVariantMap installedOfficial = registry.installOfficialApp(QStringLiteral("mipo.demo"));
    QVERIFY2(installedOfficial.value(QStringLiteral("ok")).toBool(),
             qPrintable(installedOfficial.value(QStringLiteral("message")).toString()));
    const QVariantMap officialApp = installedOfficial.value(QStringLiteral("app")).toMap();
    QCOMPARE(officialApp.value(QStringLiteral("displayMode")).toString(), QStringLiteral("qml"));
    QCOMPARE(officialApp.value(QStringLiteral("packageSource")).toString(), QStringLiteral("official-bundled"));
    QVERIFY(!officialApp.value(QStringLiteral("entryUrl")).toString().isEmpty());

    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.demo")).value(QStringLiteral("ok")).toBool());

    QTemporaryDir badPkg;
    QVERIFY(badPkg.isValid());
    QVERIFY(writeFile(QDir(badPkg.path()).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"com.dev.bad","name":"Bad","version":"1.0","runtime":"qml","entry":"main.qml","permissions":["root"]})"));
    QVERIFY(writeFile(QDir(badPkg.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    const QVariantMap badValidation = registry.validatePackage(badPkg.path());
    QCOMPARE(badValidation.value(QStringLiteral("valid")).toBool(), false);
    QVERIFY(badValidation.value(QStringLiteral("errors")).toStringList().size() >= 2);
    QVERIFY(!registry.installThirdPartyPackage(badPkg.path()).value(QStringLiteral("ok")).toBool());

    QTemporaryDir goodThirdParty;
    QVERIFY(goodThirdParty.isValid());
    QVERIFY(writeFile(QDir(goodThirdParty.path()).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"com.dev.good","name":"Good Tool","version":"1.0.0","author":"Alice","runtime":"qml","entry":"main.qml","permissions":["files"]})"));
    QVERIFY(writeFile(QDir(goodThirdParty.path()).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    const QVariantMap goodValidation = registry.validatePackage(goodThirdParty.path());
    QVERIFY(goodValidation.value(QStringLiteral("valid")).toBool());
    const QVariantMap installedThird = registry.installThirdPartyPackage(goodThirdParty.path());
    QVERIFY2(installedThird.value(QStringLiteral("ok")).toBool(),
             qPrintable(installedThird.value(QStringLiteral("message")).toString()));
    QCOMPARE(installedThird.value(QStringLiteral("app")).toMap().value(QStringLiteral("packageSource")).toString(),
             QStringLiteral("third-party-local"));
    QVERIFY(registry.uninstallApp(QStringLiteral("com.dev.good")).value(QStringLiteral("ok")).toBool());

    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
}

void AppRegistryTest::listsAndInstallsCompiledOfficialAppsWithoutDiskQml()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official sub-apps are excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    registry.setAccessContext(QStringLiteral("reader"), false);

    const QVariantList catalog = registry.listOfficialCatalogApps();
    QCOMPARE(catalog.size(), 16);
    bool hasDesign = false;
    bool hasMindmap = false;
    bool hasPhoto = false;
    bool hasSolidcraft = false;
    bool hasAppGuard = false;
    bool hasDevProxy = false;
    bool hasRemote = false;
    bool hasLoadtest = false;
    bool hasSniffer = false;
    bool hasConcat = false;
    bool hasGCompute = false;
    bool hasNetcatty = false;
    bool hasEmulator = false;
    bool hasDevStack = false;
    bool hasOpenStore = false;
    bool hasStreamTv = false;
    QString designSha256;
    for (const QVariant &item : catalog) {
        const QVariantMap map = item.toMap();
        const QString id = map.value(QStringLiteral("id")).toString();
        if (id == QStringLiteral("mipo.design")) {
            hasDesign = true;
            designSha256 = map.value(QStringLiteral("sha256")).toString();
        }
        if (id == QStringLiteral("mipo.mindmap")) hasMindmap = true;
        if (id == QStringLiteral("mipo.photo")) hasPhoto = true;
        if (id == QStringLiteral("mipo.solidcraft")) hasSolidcraft = true;
        if (id == QStringLiteral("mipo.appguard")) hasAppGuard = true;
        if (id == QStringLiteral("mipo.devproxy")) hasDevProxy = true;
        if (id == QStringLiteral("mipo.remote")) hasRemote = true;
        if (id == QStringLiteral("mipo.loadtest")) hasLoadtest = true;
        if (id == QStringLiteral("mipo.sniffer")) hasSniffer = true;
        if (id == QStringLiteral("mipo.concat")) hasConcat = true;
        if (id == QStringLiteral("mipo.gcompute")) hasGCompute = true;
        if (id == QStringLiteral("mipo.netcatty")) hasNetcatty = true;
        if (id == QStringLiteral("mipo.emulator")) hasEmulator = true;
        if (id == QStringLiteral("mipo.devstack")) hasDevStack = true;
        if (id == QStringLiteral("mipo.openstore")) hasOpenStore = true;
        if (id == QStringLiteral("mipo.streamtv")) hasStreamTv = true;
        QCOMPARE(map.value(QStringLiteral("official")).toBool(), true);
        QCOMPARE(map.value(QStringLiteral("runtime")).toString(), QStringLiteral("qml"));
    }
    QVERIFY(hasDesign && hasMindmap && hasPhoto && hasSolidcraft && hasAppGuard && hasDevProxy && hasRemote && hasLoadtest && hasSniffer && hasConcat && hasGCompute && hasNetcatty && hasEmulator && hasDevStack && hasOpenStore && hasStreamTv);
    QVERIFY(!designSha256.isEmpty());

    QVERIFY(registry.installOfficialApp(QStringLiteral("mipo.devproxy")).value(QStringLiteral("ok")).toBool());
    auto *devProxySidecar = qobject_cast<SidecarManager *>(registry.sidecarManager());
    QVERIFY(devProxySidecar != nullptr);
    QVERIFY(devProxySidecar->hasSidecar(QStringLiteral("mipo.devproxy")));
    const QVariantList scannedApps = devProxySidecar->call(QStringLiteral("mipo.devproxy"), QStringLiteral("scanLocalSystemApps"), {}, 12000)
        .value(QStringLiteral("result")).toList();
    QVERIFY(!scannedApps.isEmpty());
    static const QSet<QString> kDevProxyCats{
        QStringLiteral("ide"),
        QStringLiteral("api_dev"),
        QStringLiteral("browser"),
        QStringLiteral("desktop_app"),
        QStringLiteral("general")
    };
    for (const QVariant &appVar : scannedApps) {
        const QVariantMap item = appVar.toMap();
        const QString cat = item.value(QStringLiteral("category")).toString();
        const QString blob = (item.value(QStringLiteral("name")).toString() + QLatin1Char(' ')
            + item.value(QStringLiteral("processName")).toString() + QLatin1Char(' ')
            + item.value(QStringLiteral("bundleId")).toString()).toLower();
        QVERIFY2(kDevProxyCats.contains(cat), qPrintable(cat + QLatin1Char(':') + blob));
        QVERIFY2(!blob.contains(QStringLiteral("mipo")), qPrintable(blob));
    }
    const QVariantMap proxyStatus = devProxySidecar->call(QStringLiteral("mipo.devproxy"), QStringLiteral("detectLocalProxyStatus"),
        {{QStringLiteral("customHost"), QStringLiteral("127.0.0.1")}, {QStringLiteral("customPort"), 8888}}, 12000)
        .value(QStringLiteral("result")).toMap();
    QVERIFY(proxyStatus.value(QStringLiteral("activePort")).toInt() > 0);
    QTemporaryDir scriptOut;
    QVERIFY(scriptOut.isValid());
    const QVariantMap exportedScript = devProxySidecar->call(QStringLiteral("mipo.devproxy"), QStringLiteral("exportProxyLauncherScript"), {
        {QStringLiteral("options"), QVariantMap{
            {QStringLiteral("apps"), QVariantList{scannedApps.first()}},
            {QStringLiteral("proxyHost"), QStringLiteral("127.0.0.1")},
            {QStringLiteral("proxyPort"), 8888},
            {QStringLiteral("outputDir"), scriptOut.path()}
        }}
    }, 10000).value(QStringLiteral("result")).toMap();
    QVERIFY2(exportedScript.value(QStringLiteral("ok")).toBool(),
             qPrintable(exportedScript.value(QStringLiteral("message")).toString()));
    QVERIFY(QFileInfo::exists(exportedScript.value(QStringLiteral("path")).toString()));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.devproxy"), true, true).value(QStringLiteral("ok")).toBool());

    const QVariantMap solidInstalled = registry.installOfficialApp(QStringLiteral("mipo.solidcraft"));
    QVERIFY2(solidInstalled.value(QStringLiteral("ok")).toBool(),
             qPrintable(solidInstalled.value(QStringLiteral("message")).toString()));
    const QString solidEntryUrl = solidInstalled.value(QStringLiteral("app")).toMap().value(QStringLiteral("entryUrl")).toString();
    QVERIFY2(solidEntryUrl.startsWith(QStringLiteral("file://")) && solidEntryUrl.endsWith(QStringLiteral("/main.qml")),
             qPrintable(solidEntryUrl));
    QVERIFY(!solidEntryUrl.startsWith(QStringLiteral("qrc:")));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.solidcraft"), true).value(QStringLiteral("ok")).toBool());

    const QVariantMap installed = registry.installOfficialApp(QStringLiteral("mipo.design"));
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(),
             qPrintable(installed.value(QStringLiteral("message")).toString()));
    const QVariantMap app = installed.value(QStringLiteral("app")).toMap();
    const QString designEntryUrl = app.value(QStringLiteral("entryUrl")).toString();
    QVERIFY2(designEntryUrl.startsWith(QStringLiteral("file://")) && designEntryUrl.endsWith(QStringLiteral("/main.qml")),
             qPrintable(designEntryUrl));
    QVERIFY(!designEntryUrl.startsWith(QStringLiteral("qrc:")));
    QCOMPARE(app.value(QStringLiteral("displayMode")).toString(), QStringLiteral("qml"));
    QCOMPARE(app.value(QStringLiteral("marketplaceSha256")).toString(), designSha256);
    const QString installedPath = app.value(QStringLiteral("installedPath")).toString();
    QVERIFY(QFileInfo::exists(QDir(installedPath).filePath(QStringLiteral("main.qml"))));
    QVERIFY(QFileInfo::exists(QDir(installedPath).filePath(QStringLiteral("manifest.json"))));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.design"), true).value(QStringLiteral("ok")).toBool());

    // Third-party packages outside managed appsRoot must never use qrc: entries
    QTemporaryDir thirdPartyQrc;
    QVERIFY(thirdPartyQrc.isValid());
    QVERIFY(writeFile(QDir(thirdPartyQrc.path()).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"mipo.design","name":"Spoof","version":"1.0.0","runtime":"qml","entry":"qrc:/qt/qml/MipoAi/OfficialDesignApp.qml","official":true})"));
    QVERIFY(!registry.installThirdPartyPackage(thirdPartyQrc.path()).value(QStringLiteral("ok")).toBool());

    // Per-agent permission overrides vs inheritance
    QVERIFY(registry.setAppAiPermission(QStringLiteral("mipo.browser"), QStringLiteral("allow")));
    QVERIFY(registry.setAppAiPermissionForAgent(QStringLiteral("antigravity"), QStringLiteral("mipo.browser"), QStringLiteral("read_only")));
    QCOMPARE(registry.appAiPermissionForAgent(QStringLiteral("antigravity"), QStringLiteral("mipo.browser")), QStringLiteral("read_only"));
    QVERIFY(registry.hasAgentAppAiPermissionOverride(QStringLiteral("antigravity"), QStringLiteral("mipo.browser")));
    QVERIFY(registry.isBrowserToolAllowedForAgent(QStringLiteral("antigravity"), QStringLiteral("browser.read_page")));
    QVERIFY(!registry.isBrowserToolAllowedForAgent(QStringLiteral("antigravity"), QStringLiteral("browser.element_click")));
    QCOMPARE(registry.appAiPermissionForAgent(QStringLiteral("codex"), QStringLiteral("mipo.browser")), QStringLiteral("allow"));
    QVERIFY(!registry.hasAgentAppAiPermissionOverride(QStringLiteral("codex"), QStringLiteral("mipo.browser")));
    QVERIFY(registry.isBrowserToolAllowedForAgent(QStringLiteral("codex"), QStringLiteral("browser.element_click")));
    QVERIFY(registry.clearAgentAppAiPermissions(QStringLiteral("antigravity")));
    QCOMPARE(registry.appAiPermissionForAgent(QStringLiteral("antigravity"), QStringLiteral("mipo.browser")), QStringLiteral("allow"));
}

void AppRegistryTest::allSvgIconsUseWhiteBaseForThemeColorization()
{
    const QDir testsDir = QFileInfo(QString::fromUtf8(__FILE__)).absoluteDir();
    const QDir iconsDir(testsDir.filePath(QStringLiteral("../qml/assets/icons")));
    QVERIFY2(iconsDir.exists(), qPrintable(iconsDir.absolutePath()));

    const QStringList iconFiles = iconsDir.entryList({QStringLiteral("*.svg")}, QDir::Files, QDir::Name);
    QVERIFY2(iconFiles.size() >= 25, qPrintable(QStringLiteral("Expected >= 25 icon SVGs, got %1").arg(iconFiles.size())));

    QStringList paths;
    for (const QString &fileName : iconFiles) {
        paths.append(iconsDir.filePath(fileName));
    }
    paths.append(testsDir.filePath(QStringLiteral("../qml/assets/mipo-mark-inverse.svg")));

    for (const QString &path : paths) {
        QFile file(path);
        QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(path));
        const QString content = QString::fromUtf8(file.readAll());
        QVERIFY2(!content.contains(QStringLiteral("currentColor"), Qt::CaseInsensitive), qPrintable(path));
        QVERIFY2(!content.contains(QStringLiteral("#000"), Qt::CaseInsensitive), qPrintable(path));
        QVERIFY2(!content.contains(QStringLiteral("stroke=\"black\""), Qt::CaseInsensitive), qPrintable(path));
        QVERIFY2(!content.contains(QStringLiteral("fill=\"black\""), Qt::CaseInsensitive), qPrintable(path));
        QVERIFY2(content.contains(QStringLiteral("#fff"), Qt::CaseInsensitive), qPrintable(path));
    }
}

void AppRegistryTest::createsRevealsAndRemovesStandaloneAppShortcutsAndIcons()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official sub-apps are excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    QTemporaryDir standaloneAppsRoot;
    QTemporaryDir standaloneDesktopRoot;
    QVERIFY(standaloneAppsRoot.isValid());
    QVERIFY(standaloneDesktopRoot.isValid());
    qputenv("MIPO_STANDALONE_APPS_DIR", QFile::encodeName(standaloneAppsRoot.path()));
    qputenv("MIPO_STANDALONE_DESKTOP_DIR", QFile::encodeName(standaloneDesktopRoot.path()));

    const QStringList officialIds{
        QStringLiteral("mipo.memory"),
        QStringLiteral("mipo.browser"),
        QStringLiteral("mipo.design"),
        QStringLiteral("mipo.mindmap"),
        QStringLiteral("mipo.photo"),
        QStringLiteral("mipo.solidcraft"),
        QStringLiteral("mipo.openide"),
        QStringLiteral("mipo.appguard")
    };
    QSet<QString> distinctPrimaryColors;
    QSet<QString> distinctDarkColors;
    QSet<QByteArray> sameCaptionPayloads;
    for (const QString &sampleId : officialIds) {
        const auto palette = StandaloneApp::appBrandPalette(sampleId, QStringLiteral("design"));
        QVERIFY(!palette.primary.isEmpty());
        QVERIFY(!palette.darkPrimary.isEmpty());
        distinctPrimaryColors.insert(palette.primary.toLower());
        distinctDarkColors.insert(palette.darkPrimary.toLower());

        const QByteArray png = StandaloneApp::renderAppIconPng(sampleId, QString(), QStringLiteral("design"), QStringLiteral("测试应用"), 256);
        QVERIFY2(png.startsWith(QByteArrayLiteral("\x89PNG")), qPrintable(sampleId));
        sameCaptionPayloads.insert(png);

        const QImage rendered = QImage::fromData(png, "PNG");
        QCOMPARE(rendered.size(), QSize(256, 256));
        // Upper/center icon must preserve the official main-app brand colors (warm gold / indigo glow)
        bool hasLogoColor = false;
        for (int y = 32; y < 145 && !hasLogoColor; y += 3) {
            for (int x = 32; x < 224; x += 3) {
                const QColor px = rendered.pixelColor(x, y);
                if (px.alpha() > 200 && (qAbs(px.red() - px.green()) > 25 || qAbs(px.green() - px.blue()) > 25)) {
                    hasLogoColor = true;
                    break;
                }
            }
        }
        QVERIFY2(hasLogoColor, qPrintable(sampleId));
    }
    QCOMPARE(distinctPrimaryColors.size(), officialIds.size());
    QCOMPARE(distinctDarkColors.size(), officialIds.size());
    // Different app IDs with the same display name must render identically (no per-app visual divergence)
    QCOMPARE(sameCaptionPayloads.size(), 1);

    // Different display names must render distinct icons and differ from the bare official main-app icon
    const QByteArray bareIcon = StandaloneApp::renderAppIconPng(QStringLiteral("mipo.openide"), QString(), QStringLiteral("dev"), QString(), 256);
    QSet<QByteArray> distinctCaptionPayloads;
    for (const QString &label : {QStringLiteral("openIDE"), QStringLiteral("浏览器"), QStringLiteral("远程桌面"), QStringLiteral("设计")}) {
        const QByteArray labeled = StandaloneApp::renderAppIconPng(QStringLiteral("mipo.openide"), QString(), QStringLiteral("dev"), label, 256);
        QVERIFY(labeled.startsWith(QByteArrayLiteral("\x89PNG")));
        QVERIFY(labeled != bareIcon);
        distinctCaptionPayloads.insert(labeled);
    }
    QCOMPARE(distinctCaptionPayloads.size(), 4);

    QVERIFY(StandaloneApp::renderAppIconPng(QStringLiteral("com.example.custom"), QString(), QStringLiteral("other"), QStringLiteral("自定义"), 256).startsWith(QByteArrayLiteral("\x89PNG")));
    QVERIFY(StandaloneApp::renderAppIconPng(QStringLiteral("mipo.browser"), QStringLiteral("search"), QStringLiteral("browser"), QStringLiteral("浏览器"), 512).startsWith(QByteArrayLiteral("\x89PNG")));
    QVERIFY(StandaloneApp::renderAppIconPng(QStringLiteral("mipo.browser"), QStringLiteral("search"), QStringLiteral("browser"), QStringLiteral("浏览器"), 16).startsWith(QByteArrayLiteral("\x89PNG")));
#ifdef Q_OS_MACOS
    {
        const QImage dockIcon = StandaloneApp::renderAppIcon(QStringLiteral("mipo.remote"), QString(), QStringLiteral("dev"), QStringLiteral("远程 Agent"), 512);
        QCOMPARE(dockIcon.width(), 512);
        QCOMPARE(dockIcon.height(), 512);
        int minX = 512, minY = 512, maxX = -1, maxY = -1;
        for (int y = 0; y < dockIcon.height(); ++y) {
            for (int x = 0; x < dockIcon.width(); ++x) {
                if (dockIcon.pixelColor(x, y).alpha() > 200) {
                    minX = qMin(minX, x);
                    minY = qMin(minY, y);
                    maxX = qMax(maxX, x);
                    maxY = qMax(maxY, y);
                }
            }
        }
        const int bodyW = maxX - minX + 1;
        const int bodyH = maxY - minY + 1;
        // Must match Apple HIG 82% safe zone (~420x420 in 512x512, ~46px margin per side)
        QVERIFY2(minX >= 42 && minX <= 50, qPrintable(QStringLiteral("minX=%1").arg(minX)));
        QVERIFY2(minY >= 42 && minY <= 50, qPrintable(QStringLiteral("minY=%1").arg(minY)));
        QVERIFY2(bodyW >= 412 && bodyW <= 428, qPrintable(QStringLiteral("bodyW=%1").arg(bodyW)));
        QVERIFY2(bodyH >= 412 && bodyH <= 428, qPrintable(QStringLiteral("bodyH=%1").arg(bodyH)));
    }
#endif

    AppRegistry registry;
    registry.setAccessContext(QStringLiteral("reader"), false);
    QVERIFY(registry.installOfficialApp(QStringLiteral("mipo.solidcraft")).value(QStringLiteral("ok")).toBool());

    const QVariantMap beforeCreate = registry.appById(QStringLiteral("mipo.solidcraft"));
    QCOMPARE(beforeCreate.value(QStringLiteral("supportsStandalone")).toBool(), true);
    QCOMPARE(beforeCreate.value(QStringLiteral("standaloneShortcutCreated")).toBool(), false);
    const auto solidPalette = StandaloneApp::appBrandPalette(QStringLiteral("mipo.solidcraft"), QStringLiteral("design"));
    QCOMPARE(beforeCreate.value(QStringLiteral("brandColor")).toString(), solidPalette.primary);
    QCOMPARE(beforeCreate.value(QStringLiteral("brandColorDark")).toString(), solidPalette.darkPrimary);
    const QVariantMap browserColors = registry.appBrandColors(QStringLiteral("mipo.browser"), QStringLiteral("browser"));
    const auto browserPalette = StandaloneApp::appBrandPalette(QStringLiteral("mipo.browser"), QStringLiteral("browser"));
    QCOMPARE(browserColors.value(QStringLiteral("primary")).toString(), browserPalette.primary);
    QCOMPARE(browserColors.value(QStringLiteral("darkPrimary")).toString(), browserPalette.darkPrimary);
    QVERIFY(browserColors.value(QStringLiteral("primary")).toString() != solidPalette.primary);

    const QVariantMap created = registry.createStandaloneShortcut(QStringLiteral("mipo.solidcraft"), true);
    QVERIFY2(created.value(QStringLiteral("ok")).toBool(),
             qPrintable(created.value(QStringLiteral("message")).toString()));
    const QString bundlePath = created.value(QStringLiteral("bundlePath")).toString();
    const QString desktopPath = created.value(QStringLiteral("desktopPath")).toString();
    QVERIFY(bundlePath.startsWith(standaloneAppsRoot.path()));
    QVERIFY(QFileInfo::exists(bundlePath));
    QVERIFY(!desktopPath.isEmpty());
    QVERIFY(desktopPath.startsWith(standaloneDesktopRoot.path()));
    QVERIFY(QFileInfo(desktopPath).exists() || QFileInfo(desktopPath).isSymLink());

#ifdef Q_OS_MACOS
    const QString plistPath = QDir(bundlePath).filePath(QStringLiteral("Contents/Info.plist"));
    QVERIFY(QFileInfo::exists(plistPath));
    QFile plistFile(plistPath);
    QVERIFY(plistFile.open(QIODevice::ReadOnly));
    const QString plistText = QString::fromUtf8(plistFile.readAll());
    QVERIFY(plistText.contains(QStringLiteral("<string>MIPO 三维建模</string>")));
    QVERIFY(plistText.contains(QStringLiteral("<string>") + StandaloneApp::bundleIdentifierForApp(QStringLiteral("mipo.solidcraft")) + QStringLiteral("</string>")));
    QVERIFY(plistText.contains(QStringLiteral("<string>mipo-ai</string>")));

    QVERIFY(QFileInfo::exists(QDir(bundlePath).filePath(QStringLiteral("Contents/PkgInfo"))));
    const QString launcherExe = QDir(bundlePath).filePath(QStringLiteral("Contents/MacOS/mipo-ai"));
    QVERIFY(QFileInfo::exists(launcherExe));
    QVERIFY(QFileInfo(launcherExe).isExecutable());
    QVERIFY(QFileInfo(QDir(bundlePath).filePath(QStringLiteral("Contents/Resources/app.icns"))).size() > 0);
    const QString metaPath = QDir(bundlePath).filePath(QStringLiteral("Contents/Resources/mipo-standalone.json"));
    QVERIFY(QFileInfo::exists(metaPath));
    const QVariantMap bundleMeta = StandaloneApp::readBundleMetadata(launcherExe);
    QCOMPARE(bundleMeta.value(QStringLiteral("appId")).toString(), QStringLiteral("mipo.solidcraft"));
    QCOMPARE(bundleMeta.value(QStringLiteral("title")).toString(), QStringLiteral("MIPO 三维建模"));
    QCOMPARE(bundleMeta.value(QStringLiteral("iconSchemaVersion")).toInt(), 8);
    QVERIFY(!bundleMeta.value(QStringLiteral("hostExecutable")).toString().isEmpty());
    QVERIFY(plistText.contains(QStringLiteral("<key>NSAllowsLocalNetworking</key>")));
#endif

    const QVariantMap afterCreate = registry.appById(QStringLiteral("mipo.solidcraft"));
    QCOMPARE(afterCreate.value(QStringLiteral("standaloneShortcutCreated")).toBool(), true);
    QCOMPARE(afterCreate.value(QStringLiteral("standaloneShortcutPath")).toString(), bundlePath);
    QCOMPARE(afterCreate.value(QStringLiteral("standaloneDesktopPath")).toString(), desktopPath);

    const QVariantMap removed = registry.removeStandaloneShortcut(QStringLiteral("mipo.solidcraft"));
    QVERIFY(removed.value(QStringLiteral("ok")).toBool());
    QVERIFY(!QFileInfo::exists(bundlePath));
    QVERIFY(!QFileInfo::exists(desktopPath) && !QFileInfo(desktopPath).isSymLink());
    QCOMPARE(registry.standaloneShortcutStatus(QStringLiteral("mipo.solidcraft")).value(QStringLiteral("exists")).toBool(), false);

    // Recreate, then confirm uninstallApp automatically cleans up the shortcut too.
    QVERIFY(registry.createStandaloneShortcut(QStringLiteral("mipo.solidcraft"), true).value(QStringLiteral("ok")).toBool());
    QVERIFY(QFileInfo::exists(bundlePath));
    QVERIFY(registry.uninstallApp(QStringLiteral("mipo.solidcraft"), true).value(QStringLiteral("ok")).toBool());
    QVERIFY(!QFileInfo::exists(bundlePath));
    QVERIFY(!QFileInfo::exists(desktopPath) && !QFileInfo(desktopPath).isSymLink());

#ifdef Q_OS_MACOS
    // Regression check: standalone bundle created from a host .app/Contents/MacOS/<bin> must
    // symlink Frameworks, PlugIns, Resources/qml, Resources/qt.conf, and Resources/mipo-ai-host.
    QTemporaryDir fakeHostRoot;
    QVERIFY(fakeHostRoot.isValid());
    const QString fakeContents = QDir(fakeHostRoot.path()).filePath(QStringLiteral("FakeMipo.app/Contents"));
    const QString fakeHostExe = QDir(fakeContents).filePath(QStringLiteral("MacOS/mipo-ai"));
    QVERIFY(writeFile(fakeHostExe, QByteArrayLiteral("#!/bin/sh\nexit 0\n")));
    QVERIFY(QFile::setPermissions(fakeHostExe,
                                  QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
    QVERIFY(QDir().mkpath(QDir(fakeContents).filePath(QStringLiteral("Frameworks"))));
    QVERIFY(QDir().mkpath(QDir(fakeContents).filePath(QStringLiteral("PlugIns"))));
    QVERIFY(QDir().mkpath(QDir(fakeContents).filePath(QStringLiteral("Resources/qml"))));
    QVERIFY(writeFile(QDir(fakeContents).filePath(QStringLiteral("Resources/qt.conf")), QByteArrayLiteral("[Paths]\n")));
    QVERIFY(writeFile(QDir(fakeContents).filePath(QStringLiteral("Resources/mipo-ai-host")), QByteArrayLiteral("host")));
    QVERIFY(QDir().mkpath(QDir(fakeContents).filePath(QStringLiteral("Resources/official-apps"))));

    const QVariantMap browserShortcut = StandaloneApp::createShortcut(
        QVariantMap{
            {QStringLiteral("id"), QStringLiteral("mipo.browser")},
            {QStringLiteral("name"), QStringLiteral("浏览器")},
            {QStringLiteral("version"), QStringLiteral("1.0.0")},
            {QStringLiteral("icon"), QStringLiteral("search")},
            {QStringLiteral("category"), QStringLiteral("browser")}
        },
        fakeHostExe,
        false);
    QVERIFY2(browserShortcut.value(QStringLiteral("ok")).toBool(),
             qPrintable(browserShortcut.value(QStringLiteral("message")).toString()));
    const QString browserBundle = browserShortcut.value(QStringLiteral("bundlePath")).toString();
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/Frameworks"))).isSymLink());
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/PlugIns"))).isSymLink());
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/Resources/qml"))).isSymLink());
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/Resources/qt.conf"))).isSymLink());
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/Resources/mipo-ai-host"))).isSymLink());
    QVERIFY(QFileInfo(QDir(browserBundle).filePath(QStringLiteral("Contents/Resources/official-apps"))).isSymLink());
    QFile browserPlist(QDir(browserBundle).filePath(QStringLiteral("Contents/Info.plist")));
    QVERIFY(browserPlist.open(QIODevice::ReadOnly));
    QVERIFY(QString::fromUtf8(browserPlist.readAll()).contains(QStringLiteral("<string>MIPO 浏览器</string>")));
    QVERIFY(StandaloneApp::removeShortcut(QStringLiteral("mipo.browser")).value(QStringLiteral("ok")).toBool());
#endif

    qunsetenv("MIPO_STANDALONE_APPS_DIR");
    qunsetenv("MIPO_STANDALONE_DESKTOP_DIR");
}

void AppRegistryTest::detectLocalProxyBypassesApplicationSocksProxy()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official proxy sub-app is excluded in opensource-core builds.");
#endif
    // 1. A TCP-only non-proxy listener must NOT be accepted as a protocol-verified proxy.
    QTcpServer dummyServer;
    QVERIFY(dummyServer.listen(QHostAddress::LocalHost, 0));
    const int dummyPort = static_cast<int>(dummyServer.serverPort());

    // 2. A real mock SOCKS5 proxy listener must be protocol-verified even when the Qt
    //    application proxy points to an unreachable SOCKS5 endpoint (127.0.0.1:1).
    QTcpServer socksServer;
    QVERIFY(socksServer.listen(QHostAddress::LocalHost, 0));
    const int socksPort = static_cast<int>(socksServer.serverPort());
    QObject::connect(&socksServer, &QTcpServer::newConnection, &socksServer, [&socksServer]() {
        while (QTcpSocket *client = socksServer.nextPendingConnection()) {
            QObject::connect(client, &QTcpSocket::readyRead, client, [client]() {
                const QByteArray req = client->readAll();
                if (!req.isEmpty() && static_cast<unsigned char>(req.at(0)) == 0x05) {
                    static const char kSocksReply[2] = {0x05, 0x00};
                    client->write(kSocksReply, 2);
                    client->flush();
                } else {
                    client->disconnectFromHost();
                }
            });
            QObject::connect(client, &QTcpSocket::disconnected, client, &QObject::deleteLater);
        }
    });

    const QNetworkProxy prevProxy = QNetworkProxy::applicationProxy();
    QNetworkProxy::setApplicationProxy(QNetworkProxy(QNetworkProxy::Socks5Proxy, QStringLiteral("127.0.0.1"), 1));

    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    QVERIFY(registry.installOfficialApp(QStringLiteral("mipo.devproxy")).value(QStringLiteral("ok")).toBool());
    auto *sc = qobject_cast<SidecarManager *>(registry.sidecarManager());
    QVERIFY(sc != nullptr);
    const QVariantMap dummyStatus = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("detectLocalProxyStatus"),
        {{QStringLiteral("customHost"), QStringLiteral("127.0.0.1")}, {QStringLiteral("customPort"), dummyPort}}, 12000)
        .value(QStringLiteral("result")).toMap();
    const QVariantMap socksStatus = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("detectLocalProxyStatus"),
        {{QStringLiteral("customHost"), QStringLiteral("127.0.0.1")}, {QStringLiteral("customPort"), socksPort}}, 12000)
        .value(QStringLiteral("result")).toMap();
    QNetworkProxy::setApplicationProxy(prevProxy);

    QVERIFY(dummyStatus.value(QStringLiteral("ok")).toBool());
    QVERIFY(dummyStatus.value(QStringLiteral("activePort")).toInt() != dummyPort);
    for (const QVariant &entry : dummyStatus.value(QStringLiteral("openPorts")).toList()) {
        const QVariantMap m = entry.toMap();
        if (m.value(QStringLiteral("port")).toInt() == dummyPort) {
            QVERIFY(!m.value(QStringLiteral("protocolVerified")).toBool());
        }
    }

    QVERIFY(socksStatus.value(QStringLiteral("ok")).toBool());
    QVERIFY(socksStatus.value(QStringLiteral("detected")).toBool());
    const QVariantList openPorts = socksStatus.value(QStringLiteral("openPorts")).toList();
    bool foundVerifiedSocks = false;
    for (const QVariant &entry : openPorts) {
        const QVariantMap m = entry.toMap();
        if (m.value(QStringLiteral("port")).toInt() == socksPort) {
            foundVerifiedSocks = m.value(QStringLiteral("protocolVerified")).toBool()
                && m.value(QStringLiteral("kind")).toString() == QStringLiteral("socks");
            break;
        }
    }
    QVERIFY(foundVerifiedSocks);
    if (openPorts.size() == 1) {
        QCOMPARE(socksStatus.value(QStringLiteral("activePort")).toInt(), socksPort);
    }
}

void AppRegistryTest::workspaceListDirAndPhpDetection()
{
    QTemporaryDir repoDir;
    QVERIFY(repoDir.isValid());
    const QString root = repoDir.path();
    QVERIFY(writeFile(root + QStringLiteral("/composer.json"), "{\"name\":\"demo/php-app\"}"));
    QVERIFY(writeFile(root + QStringLiteral("/.env"), "APP_ENV=local\n"));
    QVERIFY(writeFile(root + QStringLiteral("/app/Controller/Index.php"), "<?php\nclass Index {}\n"));
    QVERIFY(writeFile(root + QStringLiteral("/vendor/autoload.php"), "<?php\n// vendor\n"));

    AppRegistry registry;
    const QVariantMap tree = registry.listWorkspaceTree(root);
    QVERIFY(tree.value(QStringLiteral("ok")).toBool());
    const QStringList dirs = tree.value(QStringLiteral("dirs")).toStringList();
    const QStringList deferred = tree.value(QStringLiteral("deferredDirs")).toStringList();
    QVERIFY(dirs.contains(QStringLiteral("vendor")));
    QVERIFY(deferred.contains(QStringLiteral("vendor")));

    const QVariantList files = tree.value(QStringLiteral("files")).toList();
    QString phpLang;
    QString envLang;
    bool hasVendorAutoloadInRootScan = false;
    for (const QVariant &v : files) {
        const QVariantMap m = v.toMap();
        const QString p = m.value(QStringLiteral("path")).toString();
        if (p == QStringLiteral("app/Controller/Index.php")) phpLang = m.value(QStringLiteral("lang")).toString();
        if (p == QStringLiteral(".env")) envLang = m.value(QStringLiteral("lang")).toString();
        if (p.startsWith(QStringLiteral("vendor/"))) hasVendorAutoloadInRootScan = true;
    }
    QCOMPARE(phpLang, QStringLiteral("PHP"));
    QCOMPARE(envLang, QStringLiteral("ENV"));
    QVERIFY(!hasVendorAutoloadInRootScan);
    QVERIFY(tree.value(QStringLiteral("runConfigs")).toStringList().contains(QStringLiteral("composer test")));

    const QVariantMap vendorListing = registry.listWorkspaceDir(root, QStringLiteral("vendor"));
    QVERIFY(vendorListing.value(QStringLiteral("ok")).toBool());
    const QVariantList vFiles = vendorListing.value(QStringLiteral("files")).toList();
    QCOMPARE(vFiles.size(), 1);
    QCOMPARE(vFiles.first().toMap().value(QStringLiteral("path")).toString(), QStringLiteral("vendor/autoload.php"));

    const QVariantMap escaped = registry.listWorkspaceDir(root, QStringLiteral("../escape"));
    QVERIFY(!escaped.value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::remoteMacPermissionGuideDistinguishesMacOsVersions()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official remote sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry registry;
    QVERIFY2(registry.installOfficialApp(QStringLiteral("mipo.remote")).value(QStringLiteral("ok")).toBool(),
             "Expected mipo.remote official app to install cleanly");
    const QVariantMap ax12 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 12}, {QStringLiteral("pane"), QStringLiteral("accessibility")}});
    QVERIFY(ax12.value(QStringLiteral("ok")).toBool());
    QCOMPARE(ax12.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统偏好设置 → 安全性与隐私 → 隐私 → 辅助功能"));

    const QVariantMap ax15 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 15}, {QStringLiteral("pane"), QStringLiteral("accessibility")}});
    QCOMPARE(ax15.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全性 → 辅助功能"));

    const QVariantMap ax26 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 26}, {QStringLiteral("pane"), QStringLiteral("accessibility")}});
    QCOMPARE(ax26.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全性 → 辅助功能"));

    const QVariantMap ax27 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 27}, {QStringLiteral("pane"), QStringLiteral("accessibility")}});
    QCOMPARE(ax27.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全 → 设备控制和数据访问"));
    QVERIFY(ax27.value(QStringLiteral("message")).toString().contains(QStringLiteral("设备控制和数据访问")));

    const QVariantMap auto27 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 27}, {QStringLiteral("pane"), QStringLiteral("automation")}});
    QCOMPARE(auto27.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全 → 自动化"));

    const QVariantMap scr13 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 13}, {QStringLiteral("pane"), QStringLiteral("screen")}});
    QCOMPARE(scr13.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全性 → 屏幕录制"));

    const QVariantMap scr27 = registry.remoteAgentDispatch(
        QStringLiteral("permission_guide"), {{QStringLiteral("major"), 27}, {QStringLiteral("pane"), QStringLiteral("screen")}});
    QCOMPARE(scr27.value(QStringLiteral("settingsPath")).toString(), QStringLiteral("系统设置 → 隐私与安全 → 录屏与系统录音"));

#ifdef Q_OS_MACOS
    const QVariantMap missingApp = registry.remoteAgentDispatch(
        QStringLiteral("send_input"),
        {{QStringLiteral("agentId"), QStringLiteral("custom")},
         {QStringLiteral("customAppName"), QStringLiteral("MipoNonExistentTargetApp99999")},
         {QStringLiteral("channel"), QStringLiteral("gui")},
         {QStringLiteral("text"), QStringLiteral("hello")}});
    QVERIFY(!missingApp.value(QStringLiteral("ok")).toBool());
    QCOMPARE(missingApp.value(QStringLiteral("errorCode")).toString(), QStringLiteral("TARGET_APP_NOT_FOUND"));
#endif
}

void AppRegistryTest::managedLocalWebServerLifecycle()
{
#ifdef Q_OS_WIN
    QSKIP("POSIX shell mock server test runs on macOS/Linux");
#else
    QTemporaryDir pkgDir;
    QVERIFY(pkgDir.isValid());
    const QString serverRel = QStringLiteral("server/mock-web-server.sh");
    const QString serverAbs = QDir(pkgDir.path()).filePath(serverRel);
    const QByteArray script = QByteArrayLiteral(
        "#!/bin/sh\n"
        "token=\"\"\n"
        "while [ \"$#\" -gt 0 ]; do\n"
        "  if [ \"$1\" = \"--token\" ]; then token=\"$2\"; shift 2; else shift; fi\n"
        "done\n"
        "echo \"MIPO openIDE Web IDE listening on http://127.0.0.1:41987/\" >&2\n"
        "echo \"Access URL with token: http://127.0.0.1:41987/?token=${token}\" >&2\n"
        "trap 'exit 0' TERM INT\n"
        "while true; do sleep 1; done\n");
    QVERIFY(writeFile(serverAbs, script));
    QVERIFY(QFile::setPermissions(serverAbs,
                                  QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));

    const QJsonObject manifest{
        {QStringLiteral("spec_version"), QStringLiteral("3.0")},
        {QStringLiteral("schema_version"), 3},
        {QStringLiteral("id"), QStringLiteral("com.example.local-ide")},
        {QStringLiteral("name"), QStringLiteral("Local IDE")},
        {QStringLiteral("version"), QStringLiteral("1.0.0")},
        {QStringLiteral("type"), QStringLiteral("web")},
        {QStringLiteral("entry"), serverRel},
        {QStringLiteral("web_server"), QJsonObject{
            {QStringLiteral("entry"), serverRel},
            {QStringLiteral("args"), QJsonArray{
                QStringLiteral("--web"), QStringLiteral("--web-dir"), QStringLiteral("{app_dir}"),
                QStringLiteral("--home"), QStringLiteral("{data_dir}"),
                QStringLiteral("--token"), QStringLiteral("{token}")
            }},
            {QStringLiteral("hide_nav_bar"), true}
        }}
    };
    QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("manifest.json")), QJsonDocument(manifest).toJson()));

    AppRegistry registry;
    const QVariantMap inst = registry.installPackage(pkgDir.path());
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(inst.value(QStringLiteral("message")).toString()));

    const QVariantMap info = registry.appById(QStringLiteral("com.example.local-ide"));
    QCOMPARE(info.value(QStringLiteral("displayMode")).toString(), QStringLiteral("webview"));
    QCOMPARE(info.value(QStringLiteral("hasLocalWebServer")).toBool(), true);
    QCOMPARE(info.value(QStringLiteral("hideWebNavBar")).toBool(), true);

    QSignalSpy readySpy(&registry, &AppRegistry::localWebAppReady);
    QSignalSpy failedSpy(&registry, &AppRegistry::localWebAppFailed);

    const QVariantMap started = registry.ensureLocalWebApp(QStringLiteral("com.example.local-ide"));
    QVERIFY2(started.value(QStringLiteral("ok")).toBool(), qPrintable(started.value(QStringLiteral("message")).toString()));
    if (!started.value(QStringLiteral("ready")).toBool()) {
        QVERIFY(readySpy.wait(5000));
    }
    QCOMPARE(failedSpy.count(), 0);
    QVERIFY(readySpy.count() >= 1);
    const QString readyUrl = readySpy.last().at(1).toString();
    QVERIFY2(readyUrl.startsWith(QStringLiteral("http://127.0.0.1:41987/?token=")), qPrintable(readyUrl));
    const QString token = readyUrl.section(QStringLiteral("token="), 1);
    QCOMPARE(token.size(), 48);

    // Log must redact session token (wait briefly for second stderr line to flush on Linux)
    QTRY_VERIFY_WITH_TIMEOUT(
        registry.appLogTail(QStringLiteral("com.example.local-ide")).contains(QStringLiteral("<redacted>")),
        3000);
    const QString logTail = registry.appLogTail(QStringLiteral("com.example.local-ide"));
    QVERIFY(logTail.contains(QStringLiteral("<redacted>")));
    QVERIFY(!logTail.contains(token));

    // Reusing while running returns ready=true immediately with same URL
    const QVariantMap reused = registry.ensureLocalWebApp(QStringLiteral("com.example.local-ide"));
    QCOMPARE(reused.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(reused.value(QStringLiteral("ready")).toBool(), true);
    QCOMPARE(reused.value(QStringLiteral("url")).toString(), readyUrl);
    QCOMPARE(registry.isAppRunning(QStringLiteral("com.example.local-ide")), true);

    const QVariantMap stopped = registry.stopLocalWebApp(QStringLiteral("com.example.local-ide"));
    QCOMPARE(stopped.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(stopped.value(QStringLiteral("wasRunning")).toBool(), true);
    QCOMPARE(registry.isAppRunning(QStringLiteral("com.example.local-ide")), false);

    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.local-ide"), true).value(QStringLiteral("ok")).toBool());
#endif
}

void AppRegistryTest::managedLocalStaticWebServerLifecycle()
{
    QTemporaryDir pkgDir;
    QVERIFY(pkgDir.isValid());
    QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("web-dist/index.html")),
                      QByteArrayLiteral("<!doctype html><html><body>MIPO_STATIC_OK</body></html>")));
    QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("web-dist/kernel.wasm")),
                      QByteArray("\x00\x61\x73\x6d\x01\x00\x00\x00", 8)));

    const QJsonObject manifest{
        {QStringLiteral("spec_version"), QStringLiteral("3.0")},
        {QStringLiteral("schema_version"), 3},
        {QStringLiteral("id"), QStringLiteral("com.example.static-wasm")},
        {QStringLiteral("name"), QStringLiteral("Static WASM App")},
        {QStringLiteral("version"), QStringLiteral("1.0.0")},
        {QStringLiteral("type"), QStringLiteral("web")},
        {QStringLiteral("entry"), QStringLiteral("web-dist/index.html")},
        {QStringLiteral("web_server"), QJsonObject{
            {QStringLiteral("static_root"), QStringLiteral("web-dist")},
            {QStringLiteral("coop_coep"), true},
            {QStringLiteral("hide_nav_bar"), true}
        }}
    };
    QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("manifest.json")), QJsonDocument(manifest).toJson()));

    AppRegistry registry;
    const QVariantMap inst = registry.installPackage(pkgDir.path());
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(inst.value(QStringLiteral("message")).toString()));

    const QVariantMap info = registry.appById(QStringLiteral("com.example.static-wasm"));
    QCOMPARE(info.value(QStringLiteral("displayMode")).toString(), QStringLiteral("webview"));
    QCOMPARE(info.value(QStringLiteral("hasLocalWebServer")).toBool(), true);
    QCOMPARE(info.value(QStringLiteral("hideWebNavBar")).toBool(), true);

    const QVariantMap started = registry.ensureLocalWebApp(QStringLiteral("com.example.static-wasm"));
    QVERIFY2(started.value(QStringLiteral("ok")).toBool(), qPrintable(started.value(QStringLiteral("message")).toString()));
    QCOMPARE(started.value(QStringLiteral("ready")).toBool(), true);
    const QUrl baseUrl(started.value(QStringLiteral("url")).toString());
    QCOMPARE(baseUrl.host(), QStringLiteral("127.0.0.1"));
    QVERIFY(baseUrl.port() > 0);
    QCOMPARE(registry.isAppRunning(QStringLiteral("com.example.static-wasm")), true);

    auto httpGet = [&](const QByteArray &reqPath, const QByteArray &extraHeaders = {}) -> QByteArray {
        QTcpSocket sock;
        sock.connectToHost(QHostAddress::LocalHost, static_cast<quint16>(baseUrl.port()));
        if (!sock.waitForConnected(2000)) return {};
        sock.write("GET " + reqPath + " HTTP/1.1\r\nHost: 127.0.0.1\r\n" + extraHeaders + "Connection: close\r\n\r\n");
        sock.flush();
        QByteArray out;
        QElapsedTimer elapsed;
        elapsed.start();
        while (elapsed.elapsed() < 3000) {
            QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
            if (sock.bytesAvailable() > 0) out.append(sock.readAll());
            if (sock.state() == QAbstractSocket::UnconnectedState && sock.bytesAvailable() == 0) break;
        }
        return out;
    };

    const QByteArray indexResp = httpGet("/");
    QVERIFY2(indexResp.contains("HTTP/1.1 200 OK"), indexResp.constData());
    QVERIFY(indexResp.contains("Cross-Origin-Opener-Policy: same-origin"));
    QVERIFY(indexResp.contains("Cross-Origin-Embedder-Policy: require-corp"));
    QVERIFY(indexResp.contains("MIPO_STATIC_OK"));

    const QByteArray wasmResp = httpGet("/kernel.wasm", "Range: bytes=0-3\r\n");
    QVERIFY2(wasmResp.contains("HTTP/1.1 206 Partial Content"), wasmResp.constData());
    QVERIFY(wasmResp.contains("Content-Type: application/wasm"));
    QVERIFY(wasmResp.contains("Content-Range: bytes 0-3/8"));

    const QByteArray spaResp = httpGet("/workspace/project-1");
    QVERIFY(spaResp.contains("HTTP/1.1 200 OK"));
    QVERIFY(spaResp.contains("MIPO_STATIC_OK"));

    const QByteArray traversalResp = httpGet("/../manifest.json");
    QVERIFY(traversalResp.contains("HTTP/1.1 403 Forbidden") || traversalResp.contains("HTTP/1.1 404 Not Found"));

    const QVariantMap stopped = registry.stopLocalWebApp(QStringLiteral("com.example.static-wasm"));
    QCOMPARE(stopped.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(stopped.value(QStringLiteral("wasRunning")).toBool(), true);
    QCOMPARE(registry.isAppRunning(QStringLiteral("com.example.static-wasm")), false);

    QVERIFY(registry.uninstallApp(QStringLiteral("com.example.static-wasm"), true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::platformSpecificAppsHiddenOnOtherOs()
{
    AppRegistry registry;
    const QString appsRoot = registry.appsRootPath();
    QVERIFY(!appsRoot.isEmpty());

    const QString otherOs =
#ifdef Q_OS_MACOS
        QStringLiteral("windows");
#else
        QStringLiteral("macos");
#endif
    const QString curOs =
#ifdef Q_OS_MACOS
        QStringLiteral("macos");
#elif defined(Q_OS_WIN)
        QStringLiteral("windows");
#else
        QStringLiteral("linux");
#endif

    // Create two installed apps: one targeting another OS only, one targeting current OS
    const QString otherDir = QDir(appsRoot).filePath(QStringLiteral("com.example.otheros"));
    const QString curDir = QDir(appsRoot).filePath(QStringLiteral("com.example.curos"));
    QDir(otherDir).removeRecursively();
    QDir(curDir).removeRecursively();
    auto cleanup = qScopeGuard([&] {
        QDir(otherDir).removeRecursively();
        QDir(curDir).removeRecursively();
    });

    QVERIFY(writeFile(QDir(otherDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QJsonObject otherManifest{
        {QStringLiteral("spec_version"), QStringLiteral("3.0")},
        {QStringLiteral("schema_version"), 3},
        {QStringLiteral("app_id"), QStringLiteral("com.example.otheros")},
        {QStringLiteral("id"), QStringLiteral("com.example.otheros")},
        {QStringLiteral("name"), QStringLiteral("Other OS App")},
        {QStringLiteral("version"), QStringLiteral("1.0.0")},
        {QStringLiteral("type"), QStringLiteral("qml")},
        {QStringLiteral("entry"), QStringLiteral("main.qml")},
        {QStringLiteral("platforms"), QJsonArray{otherOs}},
    };
    QVERIFY(writeFile(QDir(otherDir).filePath(QStringLiteral("manifest.json")), QJsonDocument(otherManifest).toJson()));

    QVERIFY(writeFile(QDir(curDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QJsonObject curManifest = otherManifest;
    curManifest.insert(QStringLiteral("app_id"), QStringLiteral("com.example.curos"));
    curManifest.insert(QStringLiteral("id"), QStringLiteral("com.example.curos"));
    curManifest.insert(QStringLiteral("name"), QStringLiteral("Current OS App"));
    curManifest.insert(QStringLiteral("platforms"), QJsonArray{curOs});
    QVERIFY(writeFile(QDir(curDir).filePath(QStringLiteral("manifest.json")), QJsonDocument(curManifest).toJson()));

    const QVariantList installed = registry.listInstalledApps();
    bool sawOther = false;
    bool sawCurrent = false;
    for (const QVariant &item : installed) {
        const QString id = item.toMap().value(QStringLiteral("id")).toString();
        if (id == QStringLiteral("com.example.otheros")) sawOther = true;
        if (id == QStringLiteral("com.example.curos")) sawCurrent = true;
    }
    QVERIFY2(!sawOther, "App targeting another OS must NOT be shown on current OS");
    QVERIFY2(sawCurrent, "App targeting current OS must be shown on current OS");
}

void AppRegistryTest::officialCatalogAndPrefsCachesInvalidateOnContextAndMutators()
{
    QTemporaryDir officialRoot;
    QVERIFY(officialRoot.isValid());
    const QString normalDir = QDir(officialRoot.path()).filePath(QStringLiteral("mipo.demo"));
    const QString betaDir = QDir(officialRoot.path()).filePath(QStringLiteral("mipo.beta"));
    QVERIFY(writeFile(QDir(normalDir).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"mipo.demo","name":"Demo","version":"1.0.0","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(QDir(normalDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));
    QVERIFY(writeFile(QDir(betaDir).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"mipo.beta","name":"Beta","version":"1.0.0","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(QDir(betaDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));

    QTemporaryDir secondOfficialRoot;
    QVERIFY(secondOfficialRoot.isValid());
    const QString secondDir = QDir(secondOfficialRoot.path()).filePath(QStringLiteral("mipo.second"));
    QVERIFY(writeFile(QDir(secondDir).filePath(QStringLiteral("mipo-app.json")),
                      R"({"schema_version":2,"id":"mipo.second","name":"Second","version":"1.0.0","runtime":"qml","entry":"main.qml","official":true})"));
    QVERIFY(writeFile(QDir(secondDir).filePath(QStringLiteral("main.qml")), "import QtQuick 6.8\nItem {}\n"));

    qputenv("MIPO_OFFICIAL_APPS_DIR", QFile::encodeName(officialRoot.path()));
    AppRegistry registry;
    registry.setAccountContext(QStringLiteral("u-cache"), QStringLiteral("rootadmin"), true);
    QCOMPARE(registry.listOfficialCatalogApps().size(), 2);
    QCOMPARE(registry.listOfficialCatalogApps().size(), 2);

    // Changing MIPO_OFFICIAL_APPS_DIR must invalidate official catalog cache immediately.
    qputenv("MIPO_OFFICIAL_APPS_DIR", QFile::encodeName(secondOfficialRoot.path()));
    QCOMPARE(registry.listOfficialCatalogApps().size(), 1);

    // INI display prefs cache must invalidate immediately on setAppEnabled/setAppShownInLauncher/setLauncherAppOrder.
    QVERIFY(registry.isAppEnabled(QStringLiteral("mipo.demo")));
    QVERIFY(registry.setAppEnabled(QStringLiteral("mipo.demo"), false));
    QVERIFY(!registry.isAppEnabled(QStringLiteral("mipo.demo")));
    QVERIFY(registry.setAppEnabled(QStringLiteral("mipo.demo"), true));
    QVERIFY(registry.isAppEnabled(QStringLiteral("mipo.demo")));

    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
}

bool AppRegistryTest::writeFile(const QString &path, const QByteArray &content)
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

bool AppRegistryTest::writeManifest(const QString &directory, const QString &entry,
                                    const QJsonObject &automation,
                                    const QString &appId)
{
    QJsonObject manifest{{QStringLiteral("schema_version"), 1},
                         {QStringLiteral("id"), appId},
                         {QStringLiteral("name"), QStringLiteral("Local App")},
                         {QStringLiteral("version"), QStringLiteral("1.0.0")},
                         {QStringLiteral("entry"), entry}};
    if (!automation.isEmpty()) manifest.insert(QStringLiteral("automation"), automation);
    return writeFile(QDir(directory).filePath(QStringLiteral("mipo-app.json")), QJsonDocument(manifest).toJson());
}

QTEST_MAIN(AppRegistryTest)
