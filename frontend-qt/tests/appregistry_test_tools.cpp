#include "appregistry_test.h"
#include "appregistry_internal.h"
#include "openidewindowmanager.h"
#include "sidecarmanager.h"

#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QHostAddress>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QNetworkProxy>
#include <QProcess>
#include <QTimer>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTemporaryDir>
#include <QTest>

namespace {
void startHttpEchoServer(QTcpServer &server, const QByteArray &body)
{
    QObject::connect(&server, &QTcpServer::newConnection, &server, [&server, body]() {
        while (QTcpSocket *sock = server.nextPendingConnection()) {
            QObject::connect(sock, &QTcpSocket::disconnected, sock, &QObject::deleteLater);
            QObject::connect(sock, &QTcpSocket::readyRead, sock, [sock, body]() {
                if (!sock->readAll().contains("\r\n\r\n") && sock->bytesAvailable() == 0) {
                    // Wait only until first request header block is present; in tests headers arrive in one chunk.
                }
                const QByteArray reply = "HTTP/1.1 200 OK\r\n"
                                         "Content-Type: text/plain\r\n"
                                         "Content-Length: " + QByteArray::number(body.size()) + "\r\n"
                                         "Connection: close\r\n\r\n" + body;
                sock->write(reply);
                sock->flush();
                sock->disconnectFromHost();
            });
        }
    });
}
} // namespace

void AppRegistryTest::loadTestControllerRunsRealLocalHttpBenchmark()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official loadtest sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    QTcpServer server;
    startHttpEchoServer(server, QByteArrayLiteral("pong"));
    QVERIFY(server.listen(QHostAddress::LocalHost, 0));

    AppRegistry reg;
    const QVariantMap inst = reg.installOfficialApp(QStringLiteral("mipo.loadtest"));
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(inst.value(QStringLiteral("message")).toString()));
    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.loadtest")));

    QVariantMap finishedSummary;
    QObject::connect(sc, &SidecarManager::eventReceived, this,
                     [&finishedSummary](const QString &appId, const QString &event, const QVariantMap &payload) {
        if (appId == QStringLiteral("mipo.loadtest") && event == QStringLiteral("finished")) {
            finishedSummary = payload;
        }
    });

    const QVariantMap started = sc->call(QStringLiteral("mipo.loadtest"), QStringLiteral("start"), {
        {QStringLiteral("config"), QVariantMap{
            {QStringLiteral("url"), QStringLiteral("http://127.0.0.1:%1/bench").arg(server.serverPort())},
            {QStringLiteral("method"), QStringLiteral("GET")},
            {QStringLiteral("concurrency"), 4},
            {QStringLiteral("totalRequests"), 12},
            {QStringLiteral("timeoutMs"), 5000},
            {QStringLiteral("bypassSystemProxy"), true}
        }}
    }, 10000).value(QStringLiteral("result")).toMap();
    QVERIFY2(started.value(QStringLiteral("ok")).toBool(), qPrintable(started.value(QStringLiteral("message")).toString()));
    QTRY_VERIFY_WITH_TIMEOUT(!finishedSummary.isEmpty(), 5000);

    QCOMPARE(finishedSummary.value(QStringLiteral("completed")).toLongLong(), 12LL);
    QCOMPARE(finishedSummary.value(QStringLiteral("succeeded")).toLongLong(), 12LL);
    QCOMPARE(finishedSummary.value(QStringLiteral("failed")).toLongLong(), 0LL);
    const QVariantMap statusCounts = finishedSummary.value(QStringLiteral("statusCounts")).toMap();
    QCOMPARE(statusCounts.value(QStringLiteral("200")).toLongLong(), 12LL);

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString reportPath = tmp.filePath(QStringLiteral("report.json"));
    const QVariantMap exported = sc->call(QStringLiteral("mipo.loadtest"), QStringLiteral("exportReport"),
                                          {{QStringLiteral("filePath"), reportPath}}, 8000)
                                     .value(QStringLiteral("result")).toMap();
    QVERIFY(exported.value(QStringLiteral("ok")).toBool());
    QVERIFY(QFile::exists(reportPath));
    sc->stop(QStringLiteral("mipo.loadtest"));
}

void AppRegistryTest::packetCaptureControllerCapturesHttpAndReplays()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official sniffer sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    QTcpServer upstream;
    startHttpEchoServer(upstream, QByteArrayLiteral("ok-sniffer"));
    QVERIFY(upstream.listen(QHostAddress::LocalHost, 0));

    AppRegistry reg;
    const QVariantMap inst = reg.installOfficialApp(QStringLiteral("mipo.sniffer"));
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(inst.value(QStringLiteral("message")).toString()));
    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.sniffer")));

    const QVariantMap started = sc->call(QStringLiteral("mipo.sniffer"), QStringLiteral("start"), {
        {QStringLiteral("config"), QVariantMap{{QStringLiteral("port"), 0}}}
    }, 8000).value(QStringLiteral("result")).toMap();
    QVERIFY2(started.value(QStringLiteral("ok")).toBool(), qPrintable(started.value(QStringLiteral("message")).toString()));
    const quint16 proxyPort = static_cast<quint16>(started.value(QStringLiteral("port")).toInt());
    QVERIFY(proxyPort > 0);

    QTcpSocket client;
    client.setProxy(QNetworkProxy::NoProxy);
    QByteArray responseData;
    QObject::connect(&client, &QTcpSocket::readyRead, &client, [&client, &responseData]() {
        responseData.append(client.readAll());
    });
    client.connectToHost(QHostAddress::LocalHost, proxyPort);
    QTRY_VERIFY_WITH_TIMEOUT(client.state() == QAbstractSocket::ConnectedState, 2000);
    const QByteArray rawReq =
        "GET http://127.0.0.1:" + QByteArray::number(upstream.serverPort()) + "/hello?x=1 HTTP/1.1\r\n"
        "Host: 127.0.0.1:" + QByteArray::number(upstream.serverPort()) + "\r\n"
        "User-Agent: SnifferTest/1.0\r\n\r\n";
    client.write(rawReq);
    client.flush();
    QTRY_VERIFY_WITH_TIMEOUT(responseData.contains("ok-sniffer"), 3000);

    QVariantList flows;
    QTRY_VERIFY_WITH_TIMEOUT(([&]() {
        flows = sc->call(QStringLiteral("mipo.sniffer"), QStringLiteral("listFlows"), {}, 5000)
                    .value(QStringLiteral("result")).toList();
        return !flows.isEmpty() && flows.first().toMap().value(QStringLiteral("status")).toInt() == 200;
    })(), 3000);

    const QVariantMap summary = flows.first().toMap();
    const int flowId = summary.value(QStringLiteral("id")).toInt();
    QCOMPARE(summary.value(QStringLiteral("method")).toString(), QStringLiteral("GET"));
    QCOMPARE(summary.value(QStringLiteral("status")).toInt(), 200);

    const QVariantMap detail = sc->call(QStringLiteral("mipo.sniffer"), QStringLiteral("flowDetail"),
                                        {{QStringLiteral("id"), flowId}}, 5000)
                                   .value(QStringLiteral("result")).toMap();
    QVERIFY(detail.value(QStringLiteral("responseBody")).toString().contains(QStringLiteral("ok-sniffer")));

    const QVariantMap replayed = sc->call(QStringLiteral("mipo.sniffer"), QStringLiteral("replayFlow"),
                                          {{QStringLiteral("id"), flowId}}, 10000)
                                     .value(QStringLiteral("result")).toMap();
    QVERIFY(replayed.value(QStringLiteral("ok")).toBool());
    QCOMPARE(replayed.value(QStringLiteral("status")).toInt(), 200);

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString harPath = tmp.filePath(QStringLiteral("capture.har"));
    const QVariantMap exported = sc->call(QStringLiteral("mipo.sniffer"), QStringLiteral("exportHar"),
                                          {{QStringLiteral("filePath"), harPath}}, 8000)
                                     .value(QStringLiteral("result")).toMap();
    QVERIFY(exported.value(QStringLiteral("ok")).toBool());

    QFile harFile(harPath);
    QVERIFY(harFile.open(QIODevice::ReadOnly));
    const QJsonObject root = QJsonDocument::fromJson(harFile.readAll()).object();
    QVERIFY(root.value(QStringLiteral("log")).toObject().value(QStringLiteral("entries")).toArray().size() >= 2);
    sc->stop(QStringLiteral("mipo.sniffer"));
}

void AppRegistryTest::videoEditorControllerProbesAndExportsRealClip()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official concat sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry reg;
    const QVariantMap inst = reg.installOfficialApp(QStringLiteral("mipo.concat"));
    QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(inst.value(QStringLiteral("message")).toString()));
    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.concat")));

    const QVariantMap env = sc->call(QStringLiteral("mipo.concat"), QStringLiteral("environment"), {}, 8000)
        .value(QStringLiteral("result")).toMap();
    if (!env.value(QStringLiteral("ffmpegAvailable")).toBool()
        || !env.value(QStringLiteral("ffprobeAvailable")).toBool()) {
        QSKIP("ffmpeg/ffprobe not installed on this runner");
    }

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString inputMp4 = tmp.filePath(QStringLiteral("sample.mp4"));
    const QString outputMp4 = tmp.filePath(QStringLiteral("exported.mp4"));

    QProcess gen;
    gen.start(env.value(QStringLiteral("ffmpegPath")).toString(), {
        QStringLiteral("-y"),
        QStringLiteral("-f"), QStringLiteral("lavfi"), QStringLiteral("-i"), QStringLiteral("color=c=blue:s=320x240:d=1.0"),
        QStringLiteral("-f"), QStringLiteral("lavfi"), QStringLiteral("-i"), QStringLiteral("sine=frequency=440:duration=1.0"),
        QStringLiteral("-c:v"), QStringLiteral("libx264"), QStringLiteral("-c:a"), QStringLiteral("aac"),
        inputMp4
    });
    QVERIFY(gen.waitForFinished(10000));
    QCOMPARE(gen.exitCode(), 0);

    const QVariantMap probed = sc->call(QStringLiteral("mipo.concat"), QStringLiteral("probeMedia"),
                                        {{QStringLiteral("filePath"), inputMp4}}, 12000)
        .value(QStringLiteral("result")).toMap();
    QVERIFY(probed.value(QStringLiteral("ok")).toBool());
    QCOMPARE(probed.value(QStringLiteral("mediaType")).toString(), QStringLiteral("video"));
    QCOMPARE(probed.value(QStringLiteral("width")).toInt(), 320);
    QCOMPARE(probed.value(QStringLiteral("height")).toInt(), 240);

    const QVariantMap frame = sc->call(QStringLiteral("mipo.concat"), QStringLiteral("extractFrame"),
                                       {{QStringLiteral("filePath"), inputMp4}, {QStringLiteral("timeSec"), 0.2}, {QStringLiteral("maxWidth"), 320}}, 12000)
        .value(QStringLiteral("result")).toMap();
    QVERIFY(frame.value(QStringLiteral("ok")).toBool());
    QVERIFY(QFile::exists(frame.value(QStringLiteral("filePath")).toString()));

    QVariantMap finishedResult;
    QEventLoop waitLoop;
    QTimer waitTimer;
    waitTimer.setSingleShot(true);
    QObject::connect(&waitTimer, &QTimer::timeout, &waitLoop, &QEventLoop::quit);
    const QMetaObject::Connection evConn = QObject::connect(
        sc, &SidecarManager::eventReceived, &waitLoop,
        [&](const QString &evAppId, const QString &evName, const QVariantMap &payload) {
            if (evAppId == QLatin1String("mipo.concat") && evName == QLatin1String("exportFinished")) {
                finishedResult = payload;
                waitLoop.quit();
            }
        });

    const QVariantMap started = sc->call(QStringLiteral("mipo.concat"), QStringLiteral("startExport"), {
        {QStringLiteral("projectSpec"), QVariantMap{
            {QStringLiteral("outputPath"), outputMp4},
            {QStringLiteral("width"), 640},
            {QStringLiteral("height"), 360},
            {QStringLiteral("fps"), 24},
            {QStringLiteral("codec"), QStringLiteral("h264")},
            {QStringLiteral("quality"), QStringLiteral("fast")},
            {QStringLiteral("clips"), QVariantList{
                QVariantMap{
                    {QStringLiteral("path"), inputMp4},
                    {QStringLiteral("mediaType"), QStringLiteral("video")},
                    {QStringLiteral("trimIn"), 0.0},
                    {QStringLiteral("trimOut"), 0.8},
                    {QStringLiteral("speed"), 1.0},
                    {QStringLiteral("hasAudio"), true},
                    {QStringLiteral("filter"), QStringLiteral("vivid")}
                }
            }}
        }}
    }, 15000).value(QStringLiteral("result")).toMap();
    QVERIFY(started.value(QStringLiteral("ok")).toBool());
    if (finishedResult.isEmpty()) {
        waitTimer.start(15000);
        waitLoop.exec();
    }
    QObject::disconnect(evConn);
    QVERIFY2(finishedResult.value(QStringLiteral("ok")).toBool(),
             qPrintable(finishedResult.value(QStringLiteral("message")).toString()));
    QVERIFY(QFileInfo(outputMp4).size() > 1000);
    QVERIFY(reg.uninstallApp(QStringLiteral("mipo.concat"), true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::remoteScansConversationsSwitchesAndCreatesNewChat()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official remote sub-app is excluded in opensource-core builds.");
#endif
    QTemporaryDir homeTmp;
    QVERIFY(homeTmp.isValid());
    const QString codexDir = homeTmp.filePath(QStringLiteral(".codex/sessions/2026/11/27"));
    const QString claudeDir = homeTmp.filePath(QStringLiteral(".claude/projects/-tmp-demo"));
    QVERIFY(QDir().mkpath(codexDir));
    QVERIFY(QDir().mkpath(claudeDir));

    QFile codexFile(codexDir + QStringLiteral("/rollout-2026-11-27-01a1.jsonl"));
    QVERIFY(codexFile.open(QIODevice::WriteOnly));
    codexFile.write(
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"01a1-codex-uuid\",\"cwd\":\"/tmp/demo-codex\"}}\n"
        "{\"type\":\"response_item\",\"payload\":{\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<environment_context>skip</environment_context>\"}]}}\n"
        "{\"type\":\"response_item\",\"payload\":{\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"修复远程弹窗与对话切换功能\"}]}}\n"
    );
    codexFile.close();

    QFile claudeFile(claudeDir + QStringLiteral("/cc-session-99.jsonl"));
    QVERIFY(claudeFile.open(QIODevice::WriteOnly));
    claudeFile.write(
        "{\"type\":\"custom-title\",\"customTitle\":\"重构后端 WebSocket\",\"sessionId\":\"cc-session-99\"}\n"
        "{\"type\":\"user\",\"sessionId\":\"cc-session-99\",\"cwd\":\"/tmp/demo-claude\",\"message\":{\"content\":\"hello\"}}\n"
    );
    claudeFile.close();

    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry reg;
    QVERIFY2(reg.installOfficialApp(QStringLiteral("mipo.remote")).value(QStringLiteral("ok")).toBool(),
             "Expected mipo.remote to install cleanly");

    const QVariantMap listed = reg.remoteAgentDispatch(QStringLiteral("list_conversations"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("homeDir"), homeTmp.path()}
    });
    QVERIFY(listed.value(QStringLiteral("ok")).toBool());
    const QVariantList codexConvs = listed.value(QStringLiteral("conversations")).toList();
    QCOMPARE(codexConvs.size(), 1);
    const QVariantMap c0 = codexConvs.first().toMap();
    QCOMPARE(c0.value(QStringLiteral("id")).toString(), QStringLiteral("01a1-codex-uuid"));
    QCOMPARE(c0.value(QStringLiteral("title")).toString(), QStringLiteral("修复远程弹窗与对话切换功能"));
    QCOMPARE(c0.value(QStringLiteral("projectDir")).toString(), QStringLiteral("/tmp/demo-codex"));

    const QVariantMap claudeListed = reg.remoteAgentDispatch(QStringLiteral("list_conversations"), {
        {QStringLiteral("agentId"), QStringLiteral("claude-code")},
        {QStringLiteral("homeDir"), homeTmp.path()}
    });
    QVERIFY(claudeListed.value(QStringLiteral("ok")).toBool());
    const QVariantList claudeConvs = claudeListed.value(QStringLiteral("conversations")).toList();
    QCOMPARE(claudeConvs.size(), 1);
    QCOMPARE(claudeConvs.first().toMap().value(QStringLiteral("title")).toString(), QStringLiteral("重构后端 WebSocket"));

    const QVariantMap selected = reg.remoteAgentDispatch(QStringLiteral("quick_action"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("op"), QStringLiteral("select_conversation")},
        {QStringLiteral("conversationId"), QStringLiteral("01a1-codex-uuid")},
        {QStringLiteral("title"), QStringLiteral("修复远程弹窗与对话切换功能")},
        {QStringLiteral("projectDir"), QStringLiteral("/tmp/demo-codex")}
    });
    QVERIFY(selected.value(QStringLiteral("ok")).toBool());

    const QVariantMap readRes = reg.remoteAgentDispatch(QStringLiteral("read_output"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("homeDir"), homeTmp.path()}
    });
    QVERIFY(readRes.value(QStringLiteral("ok")).toBool());
    QVERIFY(readRes.contains(QStringLiteral("dialogs")));
    QVERIFY(readRes.contains(QStringLiteral("conversations")));
    QCOMPARE(readRes.value(QStringLiteral("activeConversation")).toMap().value(QStringLiteral("id")).toString(),
             QStringLiteral("01a1-codex-uuid"));

    const QVariantMap newChat = reg.remoteAgentDispatch(QStringLiteral("quick_action"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("op"), QStringLiteral("new_chat")}
    });
    QVERIFY(newChat.value(QStringLiteral("ok")).toBool());
    QCOMPARE(newChat.value(QStringLiteral("conversationTitle")).toString(), QStringLiteral("新对话"));
    const QVariantMap afterNew = reg.remoteAgentDispatch(QStringLiteral("read_output"), {
        {QStringLiteral("agentId"), QStringLiteral("codex")},
        {QStringLiteral("homeDir"), homeTmp.path()}
    });
    QCOMPARE(afterNew.value(QStringLiteral("activeConversation")).toMap().value(QStringLiteral("id")).toString(), QString());
}

void AppRegistryTest::detectsCustomPortLocalProxiesViaProtocolProbing()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official devproxy sub-app is excluded in opensource-core builds.");
#endif
    auto attachMockProxy = [](QTcpServer &server, const QString &mode) {
        QObject::connect(&server, &QTcpServer::newConnection, &server, [&server, mode]() {
            while (QTcpSocket *sock = server.nextPendingConnection()) {
                QObject::connect(sock, &QTcpSocket::disconnected, sock, &QObject::deleteLater);
                QObject::connect(sock, &QTcpSocket::readyRead, sock, [sock, mode]() {
                    const QByteArray req = sock->readAll();
                    if (req.isEmpty()) return;
                    if (static_cast<unsigned char>(req.at(0)) == 0x05) {
                        if (mode == QStringLiteral("socks") || mode == QStringLiteral("mixed")) {
                            static const char kSocksOk[2] = {0x05, 0x00};
                            sock->write(kSocksOk, 2);
                            sock->flush();
                        } else {
                            sock->write("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
                            sock->flush();
                            sock->disconnectFromHost();
                        }
                        return;
                    }
                    if (req.startsWith("CONNECT ")) {
                        if (mode == QStringLiteral("http") || mode == QStringLiteral("mixed")) {
                            sock->write("HTTP/1.1 200 Connection Established\r\n\r\n");
                            sock->flush();
                        } else if (mode == QStringLiteral("web_405")) {
                            sock->write("HTTP/1.1 405 Method Not Allowed\r\nContent-Type: text/html\r\nContent-Length: 10\r\n\r\nNotAllowed");
                            sock->flush();
                            sock->disconnectFromHost();
                        } else if (mode == QStringLiteral("web_200_html")) {
                            sock->write("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 11\r\n\r\n<h1>Hi</h1>");
                            sock->flush();
                            sock->disconnectFromHost();
                        } else {
                            sock->disconnectFromHost();
                        }
                    }
                });
            }
        });
    };

    QTcpServer mixedServer, web405Server, webHtmlServer;
    attachMockProxy(mixedServer, QStringLiteral("mixed"));
    attachMockProxy(web405Server, QStringLiteral("web_405"));
    attachMockProxy(webHtmlServer, QStringLiteral("web_200_html"));

    QVERIFY(mixedServer.listen(QHostAddress::LocalHost, 0));
    QVERIFY(web405Server.listen(QHostAddress::LocalHost, 0));
    QVERIFY(webHtmlServer.listen(QHostAddress::LocalHost, 0));

    // End-to-end via mipo-sidecar-devproxy: auto-discovers custom-port mixed proxy and excludes ordinary web servers.
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry reg;
    QVERIFY(reg.installOfficialApp(QStringLiteral("mipo.devproxy")).value(QStringLiteral("ok")).toBool());
    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    const QVariantMap status = sc->call(QStringLiteral("mipo.devproxy"), QStringLiteral("detectLocalProxyStatus"),
        {{QStringLiteral("customHost"), QStringLiteral("127.0.0.1")}, {QStringLiteral("customPort"), 1}}, 12000)
        .value(QStringLiteral("result")).toMap();
    QVERIFY(status.value(QStringLiteral("ok")).toBool());
    const QVariantList openPorts = status.value(QStringLiteral("openPorts")).toList();
    bool foundMixed = false;
    bool foundWeb405 = false;
    bool foundWebHtml = false;
    for (const QVariant &v : openPorts) {
        const QVariantMap m = v.toMap();
        const int p = m.value(QStringLiteral("port")).toInt();
        if (p == mixedServer.serverPort()) {
            foundMixed = true;
            QCOMPARE(m.value(QStringLiteral("kind")).toString(), QStringLiteral("mixed"));
            QVERIFY(m.value(QStringLiteral("protocolVerified")).toBool());
        }
        if (p == web405Server.serverPort()) foundWeb405 = true;
        if (p == webHtmlServer.serverPort()) foundWebHtml = true;
    }
    QVERIFY2(foundMixed, "Expected mipo-sidecar-devproxy to auto-discover custom-port mixed proxy");
    QVERIFY2(!foundWeb405, "Expected ordinary 405 web server NOT to be reported as a proxy");
    QVERIFY2(!foundWebHtml, "Expected ordinary 200 HTML web server NOT to be reported as a proxy");
    QVERIFY(reg.uninstallApp(QStringLiteral("mipo.devproxy"), true, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::wslPathsAndRemoteWindowDispatch()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official remote sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry reg;
    QVERIFY(reg.installOfficialApp(QStringLiteral("mipo.remote")).value(QStringLiteral("ok")).toBool());
    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.remote")));

    const char16_t utf16Raw[] = u"Ubuntu-24.04\r\nDebian\r\n\r\n";
    const QByteArray rawUtf16(reinterpret_cast<const char *>(utf16Raw), sizeof(utf16Raw) - sizeof(char16_t));
    const QStringList distros = sc->call(QStringLiteral("mipo.remote"), QStringLiteral("wsl.parseDistros"), {
        {QStringLiteral("rawBase64"), QString::fromLatin1(rawUtf16.toBase64())}
    }, 8000).value(QStringLiteral("result")).toMap().value(QStringLiteral("distros")).toStringList();
    QCOMPARE(distros, QStringList({QStringLiteral("Ubuntu-24.04"), QStringLiteral("Debian")}));

    const QVariantMap parsed = sc->call(QStringLiteral("mipo.remote"), QStringLiteral("wsl.parseUnc"), {
        {QStringLiteral("path"), QStringLiteral("\\\\wsl.localhost\\Ubuntu-24.04\\home\\dev\\repo")}
    }, 8000).value(QStringLiteral("result")).toMap();
    QVERIFY(parsed.value(QStringLiteral("isWsl")).toBool());
    QCOMPARE(parsed.value(QStringLiteral("distro")).toString(), QStringLiteral("Ubuntu-24.04"));
    QCOMPARE(parsed.value(QStringLiteral("linuxPath")).toString(), QStringLiteral("/home/dev/repo"));

    const QString normPath = sc->call(QStringLiteral("mipo.remote"), QStringLiteral("wsl.normalizeLinuxPath"), {
        {QStringLiteral("path"), QStringLiteral("/home/dev//proj/../repo/")}
    }, 8000).value(QStringLiteral("result")).toMap().value(QStringLiteral("path")).toString();
    QCOMPARE(normPath, QStringLiteral("/home/dev/repo"));

    const QString vscodeUri = sc->call(QStringLiteral("mipo.remote"), QStringLiteral("wsl.buildVscodeUri"), {
        {QStringLiteral("distro"), QStringLiteral("Ubuntu-24.04")},
        {QStringLiteral("linuxPath"), QStringLiteral("/home/dev/repo")}
    }, 8000).value(QStringLiteral("result")).toMap().value(QStringLiteral("uri")).toString();
    QCOMPARE(vscodeUri, QStringLiteral("vscode-remote://wsl+Ubuntu-24.04/home/dev/repo"));

    const QVariantMap openCmd = sc->call(QStringLiteral("mipo.remote"), QStringLiteral("wsl.buildOpenProjectCommand"), {
        {QStringLiteral("agentId"), QStringLiteral("cursor")},
        {QStringLiteral("projectPath"), QStringLiteral("/home/dev/repo")},
        {QStringLiteral("envId"), QStringLiteral("wsl:Ubuntu-24.04")},
        {QStringLiteral("distro"), QStringLiteral("Ubuntu-24.04")},
        {QStringLiteral("appPath"), QStringLiteral("C:/Program Files/cursor/Cursor.exe")},
        {QStringLiteral("cliPath"), QString()},
        {QStringLiteral("platform"), QStringLiteral("windows")}
    }, 8000).value(QStringLiteral("result")).toMap();
    QCOMPARE(openCmd.value(QStringLiteral("program")).toString(), QStringLiteral("C:/Program Files/cursor/Cursor.exe"));
    QCOMPARE(openCmd.value(QStringLiteral("args")).toStringList(),
             QStringList({QStringLiteral("--folder-uri"), QStringLiteral("vscode-remote://wsl+Ubuntu-24.04/home/dev/repo")}));
}

void AppRegistryTest::officialCatalogIncludesGComputeAndBinaryHelpers()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official gcompute sub-app is excluded in opensource-core builds.");
#endif
    AppRegistry reg;
    const QVariantMap res = reg.installOfficialApp(QStringLiteral("mipo.gcompute"));
    QVERIFY2(res.value(QStringLiteral("ok")).toBool(), qPrintable(res.value(QStringLiteral("message")).toString()));
    const QString gcomputeUrl = res.value(QStringLiteral("app")).toMap().value(QStringLiteral("entryUrl")).toString();
    QVERIFY2(gcomputeUrl.startsWith(QStringLiteral("file://")) && gcomputeUrl.endsWith(QStringLiteral("/main.qml")),
             qPrintable(gcomputeUrl));
    QVERIFY(!gcomputeUrl.startsWith(QStringLiteral("qrc:")));
    QVERIFY(reg.uninstallApp(QStringLiteral("mipo.gcompute"), true).value(QStringLiteral("ok")).toBool());

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString binPath = tmp.filePath(QStringLiteral("sample.bin"));
    const QByteArray payload("mipo-gcompute-binary-test-123456");
    const QVariantMap saved = reg.saveBase64ToFile(binPath, QString::fromLatin1(payload.toBase64()));
    QVERIFY(saved.value(QStringLiteral("ok")).toBool());
    const QVariantMap loaded = reg.readFileAsBase64(binPath);
    QVERIFY(loaded.value(QStringLiteral("ok")).toBool());
    QCOMPARE(QByteArray::fromBase64(loaded.value(QStringLiteral("base64")).toByteArray()), payload);

    const QVariantList catalog = reg.listOfficialCatalogApps();
    bool hasDevStack = false;
    bool hasOpenStore = false;
    bool hasStreamTv = false;
    for (const QVariant &entry : catalog) {
        const QString cid = entry.toMap().value(QStringLiteral("id")).toString();
        if (cid == QStringLiteral("mipo.devstack")) hasDevStack = true;
        else if (cid == QStringLiteral("mipo.openstore")) hasOpenStore = true;
        else if (cid == QStringLiteral("mipo.streamtv")) hasStreamTv = true;
    }
    QVERIFY2(hasDevStack, "Official catalog missing mipo.devstack");
    QVERIFY2(hasOpenStore, "Official catalog missing mipo.openstore");
    QVERIFY2(hasStreamTv, "Official catalog missing mipo.streamtv");

    for (const QString &appId : {QStringLiteral("mipo.devstack"),
                                  QStringLiteral("mipo.openstore"),
                                  QStringLiteral("mipo.streamtv")}) {
        const QVariantMap inst = reg.installOfficialApp(appId);
        QVERIFY2(inst.value(QStringLiteral("ok")).toBool(), qPrintable(appId + QLatin1Char(' ') + inst.value(QStringLiteral("message")).toString()));
        const QString url = inst.value(QStringLiteral("app")).toMap().value(QStringLiteral("entryUrl")).toString();
        QVERIFY2(url.startsWith(QStringLiteral("file://")) && url.endsWith(QStringLiteral("/main.qml")), qPrintable(url));
        QVERIFY(reg.uninstallApp(appId, true).value(QStringLiteral("ok")).toBool());
    }
}

void AppRegistryTest::appGuardControllerDetectsReadersHardensAclAndAudits()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official appguard sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString guardedDir = tmp.filePath(QStringLiteral("secret-vault"));
    QVERIFY(QDir().mkpath(guardedDir));
    const QString guardedFile = guardedDir + QStringLiteral("/token.dat");
    QFile f(guardedFile);
    QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Truncate));
    f.write("super-secret-data-payload");
    f.close();

    AppRegistry reg;
    const QVariantMap installed = reg.installOfficialApp(QStringLiteral("mipo.appguard"));
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(), qPrintable(installed.value(QStringLiteral("message")).toString()));
    const QString entryUrl = installed.value(QStringLiteral("app")).toMap().value(QStringLiteral("entryUrl")).toString();
    QVERIFY2(entryUrl.startsWith(QStringLiteral("file://")) && entryUrl.endsWith(QStringLiteral("/main.qml")), qPrintable(entryUrl));

    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    QVERIFY(sc->hasSidecar(QStringLiteral("mipo.appguard")));

    const QString appId = QStringLiteral("mipo.appguard");
    QVERIFY(sc->call(appId, QStringLiteral("setStoragePath"),
                     {{QStringLiteral("filePath"), tmp.filePath(QStringLiteral("appguard-state.json"))}}, 8000)
                .value(QStringLiteral("ok")).toBool());

    // 1. Add protection rule and verify persistence
    const QVariantMap added = sc->call(appId, QStringLiteral("addRule"), {
        {QStringLiteral("rule"), QVariantMap{
            {QStringLiteral("name"), QStringLiteral("Test Vault")},
            {QStringLiteral("paths"), QStringList{guardedDir}},
            {QStringLiteral("trustedProcesses"), QStringList{}}
        }}
    }, 8000).value(QStringLiteral("result")).toMap();
    QVERIFY2(added.value(QStringLiteral("ok")).toBool(), qPrintable(added.value(QStringLiteral("message")).toString()));
    const QString ruleId = added.value(QStringLiteral("rule")).toMap().value(QStringLiteral("id")).toString();
    QVERIFY(!ruleId.isEmpty());
    QCOMPARE(sc->call(appId, QStringLiteral("listRules"), {}, 8000).value(QStringLiteral("result")).toList().size(), 1);

    // 2. Protected system processes must NEVER be terminable
    QVERIFY(sc->call(appId, QStringLiteral("isProtectedSystemProcess"),
                     {{QStringLiteral("pid"), 1}, {QStringLiteral("processName"), QStringLiteral("launchd")}}, 8000)
                .value(QStringLiteral("result")).toMap().value(QStringLiteral("protected")).toBool());
    QVERIFY(sc->call(appId, QStringLiteral("isProtectedSystemProcess"),
                     {{QStringLiteral("pid"), QCoreApplication::applicationPid()}, {QStringLiteral("processName"), QStringLiteral("mipo-ai")}}, 8000)
                .value(QStringLiteral("result")).toMap().value(QStringLiteral("protected")).toBool());
    const QVariantMap refusedTerm = sc->call(appId, QStringLiteral("terminateProcess"),
                                             {{QStringLiteral("pid"), 1}, {QStringLiteral("force"), false}}, 8000)
                                        .value(QStringLiteral("result")).toMap();
    QVERIFY(!refusedTerm.value(QStringLiteral("ok")).toBool());

#if defined(Q_OS_MACOS) || defined(Q_OS_LINUX)
    // 3. Spawn a real external child process holding an open read handle inside the guarded directory
    QProcess reader;
    reader.start(QStringLiteral("/bin/sh"), QStringList{
        QStringLiteral("-c"),
        QStringLiteral("exec 3< \"$1\"; sleep 12"),
        QStringLiteral("sh"),
        guardedFile
    });
    QVERIFY2(reader.waitForStarted(3000), "Failed to spawn test reader process");
    const qint64 readerPid = reader.processId();
    QVERIFY(readerPid > 0);
    QTest::qWait(250);

    const QVariantMap scanRes = sc->call(appId, QStringLiteral("scanNow"), {}, 15000).value(QStringLiteral("result")).toMap();
    QVERIFY(scanRes.value(QStringLiteral("ok")).toBool());
    const QVariantList alerts = sc->call(appId, QStringLiteral("listAlerts"),
                                         {{QStringLiteral("ruleId"), ruleId}, {QStringLiteral("statusFilter"), QString()}}, 8000)
                                    .value(QStringLiteral("result")).toList();
    bool foundReaderAlert = false;
    int readerAlertId = 0;
    for (const QVariant &item : alerts) {
        const QVariantMap m = item.toMap();
        if (m.value(QStringLiteral("pid")).toLongLong() == readerPid) {
            foundReaderAlert = true;
            readerAlertId = m.value(QStringLiteral("id")).toInt();
            break;
        }
    }
    QVERIFY2(foundReaderAlert, "Expected mipo-sidecar-appguard scanNow() to detect external process holding protected file");
    QVERIFY(readerAlertId > 0);

    // 4. Terminate the unauthorized reader via sidecar
    const QVariantMap termRes = sc->call(appId, QStringLiteral("terminateProcess"),
                                         {{QStringLiteral("pid"), readerPid}, {QStringLiteral("force"), true}}, 8000)
                                    .value(QStringLiteral("result")).toMap();
    QVERIFY2(termRes.value(QStringLiteral("ok")).toBool(), qPrintable(termRes.value(QStringLiteral("message")).toString()));
    reader.waitForFinished(3000);
    QCOMPARE(reader.state(), QProcess::NotRunning);

    // 5. Harden POSIX permissions (0500 / 0400 read-only lock) and verify + restore
    const QVariantMap hardened = sc->call(appId, QStringLiteral("hardenPathPermissions"),
                                          {{QStringLiteral("path"), guardedDir}, {QStringLiteral("readOnlyLock"), true}}, 15000)
                                     .value(QStringLiteral("result")).toMap();
    QVERIFY2(hardened.value(QStringLiteral("ok")).toBool(), qPrintable(hardened.value(QStringLiteral("message")).toString()));
    const QVariantMap posture = sc->call(appId, QStringLiteral("inspectPathSecurity"),
                                         {{QStringLiteral("path"), guardedDir}}, 8000)
                                    .value(QStringLiteral("result")).toMap();
    QVERIFY(posture.value(QStringLiteral("exists")).toBool());
    QCOMPARE(posture.value(QStringLiteral("risk")).toString(), QStringLiteral("safe"));
    QVERIFY(posture.value(QStringLiteral("readOnlyLocked")).toBool());
    const QVariantMap restored = sc->call(appId, QStringLiteral("restorePathPermissions"),
                                          {{QStringLiteral("path"), guardedDir}}, 15000)
                                     .value(QStringLiteral("result")).toMap();
    QVERIFY2(restored.value(QStringLiteral("ok")).toBool(), qPrintable(restored.value(QStringLiteral("message")).toString()));
    const QVariantMap afterRestore = sc->call(appId, QStringLiteral("inspectPathSecurity"),
                                              {{QStringLiteral("path"), guardedDir}}, 8000)
                                         .value(QStringLiteral("result")).toMap();
    QVERIFY(!afterRestore.value(QStringLiteral("readOnlyLocked")).toBool());
#endif

    // 6. Export JSON audit report and verify contents
    const QString reportPath = tmp.filePath(QStringLiteral("audit-report.json"));
    const QVariantMap exp = sc->call(appId, QStringLiteral("exportAuditReport"),
                                     {{QStringLiteral("filePath"), reportPath}}, 8000)
                                .value(QStringLiteral("result")).toMap();
    QVERIFY2(exp.value(QStringLiteral("ok")).toBool(), qPrintable(exp.value(QStringLiteral("message")).toString()));
    QFile rf(reportPath);
    QVERIFY(rf.open(QIODevice::ReadOnly));
    const QJsonObject reportObj = QJsonDocument::fromJson(rf.readAll()).object();
    QVERIFY(reportObj.contains(QStringLiteral("rules")));
    QVERIFY(reportObj.contains(QStringLiteral("alerts")));
    QCOMPARE(reportObj.value(QStringLiteral("rules")).toArray().size(), 1);

    sc->stop(appId);
    QVERIFY(reg.uninstallApp(appId, true).value(QStringLiteral("ok")).toBool());
}

void AppRegistryTest::colabComputeControllerParsesOutputsAndBuildsScripts()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official gcompute sub-app is excluded in opensource-core builds.");
#endif
    qputenv("MIPO_OFFICIAL_APPS_DIR", officialAppsSourceDir.toUtf8());
    AppRegistry reg;
    const QVariantMap installed = reg.installOfficialApp(QStringLiteral("mipo.gcompute"));
    QVERIFY2(installed.value(QStringLiteral("ok")).toBool(), qPrintable(installed.value(QStringLiteral("message")).toString()));
    QFile gcManifestFile(QDir(officialAppsSourceDir).filePath(QStringLiteral("mipo.gcompute/manifest.json")));
    QVERIFY(gcManifestFile.open(QIODevice::ReadOnly));
    const QString expectedGcVersion = QJsonDocument::fromJson(gcManifestFile.readAll())
        .object().value(QStringLiteral("version")).toString();
    QVERIFY(!expectedGcVersion.isEmpty());
    QCOMPARE(installed.value(QStringLiteral("app")).toMap().value(QStringLiteral("version")).toString(), expectedGcVersion);
    const QString entryPath = QUrl(installed.value(QStringLiteral("app")).toMap().value(QStringLiteral("entryUrl")).toString()).toLocalFile();
    const QDir installedDir = QFileInfo(entryPath).absoluteDir();
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeSidecarBridge.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeColabTab.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeColabMediaPane.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeColabLlmPane.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeColabConsolePane.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeColabApiPane.qml"))));
    QVERIFY(QFileInfo::exists(installedDir.filePath(QStringLiteral("GComputeSpinBox.qml"))));

    auto *sc = qobject_cast<SidecarManager *>(reg.sidecarManager());
    QVERIFY(sc != nullptr);
    auto gc = [&](const QString &method, const QVariantMap &params = {}) -> QVariantMap {
        const QVariantMap r = sc->call(QStringLiteral("mipo.gcompute"), method, params, 12000);
        if (!r.value(QStringLiteral("ok")).toBool()) {
            qWarning("mipo.gcompute sidecar call %s failed: %s", qPrintable(method), qPrintable(r.value(QStringLiteral("message")).toString()));
        }
        return r.value(QStringLiteral("result")).toMap();
    };

    // 1. ANSI stripping
    QCOMPARE(gc(QStringLiteral("stripAnsi"), {{QStringLiteral("text"), QStringLiteral("\x1b[32mOK\x1b[0m\r\nLine2")}})
                 .value(QStringLiteral("text")).toString(),
             QStringLiteral("OK\nLine2"));

    // 2. Parse colab sessions & status lines
    const QString sessOut = QStringLiteral(
        "[mipo-gpu] m-s-abc123 | Hardware: T4 | Shape: Standard | Variant: GPU | Status: IDLE\n"
        "[?] m-s-orphan9 | Hardware: A100 | Shape: High-RAM | Variant: GPU\n");
    const QVariantList sessions = gc(QStringLiteral("parseSessionLines"), {{QStringLiteral("output"), sessOut}})
                                      .value(QStringLiteral("sessions")).toList();
    QCOMPARE(sessions.size(), 2);
    QCOMPARE(sessions.at(0).toMap().value(QStringLiteral("name")).toString(), QStringLiteral("mipo-gpu"));
    QCOMPARE(sessions.at(0).toMap().value(QStringLiteral("hardware")).toString(), QStringLiteral("T4"));
    QCOMPARE(sessions.at(0).toMap().value(QStringLiteral("status")).toString(), QStringLiteral("IDLE"));
    QVERIFY(!sessions.at(0).toMap().value(QStringLiteral("isOrphan")).toBool());
    QVERIFY(sessions.at(1).toMap().value(QStringLiteral("isOrphan")).toBool());
    QCOMPARE(sessions.at(1).toMap().value(QStringLiteral("hardware")).toString(), QStringLiteral("A100"));

    // 3. Parse colab usage & whoami
    const QVariantMap usage = gc(QStringLiteral("parseUsageOutput"), {{QStringLiteral("output"), QStringLiteral(
        "Current balance: 85.40 compute units\n"
        "Usage rate: 1.96/hr\n"
        "Active assignments: 2\n")}});
    QCOMPARE(usage.value(QStringLiteral("balance")).toString(), QStringLiteral("85.40 compute units"));
    QCOMPARE(usage.value(QStringLiteral("rate")).toString(), QStringLiteral("1.96/hr"));
    QCOMPARE(usage.value(QStringLiteral("activeAssignments")).toInt(), 2);

    const QVariantMap who = gc(QStringLiteral("parseWhoamiOutput"), {{QStringLiteral("output"), QStringLiteral(
        "Auth provider: oauth2\n"
        "Email:         dev@example.com\n"
        "Expires in:    58m\n")}});
    QCOMPARE(who.value(QStringLiteral("provider")).toString(), QStringLiteral("oauth2"));
    QCOMPARE(who.value(QStringLiteral("email")).toString(), QStringLiteral("dev@example.com"));
    QCOMPARE(who.value(QStringLiteral("expiresIn")).toString(), QStringLiteral("58m"));

    // 4. Parse colab ls
    const QVariantList ls = gc(QStringLiteral("parseRemoteLsOutput"), {
        {QStringLiteral("output"), QStringLiteral("[colab] ok\nsample_data/\nmipo_outputs/\nvideo.mp4\n")},
        {QStringLiteral("basePath"), QStringLiteral("/content")},
    }).value(QStringLiteral("entries")).toList();
    QCOMPARE(ls.size(), 3);
    QVERIFY(ls.at(0).toMap().value(QStringLiteral("isDir")).toBool());
    QCOMPARE(ls.at(0).toMap().value(QStringLiteral("fullPath")).toString(), QStringLiteral("/content/sample_data"));
    QVERIFY(!ls.at(2).toMap().value(QStringLiteral("isDir")).toBool());
    QCOMPARE(ls.at(2).toMap().value(QStringLiteral("fullPath")).toString(), QStringLiteral("/content/video.mp4"));

    // 5. Extract structured JSON marker
    const QVariantMap extracted = gc(QStringLiteral("extractMarkedJson"), {{QStringLiteral("output"), QStringLiteral(
        "[1/4] loading...\n__MIPO_RESULT_JSON_BEGIN__\n{\"ok\":true,\"gpuName\":\"Tesla T4\",\"tokensOut\":42}\n__MIPO_RESULT_JSON_END__\n")}});
    QVERIFY(extracted.value(QStringLiteral("ok")).toBool());
    QCOMPARE(extracted.value(QStringLiteral("gpuName")).toString(), QStringLiteral("Tesla T4"));
    QCOMPARE(extracted.value(QStringLiteral("tokensOut")).toInt(), 42);

    // 6. Generated Python scripts handle arbitrary quotes/Unicode safely and pass Python syntax check
    const QString llmPy = gc(QStringLiteral("buildLlmPythonScript"), {{QStringLiteral("request"), QVariantMap{
        {QStringLiteral("modelId"), QStringLiteral("Qwen/Qwen2.5-7B-Instruct")},
        {QStringLiteral("quantization"), QStringLiteral("auto")},
        {QStringLiteral("systemPrompt"), QStringLiteral("中文系统提示 '单引号' \"双引号\" \n换行")},
        {QStringLiteral("messages"), QVariantList{QVariantMap{
            {QStringLiteral("role"), QStringLiteral("user")},
            {QStringLiteral("text"), QStringLiteral("测试 \"引号\" 和 '''三引号'''")},
        }}},
    }}}).value(QStringLiteral("script")).toString();
    QVERIFY(llmPy.contains(QStringLiteral("_MIPO_LLM_CACHE")));
    QVERIFY(llmPy.contains(QStringLiteral("BitsAndBytesConfig")));
    QVERIFY(llmPy.contains(QStringLiteral("__MIPO_RESULT_JSON_BEGIN__")));

    const QString mediaPy = gc(QStringLiteral("buildMediaPythonScript"), {
        {QStringLiteral("request"), QVariantMap{
            {QStringLiteral("presetId"), QStringLiteral("wan21-1.3b")},
            {QStringLiteral("prompt"), QStringLiteral("Cyberpunk Kyoto 'rain' \"neon\"")},
            {QStringLiteral("width"), 832},
            {QStringLiteral("height"), 480},
            {QStringLiteral("numFrames"), 33},
            {QStringLiteral("fps"), 16},
            {QStringLiteral("steps"), 28},
        }},
        {QStringLiteral("remoteRefPath"), QString()},
        {QStringLiteral("remoteOutputPath"), QStringLiteral("/content/mipo_outputs/test.mp4")},
    }).value(QStringLiteral("script")).toString();
    QVERIFY(mediaPy.contains(QStringLiteral("_MIPO_PIPE_CACHE")));
    QVERIFY(mediaPy.contains(QStringLiteral("enable_model_cpu_offload")));
    QVERIFY(mediaPy.contains(QStringLiteral("WanPipeline")));

    const QString hwPy = gc(QStringLiteral("buildGpuInspectPythonScript")).value(QStringLiteral("script")).toString();
    const QString unloadPy = gc(QStringLiteral("buildUnloadModelsPythonScript")).value(QStringLiteral("script")).toString();

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    QString pyExe = QStandardPaths::findExecutable(QStringLiteral("python3"));
    bool pyUsable = !pyExe.isEmpty();
    if (pyUsable) {
        QProcess probe;
        probe.start(pyExe, {QStringLiteral("--version")});
        pyUsable = probe.waitForFinished(3000) && probe.exitStatus() == QProcess::NormalExit && probe.exitCode() == 0;
    }
    if (pyUsable) {
        auto verifyPythonSyntax = [&](const QString &name, const QString &src) {
            const QString path = tmp.filePath(name);
            QFile f(path);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Truncate));
            f.write(src.toUtf8());
            f.close();
            QProcess proc;
            proc.start(pyExe, {QStringLiteral("-m"), QStringLiteral("py_compile"), path});
            QVERIFY2(proc.waitForFinished(5000), "py_compile timed out");
            QVERIFY2(proc.exitStatus() == QProcess::NormalExit && proc.exitCode() == 0,
                     qPrintable(QString::fromUtf8(proc.readAllStandardError())));
        };
        verifyPythonSyntax(QStringLiteral("llm.py"), llmPy);
        verifyPythonSyntax(QStringLiteral("media.py"), mediaPy);
        verifyPythonSyntax(QStringLiteral("inspect.py"), hwPy);
        verifyPythonSyntax(QStringLiteral("unload.py"), unloadPy);
    }

    // 7. Sidecar environment, proxy config, REQUEST_TIMEOUT=90, error diagnostics, banner stripping
    QVERIFY(gc(QStringLiteral("setProxyConfig"), {
        {QStringLiteral("enabled"), true},
        {QStringLiteral("host"), QStringLiteral("127.0.0.1")},
        {QStringLiteral("port"), 7897},
    }).value(QStringLiteral("ok")).toBool());
    const QVariantMap env = gc(QStringLiteral("environment"));
    QCOMPARE(env.value(QStringLiteral("proxyPort")).toInt(), 7897);
    QVERIFY(env.contains(QStringLiteral("sessionSpecs")));
    QVERIFY(env.contains(QStringLiteral("latestColabVersion")));
    QVERIFY(env.contains(QStringLiteral("colabUpdateAvailable")));
    QCOMPARE(gc(QStringLiteral("colabProcessEnvironment")).value(QStringLiteral("REQUEST_TIMEOUT")).toString(), QStringLiteral("90"));

    const QString bannerSample = QStringLiteral(
        "Update available: 0.7.0 -> 0.8.1\n"
        "Run: uv tool upgrade google-colab-cli\n\n"
        "Error: Session 'mipo-gpu' appears to be lost (not found in Colab).\n");
    const QVariantMap bannerRes = gc(QStringLiteral("stripColabUpdateBanner"), {{QStringLiteral("text"), bannerSample}});
    QCOMPARE(bannerRes.value(QStringLiteral("latestVersion")).toString(), QStringLiteral("0.8.1"));
    QVERIFY(!bannerRes.value(QStringLiteral("text")).toString().contains(QStringLiteral("Update available")));
    QCOMPARE(gc(QStringLiteral("extractLostSessionName"), {{QStringLiteral("text"), bannerRes.value(QStringLiteral("text")).toString()}})
                 .value(QStringLiteral("sessionName")).toString(),
             QStringLiteral("mipo-gpu"));
    QVERIFY(gc(QStringLiteral("diagnoseColabError"), {{QStringLiteral("text"), bannerSample}})
                .value(QStringLiteral("diagnosis")).toString().contains(QStringLiteral("回收")));
    QVERIFY(gc(QStringLiteral("diagnoseColabError"), {{QStringLiteral("text"), QStringLiteral("torch.OutOfMemoryError: CUDA out of memory")}})
                .value(QStringLiteral("diagnosis")).toString().contains(QStringLiteral("4-bit")));

    // 7b2. Verify OpenIdeWindowManager UNC/extended path normalization and non-empty project retention
    QCOMPARE(
        OpenIdeWindowManager::normalizeProjectKey(QStringLiteral("//?/UNC/wsl.localhost/Ubuntu-22.04/home/wwwroot/adc-approval")),
        OpenIdeWindowManager::normalizeProjectKey(QStringLiteral("\\\\wsl.localhost\\Ubuntu-22.04\\home\\wwwroot\\adc-approval")));
    OpenIdeWindowManager ideMgr;
    ideMgr.setServerBaseUrl(QStringLiteral("http://127.0.0.1:52077"));
    const QVariantMap w1 = ideMgr.openWindow({
        {QStringLiteral("project"), QStringLiteral("//?/UNC/wsl.localhost/Ubuntu-22.04/home/wwwroot/adc-approval")},
    });
    QVERIFY(w1.value(QStringLiteral("ok")).toBool());
    const QString w1Id = w1.value(QStringLiteral("windowId")).toString();
    QVERIFY(ideMgr.updateWindow({{QStringLiteral("windowId"), w1Id}, {QStringLiteral("project"), QString()}}).value(QStringLiteral("ok")).toBool());
    QCOMPARE(ideMgr.windows().first().toMap().value(QStringLiteral("project")).toString(),
             QStringLiteral("//?/UNC/wsl.localhost/Ubuntu-22.04/home/wwwroot/adc-approval"));
    QVERIFY(ideMgr.updateWindow({
        {QStringLiteral("windowId"), w1Id},
        {QStringLiteral("project"), QString()},
        {QStringLiteral("clearProject"), true},
    }).value(QStringLiteral("ok")).toBool());
    QCOMPARE(ideMgr.windows().first().toMap().value(QStringLiteral("project")).toString(), QString());

    // 7c. Verify mipo-sidecar-gcompute API Gateway end-to-end (401/200/403/JSON/SSE/429/Range 206/503)
    QVERIFY(gc(QStringLiteral("setTestExecMode"), {{QStringLiteral("mode"), QStringLiteral("mock_echo")}})
                .value(QStringLiteral("ok")).toBool());
    const QVariantMap gwStart = gc(QStringLiteral("startApiGateway"), {{QStringLiteral("config"), QVariantMap{
        {QStringLiteral("bindLan"), false},
        {QStringLiteral("port"), 0},
        {QStringLiteral("sessionName"), QStringLiteral("mipo-gpu")},
        {QStringLiteral("defaultModelId"), QStringLiteral("Qwen/Qwen2.5-7B-Instruct")},
        {QStringLiteral("trustRemoteCode"), true},
    }}});
    QVERIFY2(gwStart.value(QStringLiteral("ok")).toBool(), qPrintable(gwStart.value(QStringLiteral("error")).toString()));
    const int gwPort = gwStart.value(QStringLiteral("port")).toInt();
    QVERIFY(gwPort > 0);
    QCOMPARE(gc(QStringLiteral("gatewayStatus")).value(QStringLiteral("trustRemoteCode")).toBool(), true);

    const QVariantMap keyRes = gc(QStringLiteral("createApiKey"), {{QStringLiteral("options"), QVariantMap{
        {QStringLiteral("label"), QStringLiteral("unit-key")},
        {QStringLiteral("rpmLimit"), 3},
        {QStringLiteral("dailyQuota"), 10},
        {QStringLiteral("allowChat"), true},
        {QStringLiteral("allowMedia"), false},
    }}});
    QVERIFY(keyRes.value(QStringLiteral("ok")).toBool());
    const QString apiKey = keyRes.value(QStringLiteral("key")).toString();
    QVERIFY(apiKey.startsWith(QStringLiteral("mipo-sk-")));

    auto sendRawHttp = [&](int port, const QByteArray &reqBytes) -> QByteArray {
        QTcpSocket s;
        s.connectToHost(QHostAddress::LocalHost, static_cast<quint16>(port));
        if (!s.waitForConnected(2000)) return {};
        s.write(reqBytes);
        s.flush();
        QByteArray resp;
        QElapsedTimer et;
        et.start();
        while (et.elapsed() < 3000) {
            QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
            if (s.bytesAvailable() > 0) resp.append(s.readAll());
            if (s.state() == QAbstractSocket::UnconnectedState && s.bytesAvailable() == 0) break;
        }
        return resp;
    };

    const QByteArray unauth = sendRawHttp(gwPort, "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    QVERIFY2(unauth.startsWith("HTTP/1.1 401"), unauth.constData());

    const QByteArray modelsResp = sendRawHttp(gwPort,
        "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8() + "\r\n\r\n");
    QVERIFY2(modelsResp.startsWith("HTTP/1.1 200"), modelsResp.constData());
    QVERIFY(modelsResp.contains("Qwen/Qwen2.5-7B-Instruct"));

    const QByteArray vidBody = R"({"model":"wan21-1.3b","prompt":"neon river"})";
    const QByteArray deniedMedia = sendRawHttp(gwPort,
        "POST /v1/videos/generations HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8()
        + "\r\nContent-Type: application/json\r\nContent-Length: " + QByteArray::number(vidBody.size())
        + "\r\n\r\n" + vidBody);
    QVERIFY2(deniedMedia.startsWith("HTTP/1.1 403"), deniedMedia.constData());

    const QByteArray chatBody = R"({"model":"default","messages":[{"role":"user","content":"hi"}]})";
    const QByteArray chatResp = sendRawHttp(gwPort,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8()
        + "\r\nContent-Type: application/json\r\nContent-Length: " + QByteArray::number(chatBody.size())
        + "\r\n\r\n" + chatBody);
    QVERIFY2(chatResp.startsWith("HTTP/1.1 200"), chatResp.constData());
    QVERIFY(chatResp.contains("Hello from mocked Colab GPU"));
    QCOMPARE(gc(QStringLiteral("lastObservedTrustRemoteCode")).value(QStringLiteral("trustRemoteCode")).toBool(), true);

    const QByteArray sseBody = R"({"model":"default","stream":true,"messages":[{"role":"user","content":"stream"}]})";
    const QByteArray sseResp = sendRawHttp(gwPort,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8()
        + "\r\nContent-Type: application/json\r\nContent-Length: " + QByteArray::number(sseBody.size())
        + "\r\n\r\n" + sseBody);
    QVERIFY2(sseResp.startsWith("HTTP/1.1 200"), sseResp.constData());
    QVERIFY(sseResp.contains("text/event-stream"));
    QVERIFY(sseResp.contains("data: [DONE]"));

    const QByteArray deadBody = R"({"model":"default","messages":[{"role":"user","content":"trigger-dead"}]})";
    const QByteArray deadResp = sendRawHttp(gwPort,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8()
        + "\r\nContent-Type: application/json\r\nContent-Length: " + QByteArray::number(deadBody.size())
        + "\r\n\r\n" + deadBody);
    QVERIFY2(deadResp.startsWith("HTTP/1.1 503"), deadResp.constData());
    QVERIFY(deadResp.contains("session_unavailable"));

    // Hit 4 exceeds rpmLimit=3 -> 429
    const QByteArray rateResp = sendRawHttp(gwPort,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer " + apiKey.toUtf8()
        + "\r\nContent-Type: application/json\r\nContent-Length: " + QByteArray::number(chatBody.size())
        + "\r\n\r\n" + chatBody);
    QVERIFY2(rateResp.startsWith("HTTP/1.1 429"), rateResp.constData());

    // Internal preview server Range 206 streaming
    const QString dummyMp4 = tmp.filePath(QStringLiteral("sample.mp4"));
    {
        QFile f(dummyMp4);
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.write("0123456789ABCDEFGHIJ");
    }
    const QVariantMap prevRes = gc(QStringLiteral("previewEnsureAndRegister"), {
        {QStringLiteral("outputId"), QStringLiteral("out_unit_1")},
        {QStringLiteral("meta"), QVariantMap{
            {QStringLiteral("id"), QStringLiteral("out_unit_1")},
            {QStringLiteral("kind"), QStringLiteral("video")},
            {QStringLiteral("previewPath"), dummyMp4},
        }},
    });
    QVERIFY(prevRes.value(QStringLiteral("ok")).toBool());
    const QUrl mediaUrl(prevRes.value(QStringLiteral("mediaUrl")).toString());
    const QByteArray rangeResp = sendRawHttp(mediaUrl.port(),
        "GET " + mediaUrl.path().toUtf8() + "?" + mediaUrl.query().toUtf8()
        + " HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=2-7\r\n\r\n");
    QVERIFY2(rangeResp.startsWith("HTTP/1.1 206"), rangeResp.constData());
    QVERIFY(rangeResp.contains("Content-Range: bytes 2-7/20"));
    QVERIFY(rangeResp.endsWith("234567"));

    QVERIFY(gc(QStringLiteral("revokeApiKey"), {{QStringLiteral("keyId"), keyRes.value(QStringLiteral("id")).toString()}})
                .value(QStringLiteral("ok")).toBool());
    QVERIFY(gc(QStringLiteral("stopApiGateway")).value(QStringLiteral("ok")).toBool());
    QVERIFY(reg.uninstallApp(QStringLiteral("mipo.gcompute"), true, true).value(QStringLiteral("ok")).toBool());

    // 8. Verify local installed skills round-trip & custom skill save directory
    const QString origSkillsRoot = reg.skillsRootPath();
    QVERIFY(!origSkillsRoot.isEmpty());
    QTemporaryDir customSkillsDir;
    QVERIFY(customSkillsDir.isValid());
    const QVariantMap setSkillsRes = reg.setSkillsRootPath(customSkillsDir.path());
    QVERIFY(setSkillsRes.value(QStringLiteral("ok")).toBool());
    QCOMPARE(setSkillsRes.value(QStringLiteral("isCustom")).toBool(), true);
    QCOMPARE(QDir::cleanPath(reg.skillsRootPath()), QDir::cleanPath(customSkillsDir.path()));

    const QVariantMap skInstall = reg.installLocalSkill({
        {QStringLiteral("slug"), QStringLiteral("unit-local-skill")},
        {QStringLiteral("name"), QStringLiteral("unit-local-skill")},
        {QStringLiteral("description"), QStringLiteral("Local disk test skill")},
        {QStringLiteral("body"), QStringLiteral("# Test\nRuns locally.")}
    });
    QVERIFY(skInstall.value(QStringLiteral("ok")).toBool());
    QVERIFY(QDir::cleanPath(skInstall.value(QStringLiteral("path")).toString()).startsWith(QDir::cleanPath(customSkillsDir.path())));

    QTemporaryDir adHocSkillDir;
    QVERIFY(adHocSkillDir.isValid());
    const QVariantMap skAdHoc = reg.installLocalSkill({
        {QStringLiteral("slug"), QStringLiteral("adhoc-dir-skill")},
        {QStringLiteral("name"), QStringLiteral("adhoc-dir-skill")},
        {QStringLiteral("description"), QStringLiteral("Ad-hoc directory test skill")},
        {QStringLiteral("body"), QStringLiteral("# AdHoc\nSaved to chosen dir.")},
        {QStringLiteral("targetDir"), adHocSkillDir.path()}
    });
    QVERIFY(skAdHoc.value(QStringLiteral("ok")).toBool());
    QVERIFY(QDir::cleanPath(skAdHoc.value(QStringLiteral("path")).toString()).startsWith(QDir::cleanPath(adHocSkillDir.path())));

    const QVariantList localSkills = reg.listInstalledLocalSkills();
    bool sawLocalSkill = false;
    bool sawAdHocSkill = false;
    for (const QVariant &sv : localSkills) {
        const QString sSlug = sv.toMap().value(QStringLiteral("slug")).toString();
        if (sSlug == QStringLiteral("unit-local-skill")) {
            sawLocalSkill = true;
            QCOMPARE(sv.toMap().value(QStringLiteral("localInstalled")).toBool(), true);
        } else if (sSlug == QStringLiteral("adhoc-dir-skill")) {
            sawAdHocSkill = true;
        }
    }
    QVERIFY(sawLocalSkill);
    QVERIFY(sawAdHocSkill);
    QVERIFY(reg.uninstallLocalSkill(QStringLiteral("unit-local-skill")).value(QStringLiteral("removed")).toBool());
    QVERIFY(reg.uninstallLocalSkill(QStringLiteral("adhoc-dir-skill"), skAdHoc.value(QStringLiteral("path")).toString()).value(QStringLiteral("removed")).toBool());
    const QVariantMap resetSkillsRes = reg.setSkillsRootPath(QString());
    QVERIFY(resetSkillsRes.value(QStringLiteral("ok")).toBool());
    QCOMPARE(resetSkillsRes.value(QStringLiteral("isCustom")).toBool(), false);

    // 9. Verify native Web Bridge starts with auth token
    const QVariantMap bridge = reg.nativeWebBridgeInfo();
    QVERIFY(bridge.value(QStringLiteral("ok")).toBool());
    QVERIFY(bridge.value(QStringLiteral("url")).toString().startsWith(QStringLiteral("http://127.0.0.1:")));
    QVERIFY(bridge.value(QStringLiteral("token")).toString().size() >= 32);
}

namespace {

struct LoopbackHttpReply {
    int status = 0;
    QByteArray body;
};

LoopbackHttpReply sendLoopbackBridgeHttp(quint16 port,
                                         const QByteArray &method,
                                         const QByteArray &path,
                                         const QString &token,
                                         const QByteArray &jsonBody = {})
{
    QTcpSocket sock;
    sock.setProxy(QNetworkProxy::NoProxy);
    QByteArray raw;
    QEventLoop loop;
    QObject::connect(&sock, &QTcpSocket::connected, &sock, [&]() {
        QByteArray req = method + " " + path + " HTTP/1.1\r\n";
        req += "Host: 127.0.0.1:" + QByteArray::number(port) + "\r\n";
        req += "Origin: http://127.0.0.1:41234\r\n";
        if (!token.isEmpty()) req += "X-Mipo-Bridge-Token: " + token.toUtf8() + "\r\n";
        if (!jsonBody.isEmpty()) {
            req += "Content-Type: application/json\r\n";
            req += "Content-Length: " + QByteArray::number(jsonBody.size()) + "\r\n";
        }
        req += "Connection: close\r\n\r\n";
        req += jsonBody;
        sock.write(req);
        sock.flush();
    });
    QObject::connect(&sock, &QTcpSocket::readyRead, &sock, [&]() { raw.append(sock.readAll()); });
    QObject::connect(&sock, &QTcpSocket::disconnected, &loop, &QEventLoop::quit);
    QTimer::singleShot(3000, &loop, &QEventLoop::quit);
    sock.connectToHost(QHostAddress::LocalHost, port);
    loop.exec();
    raw.append(sock.readAll());

    LoopbackHttpReply out;
    const int hdrEnd = raw.indexOf("\r\n\r\n");
    if (hdrEnd < 0) return out;
    const QList<QByteArray> lines = raw.left(hdrEnd).split('\n');
    if (!lines.isEmpty()) {
        const QList<QByteArray> parts = lines.first().trimmed().split(' ');
        if (parts.size() >= 2) out.status = parts.at(1).toInt();
    }
    out.body = raw.mid(hdrEnd + 4);
    return out;
}

} // namespace

void AppRegistryTest::openIdeWindowManagerAndLoopbackBridge()
{
    AppRegistry reg;
    OpenIdeWindowManager *mgr = reg.openIdeWindows();
    QVERIFY(mgr != nullptr);
    QCOMPARE(reg.openIdeWindowManager(), static_cast<QObject *>(mgr));

    const QVariantMap bridge = reg.nativeWebBridgeInfo();
    QVERIFY(bridge.value(QStringLiteral("ok")).toBool());
    const QUrl bridgeUrl(bridge.value(QStringLiteral("url")).toString());
    const quint16 port = static_cast<quint16>(bridgeUrl.port());
    const QString token = bridge.value(QStringLiteral("token")).toString();
    QVERIFY(port > 0);
    QVERIFY(!token.isEmpty());

    // 1. Unauthorized loopback call must be rejected with 403
    const LoopbackHttpReply unauth = sendLoopbackBridgeHttp(port, "GET", "/v1/window/list", QStringLiteral("bad-token"));
    QCOMPARE(unauth.status, 403);

    // 2. Register embedded "main" window and open two independent OS windows via loopback HTTP
    QSignalSpy openSpy(mgr, &OpenIdeWindowManager::openWindowRequested);
    QSignalSpy focusSpy(mgr, &OpenIdeWindowManager::focusWindowRequested);
    QSignalSpy titleSpy(mgr, &OpenIdeWindowManager::windowTitleUpdated);
    QSignalSpy closeSpy(mgr, &OpenIdeWindowManager::closeWindowRequested);

    mgr->registerEmbeddedWindow(QStringLiteral("http://127.0.0.1:45123"), QStringLiteral("/projects/alpha"), QStringLiteral("alpha"));
    QCOMPARE(mgr->windows().size(), 1);
    QCOMPARE(mgr->independentWindowCount(), 0);

    const LoopbackHttpReply open1 = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/open", token,
        R"({"project":"/projects/beta","baseUrl":"http://127.0.0.1:45123"})");
    QCOMPARE(open1.status, 200);
    const QJsonObject open1Json = QJsonDocument::fromJson(open1.body).object();
    QCOMPARE(open1Json.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(open1Json.value(QStringLiteral("kind")).toString(), QStringLiteral("opened"));
    const QString win1Id = open1Json.value(QStringLiteral("windowId")).toString();
    QVERIFY(win1Id.startsWith(QStringLiteral("openide-win-")));
    QVERIFY(open1Json.value(QStringLiteral("url")).toString().contains(QStringLiteral("window=")));
    QVERIFY(open1Json.value(QStringLiteral("url")).toString().contains(QStringLiteral("newWindow=1")));
    QCOMPARE(openSpy.count(), 1);
    QCOMPARE(mgr->independentWindowCount(), 1);

    // 3. PhpStorm-style duplicate project detection: requesting /projects/beta again focuses win1 instead of opening duplicate
    const LoopbackHttpReply dupOpen = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/open", token,
        R"({"project":"/projects/beta","baseUrl":"http://127.0.0.1:45123"})");
    QCOMPARE(dupOpen.status, 200);
    const QJsonObject dupJson = QJsonDocument::fromJson(dupOpen.body).object();
    QCOMPARE(dupJson.value(QStringLiteral("kind")).toString(), QStringLiteral("focused"));
    QCOMPARE(dupJson.value(QStringLiteral("windowId")).toString(), win1Id);
    QCOMPARE(mgr->independentWindowCount(), 1);
    QCOMPARE(focusSpy.count(), 1);

    // 4. Open a second independent project window (/projects/gamma)
    const LoopbackHttpReply open2 = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/open", token,
        R"({"project":"/projects/gamma","baseUrl":"http://127.0.0.1:45123"})");
    QCOMPARE(open2.status, 200);
    const QString win2Id = QJsonDocument::fromJson(open2.body).object().value(QStringLiteral("windowId")).toString();
    QVERIFY(!win2Id.isEmpty() && win2Id != win1Id);
    QCOMPARE(mgr->independentWindowCount(), 2);
    QCOMPARE(mgr->windows().size(), 3);

    // 5. Update title on win1 without affecting win2 or main
    const LoopbackHttpReply upd = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/update", token,
        QStringLiteral(R"({"windowId":"%1","title":"beta — index.php"})").arg(win1Id).toUtf8());
    QCOMPARE(upd.status, 200);
    QCOMPARE(titleSpy.count(), 1);
    QCOMPARE(titleSpy.at(0).at(0).toString(), win1Id);
    QVERIFY(titleSpy.at(0).at(1).toString().contains(QStringLiteral("index.php")));

    // 6. List windows & cycle windows
    const LoopbackHttpReply listRep = sendLoopbackBridgeHttp(port, "GET", "/v1/window/list", token);
    QCOMPARE(listRep.status, 200);
    const QJsonObject listJson = QJsonDocument::fromJson(listRep.body).object();
    QCOMPARE(listJson.value(QStringLiteral("independentCount")).toInt(), 2);
    QCOMPARE(listJson.value(QStringLiteral("windows")).toArray().size(), 3);

    const LoopbackHttpReply cyc = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/cycle", token,
        QStringLiteral(R"({"windowId":"%1","forward":true})").arg(win1Id).toUtf8());
    QCOMPARE(cyc.status, 200);
    QCOMPARE(QJsonDocument::fromJson(cyc.body).object().value(QStringLiteral("windowId")).toString(), win2Id);

    // 7. Request close on win1 and notify closed: win2 & main must remain completely intact!
    const LoopbackHttpReply closeReq = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/action", token,
        QStringLiteral(R"({"windowId":"%1","action":"close"})").arg(win1Id).toUtf8());
    QCOMPARE(closeReq.status, 200);
    QCOMPARE(closeSpy.count(), 1);
    QCOMPARE(closeSpy.at(0).at(0).toString(), win1Id);

    mgr->notifyWindowClosed(win1Id);
    QCOMPARE(mgr->independentWindowCount(), 1);
    QCOMPARE(mgr->windows().size(), 2);

    // 8. Closing main via window/action is ignored (never kills MIPO host window)
    const LoopbackHttpReply closeMain = sendLoopbackBridgeHttp(
        port, "POST", "/v1/window/action", token,
        R"({"windowId":"main","action":"close"})");
    QCOMPARE(closeMain.status, 200);
    QCOMPARE(QJsonDocument::fromJson(closeMain.body).object().value(QStringLiteral("ignored")).toBool(), true);
}

void AppRegistryTest::openIdeIndependentIdentityAndSingleInstanceMultiWindowIpc()
{
    // 1. OpenIDE must have completely independent OS app identities from MIPO HUB main app across Win/macOS/Linux
#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif
    const QString mainAumid = StandaloneApp::windowsAppUserModelId(QString());
    const QString ideAumid = StandaloneApp::windowsAppUserModelId(QStringLiteral("mipo.openide"));
    QCOMPARE(mainAumid, QStringLiteral(MIPO_APP_IDENTIFIER ".memory"));
    QCOMPARE(ideAumid, QStringLiteral(MIPO_APP_IDENTIFIER ".standalone.mipo.openide"));
    QVERIFY(ideAumid != mainAumid);

    const QString mainDesktop = StandaloneApp::linuxDesktopId(QString());
    const QString ideDesktop = StandaloneApp::linuxDesktopId(QStringLiteral("mipo.openide"));
    QCOMPARE(mainDesktop, QStringLiteral("mipo-ai"));
    QCOMPARE(ideDesktop, QStringLiteral("mipo-mipo.openide"));
    QVERIFY(ideDesktop != mainDesktop);

    const QString mainServer = StandaloneApp::instanceServerNameForApp(QString());
    const QString ideServer = StandaloneApp::instanceServerNameForApp(QStringLiteral("mipo.openide"));
    QVERIFY(mainServer.startsWith(QStringLiteral("mipo-main-")));
    QVERIFY(ideServer.startsWith(QStringLiteral("mipo-app-")));
    QVERIFY(ideServer != mainServer);

    AppRegistry reg;
    const QVariantMap identity = reg.appPlatformIdentity(QStringLiteral("mipo.openide"));
    QCOMPARE(identity.value(QStringLiteral("appId")).toString(), QStringLiteral("mipo.openide"));
    QCOMPARE(identity.value(QStringLiteral("aumid")).toString(), ideAumid);
    QCOMPARE(identity.value(QStringLiteral("desktopId")).toString(), ideDesktop);
    QCOMPARE(identity.value(QStringLiteral("bundleId")).toString(), ideAumid);
    QVERIFY(QFileInfo::exists(identity.value(QStringLiteral("iconPath")).toString()));
    QVERIFY(identity.value(QStringLiteral("relaunchCommand")).toString().contains(QStringLiteral("--standalone-app mipo.openide")));
    QVERIFY(identity.value(QStringLiteral("relaunchCommand")).toString().contains(QStringLiteral("--new-window")));

    // 2. Single-process peer multi-window lifecycle (pending server -> server ready -> multiple native peer windows)
    OpenIdeWindowManager mgr;
    QSignalSpy openSpy(&mgr, &OpenIdeWindowManager::openWindowRequested);
    QSignalSpy urlReadySpy(&mgr, &OpenIdeWindowManager::windowUrlReady);
    QSignalSpy focusSpy(&mgr, &OpenIdeWindowManager::focusWindowRequested);
    QSignalSpy pickSpy(&mgr, &OpenIdeWindowManager::pickProjectForNewWindowRequested);
    QSignalSpy frontSpy(&mgr, &OpenIdeWindowManager::bringAllWindowsToFrontRequested);

    const QVariantMap w1 = mgr.openWindow({
        {QStringLiteral("project"), QStringLiteral("/workspace/repo-one")},
        {QStringLiteral("allowPendingServer"), true}
    });
    QCOMPARE(w1.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(w1.value(QStringLiteral("pendingServer")).toBool(), true);
    const QString w1Id = w1.value(QStringLiteral("windowId")).toString();
    QVERIFY(!w1Id.isEmpty());

    const QVariantMap w2 = mgr.handleExternalCommand({
        {QStringLiteral("cmd"), QStringLiteral("open_window")},
        {QStringLiteral("project"), QStringLiteral("/workspace/repo-two")}
    });
    QCOMPARE(w2.value(QStringLiteral("ok")).toBool(), true);
    const QString w2Id = w2.value(QStringLiteral("windowId")).toString();
    QVERIFY(!w2Id.isEmpty() && w2Id != w1Id);
    QCOMPARE(openSpy.count(), 2);
    QCOMPARE(mgr.independentWindowCount(), 2);

    // Server becomes ready -> both pending windows receive distinct isolated URLs
    mgr.setServerBaseUrl(QStringLiteral("http://127.0.0.1:45999"));
    QCOMPARE(urlReadySpy.count(), 2);
    QVERIFY(urlReadySpy.at(0).at(1).toString().contains(QStringLiteral("repo-one")));
    QVERIFY(urlReadySpy.at(1).at(1).toString().contains(QStringLiteral("repo-two")));

    // Requesting repo-one again focuses w1 instead of creating a duplicate window or new app
    const QVariantMap dup = mgr.handleExternalCommand({
        {QStringLiteral("cmd"), QStringLiteral("open_window")},
        {QStringLiteral("project"), QStringLiteral("/workspace/repo-one")}
    });
    QCOMPARE(dup.value(QStringLiteral("kind")).toString(), QStringLiteral("focused"));
    QCOMPARE(dup.value(QStringLiteral("windowId")).toString(), w1Id);
    QCOMPARE(mgr.independentWindowCount(), 2);
    QCOMPARE(focusSpy.count(), 1);

    // Activate focuses the most recently active window (w1), and dock actions emit expected signals
    mgr.notifyWindowState(w1Id, true, false);
    const QVariantMap act = mgr.handleExternalCommand({{QStringLiteral("cmd"), QStringLiteral("activate")}});
    QCOMPARE(act.value(QStringLiteral("windowId")).toString(), w1Id);
    mgr.handleExternalCommand({{QStringLiteral("cmd"), QStringLiteral("pick_project_new_window")}});
    QCOMPARE(pickSpy.count(), 1);
    mgr.handleExternalCommand({{QStringLiteral("cmd"), QStringLiteral("bring_all_to_front")}});
    QCOMPARE(frontSpy.count(), 1);

    // Closing Window #1 cleanly keeps Window #2 alive and updates active fallback
    mgr.notifyWindowClosed(w1Id);
    QCOMPARE(mgr.independentWindowCount(), 1);
    const QVariantMap actAfterClose = mgr.handleExternalCommand({{QStringLiteral("cmd"), QStringLiteral("activate")}});
    QCOMPARE(actAfterClose.value(QStringLiteral("windowId")).toString(), w2Id);

    // 3. Cross-process single-instance IPC round-trip (uses a test-only appId to avoid touching a live user OpenIDE)
    const QString testAppId = QStringLiteral("mipo.openide.ipc.test");
    const QString testServerName = StandaloneApp::instanceServerNameForApp(testAppId);
    QLocalServer server;
    QLocalServer::removeServer(testServerName);
    QVERIFY(server.listen(testServerName));

    QByteArray receivedPayload;
    QObject::connect(&server, &QLocalServer::newConnection, &server, [&server, &receivedPayload]() {
        while (QLocalSocket *client = server.nextPendingConnection()) {
            if (client->bytesAvailable() == 0) client->waitForReadyRead(200);
            receivedPayload = client->readAll();
            client->disconnectFromServer();
            client->deleteLater();
        }
    });

    const bool delivered = StandaloneApp::sendCommandToRunningInstance(
        testAppId,
        QJsonObject{
            {QStringLiteral("cmd"), QStringLiteral("open_window")},
            {QStringLiteral("project"), QStringLiteral("/workspace/from-mipo")}
        },
        2);
    QVERIFY(delivered);
    QTRY_VERIFY(!receivedPayload.isEmpty());
    const QJsonObject parsed = QJsonDocument::fromJson(receivedPayload.trimmed()).object();
    QCOMPARE(parsed.value(QStringLiteral("cmd")).toString(), QStringLiteral("open_window"));
    QCOMPARE(parsed.value(QStringLiteral("project")).toString(), QStringLiteral("/workspace/from-mipo"));
    server.close();
}

void AppRegistryTest::ideaProjectImporterParsesAndPreservesIdeaDir()
{
#ifdef MIPO_OPENSOURCE_CORE
    QSKIP("Closed official openide sub-app importer is excluded in opensource-core builds.");
#endif
    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString projDir = tmp.path();
    const QString ideaDir = QDir(projDir).filePath(QStringLiteral(".idea"));
    const QString runDir = QDir(ideaDir).filePath(QStringLiteral("runConfigurations"));
    const QString csDir = QDir(ideaDir).filePath(QStringLiteral("codeStyles"));
    QVERIFY(QDir().mkpath(runDir));
    QVERIFY(QDir().mkpath(csDir));

    const QByteArray imlBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<module type="WEB_MODULE" version="4">
  <component name="NewModuleRootManager">
    <content url="file://$MODULE_DIR$">
      <sourceFolder url="file://$MODULE_DIR$/src" isTestSource="false" />
      <sourceFolder url="file://$MODULE_DIR$/tests" isTestSource="true" />
      <excludeFolder url="file://$MODULE_DIR$/vendor" />
      <excludeFolder url="file://$MODULE_DIR$/node_modules" />
    </content>
  </component>
</module>
)";
    const QByteArray encBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="Encoding" defaultCharsetForPropertiesFiles="UTF-8">
    <file url="PROJECT" charset="UTF-8" />
    <file url="file://$PROJECT_DIR$/legacy.php" charset="GBK" />
  </component>
</project>
)";
    const QByteArray vcsBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="VcsDirectoryMappings">
    <mapping directory="$PROJECT_DIR$" vcs="Git" />
  </component>
</project>
)";
    const QByteArray phpBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="PhpProjectSharedConfiguration" php_language_level="8.3" />
  <component name="PhpIncludePathManager">
    <include_path>
      <path value="$PROJECT_DIR$/vendor/psr" />
    </include_path>
  </component>
</project>
)";
    const QByteArray sshBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="SshConfigs">
    <configs>
      <sshConfig id="ssh-prod" host="10.0.0.12" port="2222" username="deploy" authType="KEY_PAIR" keyPath="/home/dev/.ssh/id_ed25519" customName="Prod Box" />
    </configs>
  </component>
</project>
)";
    const QByteArray webSrvBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="WebServers">
    <option name="servers">
      <webServer id="srv-prod" name="Production SFTP" url="https://example.test">
        <fileTransfer accessType="SFTP" sshConfigId="ssh-prod" rootFolder="/var/www/app" />
      </webServer>
    </option>
  </component>
</project>
)";
    const QByteArray deployBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="PublishConfigData" serverName="Production SFTP">
    <serverData>
      <paths name="Production SFTP">
        <serverdata>
          <mappings>
            <mapping local="$PROJECT_DIR$" deploy="/" web="/" />
          </mappings>
          <excludedPaths>
            <excludedPath path="$PROJECT_DIR$/storage/logs" />
          </excludedPaths>
        </serverdata>
      </paths>
    </serverData>
  </component>
</project>
)";
    const QByteArray dsBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="DataSourceManagerImpl">
    <data-source source="LOCAL" name="Main MySQL" uuid="ds-main">
      <jdbc-driver>com.mysql.cj.jdbc.Driver</jdbc-driver>
      <jdbc-url>jdbc:mysql://127.0.0.1:3306/app_db</jdbc-url>
      <user-name>root</user-name>
    </data-source>
  </component>
</project>
)";
    const QByteArray runBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<component name="ProjectRunConfigurationManager">
  <configuration default="false" name="PHP Built-in Server" type="PhpBuiltInWebServerConfigurationType">
    <option name="SCRIPT_NAME" value="$PROJECT_DIR$/public/index.php" />
    <option name="WORKING_DIRECTORY" value="$PROJECT_DIR$" />
  </configuration>
</component>
)";
    const QByteArray wsBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="FileEditorManager">
    <leaf>
      <file>
        <entry file="file://$PROJECT_DIR$/src/App.php" />
      </file>
    </leaf>
  </component>
</project>
)";
    const QByteArray csBytes = R"(<?xml version="1.0" encoding="UTF-8"?>
<component name="ProjectCodeStyleConfiguration">
  <code_scheme name="Project" version="173">
    <indentOptions>
      <option name="INDENT_SIZE" value="4" />
      <option name="USE_TAB_CHARACTER" value="false" />
    </indentOptions>
  </code_scheme>
</component>
)";

    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("demo.iml")), imlBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("encodings.xml")), encBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("vcs.xml")), vcsBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("php.xml")), phpBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("sshConfigs.xml")), sshBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("webServers.xml")), webSrvBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("deployment.xml")), deployBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("dataSources.xml")), dsBytes));
    QVERIFY(writeFile(QDir(runDir).filePath(QStringLiteral("PHP_Server.xml")), runBytes));
    QVERIFY(writeFile(QDir(ideaDir).filePath(QStringLiteral("workspace.xml")), wsBytes));
    QVERIFY(writeFile(QDir(csDir).filePath(QStringLiteral("Project.xml")), csBytes));
    QVERIFY(QDir().mkpath(QDir(projDir).filePath(QStringLiteral("src"))));
    QVERIFY(writeFile(QDir(projDir).filePath(QStringLiteral("src/App.php")), "<?php\n"));

    AppRegistry reg;
    // Install mipo.openide MAPS v4 manifest so SidecarManager resolves & spawns real mipo-sidecar-openide
    const QString openIdeDir = QDir(reg.appsRootPath()).filePath(QStringLiteral("mipo.openide"));
    QVERIFY(QDir().mkpath(openIdeDir));
    const QByteArray openIdeManifest = QJsonDocument(QJsonObject{
        {QStringLiteral("spec_version"), QStringLiteral("4.0")},
        {QStringLiteral("app_id"), QStringLiteral("mipo.openide")},
        {QStringLiteral("name"), QStringLiteral("openIDE")},
        {QStringLiteral("version"), QStringLiteral("2.1.5")},
        {QStringLiteral("official"), true},
        {QStringLiteral("publisher"), QStringLiteral("MIPO Official")},
        {QStringLiteral("type"), QStringLiteral("web")},
        {QStringLiteral("entry"), QStringLiteral("index.html")},
        {QStringLiteral("runtime"), QJsonObject{{QStringLiteral("multi_window"), true}}},
        {QStringLiteral("sidecar"), QJsonObject{
            {QStringLiteral("protocol"), QStringLiteral("jsonrpc-stdio-v1")},
            {QStringLiteral("platforms"), QJsonObject{
                {QStringLiteral("macos-arm64"), QJsonObject{{QStringLiteral("entry"), QStringLiteral("bin/macos-arm64/mipo-sidecar-openide")}}},
                {QStringLiteral("macos-x64"), QJsonObject{{QStringLiteral("entry"), QStringLiteral("bin/macos-x64/mipo-sidecar-openide")}}},
                {QStringLiteral("windows-x64"), QJsonObject{{QStringLiteral("entry"), QStringLiteral("bin/windows-x64/mipo-sidecar-openide.exe")}}},
                {QStringLiteral("linux-x64"), QJsonObject{{QStringLiteral("entry"), QStringLiteral("bin/linux-x64/mipo-sidecar-openide")}}},
            }}
        }}
    }).toJson(QJsonDocument::Compact);
    QVERIFY(writeFile(QDir(openIdeDir).filePath(QStringLiteral("manifest.json")), openIdeManifest));
    QVERIFY(writeFile(QDir(openIdeDir).filePath(QStringLiteral("index.html")), "<html></html>"));

    const QVariantMap bridge = reg.nativeWebBridgeInfo();
    const quint16 port = static_cast<quint16>(QUrl(bridge.value(QStringLiteral("url")).toString()).port());
    const QString token = bridge.value(QStringLiteral("token")).toString();

    // 1. Trigger import over authenticated loopback HTTP /v1/idea/import
    const QByteArray reqBody = QJsonDocument(QJsonObject{{QStringLiteral("projectDir"), projDir}}).toJson(QJsonDocument::Compact);
    const LoopbackHttpReply rep = sendLoopbackBridgeHttp(port, "POST", "/v1/idea/import", token, reqBody);
    QCOMPARE(rep.status, 200);
    const QVariantMap imported = QJsonDocument::fromJson(rep.body).object().toVariantMap();
    QCOMPARE(imported.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(imported.value(QStringLiteral("detected")).toBool(), true);
    QCOMPARE(imported.value(QStringLiteral("imported")).toBool(), true);
    QCOMPARE(imported.value(QStringLiteral("defaultEncoding")).toString(), QStringLiteral("UTF-8"));
    QCOMPARE(imported.value(QStringLiteral("phpLanguageLevel")).toString(), QStringLiteral("8.3"));
    QCOMPARE(imported.value(QStringLiteral("indentSize")).toInt(), 4);
    QCOMPARE(imported.value(QStringLiteral("useTabs")).toBool(), false);
    QVERIFY(imported.value(QStringLiteral("excludedFolders")).toStringList().contains(QStringLiteral("vendor")));
    QVERIFY(imported.value(QStringLiteral("sourceFolders")).toStringList().contains(QStringLiteral("src")));
    QVERIFY(imported.value(QStringLiteral("testFolders")).toStringList().contains(QStringLiteral("tests")));
    QCOMPARE(imported.value(QStringLiteral("sshConfigs")).toList().size(), 1);
    QCOMPARE(imported.value(QStringLiteral("sshConfigs")).toList().first().toMap().value(QStringLiteral("auth")).toString(), QStringLiteral("keyPair"));
    QCOMPARE(imported.value(QStringLiteral("deploymentServers")).toList().size(), 1);
    QCOMPARE(imported.value(QStringLiteral("defaultServerId")).toString(), QStringLiteral("srv-prod"));
    QCOMPARE(imported.value(QStringLiteral("dataSources")).toList().size(), 1);
    QCOMPARE(imported.value(QStringLiteral("runConfigs")).toList().size(), 1);
    const QString expectedOpenFile = QDir::cleanPath(QDir(projDir).filePath(QStringLiteral("src/App.php")));
    QVERIFY(imported.value(QStringLiteral("openFiles")).toStringList().contains(expectedOpenFile));

    // 2. Verify .openide output files were created cleanly
    QVERIFY(QFileInfo::exists(QDir(projDir).filePath(QStringLiteral(".openide/idea-import.json"))));
    QVERIFY(QFileInfo::exists(QDir(projDir).filePath(QStringLiteral(".openide/data-sources.toml"))));

    // 3. Second call without forceReimport is idempotent (alreadyImported == true)
    const QVariantMap second = reg.importIdeaProject(projDir, false);
    QCOMPARE(second.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(second.value(QStringLiteral("alreadyImported")).toBool(), true);
    QCOMPARE(second.value(QStringLiteral("imported")).toBool(), false);

    // 4. Force re-import re-parses cleanly, and original .idea/ files remain byte-for-byte untouched
    const QVariantMap forced = reg.importIdeaProject(projDir, true);
    QCOMPARE(forced.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(forced.value(QStringLiteral("imported")).toBool(), true);

    QFile checkIml(QDir(ideaDir).filePath(QStringLiteral("demo.iml")));
    QVERIFY(checkIml.open(QIODevice::ReadOnly));
    QCOMPARE(checkIml.readAll(), imlBytes);

    // 5. Project without .idea/ returns ok=true, detected=false
    QTemporaryDir plainDir;
    QVERIFY(plainDir.isValid());
    const QVariantMap none = reg.importIdeaProject(plainDir.path());
    QCOMPARE(none.value(QStringLiteral("ok")).toBool(), true);
    QCOMPARE(none.value(QStringLiteral("detected")).toBool(), false);
}

void AppRegistryTest::rollbackPolicyEnforcesAdminRulesAndUserChoice()
{
    AppRegistry reg;
    const QString appId = QStringLiteral("com.example.rbpolicy");

    auto installVer = [&](const QString &ver) {
        QTemporaryDir pkgDir;
        QVERIFY(pkgDir.isValid());
        const QByteArray manifest = QJsonDocument(QJsonObject{
            {QStringLiteral("spec_version"), QStringLiteral("3.0")},
            {QStringLiteral("app_id"), appId},
            {QStringLiteral("name"), QStringLiteral("Rollback Demo")},
            {QStringLiteral("version"), ver},
            {QStringLiteral("publisher"), QStringLiteral("Test")},
            {QStringLiteral("category"), QStringLiteral("developer")},
            {QStringLiteral("type"), QStringLiteral("qml")},
            {QStringLiteral("entry"), QStringLiteral("main.qml")}
        }).toJson(QJsonDocument::Compact);
        QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("manifest.json")), manifest));
        QVERIFY(writeFile(QDir(pkgDir.path()).filePath(QStringLiteral("main.qml")),
                          QStringLiteral("import QtQuick 6.8\nItem { property string v: \"%1\" }\n").arg(ver).toUtf8()));
        const QVariantMap res = reg.installPackage(pkgDir.path());
        QVERIFY2(res.value(QStringLiteral("ok")).toBool(), qPrintable(res.value(QStringLiteral("message")).toString()));
    };

    installVer(QStringLiteral("2.1.0"));
    installVer(QStringLiteral("2.1.2"));
    installVer(QStringLiteral("2.1.3"));

    // 0. Empty / default policy disables rollback by default until admin enables it
    const QVariantMap blockedDefault = reg.rollbackAppVersionWithPolicy(appId, QStringLiteral("2.1.2"), QVariantMap{});
    QCOMPARE(blockedDefault.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(blockedDefault.value(QStringLiteral("errorCode")).toString(), QStringLiteral("ROLLBACK_DISABLED"));

    // 1. Disabled policy blocks all non-active candidates and rejects rollback
    const QVariantMap disabledPolicy{{QStringLiteral("rollbackEnabled"), false}};
    const QVariantList disabledList = reg.listRollbackCandidates(appId, disabledPolicy);
    QCOMPARE(disabledList.size(), 3);
    for (const QVariant &item : disabledList) {
        QCOMPARE(item.toMap().value(QStringLiteral("allowed")).toBool(), false);
    }
    const QVariantMap blockedDisabled = reg.rollbackAppVersionWithPolicy(appId, QStringLiteral("2.1.2"), disabledPolicy);
    QCOMPARE(blockedDisabled.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(blockedDisabled.value(QStringLiteral("errorCode")).toString(), QStringLiteral("ROLLBACK_DISABLED"));

    // 2. Min-version restriction (2.1.1) blocks 2.1.0 while allowing 2.1.2
    const QVariantMap minPolicy{
        {QStringLiteral("rollbackEnabled"), true},
        {QStringLiteral("rollbackMinVersion"), QStringLiteral("2.1.1")}
    };
    const QVariantMap blockedMin = reg.rollbackAppVersionWithPolicy(appId, QStringLiteral("2.1.0"), minPolicy);
    QCOMPARE(blockedMin.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(blockedMin.value(QStringLiteral("errorCode")).toString(), QStringLiteral("ROLLBACK_VERSION_RESTRICTED"));
    const QVariantMap eval212 = reg.evaluateRollbackPolicy(QStringLiteral("2.1.2"), minPolicy);
    QCOMPARE(eval212.value(QStringLiteral("allowed")).toBool(), true);

    // 3. Explicit allowlist ["2.1.0"] blocks 2.1.2 but lets the user choose and roll back directly to 2.1.0
    const QVariantMap allowlistPolicy{
        {QStringLiteral("rollbackEnabled"), true},
        {QStringLiteral("rollbackAllowedVersions"), QVariantList{QStringLiteral("2.1.0")}}
    };
    const QVariantMap blocked212 = reg.rollbackAppVersionWithPolicy(appId, QStringLiteral("2.1.2"), allowlistPolicy);
    QCOMPARE(blocked212.value(QStringLiteral("ok")).toBool(), false);
    QCOMPARE(blocked212.value(QStringLiteral("errorCode")).toString(), QStringLiteral("ROLLBACK_VERSION_RESTRICTED"));

    const QVariantMap ok210 = reg.rollbackAppVersionWithPolicy(appId, QStringLiteral("2.1.0"), allowlistPolicy);
    QVERIFY2(ok210.value(QStringLiteral("ok")).toBool(), qPrintable(ok210.value(QStringLiteral("message")).toString()));
    QCOMPARE(ok210.value(QStringLiteral("activeVersion")).toString(), QStringLiteral("2.1.0"));
    QCOMPARE(reg.appById(appId).value(QStringLiteral("version")).toString(), QStringLiteral("2.1.0"));

    QVERIFY(reg.uninstallApp(appId, true).value(QStringLiteral("ok")).toBool());
}
