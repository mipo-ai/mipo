#include "graphview.h"
#include "theme.h"

#include <QGuiApplication>
#include <QElapsedTimer>
#include <QImage>
#include <QDebug>
#include <QFile>
#include <QJSEngine>
#include <QPainter>
#include <QMouseEvent>
#include <QSignalSpy>
#include <QTest>
#include <numeric>
#include <QtMath>

class GraphViewTest final : public QObject {
    Q_OBJECT

private slots:
    void storesGraphDataAndZoom() {
        GraphView view;
        const QVariantMap node{{QStringLiteral("id"), QStringLiteral("record:1")},
                               {QStringLiteral("label"), QStringLiteral("真实记忆")}};
        view.setNodes({node});
        view.setEdges({QVariantMap{{QStringLiteral("from"), QStringLiteral("record:1")},
                                   {QStringLiteral("to"), QStringLiteral("task:1")}}});

        QCOMPARE(view.nodes().size(), 1);
        QCOMPARE(view.edges().size(), 1);
        QCOMPARE(view.selectedId(), QString());

        view.zoomIn();
        QVERIFY(view.zoom() > 1.0);
        view.zoomOut();
        view.centerView();
        QCOMPARE(view.zoom(), 1.0);
    }

    void exposes3dInteractionModes() {
        GraphView view;
        view.setNodes({QVariantMap{{QStringLiteral("id"), QStringLiteral("record:1")},
                                   {QStringLiteral("x"), 0.2},
                                   {QStringLiteral("y"), 0.3},
                                   {QStringLiteral("z"), 0.8}}});
        QVERIFY(view.autoRotate());
        view.setHoveredKind(QStringLiteral("task"));
        QVERIFY(view.autoRotate());
        view.setHoveredKind(QString());
        QVERIFY(view.autoRotate());
        view.setSelectedId(QStringLiteral("record:1"));
        QVERIFY(view.autoRotate());
        view.setSearchQuery(QStringLiteral("record"));
        QVERIFY(view.autoRotate());
        view.setSearchQuery(QString());
        view.toggleLocalMode();
        QVERIFY(view.localMode());
        QVERIFY(view.autoRotate());
        view.centerView();
        QVERIFY(!view.localMode());
        QVERIFY(view.autoRotate());
        // Only explicit manual toggle or setAutoRotate(false) pauses rotation.
        view.toggleAutoRotate();
        QVERIFY(!view.autoRotate());
        view.setSelectedId(QString());
        QVERIFY(!view.autoRotate());
        view.toggleAutoRotate();
        QVERIFY(view.autoRotate());
        QVERIFY(qFuzzyCompare(view.zoom(), 1.0));
    }

    void relationNetworkDefaultsAnimationOn() {
        GraphView view;
        view.setNodes({
            QVariantMap{{QStringLiteral("id"), QStringLiteral("record:1")},
                        {QStringLiteral("kind"), QStringLiteral("task")},
                        {QStringLiteral("x"), 0.1}, {QStringLiteral("y"), 0.2}, {QStringLiteral("z"), 0.8}},
            QVariantMap{{QStringLiteral("id"), QStringLiteral("record:2")},
                        {QStringLiteral("kind"), QStringLiteral("experience")},
                        {QStringLiteral("x"), -0.2}, {QStringLiteral("y"), -0.1}, {QStringLiteral("z"), 0.7}}
        });
        view.setEdges({QVariantMap{{QStringLiteral("from"), QStringLiteral("record:1")},
                                   {QStringLiteral("to"), QStringLiteral("record:2")},
                                   {QStringLiteral("type"), QStringLiteral("task")}}});
        QVERIFY(view.autoRotate());
        view.setLocalMode(true);
        QVERIFY(view.localMode());
        QVERIFY(view.autoRotate());
        view.setRelationFilter(QStringLiteral("task"));
        QVERIFY(view.autoRotate());
        view.setVisibleKinds({QStringLiteral("task")});
        QVERIFY(view.autoRotate());
        view.setHighlightKinds({QStringLiteral("experience")});
        QVERIFY(view.autoRotate());
        view.toggleAutoRotate();
        QVERIFY(!view.autoRotate());
        view.toggleAutoRotate();
        QVERIFY(view.autoRotate());
    }

    void filtersLocalRelationshipDepth() {
        GraphView view;
        view.setNodes({QVariantMap{{QStringLiteral("id"), QStringLiteral("record:1")},
                                   {QStringLiteral("x"), 0.0}, {QStringLiteral("y"), 0.0}, {QStringLiteral("z"), 0.9}}});
        view.setEdges({QVariantMap{{QStringLiteral("from"), QStringLiteral("record:1")},
                                   {QStringLiteral("to"), QStringLiteral("task:1")},
                                   {QStringLiteral("type"), QStringLiteral("task")}}});
        view.setSelectedId(QStringLiteral("record:1"));
        view.setLocalMode(true);
        view.setLocalDepth(2);
        view.setRelationFilter(QStringLiteral("task"));

        QCOMPARE(view.localDepth(), 2);
        QCOMPARE(view.relationFilter(), QStringLiteral("task"));
        QVERIFY(view.localMode());
        view.setRelationFilter(QStringLiteral("all"));
        QCOMPARE(view.relationFilter(), QStringLiteral("all"));
    }

    void themeSwitchPreservesGraphState() {
        GraphView view;
        view.setAutoRotate(false);
        view.setThemeTokens({{QStringLiteral("dark"), true}, {QStringLiteral("reducedMotion"), true},
                             {QStringLiteral("background"), QStringLiteral("#060910")},
                             {QStringLiteral("backgroundCenter"), QStringLiteral("#131825")},
                             {QStringLiteral("experience"), QStringLiteral("#B58AFF")}});
        view.setNodes({QVariantMap{{QStringLiteral("id"), QStringLiteral("record:exp")}}});
        view.setSelectedId(QStringLiteral("record:exp"));
        view.setLocalMode(true);
        view.zoomIn();
        const qreal initialZoom = view.zoom();

        view.setThemeTokens({{QStringLiteral("dark"), false}, {QStringLiteral("reducedMotion"), true},
                             {QStringLiteral("background"), QStringLiteral("#F7F9FD")},
                             {QStringLiteral("backgroundCenter"), QStringLiteral("#EEF3FB")},
                             {QStringLiteral("experience"), QStringLiteral("#7955B5")}});

        QCOMPARE(view.selectedId(), QStringLiteral("record:exp"));
        QCOMPARE(view.zoom(), initialZoom);
        QVERIFY(view.localMode());
        QCOMPARE(view.themeTokens().value(QStringLiteral("background")).toString(), QStringLiteral("#F7F9FD"));
    }

    void categoryMasksAndAdaptiveQualityKeepGraphDataStable() {
        GraphView view;
        const QVariantList nodes{
            QVariantMap{{QStringLiteral("id"), QStringLiteral("record:task")}, {QStringLiteral("kind"), QStringLiteral("task")},
                        {QStringLiteral("x"), -0.2}, {QStringLiteral("y"), 0.1}, {QStringLiteral("z"), 0.8}},
            QVariantMap{{QStringLiteral("id"), QStringLiteral("record:experience")}, {QStringLiteral("kind"), QStringLiteral("experience")},
                        {QStringLiteral("x"), 0.3}, {QStringLiteral("y"), -0.1}, {QStringLiteral("z"), 0.7}}
        };
        view.setNodes(nodes);
        view.setEdges({QVariantMap{{QStringLiteral("from"), QStringLiteral("record:task")},
                                   {QStringLiteral("to"), QStringLiteral("record:experience")},
                                   {QStringLiteral("type"), QStringLiteral("related")}}});
        view.setVisibleKinds({QStringLiteral("experience")});
        QCOMPARE(view.visibleKinds(), QStringList{QStringLiteral("experience")});
        QCOMPARE(view.nodes(), nodes);
        QCOMPARE(view.edges().size(), 1);

        view.setQualityMode(1);
        QCOMPARE(view.qualityMode(), 1);
        QCOMPARE(view.qualityLevel(), 2);
        view.setQualityMode(2);
        QCOMPARE(view.qualityLevel(), 1);
        view.setQualityMode(3);
        QCOMPARE(view.qualityLevel(), 0);
        view.setQualityMode(0);
        QVERIFY(view.qualityLevel() >= 0 && view.qualityLevel() <= 2);

        view.setThemeTokens({{QStringLiteral("reducedMotion"), true}});
        view.focusNodeById(QStringLiteral("record:experience"));
        QCOMPARE(view.nodes(), nodes);
        QCOMPARE(view.selectedId(), QString());
    }

    void graphKindsUseMatchingThemeTokens() {
        ThemeManager theme;
        const QString prevPreset = theme.stylePreset();
        const QString prevMode = theme.mode();
        const QStringList kinds{QStringLiteral("task"), QStringLiteral("experience"),
                                QStringLiteral("skill"), QStringLiteral("evidence"),
                                QStringLiteral("knowledge"), QStringLiteral("workflow")};
        const QStringList darkColors{QStringLiteral("#F5C469"), QStringLiteral("#8E95FF"),
                                     QStringLiteral("#68A8FF"), QStringLiteral("#E86A7D"),
                                     QStringLiteral("#42C49E"), QStringLiteral("#6382FF")};
        const QStringList lightColors{QStringLiteral("#B87A14"), QStringLiteral("#5A5CE0"),
                                      QStringLiteral("#2B6BE0"), QStringLiteral("#C83E52"),
                                      QStringLiteral("#1D8A6B"), QStringLiteral("#3D5AF1")};

        theme.setStylePreset(QStringLiteral("classic"));
        theme.setMode(QStringLiteral("dark"));
        for (int index = 0; index < kinds.size(); ++index) {
            QCOMPARE(theme.graphKindColor(kinds.at(index)), darkColors.at(index));
            QCOMPARE(theme.graphTokens().value(kinds.at(index)).toString(), darkColors.at(index));
        }
        QCOMPARE(theme.graphKindColor(QStringLiteral("unknown")), QStringLiteral("#8A99BC"));
        theme.setMode(QStringLiteral("light"));
        for (int index = 0; index < kinds.size(); ++index) {
            QCOMPARE(theme.graphKindColor(kinds.at(index)), lightColors.at(index));
            QCOMPARE(theme.graphTokens().value(kinds.at(index)).toString(), lightColors.at(index));
        }
        QCOMPARE(theme.graphKindColor(QStringLiteral("unrecognized")), QStringLiteral("#61708F"));

        const QStringList colorTokenKeys{QStringLiteral("warning"), QStringLiteral("purple"),
                                         QStringLiteral("info"), QStringLiteral("danger"),
                                         QStringLiteral("success"), QStringLiteral("accent")};
        theme.setStylePreset(QStringLiteral("apple"));
        for (const QString &mode : {QStringLiteral("dark"), QStringLiteral("light")}) {
            theme.setMode(mode);
            const QVariantMap colors = theme.colors();
            const QVariantMap graphTokens = theme.graphTokens();
            for (int index = 0; index < kinds.size(); ++index) {
                const QString expected = colors.value(colorTokenKeys.at(index)).toString();
                QCOMPARE(theme.graphKindColor(kinds.at(index)), expected);
                QCOMPARE(graphTokens.value(kinds.at(index)).toString(), expected);
            }
            QCOMPARE(theme.graphKindColor(QStringLiteral("unknown")), colors.value(QStringLiteral("muted")).toString());
        }

        theme.setStylePreset(prevPreset);
        theme.setMode(prevMode);
    }

    void graphCanvasUsesThemeAndNodeTokens() {
        GraphView view;
        view.setWidth(640);
        view.setHeight(480);
        view.setAutoRotate(false);
        ThemeManager theme;
        const QStringList kinds{QStringLiteral("task"), QStringLiteral("experience"),
                                QStringLiteral("skill"), QStringLiteral("evidence"),
                                QStringLiteral("knowledge"), QStringLiteral("workflow")};
        const QList<qreal> xPositions{-0.70, -0.42, -0.14, 0.14, 0.42, 0.70};
        QVariantList nodes;
        for (int index = 0; index < kinds.size(); ++index) {
            nodes.append(QVariantMap{{QStringLiteral("id"), QStringLiteral("record:%1").arg(kinds.at(index))},
                                     {QStringLiteral("kind"), kinds.at(index)},
                                     {QStringLiteral("x"), xPositions.at(index)},
                                     {QStringLiteral("y"), 0.0}, {QStringLiteral("z"), 0.0}});
        }
        view.setNodes(nodes);

        auto render = [&view, &theme](bool dark) {
            theme.setMode(dark ? QStringLiteral("dark") : QStringLiteral("light"));
            QVariantMap tokens = theme.graphTokens();
            tokens.insert(QStringLiteral("reducedMotion"), true);
            view.setThemeTokens(tokens);
            QImage image(640, 480, QImage::Format_ARGB32_Premultiplied);
            image.fill(Qt::transparent);
            QPainter painter(&image);
            view.paint(&painter);
            painter.end();
            return image;
        };

        const QImage darkImage = render(true);
        const QImage lightImage = render(false);
        QVERIFY(darkImage.pixelColor(0, 0).lightness() < 60);
        QVERIFY(lightImage.pixelColor(0, 0).lightness() > 180);
        const QList<QPair<int, int>> channelOrder{{0, 1}, {2, 0}, {2, 1}, {0, 1}, {1, 2}, {2, 1}};
        for (int index = 0; index < xPositions.size(); ++index) {
            const int x = qRound(640 * 0.48 + xPositions.at(index) * 480 * 0.39);
            const QColor darkNode = darkImage.pixelColor(x, 240);
            const QColor lightNode = lightImage.pixelColor(x, 240);
            const auto [darkFirst, darkSecond] = channelOrder.at(index);
            const auto channel = [](const QColor &color, int index) {
                return index == 0 ? color.red() : (index == 1 ? color.green() : color.blue());
            };
            QCOMPARE(channel(darkNode, darkFirst) > channel(darkNode, darkSecond), true);
            QCOMPARE(channel(lightNode, darkFirst) > channel(lightNode, darkSecond), true);
        }
    }

    void aggregateLabelBubbleIsClickable() {
        class TestGraphView final : public GraphView {
        public:
            using GraphView::mousePressEvent;
        };

        TestGraphView view;
        view.setWidth(640);
        view.setHeight(480);
        view.setAutoRotate(false);
        view.setThemeTokens({
            {QStringLiteral("dark"), true},
            {QStringLiteral("reducedMotion"), true},
            {QStringLiteral("background"), QStringLiteral("#060910")},
            {QStringLiteral("backgroundCenter"), QStringLiteral("#131825")},
            {QStringLiteral("tooltipBackground"), QStringLiteral("#00FF00")},
            {QStringLiteral("textPrimary"), QStringLiteral("#FFFFFF")},
            {QStringLiteral("task"), QStringLiteral("#F5B942")},
            {QStringLiteral("neutral"), QStringLiteral("#8B98AD")},
            {QStringLiteral("line"), QStringLiteral("#7D8AA6")},
            {QStringLiteral("accent"), QStringLiteral("#F5C45C")}
        });

        const QString clusterId = QStringLiteral("cluster:project:clickable");
        view.setNodes({QVariantMap{
            {QStringLiteral("id"), clusterId},
            {QStringLiteral("label"), QStringLiteral("可点击项目簇")},
            {QStringLiteral("kind"), QStringLiteral("task")},
            {QStringLiteral("x"), 0.55},
            {QStringLiteral("y"), 0.15},
            {QStringLiteral("z"), 0.15},
            {QStringLiteral("aggregate"), true},
            {QStringLiteral("aggregateCount"), 3},
            {QStringLiteral("aggregateCountsByKind"), QVariantMap{{QStringLiteral("task"), 3}}}
        }});

        QImage image(640, 480, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        view.paint(&painter);
        painter.end();

        int minX = image.width();
        int minY = image.height();
        int maxX = -1;
        int maxY = -1;
        for (int y = 0; y < image.height(); ++y) {
            for (int x = 0; x < image.width(); ++x) {
                const QColor pixel = image.pixelColor(x, y);
                if (pixel.red() > 64 || pixel.green() < 180 || pixel.blue() > 64 || pixel.alpha() < 180)
                    continue;
                minX = qMin(minX, x);
                minY = qMin(minY, y);
                maxX = qMax(maxX, x);
                maxY = qMax(maxY, y);
            }
        }
        QVERIFY2(maxX >= minX && maxY >= minY, "The aggregate label bubble was not painted");

        const QPointF bubbleCenter((minX + maxX) / 2.0, (minY + maxY) / 2.0);
        QSignalSpy selectedSpy(&view, &GraphView::nodeSelected);
        QMouseEvent click(QEvent::MouseButtonPress, bubbleCenter, bubbleCenter, bubbleCenter,
                          Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
        view.mousePressEvent(&click);

        QCOMPARE(view.selectedId(), clusterId);
        QCOMPARE(selectedSpy.count(), 1);
        QCOMPARE(selectedSpy.takeFirst().at(0).toString(), clusterId);
    }

    void graphDataUsesTrueKindsAndOnlyRealRelations() {
        QFile source(QStringLiteral(MIPO_GRAPH_DATA_SOURCE_PATH));
        QVERIFY(source.open(QIODevice::ReadOnly | QIODevice::Text));
        QString javascript = QString::fromUtf8(source.readAll());
        javascript.remove(0, javascript.indexOf(QLatin1Char('\n')) + 1);
        javascript += QStringLiteral(R"(
(function() {
    var records = [
        {id:"experience", kind:"experience", canonical_id:"base", task_id:"task-7"},
        {id:"ordinary", kind:"fact", anchors:{files:[], symbols:[]}},
        {id:"evidence", kind:"evidence", anchors:{files:["/repo/main.cpp"]}},
        {id:"base", kind:"decision"},
        {id:"mystery", kind:"new-memory-kind", anchors:{files:["/repo/hidden.cpp"]}}
    ];
    var graph = build(records, [{task_id:"task-7",goal:"真实任务"}],
                      [{id:"skill-1",name:"真实技能",from_experiences:["experience"]}]);
    var expanded = build([records[4], records[3], records[0], records[1], records[2]],
                         [{task_id:"task-7",goal:"真实任务"}],
                         [{id:"skill-1",name:"真实技能",from_experiences:["experience"]}]);
    function node(nodes, id) {
        for (var i = 0; i < nodes.length; i++) if (nodes[i].id === id) return nodes[i];
        return null;
    }
    return {
        edges: graph.edges,
        ordinary: node(graph.nodes, "record:ordinary"),
        evidence: node(graph.nodes, "record:evidence"),
        original: node(graph.nodes, "record:experience"),
        reordered: node(expanded.nodes, "record:experience"),
        unknown: node(graph.nodes, "record:mystery"),
        nodes: graph.nodes,
        edgeCount: graph.edges.length
    };
})()
)");
        QJSEngine engine;
        const QJSValue value = engine.evaluate(javascript);
        QVERIFY2(!value.isError(), qPrintable(value.toString()));
        const QVariantMap result = value.toVariant().toMap();
        const QVariantList edges = result.value(QStringLiteral("edges")).toList();
        bool canonicalFound = false;
        for (const QVariant &item : edges) {
            const QVariantMap edge = item.toMap();
            if (edge.value(QStringLiteral("from")).toString() == QStringLiteral("record:experience")
                && edge.value(QStringLiteral("to")).toString() == QStringLiteral("record:base")
                && edge.value(QStringLiteral("type")).toString() == QStringLiteral("canonical")) {
                canonicalFound = true;
            }
        }
        QVERIFY(canonicalFound);
        QCOMPARE(result.value(QStringLiteral("ordinary")).toMap().value(QStringLiteral("kind")).toString(), QStringLiteral("knowledge"));
        QCOMPARE(result.value(QStringLiteral("evidence")).toMap().value(QStringLiteral("kind")).toString(), QStringLiteral("evidence"));
        QCOMPARE(result.value(QStringLiteral("unknown")).toMap().value(QStringLiteral("kind")).toString(), QStringLiteral("unknown"));
        QCOMPARE(result.value(QStringLiteral("edgeCount")).toInt(), 3);
        const QVariantList nodes = result.value(QStringLiteral("nodes")).toList();
        for (const QVariant &item : nodes) {
            const QString id = item.toMap().value(QStringLiteral("id")).toString();
            QVERIFY(!id.startsWith(QStringLiteral("anchor:")));
            QVERIFY(!id.startsWith(QStringLiteral("project:")));
        }
        const QVariantMap original = result.value(QStringLiteral("original")).toMap();
        const QVariantMap reordered = result.value(QStringLiteral("reordered")).toMap();
        QCOMPARE(original.value(QStringLiteral("x")), reordered.value(QStringLiteral("x")));
        QCOMPARE(original.value(QStringLiteral("y")), reordered.value(QStringLiteral("y")));
        QCOMPARE(original.value(QStringLiteral("z")), reordered.value(QStringLiteral("z")));
    }

    void largeGraphSummariesAndLocalPagesStayBounded() {
        QFile graphDataSource(QStringLiteral(MIPO_GRAPH_DATA_SOURCE_PATH));
        QVERIFY(graphDataSource.open(QIODevice::ReadOnly | QIODevice::Text));
        QString graphData = QString::fromUtf8(graphDataSource.readAll());
        graphData.remove(0, graphData.indexOf(QLatin1Char('\n')) + 1);

        QFile graphLoadSource(QStringLiteral(MIPO_GRAPH_LOAD_SOURCE_PATH));
        QVERIFY(graphLoadSource.open(QIODevice::ReadOnly | QIODevice::Text));
        QString graphLoad = QString::fromUtf8(graphLoadSource.readAll());
        for (int line = 0; line < 2; ++line)
            graphLoad.remove(0, graphLoad.indexOf(QLatin1Char('\n')) + 1);

        const QString harness = QStringLiteral(R"((function() {
var tools = [
  {target:2000, memoryTotal:1990, taskRecords:1500, experience:400, knowledge:15, workflow:70, tasks:0, skills:10},
  {target:20000, memoryTotal:19950, taskRecords:16000, experience:3800, knowledge:30, workflow:100, tasks:0, skills:50},
  {target:100000, memoryTotal:99900, taskRecords:99500, experience:300, knowledge:30, workflow:50, tasks:0, skills:100}
];
function overviewFor(values) {
  return {
    kinds:[
      {kind:"task",active:values.taskRecords},
      {kind:"experience",active:values.experience},
      {kind:"fact",active:values.knowledge},
      {kind:"handoff",active:values.workflow},
      {kind:"unknown_fixture",active:values.memoryTotal-values.taskRecords-values.experience-values.knowledge-values.workflow}
    ],
    tasks:{pending:values.tasks}, skills:{verified:values.skills}
  };
}
function makeOwner() {
  var owner = {
    signedIn:true, graphRequests:{}, graphLoadGeneration:0, graphLoading:false, graphSummaryReady:false,
    graphSummaryLoading:false, graphSummaryPending:0, graphSourceTotals:{}, graphTypeCounts:{},
    graphTotal:0, graphMemoryTotal:0, graphRecords:[], graphNodes:[], graphEdges:[],
    graphClusterTasks:[], graphClusterSkills:[], graphClusterBatch:null, graphClusterTotal:0,
    graphClusterPage:0, graphClusterPageSize:25, graphMode:"global", graphError:"",
    graphPageCache:{}, graphRefreshMode:"", graphRefreshKind:"", graphRefreshPage:0,
    graphSelectionId:"", selectedRecord:null, selectedHistory:[], selectedRecordRequestId:"",
    calls:[]
  };
  owner.callTool = function(tool, args) {
    var id = "synthetic-" + owner.calls.length;
    owner.calls.push({id:id, tool:tool, args:args});
    return id;
  };
  owner.rebuildGraph = function() {
    var graph = GraphData.build(owner.graphRecords, owner.graphClusterTasks, owner.graphClusterSkills);
    owner.graphNodes = graph.nodes;
    owner.graphEdges = graph.edges;
  };
  return owner;
}
var maxSummaryNodes = 0;
var totalsMatched = true;
var owner = null;
for (var scenario = 0; scenario < tools.length; scenario++) {
  owner = makeOwner();
  load(owner, true);
  var requests = owner.graphRequests;
  if (Object.keys(requests).length !== 1) totalsMatched = false;
  for (var requestId in requests) {
    var source = requests[requestId].source;
    var response = overviewFor(tools[scenario]);
    consume(owner, requestId, response, source.tool);
    if (owner.calls.length !== 1 || owner.calls[0].tool !== "center.overview") totalsMatched = false;
  }
  var sum = 0;
  for (var nodeIndex = 0; nodeIndex < owner.graphNodes.length; nodeIndex++) {
    sum += owner.graphNodes[nodeIndex].aggregateCount;
    if (!owner.graphNodes[nodeIndex].aggregate) totalsMatched = false;
  }
  maxSummaryNodes = Math.max(maxSummaryNodes, owner.graphNodes.length);
  totalsMatched = totalsMatched && sum === tools[scenario].target && owner.graphSummaryReady;
}
var summaryCalls = owner.calls.length;
owner.graphMode = "cluster";
owner.graphClusterKind = "experience";
var preservedMode = owner.graphMode;
var preservedNodeCount = owner.graphNodes.length;
load(owner, false);
var routePreserved = owner.calls.length === summaryCalls && owner.graphMode === preservedMode && owner.graphNodes.length === preservedNodeCount;
loadCluster(owner, "experience", 0);
var preservedDuringLoad = owner.graphNodes.length === preservedNodeCount;
var pageRequestId = "";
for (var pendingId in owner.graphRequests) pageRequestId = pendingId;
var pageRequest = owner.graphRequests[pageRequestId];
var pageArgs = pageRequest.source.args;
var pageRecords = [];
for (var itemIndex = 0; itemIndex < 25; itemIndex++)
  pageRecords.push({id:"experience-" + itemIndex, kind:"experience", task_id:"unloaded-task-" + itemIndex});
var pageResponse = {total:300, records:pageRecords};
consume(owner, pageRequestId, pageResponse, "memory.list");
var callsBeforeCache = owner.calls.length;
loadCluster(owner, "experience", 0);
var cacheHit = owner.calls.length === callsBeforeCache && owner.graphNodes.length === 25;
loadCluster(owner, "experience", 1);
var staleRequestId = "";
for (var staleId in owner.graphRequests) staleRequestId = staleId;
loadCluster(owner, "knowledge", 0);
var staleResponseIgnored = consume(owner, staleRequestId, {records:[{id:"stale",kind:"experience"}]}, "memory.list") === false
  && owner.graphNodes.length === 25;
var subtypeOwner = makeOwner();
subtypeOwner.graphSourceTotals = {taskRecords:250, tasks:0, kindCounts:{task:175,case:75,fact:30,decision:10,preference:5}};
subtypeOwner.graphTypeCounts = {task:250, knowledge:45};
var splitTaskSources = clusterSources(subtypeOwner, "task", 0);
var taskSourceLimit = 0;
var stringKindsOnly = true;
for (var splitIndex = 0; splitIndex < splitTaskSources.length; splitIndex++) {
  taskSourceLimit += splitTaskSources[splitIndex].args.limit;
  if (Array.isArray(splitTaskSources[splitIndex].args.kind)) stringKindsOnly = false;
}
var splitKnowledgeSources = clusterSources(subtypeOwner, "knowledge", 0);
var knowledgeSourceLimit = 0;
for (var knowledgeIndex = 0; knowledgeIndex < splitKnowledgeSources.length; knowledgeIndex++) {
  knowledgeSourceLimit += splitKnowledgeSources[knowledgeIndex].args.limit;
  if (Array.isArray(splitKnowledgeSources[knowledgeIndex].args.kind)) stringKindsOnly = false;
}
var syntheticTaskOwner = makeOwner();
syntheticTaskOwner.graphSourceTotals = {taskRecords:1, tasks:199, kindCounts:{task:1}};
syntheticTaskOwner.graphTypeCounts = {task:200};
loadCluster(syntheticTaskOwner, "task", 0);
var memoryLimit = 0;
var taskLimit = 0;
var taskRequests = syntheticTaskOwner.graphRequests;
for (var taskRequestId in taskRequests) {
  var taskSource = taskRequests[taskRequestId].source;
  if (taskSource.target === "records") memoryLimit = taskSource.args.limit;
  if (taskSource.target === "tasks") taskLimit = taskSource.args.limit;
  var taskResponse = {};
  taskResponse[taskSource.field] = taskSource.target === "records"
    ? [{id:"task-record-1",kind:"task"}]
    : Array.from({length:taskSource.args.limit}, function(_, index) { return {task_id:"task-" + index, goal:"synthetic"}; });
  consume(syntheticTaskOwner, taskRequestId, taskResponse, taskSource.tool);
}
var taskPageNodeCount = syntheticTaskOwner.graphNodes.length;
var projectOwner = makeOwner();
load(projectOwner, true);
var projectSummaryRequest = Object.keys(projectOwner.graphRequests)[0];
consume(projectOwner, projectSummaryRequest, {
  kinds:[
    {kind:"task",active:4}, {kind:"experience",active:2}, {kind:"skill",active:1},
    {kind:"evidence",active:1}, {kind:"fact",active:1}, {kind:"handoff",active:1},
    {kind:"other_fixture",active:1}
  ],
  tasks:{pending:3}, skills:{verified:2},
  projects:[
    {project:"",total:2,kinds:{task:1,experience:1}},
    {project:"Alpha",total:5,kinds:{task:2,experience:1,fact:1}},
    {project:"Beta",total:4,kinds:{case:1,evidence:1,handoff:1,skill:1}}
  ]
}, "center.overview");
var projectAggregateCount = 0;
var projectSummaryNodeCount = projectOwner.graphNodes.length;
var alphaCluster = null;
var unassignedExpandable = false;
var hasServiceTaskCluster = false;
var hasServiceSkillCluster = false;
for (var projectNodeIndex = 0; projectNodeIndex < projectOwner.graphNodes.length; projectNodeIndex++) {
  var projectNode = projectOwner.graphNodes[projectNodeIndex];
  projectAggregateCount += projectNode.aggregateCount;
  if (projectNode.project === "Alpha") alphaCluster = projectNode;
  if (projectNode.id === "cluster:unassigned:task") unassignedExpandable = !!projectNode.expandKind;
  if (projectNode.id === "cluster:service:tasks") hasServiceTaskCluster = projectNode.expandKind === "task-service";
  if (projectNode.id === "cluster:service:skills") hasServiceSkillCluster = projectNode.expandKind === "skill-service";
}
loadCluster(projectOwner, "project", 0, "Alpha");
var alphaRequestId = Object.keys(projectOwner.graphRequests)[0];
var alphaRequest = projectOwner.graphRequests[alphaRequestId];
var alphaQueryCorrect = alphaRequest.source.args.project === "Alpha"
  && alphaRequest.source.args.limit === 25 && alphaRequest.source.args.offset === 0;
consume(projectOwner, alphaRequestId,
  {records:[{id:"alpha-memory",kind:"task",project:"Alpha",title:"Alpha memory"}]}, "memory.list");
var projectExpansionCorrect = projectOwner.graphClusterProject === "Alpha"
  && projectOwner.graphClusterTotal === 5 && projectOwner.graphNodes.length === 1;
var callsBeforeProjectCache = projectOwner.calls.length;
loadCluster(projectOwner, "project", 0, "Alpha");
var projectCacheHit = projectOwner.calls.length === callsBeforeProjectCache
  && projectOwner.graphClusterProject === "Alpha" && projectOwner.graphClusterTotal === 5;
return {
  maxSummaryNodes:maxSummaryNodes, totalsMatched:totalsMatched,
  summaryCalls:summaryCalls, routePreserved:routePreserved,
  preservedDuringLoad:preservedDuringLoad, cacheHit:cacheHit, staleResponseIgnored:staleResponseIgnored,
  taskSourceLimit:taskSourceLimit, knowledgeSourceLimit:knowledgeSourceLimit, stringKindsOnly:stringKindsOnly,
  pageLimit:pageArgs.limit, pageOffset:pageArgs.offset,
  localNodeCount:owner.graphNodes.length, localEdgeCount:owner.graphEdges.length,
  memoryLimit:memoryLimit, taskLimit:taskLimit, taskPageNodeCount:taskPageNodeCount,
  projectAggregateCount:projectAggregateCount, projectNodeCount:projectOwner.graphNodes.length,
  projectSummaryNodeCount:projectSummaryNodeCount,
  alphaProjectCount:alphaCluster ? alphaCluster.aggregateCount : 0,
  alphaTaskCount:alphaCluster ? alphaCluster.aggregateCountsByKind.task : 0,
  alphaQueryCorrect:alphaQueryCorrect, projectExpansionCorrect:projectExpansionCorrect,
  projectCacheHit:projectCacheHit,
  unassignedExpandable:unassignedExpandable,
  hasServiceTaskCluster:hasServiceTaskCluster, hasServiceSkillCluster:hasServiceSkillCluster
};
})() )");

        QJSEngine engine;
        const QString graphDataGlue = graphData + QStringLiteral("\nvar GraphData = {summaryNodes: summaryNodes, recordKind: recordKind, build: build};\n");
        const QString assembledJavaScript = graphDataGlue + graphLoad + QStringLiteral("\n") + harness;
        const QJSValue result = engine.evaluate(assembledJavaScript);
        if (result.isError()) {
            const int errorLine = result.property(QStringLiteral("lineNumber")).toInt();
            const QStringList lines = assembledJavaScript.split(QLatin1Char('\n'));
            qInfo() << "Graph scale JS error at" << errorLine << result.property(QStringLiteral("stack")).toString();
            for (int line = qMax(0, errorLine - 4); line < qMin(lines.size(), errorLine + 2); ++line)
                qInfo().noquote() << (QString::number(line + 1) + ": " + lines.at(line));
        }
        QVERIFY2(!result.isError(), qPrintable(result.toString()));
        const QVariantMap values = result.toVariant().toMap();
        QVERIFY(values.value(QStringLiteral("maxSummaryNodes")).toInt() <= 7);
        QCOMPARE(values.value(QStringLiteral("maxSummaryNodes")).toInt(), 6);
        QVERIFY(values.value(QStringLiteral("totalsMatched")).toBool());
        QCOMPARE(values.value(QStringLiteral("summaryCalls")).toInt(), 1);
        QVERIFY(values.value(QStringLiteral("routePreserved")).toBool());
        QVERIFY(values.value(QStringLiteral("preservedDuringLoad")).toBool());
        QVERIFY(values.value(QStringLiteral("cacheHit")).toBool());
        QVERIFY(values.value(QStringLiteral("staleResponseIgnored")).toBool());
        QCOMPARE(values.value(QStringLiteral("taskSourceLimit")).toInt(), 25);
        QCOMPARE(values.value(QStringLiteral("knowledgeSourceLimit")).toInt(), 25);
        QVERIFY(values.value(QStringLiteral("stringKindsOnly")).toBool());
        QCOMPARE(values.value(QStringLiteral("pageLimit")).toInt(), 25);
        QCOMPARE(values.value(QStringLiteral("pageOffset")).toInt(), 0);
        QCOMPARE(values.value(QStringLiteral("localNodeCount")).toInt(), 25);
        QCOMPARE(values.value(QStringLiteral("localEdgeCount")).toInt(), 0);
        QCOMPARE(values.value(QStringLiteral("memoryLimit")).toInt(), 1);
        QCOMPARE(values.value(QStringLiteral("taskLimit")).toInt(), 24);
        QCOMPARE(values.value(QStringLiteral("taskPageNodeCount")).toInt(), 25);
        QCOMPARE(values.value(QStringLiteral("projectAggregateCount")).toInt(), 16);
        QCOMPARE(values.value(QStringLiteral("projectNodeCount")).toInt(), 1);
        QCOMPARE(values.value(QStringLiteral("projectSummaryNodeCount")).toInt(), 6);
        QCOMPARE(values.value(QStringLiteral("alphaProjectCount")).toInt(), 5);
        QCOMPARE(values.value(QStringLiteral("alphaTaskCount")).toInt(), 2);
        QVERIFY(values.value(QStringLiteral("alphaQueryCorrect")).toBool());
        QVERIFY(values.value(QStringLiteral("projectExpansionCorrect")).toBool());
        QVERIFY(values.value(QStringLiteral("projectCacheHit")).toBool());
        QVERIFY(!values.value(QStringLiteral("unassignedExpandable")).toBool());
        QVERIFY(values.value(QStringLiteral("hasServiceTaskCluster")).toBool());
        QVERIFY(values.value(QStringLiteral("hasServiceSkillCluster")).toBool());
        qInfo().noquote() << QStringLiteral("Synthetic graph scale: 2k / 20k / 100k summaries each stayed at %1 aggregate nodes; local fetch capped at 25 records").arg(values.value(QStringLiteral("maxSummaryNodes")).toInt());
    }

    void rendersTypicalGraphWithinFrameBudget() {
        constexpr int nodeCount = 200;
        constexpr int edgeCount = 300;
        GraphView view;
        view.setWidth(1320);
        view.setHeight(840);
        view.setAutoRotate(false);
        view.setThemeTokens({
            {QStringLiteral("dark"), false},
            {QStringLiteral("reducedMotion"), true},
            {QStringLiteral("background"), QStringLiteral("#F7F9FD")},
            {QStringLiteral("backgroundCenter"), QStringLiteral("#EEF3FB")},
            {QStringLiteral("line"), QStringLiteral("#8294AA")},
            {QStringLiteral("particle"), QStringLiteral("#9EADC2")},
            {QStringLiteral("accent"), QStringLiteral("#A87317")},
            {QStringLiteral("core"), QStringLiteral("#8294AA")},
            {QStringLiteral("neutral"), QStringLiteral("#64748B")},
            {QStringLiteral("task"), QStringLiteral("#A66B10")},
            {QStringLiteral("experience"), QStringLiteral("#7955B5")},
            {QStringLiteral("skill"), QStringLiteral("#0E829C")},
            {QStringLiteral("evidence"), QStringLiteral("#C54362")},
            {QStringLiteral("knowledge"), QStringLiteral("#16845B")},
            {QStringLiteral("workflow"), QStringLiteral("#366DCE")}
        });

        const QStringList kinds{QStringLiteral("task"), QStringLiteral("experience"),
                                QStringLiteral("skill"), QStringLiteral("evidence"),
                                QStringLiteral("knowledge"), QStringLiteral("workflow")};
        QVariantList nodes;
        nodes.reserve(nodeCount);
        constexpr qreal goldenAngle = 2.399963229728653;
        for (int index = 0; index < nodeCount; ++index) {
            const qreal z = 1.0 - 2.0 * (index + 0.5) / nodeCount;
            const qreal radius = qSqrt(1.0 - z * z);
            const qreal angle = goldenAngle * index;
            nodes.append(QVariantMap{
                {QStringLiteral("id"), QStringLiteral("record:%1").arg(index)},
                {QStringLiteral("kind"), kinds.at(index % kinds.size())},
                {QStringLiteral("x"), radius * qCos(angle)},
                {QStringLiteral("y"), radius * qSin(angle)},
                {QStringLiteral("z"), z},
                {QStringLiteral("primary"), index % 20 == 0}
            });
        }

        QVariantList edges;
        edges.reserve(edgeCount);
        for (int index = 0; index < edgeCount; ++index) {
            edges.append(QVariantMap{
                {QStringLiteral("from"), QStringLiteral("record:%1").arg(index % nodeCount)},
                {QStringLiteral("to"), QStringLiteral("record:%1").arg((index * 17 + 13) % nodeCount)},
                {QStringLiteral("type"), QStringLiteral("related")}
            });
        }
        QImage image(1320, 840, QImage::Format_ARGB32_Premultiplied);
        QPainter painter(&image);
        QElapsedTimer timer;
        auto measure = [&](const QVariantList &sampleNodes, const QVariantList &sampleEdges, const QString &label) {
            view.setNodes(sampleNodes);
            view.setEdges(sampleEdges);
            for (int frame = 0; frame < 2; ++frame) view.paint(&painter);
            qint64 totalNs = 0;
            for (int frame = 0; frame < 15; ++frame) {
                timer.start();
                view.paint(&painter);
                totalNs += timer.nsecsElapsed();
            }
            const qreal averageMs = totalNs / 15000000.0;
            qInfo().noquote() << QStringLiteral("Graph render benchmark (%1): %2 nodes, %3 edges, average %4 ms (ending quality %5)")
                                     .arg(label).arg(sampleNodes.size()).arg(sampleEdges.size())
                                     .arg(averageMs, 0, 'f', 2).arg(view.qualityLevel());
            return averageMs;
        };
        measure({}, {}, QStringLiteral("canvas baseline"));
        measure(nodes, {}, QStringLiteral("nodes"));
        const qreal localPageMs = measure(nodes, edges, QStringLiteral("200-node local page"));

        constexpr int stressNodeCount = 2000;
        constexpr int stressEdgeCount = 4000;
        QVariantList stressNodes;
        stressNodes.reserve(stressNodeCount);
        for (int index = 0; index < stressNodeCount; ++index) {
            const qreal z = 1.0 - 2.0 * (index + 0.5) / stressNodeCount;
            const qreal radius = qSqrt(1.0 - z * z);
            const qreal angle = goldenAngle * index;
            stressNodes.append(QVariantMap{
                {QStringLiteral("id"), QStringLiteral("stress:%1").arg(index)},
                {QStringLiteral("kind"), kinds.at(index % kinds.size())},
                {QStringLiteral("x"), radius * qCos(angle)},
                {QStringLiteral("y"), radius * qSin(angle)},
                {QStringLiteral("z"), z},
                {QStringLiteral("primary"), index % 40 == 0}
            });
        }
        QVariantList stressEdges;
        stressEdges.reserve(stressEdgeCount);
        for (int index = 0; index < stressEdgeCount; ++index) {
            stressEdges.append(QVariantMap{
                {QStringLiteral("from"), QStringLiteral("stress:%1").arg(index % stressNodeCount)},
                {QStringLiteral("to"), QStringLiteral("stress:%1").arg((index * 17 + 13) % stressNodeCount)},
                {QStringLiteral("type"), QStringLiteral("related")}
            });
        }
        const qreal unboundedStressMs = measure(stressNodes, stressEdges, QStringLiteral("unbounded 2k-node diagnostic"));
        painter.end();
        QVERIFY2(localPageMs < 16.7, qPrintable(QStringLiteral("200-node page exceeded 16.7 ms: %1 ms").arg(localPageMs, 0, 'f', 2)));
        qInfo().noquote() << QStringLiteral("Graph frame timings: bounded local page %1 ms; unbounded 2k diagnostic %2 ms (global UI uses aggregate nodes)")
                                 .arg(localPageMs, 0, 'f', 2).arg(unboundedStressMs, 0, 'f', 2);
    }

    void pausesRotationWhileSelectedAndRespectsRotationSpeed() {
        ThemeManager theme;
        const qreal prevSpeed = theme.graphRotationSpeed();
        theme.setMode(QStringLiteral("dark"));
        theme.setGraphRotationSpeed(2.0);
        QCOMPARE(theme.graphRotationSpeed(), 2.0);
        QVERIFY(qFuzzyCompare(theme.graphTokens().value(QStringLiteral("rotationSpeed")).toDouble(), 0.16));

        GraphView view;
        view.setWidth(640);
        view.setHeight(480);
        view.setThemeTokens(theme.graphTokens());
        view.setNodes({
            QVariantMap{{QStringLiteral("id"), QStringLiteral("record:1")},
                        {QStringLiteral("kind"), QStringLiteral("task")},
                        {QStringLiteral("x"), 0.2}, {QStringLiteral("y"), 0.1}, {QStringLiteral("z"), 0.8}}
        });
        view.setAutoRotate(true);

        const qreal initialYaw = view.m_yaw;
        QTest::qWait(25);
        view.animate();
        const qreal yawAfterRotate = view.m_yaw;
        QVERIFY(yawAfterRotate > initialYaw);

        // Selecting a node pauses orbital rotation without clearing autoRotate preference
        view.setSelectedId(QStringLiteral("record:1"));
        QVERIFY(view.autoRotate());
        const qreal yawWhileSelectedStart = view.m_yaw;
        QTest::qWait(25);
        view.animate();
        QVERIFY(qFuzzyCompare(view.m_yaw, yawWhileSelectedStart));

        // Clearing selection automatically resumes orbital rotation
        view.setSelectedId(QString());
        QVERIFY(view.autoRotate());
        QTest::qWait(25);
        view.animate();
        QVERIFY(view.m_yaw > yawWhileSelectedStart);

        theme.setGraphRotationSpeed(prevSpeed);
    }

    void themeExposesHighContrastWindowBorderTokens() {
        ThemeManager theme;
        const QString prevMode = theme.mode();

        theme.setMode(QStringLiteral("light"));
        const QVariantMap lightColors = theme.colors();
        const QColor lightBorder(lightColors.value(QStringLiteral("border")).toString());
        const QColor lightWindowBorder(lightColors.value(QStringLiteral("windowBorder")).toString());
        const QColor lightInactive(lightColors.value(QStringLiteral("windowBorderInactive")).toString());
        const QColor lightInner(lightColors.value(QStringLiteral("windowInnerHighlight")).toString());
        QVERIFY(lightWindowBorder.isValid());
        QVERIFY(lightInactive.isValid());
        QVERIFY(lightInner.isValid());
        QVERIFY(lightWindowBorder.lightness() < lightBorder.lightness());
        QVERIFY(lightInactive.lightness() < lightBorder.lightness());

        theme.setMode(QStringLiteral("dark"));
        const QVariantMap darkColors = theme.colors();
        QVERIFY(QColor(darkColors.value(QStringLiteral("windowBorder")).toString()).isValid());
        QVERIFY(QColor(darkColors.value(QStringLiteral("windowBorderInactive")).toString()).isValid());
        QVERIFY(QColor(darkColors.value(QStringLiteral("windowInnerHighlight")).toString()).isValid());

        theme.setMode(prevMode);
    }

    void respectsSafeViewportInsetsAndLabelDensity() {
        GraphView view;
        view.setWidth(1000);
        view.setHeight(640);
        view.setAutoRotate(false);
        view.setThemeTokens({
            {QStringLiteral("dark"), true},
            {QStringLiteral("reducedMotion"), true},
            {QStringLiteral("background"), QStringLiteral("#060910")},
            {QStringLiteral("backgroundCenter"), QStringLiteral("#131825")},
            {QStringLiteral("tooltipBackground"), QStringLiteral("#101729")},
            {QStringLiteral("textPrimary"), QStringLiteral("#FFFFFF")},
            {QStringLiteral("textSecondary"), QStringLiteral("#95A4C0")},
            {QStringLiteral("task"), QStringLiteral("#F5B942")},
            {QStringLiteral("knowledge"), QStringLiteral("#42C49E")},
            {QStringLiteral("neutral"), QStringLiteral("#8B98AD")},
            {QStringLiteral("line"), QStringLiteral("#7D8AA6")},
            {QStringLiteral("accent"), QStringLiteral("#F5C45C")}
        });

        // 7 aggregate clusters including a north-pole cluster near top edge
        QVariantList nodes;
        for (int i = 0; i < 7; ++i) {
            nodes.append(QVariantMap{
                {QStringLiteral("id"), QStringLiteral("cluster:project:p%1").arg(i)},
                {QStringLiteral("label"), QStringLiteral("project-%1").arg(i)},
                {QStringLiteral("kind"), i % 2 == 0 ? QStringLiteral("task") : QStringLiteral("knowledge")},
                {QStringLiteral("x"), (i == 0) ? 0.0 : (-0.6 + i * 0.2)},
                {QStringLiteral("y"), (i == 0) ? -0.98 : ((i % 3 - 1) * 0.45)},
                {QStringLiteral("z"), 0.25},
                {QStringLiteral("aggregate"), true},
                {QStringLiteral("aggregateCount"), 100 - i * 10},
                {QStringLiteral("aggregateCountsByKind"), QVariantMap{{QStringLiteral("task"), 100 - i * 10}}}
            });
        }
        view.setNodes(nodes);
        view.setSafeTopInset(64.0);
        view.setSafeBottomInset(60.0);
        view.setSafeLeftInset(260.0);
        view.setSafeRightInset(24.0);

        const QPointF safeCenter = view.viewportCenter();
        QVERIFY(qAbs(safeCenter.x() - (260.0 + (1000.0 - 260.0 - 24.0) * 0.5)) < 1.0);
        QVERIFY(qAbs(safeCenter.y() - (64.0 + (640.0 - 64.0 - 60.0) * 0.5)) < 1.0);

        auto renderAndCheck = [&]() {
            QImage img(1000, 640, QImage::Format_ARGB32_Premultiplied);
            img.fill(Qt::transparent);
            QPainter painter(&img);
            view.paint(&painter);
            painter.end();
        };

        // Default "top5" caps ordinary labels at <= 5 and clamps every pill inside safe viewport
        renderAndCheck();
        QVERIFY(view.m_aggregateLabelHitRegions.size() >= 1 && view.m_aggregateLabelHitRegions.size() <= 5);
        for (const auto &region : std::as_const(view.m_aggregateLabelHitRegions)) {
            QVERIFY2(region.bounds.top() >= 64.0, qPrintable(QStringLiteral("Label overlapped top safe inset: %1").arg(region.bounds.top())));
            QVERIFY2(region.bounds.bottom() <= 640.0 - 60.0, qPrintable(QStringLiteral("Label overlapped bottom safe inset: %1").arg(region.bounds.bottom())));
            QVERIFY2(region.bounds.left() >= 260.0, qPrintable(QStringLiteral("Label overlapped left safe inset: %1").arg(region.bounds.left())));
            QVERIFY2(region.bounds.right() <= 1000.0 - 24.0, qPrintable(QStringLiteral("Label overlapped right safe inset: %1").arg(region.bounds.right())));
        }

        // "hover" density hides ordinary labels until selected/hovered
        view.setLabelDensity(QStringLiteral("hover"));
        renderAndCheck();
        QCOMPARE(view.m_aggregateLabelHitRegions.size(), 0);

        view.setSelectedId(QStringLiteral("cluster:project:p0"));
        renderAndCheck();
        QCOMPARE(view.m_aggregateLabelHitRegions.size(), 1);
        QVERIFY(view.m_aggregateLabelHitRegions.first().bounds.top() >= 64.0);

        // Toggle classic backdrop cleanly
        view.setMinimalBackdrop(false);
        QVERIFY(!view.minimalBackdrop());
        renderAndCheck();
    }

    void themeManagerRegistersPluginThemesAndFallsBackToApple() {
        ThemeManager tm;
        QSignalSpy spy(&tm, &ThemeManager::themeChanged);

        QVariantMap cyberNeon;
        cyberNeon.insert(QStringLiteral("id"), QStringLiteral("cyber_neon"));
        cyberNeon.insert(QStringLiteral("name"), QStringLiteral("Cyber Neon"));
        cyberNeon.insert(QStringLiteral("description"), QStringLiteral("Dynamic plugin theme test"));
        cyberNeon.insert(QStringLiteral("dark"), QVariantMap{
            {QStringLiteral("accent"), QStringLiteral("#00F5D4")},
            {QStringLiteral("canvas"), QStringLiteral("#050814")},
            {QStringLiteral("surface"), QStringLiteral("#0B1126")},
        });
        cyberNeon.insert(QStringLiteral("light"), QVariantMap{
            {QStringLiteral("accent"), QStringLiteral("#0096C7")},
        });
        cyberNeon.insert(QStringLiteral("styleTokens"), QVariantMap{
            {QStringLiteral("cardRadius"), 16},
            {QStringLiteral("buttonRadius"), 10},
        });

        tm.registerPluginThemes({cyberNeon});
        QVERIFY(spy.count() >= 1);
        QCOMPARE(tm.pluginThemes().size(), 1);

        tm.applyStylePreset(QStringLiteral("cyber_neon"));
        QCOMPARE(tm.stylePreset(), QStringLiteral("cyber_neon"));
        QCOMPARE(tm.colors().value(QStringLiteral("accent")).toString(), QStringLiteral("#00F5D4"));
        QCOMPARE(tm.colors().value(QStringLiteral("canvas")).toString(), QStringLiteral("#050814"));

        // Unregistering all plugin themes must safely revert to apple_studio base preset without broken palette
        tm.registerPluginThemes({});
        QCOMPARE(tm.pluginThemes().size(), 0);
        QCOMPARE(tm.stylePreset(), QStringLiteral("apple_studio"));
        QVERIFY(!tm.colors().value(QStringLiteral("canvas")).toString().isEmpty());
        tm.resetAppearanceDefaults();
    }
};

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    app.setOrganizationName(QStringLiteral("MIPO"));
    app.setApplicationName(QStringLiteral("MIPO Memory Graph Tests"));
    GraphViewTest test;
    return QTest::qExec(&test, argc, argv);
}

#include "graphview_test.moc"
