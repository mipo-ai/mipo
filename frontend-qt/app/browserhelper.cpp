#include "browserhelper.h"

#include <QBuffer>
#include <QGuiApplication>
#include <QImage>
#include <QQuickWindow>
#include <QRect>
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
