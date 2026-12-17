#include "windowcontroller.h"
#include "windowcontroller_platform.h"

#include <QGuiApplication>
#include <QQuickWindow>
#include <QSettings>
#include <QSignalSpy>
#include <QTest>
#include <QWindow>

class WindowControllerTest final : public QObject {
    Q_OBJECT

private slots:
    void requestActivationShowsHiddenWindow() {
        QQuickWindow window;
        window.setFlags(Qt::FramelessWindowHint | Qt::Window);
        window.resize(640, 480);

        WindowController controller;
        controller.attach(&window);
        window.hide();
        QVERIFY(!window.isVisible());

        QSignalSpy spy(&controller, &WindowController::activationRequested);
        controller.requestActivation(true);

        QCOMPARE(spy.count(), 1);
        QCOMPARE(spy.takeFirst().at(0).toBool(), true);
        QTRY_VERIFY(window.isVisible());
    }

    void minimizeAndBringToFrontRestoresWindow() {
        QQuickWindow window;
        window.setFlags(Qt::FramelessWindowHint | Qt::Window);
        window.resize(640, 480);

        WindowController controller;
        controller.attach(&window);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        QTest::qWait(150);

        controller.minimizeWindow(&window);
        const bool isCocoa = QGuiApplication::platformName() == QStringLiteral("cocoa");
        if (isCocoa) {
            QTRY_VERIFY_WITH_TIMEOUT(isMacNativeMinimized(&window), 3000);
        } else {
            QTest::qWait(50);
        }

        controller.bringToFront(&window);
        QTRY_VERIFY_WITH_TIMEOUT(
            window.isVisible() && window.visibility() != QWindow::Minimized && !isMacNativeMinimized(&window),
            2000
        );
    }

    void autoRefreshDefaultsOffAndPersists() {
        QSettings settings;
        const bool hadKey = settings.contains(QStringLiteral("general/autoRefreshEnabled"));
        const QVariant prev = settings.value(QStringLiteral("general/autoRefreshEnabled"));
        settings.remove(QStringLiteral("general/autoRefreshEnabled"));
        settings.sync();

        WindowController controller;
        QCOMPARE(controller.autoRefreshEnabled(), false);

        QSignalSpy spy(&controller, &WindowController::autoRefreshEnabledChanged);
        controller.setAutoRefreshEnabled(true);
        QCOMPARE(controller.autoRefreshEnabled(), true);
        QCOMPARE(spy.count(), 1);
        QCOMPARE(QSettings().value(QStringLiteral("general/autoRefreshEnabled")).toBool(), true);

        controller.setAutoRefreshEnabled(false);
        QCOMPARE(controller.autoRefreshEnabled(), false);
        QCOMPARE(spy.count(), 2);

        if (hadKey) {
            settings.setValue(QStringLiteral("general/autoRefreshEnabled"), prev);
        } else {
            settings.remove(QStringLiteral("general/autoRefreshEnabled"));
        }
        settings.sync();
    }

    void closeActionDefaultsToAskAndPersists() {
        QSettings settings;
        const bool hadKey = settings.contains(QStringLiteral("window/closeAction"));
        const QVariant prev = settings.value(QStringLiteral("window/closeAction"));
        settings.remove(QStringLiteral("window/closeAction"));
        settings.sync();

        WindowController controller;
        QCOMPARE(controller.closeAction(), QStringLiteral("ask"));

        QSignalSpy spy(&controller, &WindowController::closeActionChanged);
        controller.setCloseAction(QStringLiteral("tray"));
        QCOMPARE(controller.closeAction(), QStringLiteral("tray"));
        QCOMPARE(spy.count(), 1);
        QCOMPARE(QSettings().value(QStringLiteral("window/closeAction")).toString(), QStringLiteral("tray"));

        controller.setCloseAction(QStringLiteral("quit"));
        QCOMPARE(controller.closeAction(), QStringLiteral("quit"));
        QCOMPARE(spy.count(), 2);
        QCOMPARE(QSettings().value(QStringLiteral("window/closeAction")).toString(), QStringLiteral("quit"));

        controller.setCloseAction(QStringLiteral("invalid"));
        QCOMPARE(controller.closeAction(), QStringLiteral("ask"));
        QCOMPARE(spy.count(), 3);
        QCOMPARE(QSettings().value(QStringLiteral("window/closeAction")).toString(), QStringLiteral("ask"));

        if (hadKey) {
            settings.setValue(QStringLiteral("window/closeAction"), prev);
        } else {
            settings.remove(QStringLiteral("window/closeAction"));
        }
        settings.sync();
    }

    void doubleToggleMaximizeRestoresInitialGeometry() {
        QQuickWindow window;
        window.setFlags(Qt::FramelessWindowHint | Qt::Window);
        window.setMinimumSize(QSize(640, 480));
        window.resize(900, 620);

        WindowController controller;
        controller.attach(&window);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        QTest::qWait(150);

        const QRect initialGeom = window.geometry();
        QVERIFY(initialGeom.width() > 0 && initialGeom.height() > 0);

        // First double-click: expand to maximized
        controller.toggleMaximize(&window);
        QCOMPARE(controller.maximized(), true);
        QTest::qWait(80);

        // Second double-click: shrink back to exact initial size and position
        controller.toggleMaximize(&window);
        QCOMPARE(controller.maximized(), false);
        QTest::qWait(80);
        QCOMPARE(window.geometry(), initialGeom);

        // Auxiliary native window (e.g. OpenIDE peer window) also restores to its initial size independently
        QQuickWindow aux;
        aux.setFlags(Qt::Window);
        aux.setMinimumSize(QSize(640, 480));
        aux.setGeometry(QRect(120, 90, 860, 580));
        aux.show();
        QVERIFY(QTest::qWaitForWindowExposed(&aux));
        controller.rememberInitialGeometry(&aux);
        const QRect auxInitial = aux.geometry();

        controller.toggleMaximize(&aux);
        QTest::qWait(60);
        controller.toggleMaximize(&aux);
        QTest::qWait(60);
        QCOMPARE(aux.geometry(), auxInitial);
        QCOMPARE(controller.maximized(), false);
    }

#ifdef Q_OS_MACOS
    void macMinimizeRoutesToMenuBarTrayWhenEnabled() {
        QQuickWindow window;
        window.setFlags(Qt::FramelessWindowHint | Qt::Window);
        window.resize(900, 620);

        WindowController controller;
        controller.attach(&window);
        QSignalSpy spy(&controller, &WindowController::minimizeToTrayRequested);

        controller.setMinimizeToTrayOnMac(true);
        QCOMPARE(controller.minimizeToTrayOnMac(), true);
        controller.minimizeWindow(&window);
        QCOMPARE(spy.count(), 1);

        // Auxiliary window (e.g. OpenIDE peer window) must NOT hijack main tray minimize
        QQuickWindow aux;
        aux.setFlags(Qt::Window);
        aux.resize(800, 540);
        controller.minimizeWindow(&aux);
        QCOMPARE(spy.count(), 1);
    }

    void macMaximizedWindowKeepsRoundedCorners() {
        QQuickWindow window;
        window.setFlags(Qt::FramelessWindowHint | Qt::Window);
        window.resize(1024, 720);

        WindowController controller;
        controller.attach(&window);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));

        controller.toggleMaximize(&window);
        QCOMPARE(controller.maximized(), true);
        controller.updateWindowMask(&window);

        const QRegion mask = window.mask();
        QVERIFY(!mask.isEmpty());
        QVERIFY(!mask.contains(QPoint(0, 0)));
        QVERIFY(!mask.contains(QPoint(window.width() - 1, 0)));
        QVERIFY(!mask.contains(QPoint(0, window.height() - 1)));
        QVERIFY(!mask.contains(QPoint(window.width() - 1, window.height() - 1)));
        QVERIFY(mask.contains(QPoint(window.width() / 2, window.height() / 2)));

        controller.setFullScreen(true);
        QVERIFY(window.mask().isEmpty());
    }

    void macStatusTrayUses20ptIconAndLeftClickOpensWithoutPersistentMenu() {
        if (QGuiApplication::platformName() != QStringLiteral("cocoa")) {
            QSKIP("Native NSStatusItem verification requires the Cocoa platform plugin");
        }
        WindowController controller;
        controller.setMacTrayIcon(true,
                                  QStringLiteral("MIPO HUB"),
                                  QStringLiteral("打开 MIPO"),
                                  QStringLiteral("退出 MIPO"));
        QVERIFY(isMacStatusTrayVisible());
        QCOMPARE(macStatusTrayIconLogicalSize(), QSize(20, 20));
        QCOMPARE(macStatusTrayHasPersistentMenu(), false);

        QVariantList menuItems;
        menuItems.append(QVariantMap{
            {QStringLiteral("type"), QStringLiteral("item")},
            {QStringLiteral("title"), QStringLiteral("打开 MIPO")},
            {QStringLiteral("action"), QStringLiteral("open")}
        });
        menuItems.append(QVariantMap{
            {QStringLiteral("type"), QStringLiteral("header")},
            {QStringLiteral("title"), QStringLiteral("今天学了什么 · 今日 1")}
        });
        menuItems.append(QVariantMap{
            {QStringLiteral("type"), QStringLiteral("item")},
            {QStringLiteral("title"), QStringLiteral("[记忆] 菜单栏测试")},
            {QStringLiteral("action"), QStringLiteral("openMemoryItem")},
            {QStringLiteral("payload"), QVariantMap{{QStringLiteral("kind"), QStringLiteral("record")}}}
        });
        menuItems.append(QVariantMap{
            {QStringLiteral("type"), QStringLiteral("item")},
            {QStringLiteral("title"), QStringLiteral("openIDE")},
            {QStringLiteral("action"), QStringLiteral("openApp")},
            {QStringLiteral("accentColor"), QStringLiteral("#4F6EF7")},
            {QStringLiteral("badgeLetter"), QStringLiteral("O")},
            {QStringLiteral("payload"), QVariantMap{{QStringLiteral("appId"), QStringLiteral("mipo.openide")}}}
        });
        controller.setMacTrayMenuItems(menuItems);
        QCOMPARE(macStatusTrayMenuItemCount(), 4);
        QCOMPARE(macStatusTrayHasPersistentMenu(), false);

        QSignalSpy openSpy(&controller, &WindowController::macTrayOpenRequested);
        simulateMacStatusTrayLeftClick();
        QTRY_COMPARE_WITH_TIMEOUT(openSpy.count(), 1, 1000);
        QCOMPARE(macStatusTrayHasPersistentMenu(), false);

        controller.setMacTrayIcon(false, QString(), QString(), QString());
        QVERIFY(!isMacStatusTrayVisible());
    }
#endif

    void webClipboardPermissionDefaultsToAllowAndPersists()
    {
        QSettings settings;
        const QVariant prev = settings.value(QStringLiteral("general/webClipboardPermission"));
        settings.remove(QStringLiteral("general/webClipboardPermission"));
        settings.sync();

        WindowController c1;
        QCOMPARE(c1.webClipboardPermission(), QStringLiteral("allow"));

        QSignalSpy spy(&c1, &WindowController::webClipboardPermissionChanged);
        c1.setWebClipboardPermission(QStringLiteral("ask"));
        QCOMPARE(c1.webClipboardPermission(), QStringLiteral("ask"));
        QCOMPARE(spy.count(), 1);

        c1.setWebClipboardPermission(QStringLiteral("deny"));
        QCOMPARE(c1.webClipboardPermission(), QStringLiteral("deny"));
        QCOMPARE(spy.count(), 2);

        // Invalid values normalize safely back to default "allow"
        c1.setWebClipboardPermission(QStringLiteral("invalid-policy"));
        QCOMPARE(c1.webClipboardPermission(), QStringLiteral("allow"));
        QCOMPARE(spy.count(), 3);

        WindowController c2;
        QCOMPARE(c2.webClipboardPermission(), QStringLiteral("allow"));

        if (prev.isValid()) {
            settings.setValue(QStringLiteral("general/webClipboardPermission"), prev);
        } else {
            settings.remove(QStringLiteral("general/webClipboardPermission"));
        }
        settings.sync();
    }

    void beginnerGuideCompletedDefaultsFalseAndPersists()
    {
        QSettings settings;
        const bool hadKey = settings.contains(QStringLiteral("onboarding/beginnerGuideCompleted"));
        const QVariant prev = settings.value(QStringLiteral("onboarding/beginnerGuideCompleted"));
        settings.remove(QStringLiteral("onboarding/beginnerGuideCompleted"));
        settings.sync();

        WindowController c1;
        QCOMPARE(c1.beginnerGuideCompleted(), false);

        QSignalSpy spy(&c1, &WindowController::beginnerGuideCompletedChanged);
        c1.setBeginnerGuideCompleted(true);
        QCOMPARE(c1.beginnerGuideCompleted(), true);
        QCOMPARE(spy.count(), 1);

        WindowController c2;
        QCOMPARE(c2.beginnerGuideCompleted(), true);

        if (hadKey) {
            settings.setValue(QStringLiteral("onboarding/beginnerGuideCompleted"), prev);
        } else {
            settings.remove(QStringLiteral("onboarding/beginnerGuideCompleted"));
        }
        settings.sync();
    }

    void idleTimerAndInitialLaunchModeBehaveCleanly()
    {
        WindowController controller;
        QCOMPARE(controller.initialLaunchMode(), QStringLiteral("normal"));
        QCOMPARE(controller.shouldSuppressInitialActivation(), false);

        controller.setInitialLaunchMode(QStringLiteral("MINIMIZED"));
        QCOMPARE(controller.initialLaunchMode(), QStringLiteral("minimized"));
        QCOMPARE(controller.shouldSuppressInitialActivation(), true);

        controller.setInitialLaunchMode(QStringLiteral("tray"));
        QCOMPARE(controller.initialLaunchMode(), QStringLiteral("tray"));
        QCOMPARE(controller.shouldSuppressInitialActivation(), true);

        controller.setInitialLaunchMode(QStringLiteral("invalid"));
        QCOMPARE(controller.initialLaunchMode(), QStringLiteral("normal"));
        QCOMPARE(controller.shouldSuppressInitialActivation(), false);

        controller.noteUserActivity();
        QTest::qWait(40);
        QVERIFY(controller.userIdleMs() >= 0);
        controller.noteUserActivity();
        QVERIFY(controller.userIdleMs() < 200);
    }

    void refreshCloseActionSyncsAcrossInstances()
    {
        QSettings settings;
        const bool hadKey = settings.contains(QStringLiteral("window/closeAction"));
        const QVariant prev = settings.value(QStringLiteral("window/closeAction"));
        settings.setValue(QStringLiteral("window/closeAction"), QStringLiteral("ask"));
        settings.sync();

        WindowController mainCtrl;
        WindowController standaloneCtrl;
        QCOMPARE(mainCtrl.closeAction(), QStringLiteral("ask"));
        QCOMPARE(standaloneCtrl.closeAction(), QStringLiteral("ask"));

        // Main app changes closeAction to "tray" while standalone sub-app is already open
        mainCtrl.setCloseAction(QStringLiteral("tray"));
        QSignalSpy spy(&standaloneCtrl, &WindowController::closeActionChanged);
        QCOMPARE(standaloneCtrl.refreshCloseAction(), QStringLiteral("tray"));
        QCOMPARE(standaloneCtrl.closeAction(), QStringLiteral("tray"));
        QCOMPARE(spy.count(), 1);

        // Main app switches to "quit"
        mainCtrl.setCloseAction(QStringLiteral("quit"));
        QCOMPARE(standaloneCtrl.refreshCloseAction(), QStringLiteral("quit"));
        QCOMPARE(spy.count(), 2);

        if (hadKey) {
            settings.setValue(QStringLiteral("window/closeAction"), prev);
        } else {
            settings.remove(QStringLiteral("window/closeAction"));
        }
        settings.sync();
    }

    void externalAppCloseActionAndMinimizeToTrayPolicyWork()
    {
        QSettings settings;
        const bool hadKey = settings.contains(QStringLiteral("window/externalAppCloseAction"));
        const QVariant prev = settings.value(QStringLiteral("window/externalAppCloseAction"));
        settings.remove(QStringLiteral("window/externalAppCloseAction"));
        settings.sync();

        WindowController mainCtrl;
        WindowController externalCtrl;
        QCOMPARE(mainCtrl.externalAppCloseAction(), QStringLiteral("ask"));
        QCOMPARE(externalCtrl.externalAppCloseAction(), QStringLiteral("ask"));
        QCOMPARE(externalCtrl.minimizeToTrayOnMinimize(), false);

        // "tray" normalizes to "minimize" and syncs across instances
        mainCtrl.setExternalAppCloseAction(QStringLiteral("tray"));
        QCOMPARE(mainCtrl.externalAppCloseAction(), QStringLiteral("minimize"));
        QSignalSpy extSpy(&externalCtrl, &WindowController::externalAppCloseActionChanged);
        QCOMPARE(externalCtrl.refreshExternalAppCloseAction(), QStringLiteral("minimize"));
        QCOMPARE(extSpy.count(), 1);

        // "quit" persists cleanly and invalid values fall back to "ask"
        externalCtrl.setExternalAppCloseAction(QStringLiteral("quit"));
        QCOMPARE(mainCtrl.refreshExternalAppCloseAction(), QStringLiteral("quit"));
        mainCtrl.setExternalAppCloseAction(QStringLiteral("bogus"));
        QCOMPARE(mainCtrl.externalAppCloseAction(), QStringLiteral("ask"));

        // Toggling minimizeToTrayOnMinimize emits change signal cleanly
        QSignalSpy minSpy(&externalCtrl, &WindowController::minimizeToTrayOnMinimizeChanged);
        externalCtrl.setMinimizeToTrayOnMinimize(true);
        QCOMPARE(externalCtrl.minimizeToTrayOnMinimize(), true);
        QCOMPARE(minSpy.count(), 1);
        externalCtrl.setMinimizeToTrayOnMinimize(false);
        QCOMPARE(externalCtrl.minimizeToTrayOnMinimize(), false);
        QCOMPARE(minSpy.count(), 2);

        if (hadKey) {
            settings.setValue(QStringLiteral("window/externalAppCloseAction"), prev);
        } else {
            settings.remove(QStringLiteral("window/externalAppCloseAction"));
        }
        settings.sync();
    }
};

QTEST_MAIN(WindowControllerTest)

#include "windowcontroller_test.moc"
