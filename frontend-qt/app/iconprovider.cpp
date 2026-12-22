#include "iconprovider.h"

#include <QColor>
#include <QFile>
#include <QImageReader>
#include <QMutexLocker>
#include <QPainter>
#include <QRegularExpression>

MipoIconProvider::MipoIconProvider()
    : QQuickImageProvider(QQuickImageProvider::Image)
{
}

QImage MipoIconProvider::requestImage(const QString &id, QSize *size, const QSize &requestedSize)
{
    const QStringList parts = id.split(QLatin1Char('/'));
    const QString name = parts.value(0).trimmed();
    QString colorHex = parts.value(1).trimmed().toLower();
    if (colorHex.startsWith(QLatin1Char('#'))) {
        colorHex = colorHex.mid(1);
    }
    if (colorHex.isEmpty()) {
        colorHex = QStringLiteral("ffffff");
    }

    static const QRegularExpression kSafeName(QStringLiteral("^[A-Za-z0-9_-]+$"));
    if (name.isEmpty() || !kSafeName.match(name).hasMatch()) {
        return {};
    }

    const int w = qBound(16, requestedSize.width() > 0 ? requestedSize.width() : 40, 256);
    const int h = qBound(16, requestedSize.height() > 0 ? requestedSize.height() : 40, 256);
    const QString cacheKey = QStringLiteral("%1/%2@%3x%4").arg(name, colorHex).arg(w).arg(h);

    {
        QMutexLocker locker(&m_mutex);
        const auto it = m_cache.constFind(cacheKey);
        if (it != m_cache.constEnd()) {
            if (size) *size = it->size();
            return *it;
        }
    }

    QStringList candidates;
    if (name == QStringLiteral("mark")) {
        candidates << QStringLiteral(":/qt/qml/MipoAi/qml/assets/mipo-mark-inverse.svg")
                   << QStringLiteral(":/qt/qml/MipoRuntime/qml/assets/mipo-mark-inverse.svg");
    } else {
        candidates << QStringLiteral(":/qt/qml/MipoAi/qml/assets/icons/%1.svg").arg(name)
                   << QStringLiteral(":/qt/qml/MipoRuntime/qml/assets/icons/%1.svg").arg(name);
    }

    QString qrcPath;
    for (const QString &candidate : candidates) {
        if (QFile::exists(candidate)) {
            qrcPath = candidate;
            break;
        }
    }
    if (qrcPath.isEmpty()) {
        return {};
    }

    QImageReader reader(qrcPath);
    reader.setScaledSize(QSize(w, h));
    QImage base = reader.read();
    if (base.isNull()) {
        return {};
    }
    QImage tinted = base.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    const QColor tintColor(QLatin1Char('#') + colorHex);
    if (tintColor.isValid()) {
        QPainter painter(&tinted);
        painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
        painter.fillRect(tinted.rect(), tintColor);
        painter.end();
    }

    if (size) {
        *size = tinted.size();
    }

    {
        QMutexLocker locker(&m_mutex);
        if (m_cache.size() >= 512) {
            m_cache.clear();
        }
        m_cache.insert(cacheKey, tinted);
    }
    return tinted;
}
