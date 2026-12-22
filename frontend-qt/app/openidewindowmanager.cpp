#include "openidewindowmanager.h"
#include "mipo_i18n.h"

#include <QDir>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUrl>
#include <QUrlQuery>

OpenIdeWindowManager::OpenIdeWindowManager(QObject *parent)
    : QObject(parent)
{
}

QString OpenIdeWindowManager::normalizeProjectKey(const QString &project, const QVariant &remote)
{
    QString clean = project.trimmed();
    if (clean.isEmpty()) return {};
    clean.replace(QLatin1Char('\\'), QLatin1Char('/'));
    if (clean.startsWith(QStringLiteral("//?/UNC/"), Qt::CaseInsensitive)) {
        clean = QStringLiteral("//") + clean.mid(8);
    } else if (clean.startsWith(QStringLiteral("//?/"))) {
        clean = clean.mid(4);
    }
    while (clean.size() > 1 && clean.endsWith(QLatin1Char('/'))) {
        if (clean.size() == 3 && clean.at(1) == QLatin1Char(':')) break;
        clean.chop(1);
    }
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
    clean = clean.toLower();
#endif
    if (remote.isValid() && !remote.isNull()) {
        const QByteArray rJson = QJsonDocument::fromVariant(remote).toJson(QJsonDocument::Compact);
        if (!rJson.isEmpty() && rJson != "null" && rJson != "{}") {
            return QString::fromUtf8(rJson) + QLatin1String("::") + clean;
        }
    }
    return clean;
}

QString OpenIdeWindowManager::deriveProjectName(const QString &project)
{
    QString clean = project.trimmed();
    if (clean.isEmpty()) return {};
    clean.replace(QLatin1Char('\\'), QLatin1Char('/'));
    while (clean.size() > 1 && clean.endsWith(QLatin1Char('/'))) {
        clean.chop(1);
    }
    const int slash = clean.lastIndexOf(QLatin1Char('/'));
    const QString leaf = slash >= 0 ? clean.mid(slash + 1) : clean;
    return leaf.isEmpty() ? clean : leaf;
}

QString OpenIdeWindowManager::formatDisplayTitle(const QString &rawTitle, const QString &projectName)
{
    const QString t = rawTitle.trimmed();
    if (!t.isEmpty()) {
        if (t.contains(QStringLiteral("openIDE"), Qt::CaseInsensitive)
            || t.contains(QStringLiteral("MIPO"), Qt::CaseInsensitive)) {
            return t;
        }
        return t + QStringLiteral(" — MIPO openIDE");
    }
    if (!projectName.isEmpty()) {
        return projectName + QStringLiteral(" — MIPO openIDE");
    }
    return QStringLiteral("MIPO openIDE");
}

int OpenIdeWindowManager::findIndexByWindowId(const QString &windowId) const
{
    for (int i = 0; i < records_.size(); ++i) {
        if (records_.at(i).windowId == windowId) return i;
    }
    return -1;
}

int OpenIdeWindowManager::findIndexByLabel(const QString &label) const
{
    if (label.isEmpty()) return -1;
    for (int i = 0; i < records_.size(); ++i) {
        if (records_.at(i).windowLabel == label) return i;
    }
    return -1;
}

int OpenIdeWindowManager::findIndexByProject(const QString &project,
                                             const QVariant &remote,
                                             const QString &excludeWindowId) const
{
    const QString target = normalizeProjectKey(project, remote);
    if (target.isEmpty()) return -1;
    for (int i = 0; i < records_.size(); ++i) {
        const auto &rec = records_.at(i);
        if (!excludeWindowId.isEmpty() && rec.windowId == excludeWindowId) continue;
        if (normalizeProjectKey(rec.project, rec.remote) == target) {
            return i;
        }
    }
    return -1;
}

QVariantMap OpenIdeWindowManager::toVariantMap(const WindowRecord &rec) const
{
    return {
        {QStringLiteral("windowId"), rec.windowId},
        {QStringLiteral("windowLabel"), rec.windowLabel},
        {QStringLiteral("title"), rec.title},
        {QStringLiteral("project"), rec.project},
        {QStringLiteral("projectName"), rec.projectName},
        {QStringLiteral("remote"), rec.remote},
        {QStringLiteral("url"), rec.url},
        {QStringLiteral("baseUrl"), rec.baseUrl},
        {QStringLiteral("pendingServer"), rec.pendingServer},
        {QStringLiteral("isEmbedded"), rec.isEmbedded},
        {QStringLiteral("active"), rec.active},
        {QStringLiteral("minimized"), rec.minimized},
        {QStringLiteral("cascadeIndex"), rec.cascadeIndex}
    };
}

QVariantList OpenIdeWindowManager::windows() const
{
    QVariantList out;
    out.reserve(records_.size());
    for (const auto &rec : records_) {
        out.append(toVariantMap(rec));
    }
    return out;
}

QVariantList OpenIdeWindowManager::independentWindows() const
{
    QVariantList out;
    for (const auto &rec : records_) {
        if (!rec.isEmbedded) {
            out.append(toVariantMap(rec));
        }
    }
    return out;
}

int OpenIdeWindowManager::independentWindowCount() const
{
    int count = 0;
    for (const auto &rec : records_) {
        if (!rec.isEmbedded) ++count;
    }
    return count;
}

QString OpenIdeWindowManager::buildWindowUrl(const QString &baseUrl,
                                             const QString &windowId,
                                             const QString &windowLabel,
                                             const QString &project,
                                             const QStringList &files,
                                             bool newWindowFlag) const
{
    QString rawBase = baseUrl.trimmed();
    if (rawBase.isEmpty()) rawBase = lastBaseUrl_;
    if (rawBase.isEmpty()) return {};

    QUrl u(rawBase);
    if (!u.isValid()) return rawBase;
    u.setFragment(QString());

    QUrlQuery q(u.query());
    const QString effLabel = windowLabel.trimmed().isEmpty() ? windowId : windowLabel.trimmed();
    if (!effLabel.isEmpty()) {
        q.removeAllQueryItems(QStringLiteral("window"));
        q.addQueryItem(QStringLiteral("window"), effLabel);
    }
    if (newWindowFlag) {
        q.removeAllQueryItems(QStringLiteral("newWindow"));
        q.addQueryItem(QStringLiteral("newWindow"), QStringLiteral("1"));
    }
    if (!project.trimmed().isEmpty()) {
        q.removeAllQueryItems(QStringLiteral("project"));
        q.addQueryItem(QStringLiteral("project"), project.trimmed());
    }
    if (!files.isEmpty()) {
        q.removeAllQueryItems(QStringLiteral("openFile"));
        for (const QString &f : files) {
            if (!f.trimmed().isEmpty()) {
                q.addQueryItem(QStringLiteral("openFile"), f.trimmed());
            }
        }
    }
    u.setQuery(q);
    return u.toString();
}

void OpenIdeWindowManager::registerEmbeddedWindow(const QString &baseUrl,
                                                  const QString &project,
                                                  const QString &title)
{
    const QString cleanBase = baseUrl.trimmed();
    if (!cleanBase.isEmpty()) {
        QUrl parsed(cleanBase);
        if (parsed.isValid() && !parsed.scheme().isEmpty() && !parsed.host().isEmpty()) {
            lastBaseUrl_ = parsed.scheme() + QStringLiteral("://") + parsed.authority();
        } else {
            lastBaseUrl_ = cleanBase;
        }
    }
    const int idx = findIndexByWindowId(QStringLiteral("main"));
    const QString projName = deriveProjectName(project);
    const QString displayTitle = formatDisplayTitle(title, projName);
    if (idx >= 0) {
        auto &rec = records_[idx];
        if (!lastBaseUrl_.isEmpty()) rec.baseUrl = lastBaseUrl_;
        if (!cleanBase.isEmpty()) rec.url = cleanBase;
        if (!project.trimmed().isEmpty()) {
            rec.project = project.trimmed();
            rec.projectName = projName;
        }
        if (!title.trimmed().isEmpty()) {
            rec.title = displayTitle;
        }
        emit windowsChanged();
        return;
    }
    WindowRecord rec;
    rec.windowId = QStringLiteral("main");
    rec.windowLabel = QStringLiteral("main");
    rec.title = displayTitle;
    rec.project = project.trimmed();
    rec.projectName = projName;
    rec.url = cleanBase;
    rec.baseUrl = lastBaseUrl_;
    rec.isEmbedded = true;
    rec.active = true;
    records_.prepend(rec);
    emit windowsChanged();
}

void OpenIdeWindowManager::unregisterEmbeddedWindow()
{
    const int idx = findIndexByWindowId(QStringLiteral("main"));
    if (idx < 0) return;
    records_.removeAt(idx);
    if (mostRecentlyActiveWindowId_ == QLatin1String("main")) {
        mostRecentlyActiveWindowId_ = records_.isEmpty() ? QString() : records_.last().windowId;
    }
    emit windowsChanged();
}

void OpenIdeWindowManager::setServerBaseUrl(const QString &baseUrl)
{
    const QString clean = baseUrl.trimmed();
    if (clean.isEmpty()) return;
    lastBaseUrl_ = clean;

    QList<QPair<QString, QString>> resolvedUrls;
    bool changed = false;
    for (WindowRecord &rec : records_) {
        if (!rec.pendingServer && !rec.url.isEmpty()) continue;
        rec.baseUrl = clean;
        rec.url = buildWindowUrl(clean, rec.windowId, rec.windowLabel, rec.project, rec.pendingFiles, true);
        rec.pendingServer = false;
        rec.pendingFiles.clear();
        changed = true;
        resolvedUrls.append({rec.windowId, rec.url});
    }
    if (changed) emit windowsChanged();
    for (const auto &pair : resolvedUrls) {
        emit windowUrlReady(pair.first, pair.second);
    }
}

QVariantMap OpenIdeWindowManager::openWindow(const QVariantMap &request)
{
    const QString rawUrl = request.value(QStringLiteral("url")).toString().trimmed();
    QString baseUrl = request.value(QStringLiteral("baseUrl")).toString().trimmed();
    QString project = request.value(QStringLiteral("project")).toString().trimmed();
    const QVariant remote = request.value(QStringLiteral("remote"));
    const bool forceDuplicate = request.value(QStringLiteral("forceDuplicate"), false).toBool();
    const bool blank = request.value(QStringLiteral("blank"), false).toBool();
    const bool allowPendingServer = request.value(QStringLiteral("allowPendingServer"), false).toBool();
    QStringList files;
    for (const QVariant &v : request.value(QStringLiteral("files")).toList()) {
        const QString f = v.toString().trimmed();
        if (!f.isEmpty()) files.append(f);
    }

    // Parse query params if caller sent a full URL (e.g. intercepted window.open)
    if (!rawUrl.isEmpty()) {
        const QUrl u(rawUrl);
        if (u.isValid()) {
            if (baseUrl.isEmpty() && !u.scheme().isEmpty() && !u.host().isEmpty()) {
                baseUrl = u.scheme() + QStringLiteral("://") + u.authority();
            }
            const QUrlQuery q(u.query());
            if (project.isEmpty()) {
                project = q.queryItemValue(QStringLiteral("project"), QUrl::FullyDecoded).trimmed();
            }
            if (files.isEmpty()) {
                const QStringList openFiles = q.allQueryItemValues(QStringLiteral("openFile"), QUrl::FullyDecoded);
                for (const QString &f : openFiles) {
                    if (!f.trimmed().isEmpty()) files.append(f.trimmed());
                }
            }
        }
    }

    if (!baseUrl.isEmpty()) {
        lastBaseUrl_ = baseUrl;
    } else {
        baseUrl = lastBaseUrl_;
    }

    if (baseUrl.isEmpty() && !allowPendingServer) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), QStringLiteral("NO_OPENIDE_SERVER")},
            {QStringLiteral("message"), mipoTr(QStringLiteral("MIPO openIDE 本地服务尚未启动"))}
        };
    }

    // PhpStorm behavior: if the target project is already open in an existing window
    // (and no specific duplicate was forced), focus & restore that existing window!
    if (!blank && !forceDuplicate && !project.isEmpty() && files.isEmpty()) {
        const int existingIdx = findIndexByProject(project, remote);
        if (existingIdx >= 0) {
            const WindowRecord &existing = records_.at(existingIdx);
            mostRecentlyActiveWindowId_ = existing.windowId;
            emit focusWindowRequested(existing.windowId);
            return {
                {QStringLiteral("ok"), true},
                {QStringLiteral("kind"), QStringLiteral("focused")},
                {QStringLiteral("windowId"), existing.windowId},
                {QStringLiteral("windowLabel"), existing.windowLabel},
                {QStringLiteral("title"), existing.title},
                {QStringLiteral("project"), existing.project}
            };
        }
    }

    const int seq = nextSeq_++;
    const QString windowId = QStringLiteral("openide-win-%1").arg(seq);
    QString windowLabel = request.value(QStringLiteral("windowLabel")).toString().trimmed();
    if (windowLabel.isEmpty() || windowLabel == QLatin1String("main") || findIndexByLabel(windowLabel) >= 0) {
        windowLabel = windowId;
    }

    const QString projectName = deriveProjectName(project);
    const QString reqTitle = request.value(QStringLiteral("title")).toString().trimmed();
    const QString displayTitle = formatDisplayTitle(reqTitle, projectName);

    QString targetUrl = rawUrl;
    const bool pendingServer = baseUrl.isEmpty() && targetUrl.isEmpty();
    if (!pendingServer) {
        if (targetUrl.isEmpty()) {
            targetUrl = buildWindowUrl(baseUrl, windowId, windowLabel, project, files, true);
        } else {
            // Ensure unique windowLabel & newWindow=1 on intercepted same-origin URLs
            QUrl u(targetUrl);
            u.setFragment(QString());
            QUrlQuery q(u.query());
            q.removeAllQueryItems(QStringLiteral("window"));
            q.addQueryItem(QStringLiteral("window"), windowLabel);
            q.removeAllQueryItems(QStringLiteral("newWindow"));
            q.addQueryItem(QStringLiteral("newWindow"), QStringLiteral("1"));
            if (!project.isEmpty()) {
                q.removeAllQueryItems(QStringLiteral("project"));
                q.addQueryItem(QStringLiteral("project"), project);
            }
            u.setQuery(q);
            targetUrl = u.toString();
        }
    }

    WindowRecord rec;
    rec.windowId = windowId;
    rec.windowLabel = windowLabel;
    rec.title = displayTitle;
    rec.project = project;
    rec.projectName = projectName;
    rec.remote = remote;
    rec.url = targetUrl;
    rec.baseUrl = baseUrl;
    rec.pendingFiles = pendingServer ? files : QStringList{};
    rec.pendingServer = pendingServer;
    rec.isEmbedded = false;
    rec.active = true;
    rec.minimized = false;
    rec.cascadeIndex = (seq - 1) % 8;

    records_.append(rec);
    mostRecentlyActiveWindowId_ = rec.windowId;
    const QVariantMap spec = toVariantMap(rec);
    emit windowsChanged();
    emit openWindowRequested(spec);

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("kind"), QStringLiteral("opened")},
        {QStringLiteral("windowId"), rec.windowId},
        {QStringLiteral("windowLabel"), rec.windowLabel},
        {QStringLiteral("title"), rec.title},
        {QStringLiteral("project"), rec.project},
        {QStringLiteral("url"), rec.url},
        {QStringLiteral("pendingServer"), rec.pendingServer}
    };
}

QVariantMap OpenIdeWindowManager::handleExternalCommand(const QVariantMap &command)
{
    const QString cmd = command.value(QStringLiteral("cmd")).toString().trimmed().toLower();
    if (cmd == QLatin1String("open_window") || cmd == QLatin1String("new_window")) {
        QVariantMap req = command;
        req.insert(QStringLiteral("allowPendingServer"), true);
        if (!req.contains(QStringLiteral("blank"))
            && req.value(QStringLiteral("project")).toString().trimmed().isEmpty()
            && req.value(QStringLiteral("files")).toList().isEmpty()) {
            req.insert(QStringLiteral("blank"), true);
        }
        return openWindow(req);
    }
    if (cmd == QLatin1String("pick_project_new_window")) {
        emit pickProjectForNewWindowRequested();
        return {{QStringLiteral("ok"), true}, {QStringLiteral("kind"), QStringLiteral("pick_project")}};
    }
    if (cmd == QLatin1String("bring_all_to_front")) {
        emit bringAllWindowsToFrontRequested();
        return {{QStringLiteral("ok"), true}, {QStringLiteral("kind"), QStringLiteral("bring_all_to_front")}};
    }

    // Default: "activate" — focus the most recently active OpenIDE window, or open a new one if none exist.
    if (!records_.isEmpty()) {
        int idx = findIndexByWindowId(mostRecentlyActiveWindowId_);
        if (idx < 0) idx = records_.size() - 1;
        const QString targetId = records_.at(idx).windowId;
        mostRecentlyActiveWindowId_ = targetId;
        emit focusWindowRequested(targetId);
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("kind"), QStringLiteral("focused")},
            {QStringLiteral("windowId"), targetId}
        };
    }
    return openWindow(QVariantMap{
        {QStringLiteral("blank"), true},
        {QStringLiteral("allowPendingServer"), true}
    });
}

QVariantMap OpenIdeWindowManager::updateWindow(const QVariantMap &request)
{
    const QString windowId = request.value(QStringLiteral("windowId")).toString().trimmed();
    const QString windowLabel = request.value(QStringLiteral("windowLabel")).toString().trimmed();
    int idx = findIndexByWindowId(windowId);
    if (idx < 0 && !windowLabel.isEmpty()) {
        idx = findIndexByLabel(windowLabel);
    }
    if (idx < 0 && windowId == QLatin1String("main")) {
        registerEmbeddedWindow(lastBaseUrl_,
                               request.value(QStringLiteral("project")).toString(),
                               request.value(QStringLiteral("title")).toString());
        idx = findIndexByWindowId(QStringLiteral("main"));
    }
    if (idx < 0) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("WINDOW_NOT_FOUND")}};
    }

    WindowRecord &rec = records_[idx];
    bool changed = false;
    bool titleChanged = false;

    if (!windowLabel.isEmpty() && rec.windowLabel != windowLabel) {
        rec.windowLabel = windowLabel;
        changed = true;
    }
    if (request.contains(QStringLiteral("project"))) {
        const QString nextProj = request.value(QStringLiteral("project")).toString().trimmed();
        const bool clearProject = request.value(QStringLiteral("clearProject"), false).toBool();
        if ((!nextProj.isEmpty() || clearProject) && rec.project != nextProj) {
            rec.project = nextProj;
            rec.projectName = deriveProjectName(nextProj);
            changed = true;
        }
    }
    if (request.contains(QStringLiteral("remote"))) {
        rec.remote = request.value(QStringLiteral("remote"));
        changed = true;
    }
    if (request.contains(QStringLiteral("title"))) {
        const QString rawTitle = request.value(QStringLiteral("title")).toString().trimmed();
        const QString nextTitle = formatDisplayTitle(rawTitle, rec.projectName);
        if (rec.title != nextTitle) {
            rec.title = nextTitle;
            changed = true;
            titleChanged = true;
        }
    } else if (changed && !rec.projectName.isEmpty() && rec.title == QLatin1String("MIPO openIDE")) {
        rec.title = formatDisplayTitle(QString(), rec.projectName);
        titleChanged = true;
    }

    if (changed) emit windowsChanged();
    if (titleChanged) emit windowTitleUpdated(rec.windowId, rec.title);
    return {{QStringLiteral("ok"), true}, {QStringLiteral("window"), toVariantMap(rec)}};
}

QVariantMap OpenIdeWindowManager::focusWindow(const QVariantMap &request)
{
    const QString windowId = request.value(QStringLiteral("windowId")).toString().trimmed();
    const QString windowLabel = request.value(QStringLiteral("windowLabel")).toString().trimmed();
    const QString project = request.value(QStringLiteral("project")).toString().trimmed();
    const QVariant remote = request.value(QStringLiteral("remote"));
    const bool onlyOther = request.value(QStringLiteral("onlyOtherWindow"), false).toBool();
    const QString sourceId = request.value(QStringLiteral("sourceWindowId")).toString().trimmed();

    int idx = -1;
    if (!windowId.isEmpty()) idx = findIndexByWindowId(windowId);
    if (idx < 0 && !windowLabel.isEmpty()) idx = findIndexByLabel(windowLabel);
    if (idx < 0 && !project.isEmpty()) {
        idx = findIndexByProject(project, remote, onlyOther ? sourceId : QString());
    }
    if (idx < 0) {
        return {{QStringLiteral("ok"), true}, {QStringLiteral("focused"), false}};
    }

    const QString targetId = records_.at(idx).windowId;
    emit focusWindowRequested(targetId);
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("focused"), true},
        {QStringLiteral("windowId"), targetId},
        {QStringLiteral("windowLabel"), records_.at(idx).windowLabel}
    };
}

QVariantMap OpenIdeWindowManager::cycleWindow(const QString &fromWindowId, bool forward)
{
    if (records_.size() <= 1) {
        return {{QStringLiteral("ok"), true}, {QStringLiteral("cycled"), false}};
    }
    int cur = findIndexByWindowId(fromWindowId);
    if (cur < 0) cur = 0;
    const int n = records_.size();
    const int next = forward ? ((cur + 1) % n) : ((cur - 1 + n) % n);
    const QString targetId = records_.at(next).windowId;
    emit focusWindowRequested(targetId);
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("cycled"), true},
        {QStringLiteral("windowId"), targetId}
    };
}

QVariantMap OpenIdeWindowManager::requestWindowAction(const QString &windowId, const QString &action)
{
    const QString cleanAction = action.trimmed();
    const int idx = findIndexByWindowId(windowId);
    if (idx < 0 || cleanAction.isEmpty()) {
        return {{QStringLiteral("ok"), false}, {QStringLiteral("error"), QStringLiteral("WINDOW_NOT_FOUND")}};
    }
    if (cleanAction == QLatin1String("close")) {
        if (records_.at(idx).isEmbedded) {
            return {{QStringLiteral("ok"), true}, {QStringLiteral("ignored"), true}};
        }
        emit closeWindowRequested(windowId);
        return {{QStringLiteral("ok"), true}, {QStringLiteral("action"), cleanAction}};
    }
    if (cleanAction == QLatin1String("focus") || cleanAction == QLatin1String("unminimize")) {
        emit focusWindowRequested(windowId);
    }
    emit windowActionRequested(windowId, cleanAction);
    return {{QStringLiteral("ok"), true}, {QStringLiteral("action"), cleanAction}};
}

void OpenIdeWindowManager::notifyWindowClosed(const QString &windowId)
{
    const int idx = findIndexByWindowId(windowId);
    if (idx < 0) return;
    records_.removeAt(idx);
    if (mostRecentlyActiveWindowId_ == windowId) {
        mostRecentlyActiveWindowId_ = records_.isEmpty() ? QString() : records_.last().windowId;
    }
    emit windowsChanged();
}

void OpenIdeWindowManager::notifyWindowState(const QString &windowId, bool active, bool minimized)
{
    const int idx = findIndexByWindowId(windowId);
    if (idx < 0) return;
    if (active) {
        mostRecentlyActiveWindowId_ = windowId;
    }
    auto &rec = records_[idx];
    if (rec.active == active && rec.minimized == minimized) return;
    rec.active = active;
    rec.minimized = minimized;
    emit windowsChanged();
}

QVariantMap OpenIdeWindowManager::listWindowsResponse() const
{
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("windows"), windows()},
        {QStringLiteral("independentCount"), independentWindowCount()}
    };
}
