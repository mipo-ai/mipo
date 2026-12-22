#include "appregistry.h"
#include "cadviewport.h"
#include "sidecarmanager.h"

#include <QDir>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <cmath>

class CadKernelTest final : public QObject {
    Q_OBJECT

    QTemporaryDir m_dataRoot;
    AppRegistry *m_reg = nullptr;
    SidecarManager *m_sc = nullptr;

    QVariantMap callSc(const QString &method, const QVariantMap &params = {}, int timeoutMs = 20000)
    {
        const QVariantMap reply = m_sc->call(QStringLiteral("mipo.solidcraft"), method, params, timeoutMs);
        Q_ASSERT_X(reply.value(QStringLiteral("ok")).toBool(), "callSc",
                   qPrintable(reply.value(QStringLiteral("message")).toString()));
        return reply.value(QStringLiteral("result")).toMap();
    }

private slots:
    void initTestCase()
    {
        QStandardPaths::setTestModeEnabled(true);
        QVERIFY(m_dataRoot.isValid());
        qputenv("MIPO_DATA_ROOT", m_dataRoot.path().toUtf8());
#ifdef MIPO_OFFICIAL_APPS_SOURCE_DIR
        qputenv("MIPO_OFFICIAL_APPS_DIR", QByteArrayLiteral(MIPO_OFFICIAL_APPS_SOURCE_DIR));
#elif defined(QT_TESTCASE_SOURCEDIR)
        if (qEnvironmentVariableIsEmpty("MIPO_OFFICIAL_APPS_DIR")) {
            qputenv("MIPO_OFFICIAL_APPS_DIR", (QStringLiteral(QT_TESTCASE_SOURCEDIR) + QStringLiteral("/apps")).toUtf8());
        }
#endif
        m_reg = new AppRegistry(this);
        const QVariantMap inst = m_reg->installOfficialApp(QStringLiteral("mipo.solidcraft"));
        QVERIFY2(inst.value(QStringLiteral("ok")).toBool(),
                 qPrintable(inst.value(QStringLiteral("message")).toString()));
        m_sc = qobject_cast<SidecarManager *>(m_reg->sidecarManager());
        QVERIFY(m_sc != nullptr);
        QVERIFY(m_sc->hasSidecar(QStringLiteral("mipo.solidcraft")));
    }

    void cleanupTestCase()
    {
        if (m_sc) m_sc->stopAll();
    }

    void evaluatesParametricExpressionsAndCyclesSafely()
    {
        const QVariantMap params{
            {QStringLiteral("outer_d"), 96.0},
            {QStringLiteral("half_d"), QStringLiteral("outer_d / 2")},
            {QStringLiteral("cyc_a"), QStringLiteral("cyc_b + 1")},
            {QStringLiteral("cyc_b"), QStringLiteral("cyc_a + 1")},
        };

        const QVariantMap r1 = callSc(QStringLiteral("evaluateExpression"),
                                      {{QStringLiteral("expr"), QStringLiteral("half_d + 12 * 2")},
                                       {QStringLiteral("parameters"), params}});
        QVERIFY(r1.value(QStringLiteral("ok")).toBool());
        QCOMPARE(r1.value(QStringLiteral("value")).toDouble(), 72.0);

        const QVariantMap r2 = callSc(QStringLiteral("evaluateExpression"),
                                      {{QStringLiteral("expr"), QStringLiteral("max(10, sqrt(144)) + min(3, 7)")},
                                       {QStringLiteral("parameters"), params}});
        QVERIFY(r2.value(QStringLiteral("ok")).toBool());
        QCOMPARE(std::round(r2.value(QStringLiteral("value")).toDouble()), 15.0);

        const QVariantMap r3 = callSc(QStringLiteral("evaluateExpression"),
                                      {{QStringLiteral("expr"), QStringLiteral("sin(30) * 100")},
                                       {QStringLiteral("parameters"), params}});
        QVERIFY(r3.value(QStringLiteral("ok")).toBool());
        QCOMPARE(std::round(r3.value(QStringLiteral("value")).toDouble()), 50.0);

        const QVariantMap r4 = callSc(QStringLiteral("evaluateExpression"),
                                      {{QStringLiteral("expr"), QStringLiteral("cyc_a")},
                                       {QStringLiteral("parameters"), params}});
        QVERIFY(!r4.value(QStringLiteral("ok")).toBool());
    }

    void evaluatesAllBuiltInPresetsWithoutWarningsAndPopulatesViewport()
    {
        CadViewport viewport;
        for (const QString &name : {QStringLiteral("flange"), QStringLiteral("bracket"),
                                    QStringLiteral("enclosure"), QStringLiteral("pulley")}) {
            const QVariantMap preset = callSc(QStringLiteral("presetDocument"),
                                              {{QStringLiteral("name"), name},
                                               {QStringLiteral("includeScene"), true}});
            const QVariantMap scene = preset.value(QStringLiteral("scene")).toMap();
            const QVariantList warns = scene.value(QStringLiteral("warnings")).toList();
            QVERIFY2(warns.isEmpty(), qPrintable(name));
            const QVariantList bodies = scene.value(QStringLiteral("bodies")).toList();
            QCOMPARE(bodies.size(), 1);
            const QVariantMap b = bodies.first().toMap();
            QVERIFY2(b.value(QStringLiteral("volumeMm3")).toDouble() > 1000.0, qPrintable(name));
            QVERIFY2(b.value(QStringLiteral("areaMm2")).toDouble() > 500.0, qPrintable(name));
            QVERIFY2(b.value(QStringLiteral("edgeCount")).toInt() > 0, qPrintable(name));
            const QVariantList sz = b.value(QStringLiteral("size")).toList();
            QVERIFY2(sz.size() == 3 && sz[0].toDouble() > 0 && sz[1].toDouble() > 0 && sz[2].toDouble() > 0, qPrintable(name));

            // Feed binary base64 scene straight into generic CadViewport and verify decode.
            viewport.setDocument(preset.value(QStringLiteral("document")).toMap());
            viewport.setEvaluatedScene(scene);
            QCOMPARE(viewport.evaluatedBodies().size(), 1);
            QCOMPARE(viewport.evaluatedBodies().first().toMap().value(QStringLiteral("triangles")).toInt(),
                     b.value(QStringLiteral("triangles")).toInt());
        }

        const QVariantMap empty = callSc(QStringLiteral("presetDocument"),
                                         {{QStringLiteral("name"), QStringLiteral("empty")},
                                          {QStringLiteral("includeScene"), true}});
        const QVariantMap emptyScene = empty.value(QStringLiteral("scene")).toMap();
        QVERIFY(emptyScene.value(QStringLiteral("warnings")).toList().isEmpty());
        QCOMPARE(emptyScene.value(QStringLiteral("bodies")).toList().size(), 0);
    }

    void csgThroughHoleVolumeMatchesAnalyticWithinFourPercent()
    {
        const QVariantMap doc{
            {QStringLiteral("features"), QVariantList{
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("b1")},
                    {QStringLiteral("type"), QStringLiteral("box")},
                    {QStringLiteral("w"), 20.0},
                    {QStringLiteral("d"), 20.0},
                    {QStringLiteral("h"), 20.0},
                    {QStringLiteral("cz"), 10.0},
                },
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("h1")},
                    {QStringLiteral("type"), QStringLiteral("hole")},
                    {QStringLiteral("holeType"), QStringLiteral("through")},
                    {QStringLiteral("face"), QStringLiteral("top")},
                    {QStringLiteral("diameter"), 10.0},
                },
            }},
        };

        const QVariantMap res = callSc(QStringLiteral("evaluateDocument"),
                                       {{QStringLiteral("document"), doc},
                                        {QStringLiteral("includeGeometry"), false}});
        QVERIFY(res.value(QStringLiteral("warnings")).toList().isEmpty());
        const QVariantList bodies = res.value(QStringLiteral("bodies")).toList();
        QCOMPARE(bodies.size(), 1);
        const double expected = 20.0 * 20.0 * 20.0 - M_PI * 5.0 * 5.0 * 20.0;
        const double actual = bodies.first().toMap().value(QStringLiteral("volumeMm3")).toDouble();
        const double relErr = std::abs(actual - expected) / expected;
        QVERIFY2(relErr < 0.04, qPrintable(QStringLiteral("actual=%1 expected=%2").arg(actual).arg(expected)));
    }

    void shellHollowingAndRevolveAndMirrorAndPatternsWork()
    {
        const QVariantMap doc{
            {QStringLiteral("features"), QVariantList{
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("b1")},
                    {QStringLiteral("type"), QStringLiteral("box")},
                    {QStringLiteral("w"), 40.0},
                    {QStringLiteral("d"), 40.0},
                    {QStringLiteral("h"), 20.0},
                    {QStringLiteral("cz"), 10.0},
                },
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("s1")},
                    {QStringLiteral("type"), QStringLiteral("shell")},
                    {QStringLiteral("wallThickness"), 3.0},
                    {QStringLiteral("openFace"), QStringLiteral("top")},
                },
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("lp1")},
                    {QStringLiteral("type"), QStringLiteral("linear_pattern")},
                    {QStringLiteral("countX"), 2},
                    {QStringLiteral("spacingX"), 50.0},
                    {QStringLiteral("mergeBodies"), false},
                },
                QVariantMap{
                    {QStringLiteral("id"), QStringLiteral("m1")},
                    {QStringLiteral("type"), QStringLiteral("mirror")},
                    {QStringLiteral("plane"), QStringLiteral("XZ")},
                    {QStringLiteral("planeOffset"), 40.0},
                    {QStringLiteral("keepOriginal"), true},
                    {QStringLiteral("mergeBodies"), false},
                },
            }},
        };

        const QVariantMap res = callSc(QStringLiteral("evaluateDocument"),
                                       {{QStringLiteral("document"), doc},
                                        {QStringLiteral("includeGeometry"), false}});
        QVERIFY(res.value(QStringLiteral("warnings")).toList().isEmpty());
        const QVariantList bodies = res.value(QStringLiteral("bodies")).toList();
        QCOMPARE(bodies.size(), 3);
        const double expectedShell = 32000.0 - 34.0 * 34.0 * 17.0;
        for (const QVariant &bv : bodies) {
            const double vol = bv.toMap().value(QStringLiteral("volumeMm3")).toDouble();
            QVERIFY(std::abs(vol - expectedShell) < 50.0);
        }
    }

    void rollbackAndSuppressionControlTimelineDeterministically()
    {
        QVariantMap doc = callSc(QStringLiteral("presetDocument"),
                                 {{QStringLiteral("name"), QStringLiteral("flange")}})
                              .value(QStringLiteral("document")).toMap();
        const double fullVol = callSc(QStringLiteral("evaluateDocument"),
                                      {{QStringLiteral("document"), doc}, {QStringLiteral("includeGeometry"), false}})
                                   .value(QStringLiteral("bodies")).toList().first().toMap()
                                   .value(QStringLiteral("volumeMm3")).toDouble();

        doc.insert(QStringLiteral("rollbackIndex"), 1);
        const QVariantList rolledBodies = callSc(QStringLiteral("evaluateDocument"),
                                                 {{QStringLiteral("document"), doc}, {QStringLiteral("includeGeometry"), false}})
                                              .value(QStringLiteral("bodies")).toList();
        QCOMPARE(rolledBodies.size(), 1);
        QVERIFY(rolledBodies.first().toMap().value(QStringLiteral("volumeMm3")).toDouble() < fullVol - 5000.0);

        doc.insert(QStringLiteral("rollbackIndex"), -1);
        QVariantList features = doc.value(QStringLiteral("features")).toList();
        for (int i = 0; i < features.size(); ++i) {
            QVariantMap fm = features[i].toMap();
            if (fm.value(QStringLiteral("id")).toString() == QStringLiteral("f5")) {
                fm.insert(QStringLiteral("suppressed"), true);
                features[i] = fm;
            }
        }
        doc.insert(QStringLiteral("features"), features);
        const double noHolesVol = callSc(QStringLiteral("evaluateDocument"),
                                         {{QStringLiteral("document"), doc}, {QStringLiteral("includeGeometry"), false}})
                                      .value(QStringLiteral("bodies")).toList().first().toMap()
                                      .value(QStringLiteral("volumeMm3")).toDouble();
        QVERIFY(noHolesVol > fullVol + 1500.0);
    }

    void stlObjStepExportAndImportRoundTrip()
    {
        const QVariantMap preset = callSc(QStringLiteral("presetDocument"),
                                          {{QStringLiteral("name"), QStringLiteral("bracket")},
                                           {QStringLiteral("includeScene"), true}});
        const QVariantMap doc = preset.value(QStringLiteral("document")).toMap();
        const int triCount = preset.value(QStringLiteral("scene")).toMap()
                                 .value(QStringLiteral("bodies")).toList().first().toMap()
                                 .value(QStringLiteral("triangles")).toInt();

        const QString stl = callSc(QStringLiteral("exportStl"),
                                   {{QStringLiteral("document"), doc}, {QStringLiteral("solidName"), QStringLiteral("Bracket")}})
                                .value(QStringLiteral("content")).toString();
        QVERIFY(stl.startsWith(QStringLiteral("solid Bracket")));
        QVERIFY(stl.contains(QStringLiteral("facet normal")));
        QVERIFY(stl.contains(QStringLiteral("endsolid Bracket")));

        const QString obj = callSc(QStringLiteral("exportObj"), {{QStringLiteral("document"), doc}})
                                .value(QStringLiteral("content")).toString();
        QVERIFY(obj.contains(QStringLiteral("v ")));
        QVERIFY(obj.contains(QStringLiteral("f ")));

        const QString step = callSc(QStringLiteral("exportStep"),
                                    {{QStringLiteral("document"), doc}, {QStringLiteral("modelName"), QStringLiteral("Bracket")}})
                                 .value(QStringLiteral("content")).toString();
        QVERIFY(step.startsWith(QStringLiteral("ISO-10303-21;")));
        QVERIFY(step.contains(QStringLiteral("CLOSED_SHELL")));
        QVERIFY(step.contains(QStringLiteral("MANIFOLD_SOLID_BREP")));

        const QVariantMap parsedStl = callSc(QStringLiteral("parseImportedMesh"),
                                             {{QStringLiteral("filename"), QStringLiteral("test.stl")},
                                              {QStringLiteral("content"), stl}});
        QVERIFY(parsedStl.value(QStringLiteral("ok")).toBool());
        QCOMPARE(parsedStl.value(QStringLiteral("triangleCount")).toInt(), triCount);

        const QVariantMap parsedObj = callSc(QStringLiteral("parseImportedMesh"),
                                             {{QStringLiteral("filename"), QStringLiteral("test.obj")},
                                              {QStringLiteral("content"), obj}});
        QVERIFY(parsedObj.value(QStringLiteral("ok")).toBool());
        QCOMPARE(parsedObj.value(QStringLiteral("triangleCount")).toInt(), triCount);
    }

    void declarativeJsonCommandLayerUpdatesParametersAndFeatures()
    {
        const QVariantMap preset = callSc(QStringLiteral("presetDocument"),
                                          {{QStringLiteral("name"), QStringLiteral("flange")},
                                           {QStringLiteral("includeScene"), true}});
        const QVariantMap base = preset.value(QStringLiteral("document")).toMap();
        const double origVol = preset.value(QStringLiteral("scene")).toMap()
                                   .value(QStringLiteral("bodies")).toList().first().toMap()
                                   .value(QStringLiteral("volumeMm3")).toDouble();

        const QVariantMap reply = callSc(QStringLiteral("executeCommand"), {
            {QStringLiteral("document"), base},
            {QStringLiteral("jsonText"), QStringLiteral(R"([
                {"op": "set_param", "name": "outer_d", "value": 120},
                {"op": "set_param", "name": "bolt_count", "value": 8}
            ])")},
            {QStringLiteral("includeScene"), false}
        });
        QVERIFY(reply.value(QStringLiteral("ok")).toBool());
        const double newVol = reply.value(QStringLiteral("metrics")).toMap().value(QStringLiteral("volumeMm3")).toDouble();
        QVERIFY(newVol > origVol * 1.25);
    }
};

QTEST_MAIN(CadKernelTest)
#include "cadkernel_test.moc"
