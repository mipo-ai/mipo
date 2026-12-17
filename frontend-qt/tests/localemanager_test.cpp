#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QtTest>
#include <memory>

#include "localemanager.h"
#include "mipo_i18n.h"

class LocaleManagerTest final : public QObject {
    Q_OBJECT

private slots:
    void translatesErrorsAndReturnMessagesAcrossLocales()
    {
        LocaleManager mgr;

        // 1. Chinese (zh-CN) translates raw English host errors & error codes
        mgr.setLanguage(QStringLiteral("zh-CN"));
        QVERIFY(mgr.translateMessage(QStringLiteral("PACKAGE_INVALID"),
            QStringLiteral("App package contains an unsupported number of files"))
            .contains(QStringLiteral("文件数量超出系统限制")));
        QVERIFY(mgr.translateMessage(QStringLiteral("NO_UPDATE"),
            QStringLiteral("The installed app is already current"))
            .contains(QStringLiteral("仅版本号升级时允许更新")));
        QVERIFY(mgr.translateMessage(QStringLiteral("AUTH_REQUIRED"), QString())
            .contains(QStringLiteral("重新登录")));
        QVERIFY(mgr.translateMessage(QStringLiteral("METHOD_NOT_FOUND"),
            QStringLiteral("Unknown host method"))
            .contains(QStringLiteral("不支持此接口方法")));
        QVERIFY(mgr.translateMessage(QString(), QStringLiteral("Unknown host method"))
            .contains(QStringLiteral("不支持此接口方法")));
        QVERIFY(mgr.translateMessage(QStringLiteral("VAULT_ERROR"), QString())
            .contains(QStringLiteral("加密记忆库")));
        QVERIFY(mgr.translateMessage(QStringLiteral("ORIGIN_OFFLINE"),
            QStringLiteral("Local origin computer is offline"))
            .contains(QStringLiteral("源端服务器当前离线")));
        QVERIFY(mgr.translateMessage(QString(),
            QStringLiteral("Local origin computer is offline"))
            .contains(QStringLiteral("源端服务器当前离线")));

        // 2. English (en-US) translates Chinese return notices, error codes, and dynamic patterns
        mgr.setLanguage(QStringLiteral("en-US"));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("个人资料已保存")),
                 QStringLiteral("Profile saved"));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("记忆已保存")),
                 QStringLiteral("Memory saved"));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("应用安装完成")),
                 QStringLiteral("App installed successfully"));
        QCOMPARE(mgr.translateMessage(QStringLiteral("NO_UPDATE"),
            QStringLiteral("当前已是最新版本，仅版本号升级时允许更新")),
                 QStringLiteral("This app is already up to date. Updates require a newer version number."));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("双向同步完成：拉取 3 条，上传 2 条")),
                 QStringLiteral("Two-way sync complete: pulled 3, pushed 2"));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("发现 MIPO HUB 主应用新版本 v2.0.1，点击顶部通知可一键更新")),
                 QStringLiteral("New MIPO HUB update v2.0.1 available. Click notifications to update."));

        // 3. Japanese (ja) & Traditional Chinese (zh-TW) & other locales return localized catalog & messages
        mgr.setLanguage(QStringLiteral("ja"));
        QVERIFY(mgr.translateMessage(QString(), QStringLiteral("记忆已保存")).contains(QStringLiteral("記憶を保存")));
        QCOMPARE(mgr.catalog().value(QStringLiteral("settings.nav.updates")).toString(),
                 QStringLiteral("ソフトウェア更新"));

        mgr.setLanguage(QStringLiteral("zh-TW"));
        QCOMPARE(mgr.translateMessage(QString(), QStringLiteral("个人资料已保存")),
                 QStringLiteral("個人資料已儲存"));
        QCOMPARE(mgr.catalog().value(QStringLiteral("settings.nav.appearance")).toString(),
                 QStringLiteral("外觀與顯示"));

        // 4. All 10 supported locales provide non-empty settings navigation labels and error translations
        const QStringList allLocales{
            QStringLiteral("zh-CN"), QStringLiteral("zh-TW"), QStringLiteral("en-US"),
            QStringLiteral("ja"), QStringLiteral("ko"), QStringLiteral("fr"),
            QStringLiteral("de"), QStringLiteral("es"), QStringLiteral("pt-BR"),
            QStringLiteral("ru")
        };
        for (const QString &lang : allLocales) {
            mgr.setLanguage(lang);
            QCOMPARE(mipoCurrentLanguage(), lang);
            const QVariantMap cat = mgr.catalog();
            QVERIFY2(!cat.value(QStringLiteral("settings.nav.appearance")).toString().isEmpty(), qPrintable(lang));
            QVERIFY2(!cat.value(QStringLiteral("settings.nav.updates")).toString().isEmpty(), qPrintable(lang));
            QVERIFY2(!mgr.translateMessage(QStringLiteral("DOWNLOAD_FAILED"), QString()).isEmpty(), qPrintable(lang));
            QVERIFY2(!mgr.translateMessage(QString(), QStringLiteral("应用安装完成")).isEmpty(), qPrintable(lang));

            // 5. Full 10-language QRC JSON bundle works via both LocaleManager::t() and QCoreApplication::translate / mipoTr()
            const QString translatedStudio = mipoTr(QStringLiteral("云端算力工坊"));
            QVERIFY2(!translatedStudio.isEmpty(), qPrintable(lang));
            QCOMPARE(translatedStudio, mgr.t(QStringLiteral("云端算力工坊")));
            const QString translatedLoad = mipoTr(QStringLiteral("已加载 %1 / %2 条")).arg(3).arg(10);
            QVERIFY2(translatedLoad.contains(QStringLiteral("3")) && translatedLoad.contains(QStringLiteral("10")), qPrintable(lang));
            if (lang != QStringLiteral("zh-CN")) {
                QVERIFY2(translatedStudio != QStringLiteral("云端算力工坊"), qPrintable(lang));
                // Verify catalog entries beyond hardcoded overrides are also localized (not stuck in English)
                const QString curated = cat.value(QStringLiteral("skills.catalogTitle")).toString();
                QVERIFY2(!curated.isEmpty(), qPrintable(lang));
                if (lang != QStringLiteral("en-US")) {
                    QVERIFY2(curated != QStringLiteral("Featured skills"), qPrintable(lang));
                }
            }
        }
    }

    void liveQmlRetranslateUpdatesBindingsAcrossAllLocales()
    {
        LocaleManager mgr;
        mgr.setLanguage(QStringLiteral("zh-CN"));

        QQmlEngine engine;
        engine.rootContext()->setContextProperty(QStringLiteral("localeManager"), &mgr);
        QObject::connect(&mgr, &LocaleManager::languageChanged, &engine, &QQmlEngine::retranslate);

        QQmlComponent comp(&engine);
        comp.setData(
            "import QtQuick 6.8\n"
            "QtObject {\n"
            "    property string directLabel: qsTr(\"云端算力工坊\")\n"
            "    property string argLabel: qsTr(\"已加载 %1 / %2 条\").arg(3).arg(10)\n"
            "    property string catLabel: localeManager.catalog[\"nav.market\"] || \"\"\n"
            "    function helperTr(s) { return typeof qsTr === \"function\" ? qsTr(s) : s; }\n"
            "    property string fnLabel: helperTr(\"应用市场\")\n"
            "}\n",
            QUrl(QStringLiteral("qrc:/test_i18n_live.qml")));
        QVERIFY2(comp.isReady(), qPrintable(comp.errorString()));
        std::unique_ptr<QObject> obj(comp.create());
        QVERIFY(obj != nullptr);

        QCOMPARE(obj->property("directLabel").toString(), QStringLiteral("云端算力工坊"));
        QCOMPARE(obj->property("fnLabel").toString(), QStringLiteral("应用市场"));

        for (const QString &lang : {QStringLiteral("en-US"), QStringLiteral("ja"), QStringLiteral("ko"),
                                    QStringLiteral("fr"), QStringLiteral("de"), QStringLiteral("es"),
                                    QStringLiteral("pt-BR"), QStringLiteral("ru"), QStringLiteral("zh-TW")}) {
            mgr.setLanguage(lang);
            QCOMPARE(obj->property("directLabel").toString(), mgr.t(QStringLiteral("云端算力工坊")));
            QVERIFY2(obj->property("directLabel").toString() != QStringLiteral("云端算力工坊"), qPrintable(lang));
            QCOMPARE(obj->property("fnLabel").toString(), mgr.t(QStringLiteral("应用市场")));
            QVERIFY2(obj->property("fnLabel").toString() != QStringLiteral("应用市场"), qPrintable(lang));
            const QString argText = obj->property("argLabel").toString();
            QVERIFY2(argText.contains(QStringLiteral("3")) && argText.contains(QStringLiteral("10")), qPrintable(lang));
            QVERIFY2(!obj->property("catLabel").toString().isEmpty(), qPrintable(lang));
        }

        // Switching back to zh-CN restores canonical Simplified Chinese live
        mgr.setLanguage(QStringLiteral("zh-CN"));
        QCOMPARE(obj->property("directLabel").toString(), QStringLiteral("云端算力工坊"));
        QCOMPARE(obj->property("fnLabel").toString(), QStringLiteral("应用市场"));
    }

    void loadsPerPackageSubAppI18nOverlaysDynamically()
    {
        QTemporaryDir pkgDir;
        QVERIFY(pkgDir.isValid());
        const QString i18nDir = QDir(pkgDir.path()).filePath(QStringLiteral("i18n"));
        QVERIFY(QDir().mkpath(i18nDir));
        {
            QFile f(QDir(i18nDir).filePath(QStringLiteral("en-US.json")));
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("{\"测试子应用独立文案\":\"Sub-App External Overlay Copy\"}");
        }
        {
            QFile f(QDir(i18nDir).filePath(QStringLiteral("ja.json")));
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("{\"测试子应用独立文案\":\"サブアプリ独自翻訳テキスト\"}");
        }

        LocaleManager mgr;
        mgr.setLanguage(QStringLiteral("en-US"));
        QCOMPARE(mipoTr(QStringLiteral("测试子应用独立文案")), QStringLiteral("测试子应用独立文案"));

        QVERIFY(mgr.registerAppTranslations(QStringLiteral("com.test.overlay"), pkgDir.path()));
        QCOMPARE(mipoTr(QStringLiteral("测试子应用独立文案")), QStringLiteral("Sub-App External Overlay Copy"));
        QCOMPARE(mgr.t(QStringLiteral("测试子应用独立文案")), QStringLiteral("Sub-App External Overlay Copy"));

        mgr.setLanguage(QStringLiteral("ja"));
        QCOMPARE(mipoTr(QStringLiteral("测试子应用独立文案")), QStringLiteral("サブアプリ独自翻訳テキスト"));

        mgr.unregisterAppTranslations(QStringLiteral("com.test.overlay"));
        QCOMPARE(mipoTr(QStringLiteral("测试子应用独立文案")), QStringLiteral("测试子应用独立文案"));
    }
};

QTEST_MAIN(LocaleManagerTest)
#include "localemanager_test.moc"
