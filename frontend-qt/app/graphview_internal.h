#pragma once

#include <QColor>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QtMath>

#include <limits>
#include "mipo_i18n.h"

namespace GraphViewInternal {

constexpr qreal kPi = 3.14159265358979323846;
constexpr qreal kGoldenAngle = 2.39996322972865332;

inline quint32 mixValue(quint32 value) {
    value ^= value >> 16;
    value *= 0x7feb352dU;
    value ^= value >> 15;
    value *= 0x846ca68bU;
    return value ^ (value >> 16);
}

inline qreal unitValue(quint32 seed) {
    return static_cast<qreal>(mixValue(seed)) / static_cast<qreal>(std::numeric_limits<quint32>::max());
}

inline quint32 stableStringHash(const QString &value) {
    quint32 hash = 2166136261U;
    for (const QChar character : value) hash = (hash ^ character.unicode()) * 16777619U;
    return mixValue(hash);
}

inline qreal shortestAngle(qreal from, qreal to) {
    qreal delta = std::fmod(to - from + kPi, 2.0 * kPi);
    if (delta < 0.0) delta += 2.0 * kPi;
    return delta - kPi;
}

inline QString graphKindLabel(const QString &kind) {
    if (kind == QStringLiteral("task")) return mipoTr(QStringLiteral("任务"));
    if (kind == QStringLiteral("experience")) return mipoTr(QStringLiteral("经验"));
    if (kind == QStringLiteral("skill")) return mipoTr(QStringLiteral("技能"));
    if (kind == QStringLiteral("evidence")) return mipoTr(QStringLiteral("证据"));
    if (kind == QStringLiteral("knowledge")) return mipoTr(QStringLiteral("知识"));
    if (kind == QStringLiteral("workflow")) return mipoTr(QStringLiteral("工作流"));
    return mipoTr(QStringLiteral("其他"));
}

inline QString graphKindClusterTitle(const QString &kind) {
    if (kind == QStringLiteral("task")) return mipoTr(QStringLiteral("任务执行"));
    if (kind == QStringLiteral("experience")) return mipoTr(QStringLiteral("经验沉淀"));
    if (kind == QStringLiteral("skill")) return mipoTr(QStringLiteral("技能体系"));
    if (kind == QStringLiteral("evidence")) return mipoTr(QStringLiteral("证据档案"));
    if (kind == QStringLiteral("knowledge")) return mipoTr(QStringLiteral("知识库"));
    if (kind == QStringLiteral("workflow")) return mipoTr(QStringLiteral("工作流"));
    return mipoTr(QStringLiteral("其他记忆"));
}

inline void drawClusterGlyph(QPainter *painter, const QRectF &box, const QString &kind, const QColor &color) {
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);
    const QPointF c = box.center();
    const qreal r = box.width() * 0.28;
    painter->setPen(QPen(color, 1.45, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter->setBrush(Qt::NoBrush);
    if (kind == QStringLiteral("task")) {
        painter->drawRoundedRect(QRectF(c.x() - r, c.y() - r, r * 2.0, r * 2.0), 2.5, 2.5);
        QPainterPath check;
        check.moveTo(c.x() - r * 0.48, c.y() + r * 0.02);
        check.lineTo(c.x() - r * 0.12, c.y() + r * 0.42);
        check.lineTo(c.x() + r * 0.55, c.y() - r * 0.38);
        painter->drawPath(check);
    } else if (kind == QStringLiteral("experience")) {
        painter->drawEllipse(c, r * 0.85, r * 0.85);
        painter->setBrush(color);
        painter->setPen(Qt::NoPen);
        painter->drawEllipse(c + QPointF(-r * 0.35, -r * 0.2), 1.5, 1.5);
        painter->drawEllipse(c + QPointF(r * 0.35, -r * 0.2), 1.5, 1.5);
        painter->drawEllipse(c + QPointF(0.0, r * 0.32), 1.5, 1.5);
    } else if (kind == QStringLiteral("skill")) {
        painter->drawLine(c + QPointF(-r * 0.8, -r * 0.8), c + QPointF(r * 0.8, r * 0.8));
        painter->drawLine(c + QPointF(r * 0.8, -r * 0.8), c + QPointF(-r * 0.8, r * 0.8));
        painter->drawEllipse(c, r * 0.35, r * 0.35);
    } else if (kind == QStringLiteral("knowledge")) {
        QPainterPath book;
        book.moveTo(c.x(), c.y() - r * 0.65);
        book.lineTo(c.x(), c.y() + r * 0.72);
        book.moveTo(c.x() - r * 0.9, c.y() - r * 0.65);
        book.lineTo(c.x(), c.y() - r * 0.45);
        book.lineTo(c.x() + r * 0.9, c.y() - r * 0.65);
        book.lineTo(c.x() + r * 0.9, c.y() + r * 0.55);
        book.lineTo(c.x(), c.y() + r * 0.72);
        book.lineTo(c.x() - r * 0.9, c.y() + r * 0.55);
        book.closeSubpath();
        painter->drawPath(book);
    } else if (kind == QStringLiteral("workflow")) {
        QPainterPath top;
        top.moveTo(c.x(), c.y() - r * 0.9);
        top.lineTo(c.x() + r * 0.95, c.y() - r * 0.25);
        top.lineTo(c.x(), c.y() + r * 0.25);
        top.lineTo(c.x() - r * 0.95, c.y() - r * 0.25);
        top.closeSubpath();
        painter->drawPath(top);
        painter->drawLine(c + QPointF(-r * 0.85, r * 0.32), c + QPointF(0.0, r * 0.82));
        painter->drawLine(c + QPointF(0.0, r * 0.82), c + QPointF(r * 0.85, r * 0.32));
    } else if (kind == QStringLiteral("evidence")) {
        painter->drawRoundedRect(QRectF(c.x() - r * 0.75, c.y() - r * 0.9, r * 1.5, r * 1.8), 2.0, 2.0);
        painter->drawLine(c + QPointF(-r * 0.38, -r * 0.25), c + QPointF(r * 0.38, -r * 0.25));
        painter->drawLine(c + QPointF(-r * 0.38, r * 0.25), c + QPointF(r * 0.25, r * 0.25));
    } else {
        painter->setBrush(color);
        painter->setPen(Qt::NoPen);
        painter->drawEllipse(c, r * 0.55, r * 0.55);
    }
    painter->restore();
}

} // namespace GraphViewInternal
