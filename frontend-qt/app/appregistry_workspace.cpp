#include "appregistry.h"
#include "standaloneapp.h"

#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QMimeDatabase>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpSocket>
#include <QThread>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif
#include <limits>

#include "appregistry_internal.h"
#include "mipo_i18n.h"

namespace {
using namespace AppRegistryInternal;

QString normalizedRootPath(const QFileInfo &rootInfo)
{
    const QString canon = rootInfo.canonicalFilePath();
    if (!canon.isEmpty()) return QDir::fromNativeSeparators(canon);
    return QDir::fromNativeSeparators(rootInfo.absoluteFilePath());
}

bool isIgnoredWorkspaceDir(const QString &name)
{
    static const QSet<QString> ignored{
        QStringLiteral(".git"), QStringLiteral("node_modules"), QStringLiteral("target"),
        QStringLiteral("dist"), QStringLiteral(".next"), QStringLiteral(".nuxt"),
        QStringLiteral(".venv"), QStringLiteral("venv"), QStringLiteral("__pycache__"),
        QStringLiteral(".idea"), QStringLiteral(".vscode"), QStringLiteral("Pods"),
        QStringLiteral("DerivedData"), QStringLiteral(".gradle"), QStringLiteral(".cache"),
        QStringLiteral("build")
    };
    return ignored.contains(name) || name.startsWith(QStringLiteral("build-"));
}

bool isDeferredWorkspaceDir(const QString &name)
{
    static const QSet<QString> deferred{
        QStringLiteral("vendor"), QStringLiteral(".phpunit.cache")
    };
    return deferred.contains(name);
}

QString detectLangCodeForPath(const QString &relPath)
{
    const QString p = relPath.toLower();
    const QString base = QFileInfo(p).fileName();
    if (base == QStringLiteral("dockerfile") || base.startsWith(QStringLiteral("dockerfile."))) return QStringLiteral("DOCKER");
    if (base == QStringLiteral("makefile") || base == QStringLiteral("gnumakefile")) return QStringLiteral("MAKE");
    if (base == QStringLiteral(".env") || base.startsWith(QStringLiteral(".env."))) return QStringLiteral("ENV");
    if (p.endsWith(QStringLiteral(".php")) || p.endsWith(QStringLiteral(".phtml"))) return QStringLiteral("PHP");
    if (p.endsWith(QStringLiteral(".xml")) || p.endsWith(QStringLiteral(".xsd")) || p.endsWith(QStringLiteral(".wsdl"))) return QStringLiteral("XML");
    if (p.endsWith(QStringLiteral(".ini")) || p.endsWith(QStringLiteral(".conf")) || p.endsWith(QStringLiteral(".cnf"))) return QStringLiteral("INI");
    if (p.endsWith(QStringLiteral(".java"))) return QStringLiteral("JAVA");
    if (p.endsWith(QStringLiteral(".kt")) || p.endsWith(QStringLiteral(".kts"))) return QStringLiteral("KT");
    if (p.endsWith(QStringLiteral(".cs"))) return QStringLiteral("CS");
    if (p.endsWith(QStringLiteral(".vue"))) return QStringLiteral("VUE");
    if (p.endsWith(QStringLiteral(".rb"))) return QStringLiteral("RB");
    if (p.endsWith(QStringLiteral(".swift"))) return QStringLiteral("SWIFT");
    if (p.endsWith(QStringLiteral(".dart"))) return QStringLiteral("DART");
    if (p.endsWith(QStringLiteral(".rs"))) return QStringLiteral("RS");
    if (p.endsWith(QStringLiteral(".toml"))) return QStringLiteral("TOML");
    if (p.endsWith(QStringLiteral(".tsx"))) return QStringLiteral("TSX");
    if (p.endsWith(QStringLiteral(".ts"))) return QStringLiteral("TS");
    if (p.endsWith(QStringLiteral(".jsx"))) return QStringLiteral("JSX");
    if (p.endsWith(QStringLiteral(".js")) || p.endsWith(QStringLiteral(".mjs")) || p.endsWith(QStringLiteral(".cjs"))) return QStringLiteral("JS");
    if (p.endsWith(QStringLiteral(".py"))) return QStringLiteral("PY");
    if (p.endsWith(QStringLiteral(".qml"))) return QStringLiteral("QML");
    if (p.endsWith(QStringLiteral(".cpp")) || p.endsWith(QStringLiteral(".cc"))
        || p.endsWith(QStringLiteral(".cxx")) || p.endsWith(QStringLiteral(".mm"))) return QStringLiteral("CPP");
    if (p.endsWith(QStringLiteral(".h")) || p.endsWith(QStringLiteral(".hpp")) || p.endsWith(QStringLiteral(".c"))) return QStringLiteral("H");
    if (p.endsWith(QStringLiteral(".go"))) return QStringLiteral("GO");
    if (p.endsWith(QStringLiteral(".json"))) return QStringLiteral("JSON");
    if (p.endsWith(QStringLiteral(".yaml")) || p.endsWith(QStringLiteral(".yml"))) return QStringLiteral("YAML");
    if (p.endsWith(QStringLiteral(".md"))) return QStringLiteral("MD");
    if (p.endsWith(QStringLiteral(".sh")) || p.endsWith(QStringLiteral(".zsh"))) return QStringLiteral("SH");
    if (p.endsWith(QStringLiteral(".css")) || p.endsWith(QStringLiteral(".scss"))) return QStringLiteral("CSS");
    if (p.endsWith(QStringLiteral(".html")) || p.endsWith(QStringLiteral(".htm"))) return QStringLiteral("HTML");
    if (p.endsWith(QStringLiteral(".sql"))) return QStringLiteral("SQL");
    return QStringLiteral("TXT");
}

QStringList detectWorkspaceRunConfigs(const QDir &rootDir)
{
    QStringList configs;
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("composer.json")))) {
        configs << QStringLiteral("composer test") << QStringLiteral("php -v");
    }
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("Cargo.toml")))) {
        configs << QStringLiteral("cargo check") << QStringLiteral("cargo test") << QStringLiteral("cargo run");
    }
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("package.json")))) {
        configs << QStringLiteral("npm run dev") << QStringLiteral("npm test") << QStringLiteral("npm run build");
    }
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("CMakeLists.txt")))) {
        configs << QStringLiteral("cmake --build build") << QStringLiteral("ctest --test-dir build --output-on-failure");
    }
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("pyproject.toml")))
        || QFileInfo::exists(rootDir.filePath(QStringLiteral("requirements.txt")))) {
        configs << QStringLiteral("pytest -v") << QStringLiteral("python3 main.py");
    }
    if (QFileInfo::exists(rootDir.filePath(QStringLiteral("go.mod")))) {
        configs << QStringLiteral("go test ./...") << QStringLiteral("go run .");
    }
    if (configs.isEmpty()) {
        configs << QStringLiteral("ls -la") << QStringLiteral("git status");
    }
    return configs;
}

bool isProbablyBinarySample(const QByteArray &sample)
{
    return sample.contains('\0');
}

QString cappedUtf8Output(const QByteArray &bytes, int maxBytes = 256 * 1024)
{
    if (bytes.size() <= maxBytes) return QString::fromUtf8(bytes);
    return QString::fromUtf8(bytes.left(maxBytes))
        + QStringLiteral("\n… [output truncated to %1 KB]").arg(maxBytes / 1024);
}

} // namespace

QVariantMap AppRegistry::listWorkspaceTree(const QString &rootPath, int maxFiles) const
{
    const QString local = urlToLocalPath(rootPath);
    if (local.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("工作区路径为空")));
    const QFileInfo rootInfo(local);
    if (!rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("找不到工作区目录：%1")).arg(local));
    }
    const QString canonicalRoot = normalizedRootPath(rootInfo);
    const QDir rootDir(canonicalRoot);
    const int limit = std::clamp(maxFiles, 1, 4000);

    QVariantList files;
    QStringList dirs;
    QStringList deferredDirs;
    bool truncated = false;
    QQueue<QString> queue;
    queue.enqueue(canonicalRoot);

    while (!queue.isEmpty() && !truncated) {
        const QString current = queue.dequeue();
        const QDir dir(current);
        const QFileInfoList entries = dir.entryInfoList(
            QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
            QDir::DirsFirst | QDir::Name | QDir::IgnoreCase);
        for (const QFileInfo &entry : entries) {
            if (entry.isSymLink()) continue;
            const QString fname = entry.fileName();
            if (entry.isDir()) {
                if (isIgnoredWorkspaceDir(fname)) continue;
                const QString relDir = QDir::fromNativeSeparators(rootDir.relativeFilePath(entry.absoluteFilePath()));
                if (!relDir.startsWith(QStringLiteral("../")) && !relDir.isEmpty() && relDir != QStringLiteral(".")) {
                    dirs.append(relDir);
                    if (isDeferredWorkspaceDir(fname)) {
                        deferredDirs.append(relDir);
                        continue;
                    }
                }
                queue.enqueue(entry.absoluteFilePath());
            } else if (entry.isFile()) {
                if (fname == QStringLiteral(".DS_Store")) continue;
                const QString rel = QDir::fromNativeSeparators(rootDir.relativeFilePath(entry.absoluteFilePath()));
                if (rel.startsWith(QStringLiteral("../")) || rel.isEmpty()) continue;
                files.append(QVariantMap{
                    {QStringLiteral("path"), rel},
                    {QStringLiteral("name"), fname},
                    {QStringLiteral("dir"), QFileInfo(rel).path() == QStringLiteral(".") ? QString() : QFileInfo(rel).path()},
                    {QStringLiteral("lang"), detectLangCodeForPath(rel)},
                    {QStringLiteral("size"), entry.size()}
                });
                if (files.size() >= limit) {
                    truncated = true;
                    break;
                }
            }
        }
    }

    auto caseAsc = [](const QString &a, const QString &b) {
        return a.compare(b, Qt::CaseInsensitive) < 0;
    };
    std::sort(dirs.begin(), dirs.end(), caseAsc);
    std::sort(deferredDirs.begin(), deferredDirs.end(), caseAsc);
    std::sort(files.begin(), files.end(), [](const QVariant &a, const QVariant &b) {
        return a.toMap().value(QStringLiteral("path")).toString().compare(
            b.toMap().value(QStringLiteral("path")).toString(), Qt::CaseInsensitive) < 0;
    });

    const bool isGitRepo = QFileInfo::exists(rootDir.filePath(QStringLiteral(".git")));
    QString gitBranch;
    if (isGitRepo) {
        QProcess git;
        git.setWorkingDirectory(canonicalRoot);
#ifdef Q_OS_WIN
        git.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
            cpArgs->flags |= CREATE_NO_WINDOW;
        });
#endif
        git.start(QStringLiteral("git"), {QStringLiteral("rev-parse"), QStringLiteral("--abbrev-ref"), QStringLiteral("HEAD")});
        if (git.waitForFinished(2000) && git.exitStatus() == QProcess::NormalExit && git.exitCode() == 0) {
            gitBranch = QString::fromUtf8(git.readAllStandardOutput()).trimmed();
        }
    }

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("rootPath"), canonicalRoot},
        {QStringLiteral("projectName"), QFileInfo(canonicalRoot).fileName()},
        {QStringLiteral("dirs"), dirs},
        {QStringLiteral("deferredDirs"), deferredDirs},
        {QStringLiteral("files"), files},
        {QStringLiteral("truncated"), truncated},
        {QStringLiteral("isGitRepo"), isGitRepo},
        {QStringLiteral("gitBranch"), gitBranch},
        {QStringLiteral("runConfigs"), detectWorkspaceRunConfigs(rootDir)}
    };
}

QVariantMap AppRegistry::listWorkspaceDir(const QString &rootPath, const QString &relativeDir) const
{
    const QString local = urlToLocalPath(rootPath);
    if (local.isEmpty()) return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("工作区路径为空")));
    const QFileInfo rootInfo(local);
    if (!rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("找不到工作区目录：%1")).arg(local));
    }
    const QString canonicalRoot = normalizedRootPath(rootInfo);
    const QString cleanRel = QDir::cleanPath(QDir::fromNativeSeparators(relativeDir.trimmed()));
    if (!cleanRel.isEmpty() && cleanRel != QStringLiteral(".")) {
        if (cleanRel.startsWith(QStringLiteral("/"))
            || cleanRel.startsWith(QStringLiteral(".."))
            || cleanRel.contains(QStringLiteral("/../"))) {
            return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("非法目录路径")));
        }
    }
    const QDir rootDir(canonicalRoot);
    const QString targetPath = (cleanRel.isEmpty() || cleanRel == QStringLiteral("."))
        ? canonicalRoot
        : rootDir.filePath(cleanRel);
    const QFileInfo targetInfo(targetPath);
    if (!targetInfo.exists() || !targetInfo.isDir() || targetInfo.isSymLink()) {
        return failure(QStringLiteral("DIR_NOT_FOUND"), mipoTr(QStringLiteral("目录不存在：%1")).arg(cleanRel));
    }
    const QString resolvedTarget = normalizedRootPath(targetInfo);
    const QString rootPrefix = canonicalRoot.endsWith(QLatin1Char('/')) ? canonicalRoot : (canonicalRoot + QLatin1Char('/'));
    if (resolvedTarget != canonicalRoot && !resolvedTarget.startsWith(rootPrefix)) {
        return failure(QStringLiteral("PATH_ESCAPES_WORKSPACE"), mipoTr(QStringLiteral("目录超出工作区边界")));
    }

    QStringList dirs;
    QVariantList files;
    const QFileInfoList entries = QDir(resolvedTarget).entryInfoList(
        QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
        QDir::DirsFirst | QDir::Name | QDir::IgnoreCase);
    for (const QFileInfo &entry : entries) {
        if (entry.isSymLink()) continue;
        const QString fname = entry.fileName();
        if (entry.isDir()) {
            if (isIgnoredWorkspaceDir(fname)) continue;
            const QString relDir = QDir::fromNativeSeparators(rootDir.relativeFilePath(entry.absoluteFilePath()));
            if (!relDir.startsWith(QStringLiteral("../")) && !relDir.isEmpty() && relDir != QStringLiteral(".")) {
                dirs.append(relDir);
            }
        } else if (entry.isFile()) {
            if (fname == QStringLiteral(".DS_Store")) continue;
            const QString rel = QDir::fromNativeSeparators(rootDir.relativeFilePath(entry.absoluteFilePath()));
            if (rel.startsWith(QStringLiteral("../")) || rel.isEmpty()) continue;
            files.append(QVariantMap{
                {QStringLiteral("path"), rel},
                {QStringLiteral("name"), fname},
                {QStringLiteral("dir"), QFileInfo(rel).path() == QStringLiteral(".") ? QString() : QFileInfo(rel).path()},
                {QStringLiteral("lang"), detectLangCodeForPath(rel)},
                {QStringLiteral("size"), entry.size()}
            });
        }
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("dir"), cleanRel == QStringLiteral(".") ? QString() : cleanRel},
        {QStringLiteral("dirs"), dirs},
        {QStringLiteral("files"), files}
    };
}

QVariantMap AppRegistry::createWorkspaceDir(const QString &rootPath, const QString &relativePath) const
{
    const QString localRoot = urlToLocalPath(rootPath);
    const QFileInfo rootInfo(localRoot);
    if (localRoot.isEmpty() || !rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("工作区目录不存在")));
    }
    const QString canonicalRoot = rootInfo.canonicalFilePath();
    const QString cleanRel = QDir::cleanPath(QDir::fromNativeSeparators(relativePath.trimmed()));
    if (cleanRel.isEmpty() || cleanRel == QStringLiteral(".")
        || cleanRel.startsWith(QStringLiteral("/"))
        || cleanRel.startsWith(QStringLiteral(".."))
        || cleanRel.contains(QStringLiteral("/../"))) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("非法目录路径")));
    }
    const QString candidate = QDir(canonicalRoot).filePath(cleanRel);
    if (!QDir().mkpath(candidate)) {
        return failure(QStringLiteral("MKDIR_FAILED"), mipoTr(QStringLiteral("无法创建目录：%1")).arg(cleanRel));
    }
    const QString canonicalTarget = QFileInfo(candidate).canonicalFilePath();
    if (!canonicalTarget.startsWith(canonicalRoot + QLatin1Char('/'))) {
        return failure(QStringLiteral("PATH_ESCAPES_WORKSPACE"), mipoTr(QStringLiteral("目录路径超出工作区边界")));
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), cleanRel}
    };
}

QVariantMap AppRegistry::renameWorkspacePath(const QString &rootPath, const QString &oldRelativePath, const QString &newRelativePath) const
{
    const QString localRoot = urlToLocalPath(rootPath);
    const QFileInfo rootInfo(localRoot);
    if (localRoot.isEmpty() || !rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("工作区目录不存在")));
    }
    const QString canonicalRoot = rootInfo.canonicalFilePath();
    auto validateRel = [](const QString &raw) -> QString {
        const QString clean = QDir::cleanPath(QDir::fromNativeSeparators(raw.trimmed()));
        if (clean.isEmpty() || clean == QStringLiteral(".")
            || clean.startsWith(QStringLiteral("/"))
            || clean.startsWith(QStringLiteral(".."))
            || clean.contains(QStringLiteral("/../"))) {
            return {};
        }
        return clean;
    };
    const QString cleanOld = validateRel(oldRelativePath);
    const QString cleanNew = validateRel(newRelativePath);
    if (cleanOld.isEmpty() || cleanNew.isEmpty()) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("非法重命名路径")));
    }
    const QString oldFull = QDir(canonicalRoot).filePath(cleanOld);
    const QFileInfo oldInfo(oldFull);
    if (!oldInfo.exists() || oldInfo.isSymLink()) {
        return failure(QStringLiteral("PATH_NOT_FOUND"), mipoTr(QStringLiteral("源文件或目录不存在：%1")).arg(cleanOld));
    }
    const QString canonicalOld = oldInfo.canonicalFilePath();
    if (!canonicalOld.startsWith(canonicalRoot + QLatin1Char('/'))) {
        return failure(QStringLiteral("PATH_ESCAPES_WORKSPACE"), mipoTr(QStringLiteral("源路径超出工作区边界")));
    }
    const QString newFull = QDir(canonicalRoot).filePath(cleanNew);
    if (QFileInfo::exists(newFull)) {
        return failure(QStringLiteral("TARGET_EXISTS"), mipoTr(QStringLiteral("目标名称已存在：%1")).arg(cleanNew));
    }
    if (!QDir().mkpath(QFileInfo(newFull).absolutePath()) || !QDir().rename(canonicalOld, newFull)) {
        return failure(QStringLiteral("RENAME_FAILED"), mipoTr(QStringLiteral("重命名失败：%1 -> %2")).arg(cleanOld, cleanNew));
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("oldPath"), cleanOld},
        {QStringLiteral("newPath"), cleanNew}
    };
}

QVariantMap AppRegistry::deleteWorkspaceFile(const QString &rootPath, const QString &relativePath) const
{
    const QString localRoot = urlToLocalPath(rootPath);
    const QFileInfo rootInfo(localRoot);
    if (localRoot.isEmpty() || !rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("工作区目录不存在")));
    }
    const QString canonicalRoot = rootInfo.canonicalFilePath();
    const QString cleanRel = QDir::cleanPath(QDir::fromNativeSeparators(relativePath.trimmed()));
    if (cleanRel.isEmpty() || cleanRel == QStringLiteral(".")
        || cleanRel.startsWith(QStringLiteral("/"))
        || cleanRel.startsWith(QStringLiteral(".."))
        || cleanRel.contains(QStringLiteral("/../"))) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("非法文件路径，拒绝删除")));
    }

    const QString candidatePath = QDir(canonicalRoot).filePath(cleanRel);
    const QFileInfo candidateInfo(candidatePath);
    if (!candidateInfo.exists() || !candidateInfo.isFile() || candidateInfo.isSymLink()) {
        return failure(QStringLiteral("FILE_NOT_FOUND"), mipoTr(QStringLiteral("目标文件不存在或不是常规文件：%1")).arg(cleanRel));
    }
    const QString canonicalTarget = candidateInfo.canonicalFilePath();
    if (!canonicalTarget.startsWith(canonicalRoot + QLatin1Char('/'))) {
        return failure(QStringLiteral("PATH_ESCAPES_WORKSPACE"), mipoTr(QStringLiteral("文件路径超出工作区边界，拒绝删除")));
    }
    if (!QFile::remove(canonicalTarget)) {
        return failure(QStringLiteral("DELETE_FAILED"), mipoTr(QStringLiteral("删除文件失败：%1")).arg(cleanRel));
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), cleanRel}
    };
}

QVariantMap AppRegistry::searchInWorkspace(const QString &rootPath, const QString &query, int maxMatches) const
{
    const QString trimmedQuery = query.trimmed();
    if (trimmedQuery.isEmpty()) {
        return {
            {QStringLiteral("ok"), true},
            {QStringLiteral("query"), QString()},
            {QStringLiteral("matches"), QVariantList()},
            {QStringLiteral("truncated"), false}
        };
    }
    const QString local = urlToLocalPath(rootPath);
    const QFileInfo rootInfo(local);
    if (local.isEmpty() || !rootInfo.exists() || !rootInfo.isDir()) {
        return failure(QStringLiteral("WORKSPACE_NOT_FOUND"), mipoTr(QStringLiteral("找不到工作区目录")));
    }
    const QString canonicalRoot = rootInfo.canonicalFilePath().isEmpty()
        ? rootInfo.absoluteFilePath()
        : rootInfo.canonicalFilePath();
    const QDir rootDir(canonicalRoot);
    const int limit = std::clamp(maxMatches, 1, 300);

    QVariantList matches;
    bool truncated = false;
    QQueue<QString> queue;
    queue.enqueue(canonicalRoot);

    while (!queue.isEmpty() && !truncated) {
        const QString current = queue.dequeue();
        const QFileInfoList entries = QDir(current).entryInfoList(
            QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
            QDir::DirsFirst | QDir::Name | QDir::IgnoreCase);
        for (const QFileInfo &entry : entries) {
            if (entry.isSymLink()) continue;
            const QString fname = entry.fileName();
            if (entry.isDir()) {
                if (isIgnoredWorkspaceDir(fname)) continue;
                queue.enqueue(entry.absoluteFilePath());
            } else if (entry.isFile()) {
                if (fname == QStringLiteral(".DS_Store") || entry.size() > 512 * 1024) continue;
                QFile file(entry.absoluteFilePath());
                if (!file.open(QIODevice::ReadOnly)) continue;
                const QByteArray bytes = file.readAll();
                if (isProbablyBinarySample(bytes.left(4096))) continue;

                const QString rel = QDir::fromNativeSeparators(rootDir.relativeFilePath(entry.absoluteFilePath()));
                const QString text = QString::fromUtf8(bytes);
                const QStringList lines = text.split(QLatin1Char('\n'));
                for (int i = 0; i < lines.size(); ++i) {
                    const QString &lineText = lines.at(i);
                    if (lineText.contains(trimmedQuery, Qt::CaseInsensitive)) {
                        QString preview = lineText.trimmed();
                        if (preview.size() > 200) preview = preview.left(200) + QStringLiteral("…");
                        matches.append(QVariantMap{
                            {QStringLiteral("file"), rel},
                            {QStringLiteral("line"), i + 1},
                            {QStringLiteral("preview"), preview}
                        });
                        if (matches.size() >= limit) {
                            truncated = true;
                            break;
                        }
                    }
                }
                if (truncated) break;
            }
        }
    }

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("query"), trimmedQuery},
        {QStringLiteral("matches"), matches},
        {QStringLiteral("truncated"), truncated}
    };
}

QVariantMap AppRegistry::runWorkspaceCommand(const QString &workingDir, const QString &command, int timeoutMs) const
{
    const QString cleanCmd = command.trimmed();
    if (cleanCmd.isEmpty()) {
        return failure(QStringLiteral("EMPTY_COMMAND"), mipoTr(QStringLiteral("执行命令不能为空")));
    }
    const QString resolvedDir = workingDir.trimmed().isEmpty()
        ? QDir::homePath()
        : urlToLocalPath(workingDir);
    const QFileInfo dirInfo(resolvedDir);
    if (!dirInfo.exists() || !dirInfo.isDir()) {
        return failure(QStringLiteral("INVALID_WORKING_DIR"), mipoTr(QStringLiteral("工作目录不存在：%1")).arg(resolvedDir));
    }

    const int clampedTimeout = std::clamp(timeoutMs, 1000, 30000);
    QProcess proc;
    proc.setWorkingDirectory(dirInfo.absoluteFilePath());
#ifdef Q_OS_WIN
    proc.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *cpArgs) {
        cpArgs->flags |= CREATE_NO_WINDOW;
    });
#endif
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("TERM"), QStringLiteral("dumb"));
#ifndef Q_OS_WIN
    const QString existingPath = env.value(QStringLiteral("PATH"));
    const QString extraPath = QStringLiteral("/opt/homebrew/bin:/usr/local/bin:") + QDir::homePath() + QStringLiteral("/.cargo/bin");
    env.insert(QStringLiteral("PATH"), existingPath.isEmpty() ? extraPath : (extraPath + QLatin1Char(':') + existingPath));
#endif
    proc.setProcessEnvironment(env);

    QElapsedTimer timer;
    timer.start();
#ifdef Q_OS_WIN
    proc.start(QStringLiteral("cmd.exe"), {QStringLiteral("/C"), cleanCmd});
#else
    const QString shell = QFileInfo::exists(QStringLiteral("/bin/zsh"))
        ? QStringLiteral("/bin/zsh")
        : QStringLiteral("/bin/sh");
    proc.start(shell, {QStringLiteral("-lc"), cleanCmd});
#endif
    if (!proc.waitForStarted(3000)) {
        return failure(QStringLiteral("PROCESS_START_FAILED"), mipoTr(QStringLiteral("无法启动命令：%1")).arg(proc.errorString()));
    }

    const bool finished = proc.waitForFinished(clampedTimeout);
    if (!finished) {
        proc.kill();
        proc.waitForFinished(500);
    }
    const qint64 elapsed = timer.elapsed();
    const QByteArray stdoutBytes = proc.readAllStandardOutput();
    const QByteArray stderrBytes = proc.readAllStandardError();
    const int exitCode = finished && proc.exitStatus() == QProcess::NormalExit ? proc.exitCode() : -1;

    return {
        {QStringLiteral("ok"), finished && proc.exitStatus() == QProcess::NormalExit && exitCode == 0},
        {QStringLiteral("exitCode"), exitCode},
        {QStringLiteral("timedOut"), !finished},
        {QStringLiteral("stdout"), cappedUtf8Output(stdoutBytes)},
        {QStringLiteral("stderr"), cappedUtf8Output(stderrBytes)},
        {QStringLiteral("durationMs"), elapsed}
    };
}

QVariantMap AppRegistry::sendHttpRequest(const QString &method, const QString &url,
                                         const QString &headersJson, const QString &body,
                                         int timeoutMs) const
{
    return sendHttpRequestEx(method, url, headersJson, body, timeoutMs, QString(), 0);
}

QVariantMap AppRegistry::sendHttpRequestEx(const QString &method, const QString &url,
                                           const QString &headersJson, const QString &body,
                                           int timeoutMs, const QString &proxyHost, int proxyPort) const
{
    const QUrl parsedUrl(url.trimmed());
    const QString scheme = parsedUrl.scheme().toLower();
    if (!parsedUrl.isValid() || (scheme != QStringLiteral("http") && scheme != QStringLiteral("https"))) {
        QVariantMap out = failure(QStringLiteral("INVALID_URL"), mipoTr(QStringLiteral("请输入合法的 http:// 或 https:// 地址")));
        out.insert(QStringLiteral("error"), out.value(QStringLiteral("message")));
        return out;
    }

    QVariantMap customHeaders;
    if (!headersJson.trimmed().isEmpty()) {
        QJsonParseError parseErr{};
        const QJsonDocument doc = QJsonDocument::fromJson(headersJson.toUtf8(), &parseErr);
        if (parseErr.error == QJsonParseError::NoError && doc.isObject()) {
            customHeaders = doc.object().toVariantMap();
        }
    }

    const HttpResponseData res = performHttpRequest(
        method, parsedUrl, customHeaders, body.toUtf8(), timeoutMs, QStringLiteral("MIPO-Client/1.6"),
        proxyHost, proxyPort);

    return {
        {QStringLiteral("ok"), res.ok},
        {QStringLiteral("statusCode"), res.statusCode},
        {QStringLiteral("reasonPhrase"), res.reasonPhrase},
        {QStringLiteral("headers"), res.headers},
        {QStringLiteral("body"), cappedUtf8Output(res.bodyBytes, 4 * 1024 * 1024)},
        {QStringLiteral("error"), res.error},
        {QStringLiteral("durationMs"), res.durationMs}
    };
}

QVariantMap AppRegistry::downloadFileToPath(const QString &url, const QString &savePath,
                                            const QString &headersJson, int timeoutMs,
                                            const QString &proxyHost, int proxyPort) const
{
    const QUrl parsedUrl(url.trimmed());
    const QString scheme = parsedUrl.scheme().toLower();
    if (!parsedUrl.isValid() || (scheme != QStringLiteral("http") && scheme != QStringLiteral("https"))) {
        return failure(QStringLiteral("INVALID_URL"), mipoTr(QStringLiteral("请输入合法的下载地址")));
    }
    const QString localPath = urlToLocalPath(savePath);
    if (localPath.isEmpty()) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("保存路径无效")));
    }

    QVariantMap customHeaders;
    if (!headersJson.trimmed().isEmpty()) {
        QJsonParseError parseErr{};
        const QJsonDocument doc = QJsonDocument::fromJson(headersJson.toUtf8(), &parseErr);
        if (parseErr.error == QJsonParseError::NoError && doc.isObject()) {
            customHeaders = doc.object().toVariantMap();
        }
    }

    const HttpResponseData res = performHttpRequest(
        QStringLiteral("GET"), parsedUrl, customHeaders, {}, timeoutMs,
        QStringLiteral("MIPO-Client/1.6"), proxyHost, proxyPort);
    if (!res.ok || res.bodyBytes.isEmpty()) {
        QVariantMap err = failure(QStringLiteral("DOWNLOAD_FAILED"),
                                  !res.error.isEmpty() ? res.error
                                                       : mipoTr(QStringLiteral("下载失败 (HTTP %1)")).arg(res.statusCode));
        err.insert(QStringLiteral("statusCode"), res.statusCode);
        return err;
    }

    QDir().mkpath(QFileInfo(localPath).absolutePath());
    QSaveFile out(localPath);
    if (!out.open(QIODevice::WriteOnly) || out.write(res.bodyBytes) != res.bodyBytes.size() || !out.commit()) {
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("写入本地文件失败：%1")).arg(localPath));
    }

    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), localPath},
        {QStringLiteral("bytes"), static_cast<qint64>(res.bodyBytes.size())},
        {QStringLiteral("statusCode"), res.statusCode},
        {QStringLiteral("contentType"), res.headers.value(QStringLiteral("content-type")).toString()},
        {QStringLiteral("durationMs"), res.durationMs}
    };
}

QVariantMap AppRegistry::readFileAsBase64(const QString &urlOrPath, int maxBytes) const
{
    const QString localPath = urlToLocalPath(urlOrPath);
    QFileInfo info(localPath);
    if (localPath.isEmpty() || !info.exists() || !info.isFile()) {
        return failure(QStringLiteral("FILE_NOT_FOUND"), mipoTr(QStringLiteral("找不到指定文件")));
    }
    const qint64 limit = std::clamp<qint64>(maxBytes, 1024, 64LL * 1024 * 1024);
    if (info.size() > limit) {
        return failure(QStringLiteral("FILE_TOO_LARGE"),
                       mipoTr(QStringLiteral("文件超过大小限制 (%1 MB)")).arg(limit / (1024 * 1024)));
    }
    QFile file(localPath);
    if (!file.open(QIODevice::ReadOnly)) {
        return failure(QStringLiteral("FILE_READ_FAILED"), mipoTr(QStringLiteral("无法读取文件：%1")).arg(localPath));
    }
    const QByteArray raw = file.readAll();
    const QString mime = QMimeDatabase().mimeTypeForFile(localPath).name();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), localPath},
        {QStringLiteral("mimeType"), mime.isEmpty() ? QStringLiteral("application/octet-stream") : mime},
        {QStringLiteral("base64"), QString::fromLatin1(raw.toBase64())},
        {QStringLiteral("bytes"), static_cast<qint64>(raw.size())}
    };
}

QVariantMap AppRegistry::saveBase64ToFile(const QString &urlOrPath, const QString &base64Data) const
{
    const QString localPath = urlToLocalPath(urlOrPath);
    if (localPath.isEmpty()) {
        return failure(QStringLiteral("INVALID_PATH"), mipoTr(QStringLiteral("保存路径无效")));
    }
    const QByteArray decoded = QByteArray::fromBase64(base64Data.toLatin1());
    if (decoded.isEmpty()) {
        return failure(QStringLiteral("INVALID_DATA"), mipoTr(QStringLiteral("文件内容为空或 Base64 编码无效")));
    }
    QDir().mkpath(QFileInfo(localPath).absolutePath());
    QSaveFile out(localPath);
    if (!out.open(QIODevice::WriteOnly) || out.write(decoded) != decoded.size() || !out.commit()) {
        return failure(QStringLiteral("FILE_WRITE_FAILED"), mipoTr(QStringLiteral("写入文件失败：%1")).arg(localPath));
    }
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("path"), localPath},
        {QStringLiteral("bytes"), static_cast<qint64>(decoded.size())}
    };
}

