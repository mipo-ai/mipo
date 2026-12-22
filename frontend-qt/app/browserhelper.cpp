#include "browserhelper.h"

#include <QBuffer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QQuickWindow>
#include <QRect>
#include <QStandardPaths>
#include <QWindow>

#include <cmath>
#include "mipo_i18n.h"

namespace {

QQuickWindow *resolveQuickWindow(QObject *windowObject) {
    if (auto *qw = qobject_cast<QQuickWindow *>(windowObject)) {
        return qw;
    }
    for (QWindow *w : QGuiApplication::topLevelWindows()) {
        if (auto *qw = qobject_cast<QQuickWindow *>(w)) {
            if (qw->isVisible()) return qw;
        }
    }
    return nullptr;
}

}  // namespace

BrowserHelper::BrowserHelper(QObject *parent) : QObject(parent) {}
BrowserHelper::~BrowserHelper() = default;

bool BrowserHelper::openDevTools(QObject *windowObject) {
    Q_UNUSED(windowObject);
    return false;
}

bool BrowserHelper::setPageZoom(QObject *windowObject, qreal zoomFactor) {
    Q_UNUSED(windowObject);
    Q_UNUSED(zoomFactor);
    return false;
}

void BrowserHelper::prepareNextWebViewPartition(const QString &partitionId) {
    Q_UNUSED(partitionId);
}

void BrowserHelper::setWindowWebViewsSuppressed(QObject *windowObject, bool suppressed) {
    Q_UNUSED(windowObject);
    Q_UNUSED(suppressed);
}

void BrowserHelper::captureViewport(QObject *windowObject,
                                    const QString &requestId,
                                    qreal x,
                                    qreal y,
                                    qreal width,
                                    qreal height) {
    QQuickWindow *quickWindow = resolveQuickWindow(windowObject);
    if (!quickWindow) {
        emit screenshotCaptured(requestId, false, QString(), mipoTr(QStringLiteral("浏览器窗口尚未就绪")));
        return;
    }
    QImage image = quickWindow->grabWindow();
    if (image.isNull()) {
        emit screenshotCaptured(requestId, false, QString(), mipoTr(QStringLiteral("截取内置浏览器画面失败")));
        return;
    }
    if (width > 1.0 && height > 1.0) {
        const qreal dpr = quickWindow->devicePixelRatio();
        const QRect cropRect = QRect(
            static_cast<int>(std::round(x * dpr)),
            static_cast<int>(std::round(y * dpr)),
            static_cast<int>(std::round(width * dpr)),
            static_cast<int>(std::round(height * dpr))
        ).intersected(image.rect());
        if (!cropRect.isEmpty()) {
            image = image.copy(cropRect);
        }
    }
    QByteArray pngBytes;
    QBuffer buffer(&pngBytes);
    if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
        emit screenshotCaptured(requestId, false, QString(), mipoTr(QStringLiteral("PNG 图像编码失败")));
        return;
    }
    emit screenshotCaptured(requestId, true, QString::fromLatin1(pngBytes.toBase64()), QString());
}

namespace {

bool isAllowedMediaExtension(const QString &suffix) {
    static const QStringList kAllowed{
        QStringLiteral("mp4"), QStringLiteral("mov"), QStringLiteral("webm"),
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"),
        QStringLiteral("webp"), QStringLiteral("gif")
    };
    return kAllowed.contains(suffix.toLower());
}

QString guessMediaMime(const QString &suffix) {
    const QString s = suffix.toLower();
    if (s == QStringLiteral("mp4")) return QStringLiteral("video/mp4");
    if (s == QStringLiteral("mov")) return QStringLiteral("video/quicktime");
    if (s == QStringLiteral("webm")) return QStringLiteral("video/webm");
    if (s == QStringLiteral("png")) return QStringLiteral("image/png");
    if (s == QStringLiteral("jpg") || s == QStringLiteral("jpeg")) return QStringLiteral("image/jpeg");
    if (s == QStringLiteral("webp")) return QStringLiteral("image/webp");
    if (s == QStringLiteral("gif")) return QStringLiteral("image/gif");
    return QStringLiteral("application/octet-stream");
}

QStringList approvedMediaRoots() {
    QStringList roots;
    const QString envDir = QString::fromUtf8(qgetenv("MIPO_MEDIA_OUTPUT_DIR")).trimmed();
    if (!envDir.isEmpty()) roots.append(envDir);
    const QString appData = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    if (!appData.isEmpty()) {
        roots.append(QDir(appData).filePath(QStringLiteral("automation")));
        roots.append(QDir(appData).filePath(QStringLiteral("MIPO-Colab-Outputs")));
    }
    const QString home = QDir::homePath();
    roots.append(QDir(home).filePath(QStringLiteral("Library/Application Support/MIPO/automation")));
    roots.append(QDir(home).filePath(QStringLiteral("Library/Application Support/MIPO/MIPO AI Automation Platform/automation")));
    roots.append(QDir::current().filePath(QStringLiteral("promo/github-factory/output")));
    roots.append(QDir::current().filePath(QStringLiteral("promo/github-factory/.work")));
    return roots;
}

bool isApprovedMediaPath(const QString &filePath, QString *canonicalOut) {
    const QFileInfo fi(filePath);
    if (!fi.exists() || !fi.isFile() || fi.isSymLink()) return false;
    if (!isAllowedMediaExtension(fi.suffix())) return false;
    const QString canon = fi.canonicalFilePath();
    if (canon.isEmpty()) return false;
    for (const QString &rawRoot : approvedMediaRoots()) {
        const QFileInfo rfi(rawRoot);
        if (!rfi.exists() || !rfi.isDir()) continue;
        const QString rootCanon = rfi.canonicalFilePath();
        if (rootCanon.isEmpty()) continue;
        if (canon == rootCanon || canon.startsWith(rootCanon + QLatin1Char('/'))) {
            if (canonicalOut) *canonicalOut = canon;
            return true;
        }
    }
    return false;
}

}  // namespace

QVariantMap BrowserHelper::dispatchNativeHumanInput(QObject *windowObject,
                                                    const QString &kind,
                                                    qreal vx,
                                                    qreal vy,
                                                    const QVariantMap &opts) {
    Q_UNUSED(windowObject);
    Q_UNUSED(kind);
    Q_UNUSED(vx);
    Q_UNUSED(vy);
    Q_UNUSED(opts);
    return {
        {QStringLiteral("ok"), false},
        {QStringLiteral("nativeTrusted"), false},
        {QStringLiteral("fallbackToJs"), true}
    };
}

QVariantMap BrowserHelper::readApprovedMediaChunk(const QString &filePath,
                                                  qint64 offset,
                                                  qint64 maxBytes) {
    QString canonical;
    if (!isApprovedMediaPath(filePath, &canonical)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("文件路径不在允许的自动化媒体输出目录内或扩展名不受支持"))}
        };
    }
    QFile f(canonical);
    if (!f.open(QIODevice::ReadOnly)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("无法读取本地媒体文件"))}
        };
    }
    const qint64 totalSize = f.size();
    const qint64 safeOffset = qMax(qint64(0), offset);
    const qint64 chunkCap = qBound(qint64(65536), maxBytes, qint64(1024 * 1024));
    if (safeOffset > totalSize || !f.seek(safeOffset)) {
        return {
            {QStringLiteral("ok"), false},
            {QStringLiteral("error"), mipoTr(QStringLiteral("文件读取偏移越界"))}
        };
    }
    const QByteArray bytes = f.read(chunkCap);
    const qint64 nextOffset = safeOffset + bytes.size();
    const QFileInfo fi(canonical);
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("fileName"), fi.fileName()},
        {QStringLiteral("mimeType"), guessMediaMime(fi.suffix())},
        {QStringLiteral("size"), totalSize},
        {QStringLiteral("offset"), safeOffset},
        {QStringLiteral("nextOffset"), nextOffset},
        {QStringLiteral("eof"), nextOffset >= totalSize},
        {QStringLiteral("base64"), QString::fromLatin1(bytes.toBase64())}
    };
}
