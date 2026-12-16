#include <QtQuickTest/quicktest.h>
#include <QQmlEngine>

class MipoUiTestSetup : public QObject {
    Q_OBJECT
public slots:
    void qmlEngineAvailable(QQmlEngine *engine)
    {
        // Load the real shared controls from an isolated test module root.
        // Generating a second production qmldir would collide with the app.
        engine->addImportPath(QStringLiteral("qrc:/mipo-test/imports"));
    }
};

QUICK_TEST_MAIN_WITH_SETUP(mipo_main_ui, MipoUiTestSetup)

#include "qmltests.moc"
