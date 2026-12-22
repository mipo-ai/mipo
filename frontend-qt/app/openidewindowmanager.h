#pragma once

#include <QObject>
#include <QString>
#include <QVariantList>
#include <QVariantMap>

class OpenIdeWindowManager final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantList windows READ windows NOTIFY windowsChanged)
    Q_PROPERTY(QVariantList independentWindows READ independentWindows NOTIFY windowsChanged)
    Q_PROPERTY(int independentWindowCount READ independentWindowCount NOTIFY windowsChanged)

public:
    explicit OpenIdeWindowManager(QObject *parent = nullptr);

    QVariantList windows() const;
    QVariantList independentWindows() const;
    int independentWindowCount() const;

    Q_INVOKABLE void registerEmbeddedWindow(const QString &baseUrl,
                                            const QString &project = QString(),
                                            const QString &title = QString());
    Q_INVOKABLE void unregisterEmbeddedWindow();
    Q_INVOKABLE void setServerBaseUrl(const QString &baseUrl);
    Q_INVOKABLE QString serverBaseUrl() const { return lastBaseUrl_; }

    Q_INVOKABLE QVariantMap openWindow(const QVariantMap &request);
    Q_INVOKABLE QVariantMap handleExternalCommand(const QVariantMap &command);
    Q_INVOKABLE QVariantMap updateWindow(const QVariantMap &request);
    Q_INVOKABLE QVariantMap focusWindow(const QVariantMap &request);
    Q_INVOKABLE QVariantMap cycleWindow(const QString &fromWindowId, bool forward);
    Q_INVOKABLE QVariantMap requestWindowAction(const QString &windowId, const QString &action);
    Q_INVOKABLE void notifyWindowClosed(const QString &windowId);
    Q_INVOKABLE void notifyWindowState(const QString &windowId, bool active, bool minimized);
    Q_INVOKABLE QVariantMap listWindowsResponse() const;

    Q_INVOKABLE QString buildWindowUrl(const QString &baseUrl,
                                       const QString &windowId,
                                       const QString &windowLabel,
                                       const QString &project = QString(),
                                       const QStringList &files = {},
                                       bool newWindowFlag = true) const;
    static QString normalizeProjectKey(const QString &project, const QVariant &remote = QVariant());

signals:
    void windowsChanged();
    void openWindowRequested(const QVariantMap &windowSpec);
    void windowUrlReady(const QString &windowId, const QString &url);
    void focusWindowRequested(const QString &windowId);
    void closeWindowRequested(const QString &windowId);
    void windowActionRequested(const QString &windowId, const QString &action);
    void windowTitleUpdated(const QString &windowId, const QString &title);
    void pickProjectForNewWindowRequested();
    void bringAllWindowsToFrontRequested();

private:
    struct WindowRecord {
        QString windowId;
        QString windowLabel;
        QString title;
        QString project;
        QString projectName;
        QVariant remote;
        QString url;
        QString baseUrl;
        QStringList pendingFiles;
        bool pendingServer = false;
        bool isEmbedded = false;
        bool active = false;
        bool minimized = false;
        int cascadeIndex = 0;
    };

    static QString deriveProjectName(const QString &project);
    static QString formatDisplayTitle(const QString &rawTitle, const QString &projectName);
    int findIndexByWindowId(const QString &windowId) const;
    int findIndexByLabel(const QString &label) const;
    int findIndexByProject(const QString &project,
                           const QVariant &remote,
                           const QString &excludeWindowId = QString()) const;
    QVariantMap toVariantMap(const WindowRecord &rec) const;

    QList<WindowRecord> records_;
    QString lastBaseUrl_;
    QString mostRecentlyActiveWindowId_;
    int nextSeq_ = 1;
};
