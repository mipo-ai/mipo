#include "graphview.h"

#include <QHash>
#include <QHoverEvent>
#include <QLineF>
#include <QLocale>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QFontMetricsF>
#include <QWheelEvent>
#include <QtMath>

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <tuple>

#include "graphview_internal.h"

using namespace GraphViewInternal;

void GraphView::paint(QPainter *painter) {
    m_aggregateLabelHitRegions.clear();
    QElapsedTimer paintClock;
    paintClock.start();
    painter->setRenderHint(QPainter::Antialiasing, true);
    painter->setRenderHint(QPainter::TextAntialiasing, true);

    GraphPaintContext ctx;
    ctx.dark = m_themeTokens.value(QStringLiteral("dark"), true).toBool();
    ctx.quality = qualityLevel();
    ctx.decorationOpacity = ctx.quality == 0 ? 0.56 : (ctx.quality == 1 ? 0.78 : 1.0);
    ctx.backgroundColor = themeColor(QStringLiteral("background"), QColor(QStringLiteral("#060910")));
    ctx.backgroundCenter = themeColor(QStringLiteral("backgroundCenter"), QColor(QStringLiteral("#131825")));
    ctx.lineToken = themeColor(QStringLiteral("line"), QColor(QStringLiteral("#7D8AA6")));
    ctx.particleToken = themeColor(QStringLiteral("particle"), QColor(QStringLiteral("#D8A84A")));
    ctx.accentToken = themeColor(QStringLiteral("accent"), QColor(QStringLiteral("#F5C45C")));
    ctx.center = viewportCenter();
    ctx.sphereRadius = viewportExtent() * 0.43 * m_zoom;

    paintBackdropAndCore(painter, ctx);
    paintEdgesAndPointClouds(painter, ctx);
    paintIndividualNodesAndLabels(painter, ctx);
    recordPaintDuration(paintClock.nsecsElapsed() / 1000000.0);
}

void GraphView::paintBackdropAndCore(QPainter *painter, const GraphPaintContext &ctx) {
    const bool dark = ctx.dark;
    const int quality = ctx.quality;
    const qreal decorationOpacity = ctx.decorationOpacity;
    const QColor backgroundColor = ctx.backgroundColor;
    const QColor backgroundCenter = ctx.backgroundCenter;
    const QColor lineToken = ctx.lineToken;
    const QColor particleToken = ctx.particleToken;
    const QColor accentToken = ctx.accentToken;
    const QPointF center = ctx.center;
    const qreal backdropRadius = qMax(width(), height()) * 0.78;
    const QSize cacheSize(qMax(1, qCeil(width())), qMax(1, qCeil(height())));
    const qreal extent = viewportExtent();
    if (quality == 0) {
        painter->fillRect(boundingRect(), backgroundColor);
    } else {
        if (m_backgroundCache.size() != cacheSize
            || m_backgroundCacheCenter != backgroundCenter
            || m_backgroundCacheOuter != backgroundColor
            || (m_backgroundCacheCenterPos - center).manhattanLength() > 0.5
            || !qFuzzyCompare(m_backgroundCacheExtent + 1.0, extent + 1.0)
            || m_backgroundCacheMinimal != m_minimalBackdrop) {
            m_backgroundCache = QImage(cacheSize, QImage::Format_ARGB32_Premultiplied);
            QPainter cachePainter(&m_backgroundCache);
            cachePainter.setRenderHint(QPainter::Antialiasing, true);
            const QPointF cacheCenter = center;
            QRadialGradient background(cacheCenter, backdropRadius);
            background.setColorAt(0.0, backgroundCenter);
            background.setColorAt(0.42, backgroundCenter);
            background.setColorAt(1.0, backgroundColor);
            cachePainter.fillRect(QRectF(QPointF(0, 0), QSizeF(cacheSize)), background);

            const qreal baseR = extent * 0.43;
            const qreal maxHudX = qMax<qreal>(40.0, qMin(cacheCenter.x(), cacheSize.width() - cacheCenter.x()) - 24.0);
            const qreal maxHudY = qMax<qreal>(40.0, qMin(cacheCenter.y(), cacheSize.height() - cacheCenter.y()) - 18.0);
            const qreal hudR = qMin(baseR * 1.42, qMin(maxHudX, maxHudY));

            cachePainter.save();
            if (dark) cachePainter.setCompositionMode(QPainter::CompositionMode_Screen);
            cachePainter.setPen(Qt::NoPen);

            auto drawNebulaPuff = [&](const QPointF &pos, qreal radius, const QColor &col, int alpha) {
                QRadialGradient grad(pos, radius);
                QColor c0 = col;
                c0.setAlpha(alpha);
                QColor c1 = col;
                c1.setAlpha(alpha / 3);
                QColor c2 = col;
                c2.setAlpha(0);
                grad.setColorAt(0.0, c0);
                grad.setColorAt(0.48, c1);
                grad.setColorAt(1.0, c2);
                cachePainter.setBrush(grad);
                cachePainter.drawEllipse(pos, radius, radius);
            };

            if (dark) {
                // Ambient cosmic nebula aura around the sphere periphery
                drawNebulaPuff(cacheCenter + QPointF(-baseR * 0.68, baseR * 0.78), baseR * 0.78, QColor(245, 158, 42), 54);
                drawNebulaPuff(cacheCenter + QPointF(baseR * 0.64, -baseR * 0.68), baseR * 0.85, QColor(156, 78, 255), 52);
                drawNebulaPuff(cacheCenter + QPointF(baseR * 0.74, baseR * 0.76), baseR * 0.88, QColor(42, 130, 255), 58);
                drawNebulaPuff(cacheCenter + QPointF(-baseR * 0.55, -baseR * 0.62), baseR * 0.68, QColor(115, 72, 235), 34);
                drawNebulaPuff(cacheCenter + QPointF(0.0, baseR * 0.94), baseR * 0.56, QColor(244, 114, 182), 36);
            } else {
                // Luminous holographic table aura (keeps outer (0, 0) corners crisp & bright)
                drawNebulaPuff(cacheCenter + QPointF(baseR * 0.42, -baseR * 0.36), baseR * 0.76, QColor(14, 165, 233), 26);
                drawNebulaPuff(cacheCenter + QPointF(-baseR * 0.44, baseR * 0.38), baseR * 0.74, QColor(99, 102, 241), 22);
                drawNebulaPuff(cacheCenter + QPointF(0.0, 0.0), baseR * 0.88, QColor(245, 158, 11), 20);
            }

            // Starfield particles framed within the projection zone (leaving outer corners clean)
            const int starCount = dark ? 110 : 64;
            for (int s = 0; s < starCount; ++s) {
                const qreal ang = unitValue(static_cast<quint32>(s * 131 + 19)) * 2.0 * kPi;
                const qreal dist = (0.18 + unitValue(static_cast<quint32>(s * 173 + 23)) * 0.96) * qMin(baseR * 1.25, hudR);
                const QPointF pt = cacheCenter + QPointF(qCos(ang) * dist, qSin(ang) * dist);
                const qreal sr = (dark ? 0.55 : 0.48) + unitValue(static_cast<quint32>(s * 197 + 29)) * (dark ? 1.15 : 0.95);
                const int sa = dark
                    ? (28 + qRound(unitValue(static_cast<quint32>(s * 211 + 31)) * 96.0))
                    : (22 + qRound(unitValue(static_cast<quint32>(s * 211 + 31)) * 52.0));
                QColor starCol = dark
                    ? ((s % 5 == 0) ? QColor(245, 196, 92, sa)
                                    : ((s % 4 == 0) ? QColor(175, 150, 255, sa)
                                                    : QColor(200, 220, 255, sa)))
                    : ((s % 3 == 0) ? QColor(217, 119, 6, sa)
                                    : ((s % 2 == 0) ? QColor(99, 102, 241, sa)
                                                    : QColor(14, 165, 233, sa)));
                cachePainter.setBrush(starCol);
                cachePainter.drawEllipse(pt, sr, sr);
            }

            // Concentric holographic radar rings + degree tick marks + 4-corner brackets (classic mode only)
            if (!m_minimalBackdrop) {
                cachePainter.setBrush(Qt::NoBrush);
                const std::array<qreal, 3> radarMults{1.14, 1.28, 1.42};
                for (int ri = 0; ri < static_cast<int>(radarMults.size()); ++ri) {
                    const qreal r = qMin(baseR * radarMults[ri], hudR * (0.86 + ri * 0.07));
                    QColor ringCol = dark ? QColor(56, 189, 248, 38 - ri * 8)
                                          : QColor(14, 165, 233, 42 - ri * 10);
                    cachePainter.setPen(QPen(ringCol, ri == 0 ? 0.9 : 0.7, ri == 1 ? Qt::DashLine : Qt::SolidLine));
                    cachePainter.drawEllipse(cacheCenter, r, r);
                }
                const qreal tickInner = qMin(baseR * 1.14, hudR * 0.86);
                for (int deg = 0; deg < 360; deg += 15) {
                    const qreal rad = qDegreesToRadians(static_cast<qreal>(deg));
                    const bool cardinal = (deg % 45 == 0);
                    const qreal len = cardinal ? 8.0 : 4.0;
                    QColor tickCol = dark ? QColor(cardinal ? 167 : 56, cardinal ? 139 : 189, cardinal ? 250 : 248, cardinal ? 92 : 48)
                                          : QColor(cardinal ? 99 : 14, cardinal ? 102 : 165, cardinal ? 241 : 233, cardinal ? 76 : 44);
                    cachePainter.setPen(QPen(tickCol, cardinal ? 1.1 : 0.75, Qt::SolidLine, Qt::RoundCap));
                    cachePainter.drawLine(
                        cacheCenter + QPointF(qCos(rad) * tickInner, qSin(rad) * tickInner),
                        cacheCenter + QPointF(qCos(rad) * (tickInner + len), qSin(rad) * (tickInner + len)));
                }

                // Sleek 4-corner holographic HUD targeting brackets framing the field
                const qreal brX = qMin(maxHudX, baseR * 1.24);
                const qreal brY = qMin(maxHudY, baseR * 1.06);
                const qreal arm = 18.0;
                QColor bracketCol = dark ? QColor(56, 189, 248, 86) : QColor(14, 165, 233, 68);
                cachePainter.setPen(QPen(bracketCol, 1.35, Qt::SolidLine, Qt::RoundCap));
                for (int sx : {-1, 1}) {
                    for (int sy : {-1, 1}) {
                        const QPointF corner(cacheCenter.x() + sx * brX, cacheCenter.y() + sy * brY);
                        cachePainter.drawLine(corner, corner + QPointF(-sx * arm, 0.0));
                        cachePainter.drawLine(corner, corner + QPointF(0.0, -sy * arm));
                    }
                }
            }
            cachePainter.restore();

            m_backgroundCacheCenter = backgroundCenter;
            m_backgroundCacheOuter = backgroundColor;
            m_backgroundCacheCenterPos = center;
            m_backgroundCacheExtent = extent;
            m_backgroundCacheMinimal = m_minimalBackdrop;
        }
        painter->drawImage(boundingRect(), m_backgroundCache);
    }

    const qreal sphereRadius = ctx.sphereRadius;
    if (quality > 0) {
        QRadialGradient atmosphere(center, sphereRadius * 1.38);
        QColor atmosphereColor = dark ? QColor(112, 92, 230) : QColor(14, 165, 233);
        atmosphereColor.setAlpha(qRound((dark ? 34 : 26) * decorationOpacity));
        QColor atmosphereMid = dark ? accentToken : QColor(99, 102, 241);
        atmosphereMid.setAlpha(qRound((dark ? 14 : 13) * decorationOpacity));
        atmosphere.setColorAt(0.0, atmosphereColor);
        atmosphere.setColorAt(0.55, atmosphereMid);
        atmosphere.setColorAt(1.0, QColor(0, 0, 0, 0));
        painter->setPen(Qt::NoPen);
        painter->setBrush(atmosphere);
        painter->drawEllipse(center, sphereRadius * 1.38, sphereRadius * 1.38);

        QRadialGradient sphereBody(center, sphereRadius * 1.02);
        if (dark) {
            // Deep cosmic holographic glass fill inside the sphere
            sphereBody.setColorAt(0.0, QColor(16, 22, 46, 52));
            sphereBody.setColorAt(0.74, QColor(12, 18, 42, 72));
            sphereBody.setColorAt(0.95, QColor(88, 68, 178, 56));
            sphereBody.setColorAt(1.0, QColor(136, 118, 255, 0));
        } else {
            // Translucent icy-cyan / indigo holographic sphere glass
            sphereBody.setColorAt(0.0, QColor(240, 249, 255, 16));
            sphereBody.setColorAt(0.72, QColor(99, 102, 241, 22));
            sphereBody.setColorAt(0.94, QColor(14, 165, 233, 38));
            sphereBody.setColorAt(1.0, QColor(14, 165, 233, 0));
        }
        painter->setBrush(sphereBody);
        painter->drawEllipse(center, sphereRadius * 1.02, sphereRadius * 1.02);
    }

    const int shellCount = m_minimalBackdrop
        ? (quality == 0 ? 1 : 3)
        : (quality == 0 ? 2 : (quality == 1 ? (dark ? 5 : 4) : (dark ? 7 : 6)));
    const int shellSamples = quality == 0 ? 48 : (quality == 1 ? 80 : 112);
    for (int ringIndex = 0; ringIndex < shellCount; ++ringIndex) {
        QPainterPath path;
        const qreal latitude = shellCount == 1 ? 0.0 : (-0.76 + ringIndex * (1.52 / qMax(1, shellCount - 1)));
        const qreal tilt = shellCount == 1 ? -0.18 : (-0.72 + ringIndex * (1.44 / qMax(1, shellCount - 1)));
        for (int sample = 0; sample <= shellSamples; ++sample) {
            const qreal angle = (2.0 * kPi * sample) / shellSamples;
            const Projection projection = projectPoint(bandPoint(angle, latitude, tilt, 1.015));
            if (sample == 0) path.moveTo(projection.point);
            else path.lineTo(projection.point);
        }
        QColor shellColor = dark
            ? ((ringIndex % 2 == 0) ? QColor(140, 122, 245) : accentToken)
            : ((ringIndex % 2 == 0) ? QColor(14, 165, 233) : QColor(99, 102, 241));
        const qreal shellAlphaScale = m_minimalBackdrop ? 0.55 : 1.0;
        shellColor.setAlpha(qRound((dark ? 22 + (ringIndex % 3) * 5 : 32 + (ringIndex % 3) * 7) * decorationOpacity * shellAlphaScale));
        painter->setBrush(Qt::NoBrush);
        painter->setPen(QPen(shellColor, dark ? 0.78 : 0.78));
        painter->drawPath(path);
    }

    // Geodesic 3D longitude meridian wireframe arcs (classic mode only)
    if (quality > 0 && !m_minimalBackdrop) {
        const int meridianCount = 4;
        const int meridianSamples = quality == 1 ? 48 : 72;
        for (int m = 0; m < meridianCount; ++m) {
            QPainterPath mPath;
            const qreal phi = (kPi * m) / meridianCount;
            for (int s = 0; s <= meridianSamples; ++s) {
                const qreal theta = (2.0 * kPi * s) / meridianSamples;
                const QVector3D pt(qCos(phi) * qSin(theta) * 1.015,
                                   qCos(theta) * 1.015,
                                   qSin(phi) * qSin(theta) * 1.015);
                const Projection projection = projectPoint(pt);
                if (s == 0) mPath.moveTo(projection.point);
                else mPath.lineTo(projection.point);
            }
            QColor mCol = dark ? QColor(56, 189, 248, qRound(20 * decorationOpacity))
                               : QColor(14, 165, 233, qRound(30 * decorationOpacity));
            painter->setBrush(Qt::NoBrush);
            painter->setPen(QPen(mCol, 0.7));
            painter->drawPath(mPath);
        }
    }

    // Two luminous sweeping cosmic orbital rings + rotating HUD scanner ring wrapping the sphere (classic mode only)
    if (quality > 0 && !m_minimalBackdrop) {
        painter->save();
        if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
        painter->setBrush(Qt::NoBrush);
        painter->translate(center);
        const qreal r = sphereRadius;
        // Ring 1: warm amber-violet-cyan galactic belt
        painter->save();
        painter->rotate(-16.0);
        QLinearGradient orbitGrad1(-r * 1.28, 0.0, r * 1.28, 0.0);
        orbitGrad1.setColorAt(0.0, dark ? QColor(245, 185, 66, qRound(155 * decorationOpacity))
                                        : QColor(217, 119, 6, qRound(160 * decorationOpacity)));
        orbitGrad1.setColorAt(0.28, dark ? QColor(186, 134, 255, qRound(76 * decorationOpacity))
                                         : QColor(99, 102, 241, qRound(100 * decorationOpacity)));
        orbitGrad1.setColorAt(0.72, dark ? QColor(96, 165, 250, qRound(82 * decorationOpacity))
                                         : QColor(14, 165, 233, qRound(110 * decorationOpacity)));
        orbitGrad1.setColorAt(1.0, dark ? QColor(244, 114, 182, qRound(160 * decorationOpacity))
                                        : QColor(217, 119, 6, qRound(160 * decorationOpacity)));
        painter->setPen(QPen(QBrush(orbitGrad1), dark ? 1.35 : 1.25));
        painter->drawEllipse(QRectF(-r * 1.26, -r * 0.34, r * 2.52, r * 0.68));
        painter->setPen(QPen(QBrush(orbitGrad1), 5.5));
        painter->setOpacity(dark ? 0.24 : 0.16);
        painter->drawEllipse(QRectF(-r * 1.26, -r * 0.34, r * 2.52, r * 0.68));
        painter->restore();
        // Ring 2: delicate counter-tilted cyan-indigo ring
        painter->save();
        painter->rotate(19.0);
        QLinearGradient orbitGrad2(-r * 1.18, 0.0, r * 1.18, 0.0);
        orbitGrad2.setColorAt(0.0, dark ? QColor(99, 155, 255, qRound(120 * decorationOpacity))
                                        : QColor(14, 165, 233, qRound(140 * decorationOpacity)));
        orbitGrad2.setColorAt(0.5, dark ? QColor(245, 196, 92, qRound(58 * decorationOpacity))
                                        : QColor(217, 119, 6, qRound(72 * decorationOpacity)));
        orbitGrad2.setColorAt(1.0, dark ? QColor(181, 138, 255, qRound(135 * decorationOpacity))
                                        : QColor(99, 102, 241, qRound(145 * decorationOpacity)));
        painter->setPen(QPen(QBrush(orbitGrad2), dark ? 1.05 : 1.05));
        painter->drawEllipse(QRectF(-r * 1.16, -r * 0.28, r * 2.32, r * 0.56));
        painter->restore();

        // Segmented rotating HUD telemetry scanner ring around sphere perimeter
        const qreal scanR = r * 1.09;
        const QRectF scanRect(-scanR, -scanR, scanR * 2.0, scanR * 2.0);
        const qreal hudSpinDeg = m_reducedMotion ? 0.0 : m_time * 12.6;
        QColor dashCol = dark ? QColor(56, 189, 248, qRound(56 * decorationOpacity))
                              : QColor(14, 165, 233, qRound(74 * decorationOpacity));
        QPen dashPen(dashCol, 0.85, Qt::DashLine);
        dashPen.setDashPattern({4.0, 7.0});
        painter->save();
        painter->rotate(hudSpinDeg);
        painter->setPen(dashPen);
        painter->drawEllipse(scanRect);
        QColor arcCol = dark ? QColor(56, 189, 248, qRound(190 * decorationOpacity))
                             : QColor(2, 132, 199, qRound(165 * decorationOpacity));
        painter->setPen(QPen(arcCol, 2.0, Qt::SolidLine, Qt::RoundCap));
        for (int seg = 0; seg < 3; ++seg) {
            painter->drawArc(scanRect, (seg * 120 + 10) * 16, 26 * 16);
        }
        // Two orbiting telemetry sensor nodes on scanner ring
        painter->setPen(Qt::NoPen);
        painter->setBrush(arcCol);
        painter->drawEllipse(QPointF(scanR, 0.0), 2.4, 2.4);
        painter->setBrush(dark ? accentToken : QColor(217, 119, 6, 200));
        painter->drawEllipse(QPointF(-scanR * 0.5, scanR * 0.866), 2.2, 2.2);
        painter->restore();

        painter->restore();
    }

    // Luminous iridescent glass sphere rim (both dark and light modes)
    painter->save();
    if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
    painter->setBrush(Qt::NoBrush);
    QConicalGradient rimGrad(center, 35.0);
    if (dark) {
        rimGrad.setColorAt(0.00, QColor(192, 132, 252, qRound(205 * decorationOpacity)));
        rimGrad.setColorAt(0.22, QColor(244, 114, 182, qRound(195 * decorationOpacity)));
        rimGrad.setColorAt(0.42, QColor(245, 185, 66, qRound(200 * decorationOpacity)));
        rimGrad.setColorAt(0.68, QColor(99, 155, 255, qRound(210 * decorationOpacity)));
        rimGrad.setColorAt(0.86, QColor(56, 189, 248, qRound(190 * decorationOpacity)));
        rimGrad.setColorAt(1.00, QColor(192, 132, 252, qRound(205 * decorationOpacity)));
        painter->setOpacity(0.18);
        painter->setPen(QPen(QBrush(rimGrad), 10.0));
        painter->drawEllipse(center, sphereRadius * 1.025, sphereRadius * 1.025);
        painter->setOpacity(0.45);
        painter->setPen(QPen(QBrush(rimGrad), 3.2));
        painter->drawEllipse(center, sphereRadius * 1.025, sphereRadius * 1.025);
        painter->setOpacity(0.92);
        painter->setPen(QPen(QBrush(rimGrad), 1.25));
        painter->drawEllipse(center, sphereRadius * 1.025, sphereRadius * 1.025);
    } else {
        rimGrad.setColorAt(0.00, QColor(14, 165, 233, qRound(195 * decorationOpacity)));
        rimGrad.setColorAt(0.25, QColor(99, 102, 241, qRound(185 * decorationOpacity)));
        rimGrad.setColorAt(0.50, QColor(139, 92, 246, qRound(180 * decorationOpacity)));
        rimGrad.setColorAt(0.75, QColor(245, 158, 11, qRound(190 * decorationOpacity)));
        rimGrad.setColorAt(1.00, QColor(14, 165, 233, qRound(195 * decorationOpacity)));
        painter->setOpacity(0.22);
        painter->setPen(QPen(QBrush(rimGrad), 6.5));
        painter->drawEllipse(center, sphereRadius * 1.025, sphereRadius * 1.025);
        painter->setOpacity(0.88);
        painter->setPen(QPen(QBrush(rimGrad), 1.35));
        painter->drawEllipse(center, sphereRadius * 1.025, sphereRadius * 1.025);
    }
    painter->restore();

    constexpr std::array<const char *, 6> particleKinds{
        "task", "experience", "skill", "evidence", "knowledge", "workflow"
    };
    constexpr int particleStylesPerKind = 15;
    std::array<QVector<QPointF>, 7 * particleStylesPerKind> particleBuckets;
    QVector<QPair<QPointF, qreal>> accentStars;
    QVector<QPair<QString, QVector3D>> aggregateDirections;
    aggregateDirections.reserve(7);
    for (const RenderNode &node : m_renderNodes) {
        if (node.aggregate) aggregateDirections.append({node.kind, node.position.normalized()});
    }
    const int particleCount = m_particles.size();
    const int particleStride = quality == 0 ? 24 : (quality == 1 ? 2 : 1);
    for (int particleIndex = 0; particleIndex < particleCount; particleIndex += particleStride) {
        const Particle &particle = m_particles.at(particleIndex);
        const Projection projection = projectPoint(particle.position);
        const qreal twinkle = m_reducedMotion ? 1.0 : 0.92 + 0.08 * qSin(m_time * 0.55 + particle.phase);
        const qreal minOpacity = dark ? 0.18 : 0.20;
        const qreal maxOpacity = dark ? 0.62 : 0.56;
        const qreal depthFactor = 0.45 + projection.depth * 0.55;
        const qreal particleOpacity = qBound(minOpacity, minOpacity + (particle.alpha / 255.0)
                                              * (maxOpacity - minOpacity) * depthFactor * twinkle, maxOpacity);
        const qreal maxSize = dark ? 2.65 : 2.65;
        const qreal sizeScale = dark ? 1.18 : 1.32;
        const qreal size = qBound<qreal>(0.4, particle.size * sizeScale
                                                    * (0.78 + projection.depth * 0.82), maxSize);
        const int alphaBand = qBound(0, qRound((particleOpacity - minOpacity)
                                               / qMax<qreal>(0.001, maxOpacity - minOpacity) * 4.0), 4);
        const int sizeBand = size < 0.95 ? 0 : (size < 1.55 ? 1 : 2);
        int kindBand = 6;
        qreal closestAlignment = 0.82;
        const QVector3D direction = particle.position.normalized();
        for (const auto &cluster : aggregateDirections) {
            const qreal alignment = QVector3D::dotProduct(direction, cluster.second);
            if (alignment <= closestAlignment) continue;
            closestAlignment = alignment;
            kindBand = 6;
            for (int kindIndex = 0; kindIndex < static_cast<int>(particleKinds.size()); ++kindIndex) {
                if (cluster.first == QLatin1String(particleKinds.at(kindIndex))) {
                    kindBand = kindIndex;
                    break;
                }
            }
        }
        particleBuckets[kindBand * particleStylesPerKind + alphaBand * 3 + sizeBand].append(projection.point);
        if (particle.accent && projection.depth > 0.35) accentStars.append({projection.point, size});
    }
    constexpr qreal particlePenWidths[] = {0.65, 1.05, 1.55};
    painter->save();
    if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
    for (int bucket = 0; bucket < static_cast<int>(particleBuckets.size()); ++bucket) {
        const QVector<QPointF> &points = particleBuckets[bucket];
        if (points.isEmpty()) continue;
        const int kindBand = bucket / particleStylesPerKind;
        const int style = bucket % particleStylesPerKind;
        const int alphaBand = style / 3;
        const int sizeBand = style % 3;
        QColor color = kindBand < static_cast<int>(particleKinds.size())
                           ? themeColor(QString::fromLatin1(particleKinds.at(kindBand)), particleToken)
                           : particleToken;
        const qreal minOpacity = dark ? 0.18 : 0.20;
        const qreal maxOpacity = dark ? 0.62 : 0.56;
        color.setAlpha(qRound((minOpacity + (maxOpacity - minOpacity) * alphaBand / 4.0) * 255.0));
        painter->setPen(QPen(color, particlePenWidths[sizeBand] * (dark ? 1.0 : 1.28),
                             Qt::SolidLine, Qt::RoundCap));
        painter->drawPoints(points.constData(), points.size());
    }
    painter->restore();

    painter->save();
    if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
    for (const auto &star : accentStars) {
        const QPointF point = star.first;
        const qreal radius = dark ? qMax<qreal>(2.2, star.second * 2.5)
                                  : qMax<qreal>(2.2, star.second * 2.1);
        QColor starColor = accentToken;
        starColor.setAlpha(dark ? 128 : 118);
        QRadialGradient starGlow(point, radius * (dark ? 2.6 : 2.0));
        starGlow.setColorAt(0.0, starColor);
        starColor.setAlpha(dark ? 22 : 38);
        starGlow.setColorAt(0.36, starColor);
        starColor.setAlpha(0);
        starGlow.setColorAt(1.0, starColor);
        painter->setPen(Qt::NoPen);
        painter->setBrush(starGlow);
        painter->drawEllipse(point, radius * 2.6, radius * 2.6);
        starColor.setAlpha(dark ? 156 : 164);
        painter->setPen(QPen(starColor, dark ? 0.75 : 0.55, Qt::SolidLine, Qt::RoundCap));
        painter->drawLine(point + QPointF(-radius * 1.8, 0), point + QPointF(radius * 1.8, 0));
        painter->drawLine(point + QPointF(0, -radius * 1.8), point + QPointF(0, radius * 1.8));
        painter->setPen(Qt::NoPen);
        painter->setBrush(starColor);
        painter->drawEllipse(point, dark ? 1.15 : 0.85, dark ? 1.15 : 0.85);
    }
    painter->restore();

    const int streamStride = quality == 2 ? 2 : 5;
    if (!m_reducedMotion && quality > 0) for (int streamIndex = 0; streamIndex < m_streams.size(); streamIndex += streamStride) {
        const Stream &stream = m_streams.at(streamIndex);
        QPointF previous;
        bool hasPrevious = false;
        const bool cyanPhoton = (streamIndex % 2 == 0);
        for (int tail = 7; tail >= 0; --tail) {
            const qreal angle = stream.phase + m_time * stream.speed - tail * 0.035;
            const Projection projection = projectPoint(bandPoint(angle, stream.latitude, stream.tilt, stream.radius));
            const int alpha = dark
                ? qBound(1, qRound(qMax(10, 56 - tail * 6) * (0.48 + projection.depth * 0.52)), 62)
                : qBound(1, qRound(qMax(12, 68 - tail * 8) * (0.48 + projection.depth * 0.52)), 74);
            QColor streamColor = dark
                ? (cyanPhoton ? QColor(56, 189, 248) : accentToken)
                : (cyanPhoton ? QColor(2, 132, 199) : QColor(217, 119, 6));
            streamColor.setAlpha(alpha);
            painter->setPen(QPen(streamColor, (tail == 0 ? 1.65 : 0.45) + projection.depth * 0.45,
                                 Qt::SolidLine, Qt::RoundCap));
            painter->drawPoint(projection.point);
            if (hasPrevious && tail < 5) painter->drawLine(previous, projection.point);
            previous = projection.point;
            hasPrevious = true;
        }
    }

    // Luminous Quantum Spiral Reactor Core (softened in relationship network view so edges shine)
    const bool isRelationNetworkView = aggregateDirections.isEmpty() && !m_renderEdges.isEmpty();
    const qreal coreOpacity = decorationOpacity * (isRelationNetworkView ? 0.52 : 1.0);
    const qreal coreRadius = qMin<qreal>(dark ? 168.0 : 138.0, sphereRadius * (isRelationNetworkView ? 0.40 : 0.52));
    QRadialGradient core(center, coreRadius);
    QColor coreCenter = themeColor(QStringLiteral("core"), accentToken);
    if (dark) {
        core.setColorAt(0.0, QColor(255, 250, 230, qRound(235 * coreOpacity)));
        core.setColorAt(0.11, QColor(coreCenter.red(), coreCenter.green(), coreCenter.blue(), qRound(185 * coreOpacity)));
        core.setColorAt(0.32, QColor(242, 160, 44, qRound(88 * coreOpacity)));
        core.setColorAt(0.65, QColor(180, 96, 36, qRound(26 * coreOpacity)));
        core.setColorAt(1.0, QColor(180, 96, 36, 0));
    } else {
        core.setColorAt(0.0, QColor(255, 248, 225, qRound(105 * coreOpacity)));
        core.setColorAt(0.14, QColor(14, 165, 233, qRound(66 * coreOpacity)));
        core.setColorAt(0.38, QColor(99, 102, 241, qRound(34 * coreOpacity)));
        core.setColorAt(0.72, QColor(245, 158, 11, qRound(16 * coreOpacity)));
        core.setColorAt(1.0, QColor(14, 165, 233, 0));
    }
    painter->save();
    if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
    painter->setBrush(core);
    painter->setPen(Qt::NoPen);
    painter->drawEllipse(center, coreRadius, coreRadius);

    // Swirling spiral galaxy arms + luminous quantum accretion rings (classic mode only)
    if (!m_minimalBackdrop) {
        painter->translate(center);
        painter->rotate(-16.0);
        QColor coreSpark = themeColor(QStringLiteral("core"), accentToken);
        if (quality > 0 && !isRelationNetworkView) {
            const qreal spin = m_reducedMotion ? 0.0 : m_time * 0.16;
            painter->setBrush(Qt::NoBrush);
            for (int arm = 0; arm < 3; ++arm) {
                QPainterPath spiral;
                const qreal baseAngle = spin + arm * (2.0 * kPi / 3.0);
                for (int step = 0; step <= 26; ++step) {
                    const qreal t = step / 26.0;
                    const qreal theta = baseAngle + t * 3.85;
                    const qreal rx = (8.0 + t * coreRadius * 0.64);
                    const qreal ry = rx * 0.38;
                    const QPointF pt(qCos(theta) * rx, qSin(theta) * ry);
                    if (step == 0) spiral.moveTo(pt);
                    else spiral.lineTo(pt);
                }
                QColor armColor = dark
                    ? ((arm == 0) ? QColor(255, 224, 142) : (arm == 1 ? QColor(56, 189, 248) : coreSpark))
                    : ((arm == 0) ? QColor(14, 165, 233) : (arm == 1 ? QColor(99, 102, 241) : QColor(217, 119, 6)));
                armColor.setAlpha(qRound((dark ? 98 : 88) * decorationOpacity));
                painter->setPen(QPen(armColor, dark ? 1.35 : 1.15, Qt::SolidLine, Qt::RoundCap));
                painter->drawPath(spiral);
                armColor.setAlpha(qRound((dark ? 32 : 24) * decorationOpacity));
                painter->setPen(QPen(armColor, 4.0, Qt::SolidLine, Qt::RoundCap));
                painter->drawPath(spiral);
            }
        }
        if (!isRelationNetworkView) {
            QColor ring1Col = dark ? coreSpark : QColor(14, 165, 233);
            ring1Col.setAlpha(qRound((dark ? 172 : 124) * decorationOpacity));
            painter->setBrush(Qt::NoBrush);
            painter->setPen(QPen(ring1Col, dark ? 1.15 : 1.0));
            painter->drawEllipse(QRectF(-84.0, -22.0, 168.0, 44.0));
            QColor ring2Col = dark ? QColor(56, 189, 248) : QColor(99, 102, 241);
            ring2Col.setAlpha(qRound((dark ? 120 : 88) * decorationOpacity));
            painter->setPen(QPen(ring2Col, 0.8));
            painter->drawEllipse(QRectF(-52.0, -13.0, 104.0, 26.0));
        }
    }
    painter->restore();

    // Center star core (plus crosshair reticle only in classic mode)
    painter->save();
    if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
    painter->setPen(Qt::NoPen);
    painter->setBrush(dark ? QColor(255, 250, 232, qRound((m_minimalBackdrop ? 185 : 245) * decorationOpacity))
                           : QColor(14, 165, 233, qRound((m_minimalBackdrop ? 145 : 200) * decorationOpacity)));
    painter->drawEllipse(center, dark ? (m_minimalBackdrop ? 3.8 : 5.2) : 3.2, dark ? (m_minimalBackdrop ? 3.8 : 5.2) : 3.2);

    if (!m_minimalBackdrop) {
        painter->setBrush(Qt::NoBrush);
        QColor retInner = dark ? QColor(255, 222, 138, qRound(155 * decorationOpacity))
                               : QColor(2, 132, 199, qRound(135 * decorationOpacity));
        painter->setPen(QPen(retInner, 0.9, Qt::SolidLine, Qt::RoundCap));
        painter->drawEllipse(center, 7.5, 7.5);
        painter->drawLine(center + QPointF(-24.0, 0.0), center + QPointF(24.0, 0.0));
        painter->drawLine(center + QPointF(0.0, -20.0), center + QPointF(0.0, 20.0));

        QColor retOuter = dark ? QColor(56, 189, 248, qRound(120 * decorationOpacity))
                               : QColor(99, 102, 241, qRound(100 * decorationOpacity));
        QPen retDash(retOuter, 0.85, Qt::DashLine);
        retDash.setDashPattern({3.0, 4.0});
        painter->setPen(retDash);
        painter->drawEllipse(center, 15.0, 15.0);
        retOuter.setAlpha(qRound((dark ? 65 : 58) * decorationOpacity));
        painter->setPen(QPen(retOuter, 0.75));
        painter->drawEllipse(center, 24.0, 24.0);
    }
    painter->restore();

}

void GraphView::paintEdgesAndPointClouds(QPainter *painter, GraphPaintContext &ctx) {
    const QPointF center = ctx.center;
    const bool dark = ctx.dark;
    const int quality = ctx.quality;
    const QColor lineToken = ctx.lineToken;
    const QColor accentToken = ctx.accentToken;
    auto &individualNodes = ctx.individualNodes;
    ctx.selectedFocus = relatedIds(m_selectedId, m_localMode ? m_localDepth : 1);
    ctx.hoveredFocus = relatedIds(m_hoveredId, 1);
    ctx.focusActive = !ctx.selectedFocus.isEmpty() || !ctx.hoveredFocus.isEmpty();
    const auto &selectedFocus = ctx.selectedFocus;
    const auto &hoveredFocus = ctx.hoveredFocus;
    const bool focusActive = ctx.focusActive;
    QVector<Projection> projections;
    projections.reserve(m_renderNodes.size());
    QVector<QPair<Projection, int>> projectedNodes;
    projectedNodes.reserve(m_renderNodes.size());
    for (int index = 0; index < m_renderNodes.size(); ++index) {
        const Projection projection = projectPoint(m_renderNodes.at(index).position);
        projections.append(projection);
        projectedNodes.append({projection, index});
    }
    std::sort(projectedNodes.begin(), projectedNodes.end(), [](const auto &left, const auto &right) {
        return left.first.z < right.first.z;
    });

    constexpr std::array<const char *, 7> relationKinds{
        "task", "experience", "skill", "evidence", "knowledge", "workflow", "unknown"
    };
    constexpr int baselineStyleCount = 4;
    constexpr int relationStyleCount = baselineStyleCount + 3 * static_cast<int>(relationKinds.size());
    std::array<QPainterPath, relationStyleCount> relationPaths;
    std::array<QPainterPath, 2 * static_cast<int>(relationKinds.size())> arrowPaths;
    std::array<QColor, relationStyleCount> relationColors;
    std::array<qreal, relationStyleCount> relationWidths{};
    for (int style = 0; style < baselineStyleCount; ++style) {
        const bool contextual = style == 1 || style == 3;
        qreal alpha = dark ? (contextual ? 0.16 : 0.22) : 0.20;
        relationColors[style] = dark ? QColor(232, 174, 68) : lineToken;
        relationColors[style].setAlpha(qBound(0, qRound(alpha * 255.0), 255));
        relationWidths[style] = dark ? 0.80 : 0.82;
    }
    std::array<QColor, 2 * static_cast<int>(relationKinds.size())> arrowColors;
    for (int kindIndex = 0; kindIndex < static_cast<int>(relationKinds.size()); ++kindIndex) {
        const QString kind = QString::fromLatin1(relationKinds.at(kindIndex));
        const QColor color = themeColor(kind, themeColor(QStringLiteral("neutral"), lineToken));
        for (int emphasis = 0; emphasis < 3; ++emphasis) {
            const int style = baselineStyleCount + emphasis * static_cast<int>(relationKinds.size()) + kindIndex;
            relationColors[style] = (dark && emphasis == 0) ? accentToken : color;
            const qreal alpha = emphasis == 0 ? (dark ? 0.94 : 0.93)
                               : emphasis == 1 ? 0.76 : 0.58;
            relationColors[style].setAlpha(qRound(alpha * 255.0));
            relationWidths[style] = emphasis == 0 ? (dark ? 1.85 : 1.55) : 1.3;
        }
        for (int emphasis = 0; emphasis < 2; ++emphasis) {
            const int style = emphasis * static_cast<int>(relationKinds.size()) + kindIndex;
            arrowColors[style] = (dark && emphasis == 0) ? accentToken : color;
            arrowColors[style].setAlpha(qRound((emphasis == 0 ? (dark ? 0.94 : 0.93) : 0.72) * 255.0));
        }
    }

    // Keep a deterministic sample of ordinary relations at overview scale. All
    // selected, hovered, and search-matching real relations remain visible.
    const int edgeBudget = quality == 0 ? 48 : (quality == 1 ? (dark ? 220 : 104) : (m_zoom > 1.5 ? 360 : 240));
    const int edgeStride = qMax(1, (m_renderEdges.size() + edgeBudget - 1) / edgeBudget);
    int edgeIndex = 0;
    for (const RenderEdge &edge : m_renderEdges) {
        const int currentEdgeIndex = edgeIndex++;
        if (!edgeMatches(edge)) continue;
        if (edge.from < 0 || edge.to < 0 || edge.from >= projections.size() || edge.to >= projections.size()) continue;
        const bool representativeEdge = currentEdgeIndex % edgeStride == 0;
        if (!representativeEdge && m_selectedId.isEmpty() && m_hoveredId.isEmpty() && m_searchQuery.isEmpty()) continue;
        const RenderNode &fromNode = m_renderNodes.at(edge.from);
        const RenderNode &toNode = m_renderNodes.at(edge.to);
        if (!m_visibleKinds.isEmpty()
            && (!m_visibleKinds.contains(fromNode.kind) || !m_visibleKinds.contains(toNode.kind))) continue;
        const QString &fromId = fromNode.id;
        const QString &toId = toNode.id;
        const Projection from = projections.at(edge.from);
        const Projection to = projections.at(edge.to);
        const bool selectedRelation = fromId == m_selectedId || toId == m_selectedId;
        const bool hoveredRelation = fromId == m_hoveredId || toId == m_hoveredId;
        const bool fromMatchesSearch = nodeMatchesSearch(fromNode);
        const bool toMatchesSearch = nodeMatchesSearch(toNode);
        const bool matchingSearch = !m_searchQuery.isEmpty() && (fromMatchesSearch || toMatchesSearch);
        if (!representativeEdge && !selectedRelation && !hoveredRelation && !matchingSearch) continue;
        int style = (focusActive || !m_hoveredKind.isEmpty() || !m_searchQuery.isEmpty()) ? 1 : 0;
        if (m_localMode) style += 2;
        if (selectedRelation || hoveredRelation || matchingSearch) {
            QString kind = selectedRelation ? (fromId == m_selectedId ? toNode.kind : fromNode.kind)
                          : (hoveredRelation ? (fromId == m_hoveredId ? toNode.kind : fromNode.kind)
                                             : (fromMatchesSearch ? fromNode.kind : toNode.kind));
            int kindIndex = 6;
            for (int index = 0; index < static_cast<int>(relationKinds.size()) - 1; ++index) {
                if (kind == QLatin1String(relationKinds.at(index))) {
                    kindIndex = index;
                    break;
                }
            }
            const int emphasis = selectedRelation ? 0 : (hoveredRelation ? 1 : 2);
            style = baselineStyleCount + emphasis * static_cast<int>(relationKinds.size()) + kindIndex;
        }
        const QPointF midpoint = (from.point + to.point) * 0.5;
        const QPointF radial = midpoint - center;
        const QPointF control = midpoint + radial * 0.055;
        relationPaths[style].moveTo(from.point);
        relationPaths[style].quadTo(control, to.point);
        if (selectedRelation || hoveredRelation) {
            constexpr qreal t = 0.68;
            const QPointF arrowTip = (1.0 - t) * (1.0 - t) * from.point + 2.0 * (1.0 - t) * t * control + t * t * to.point;
            QPointF tangent = (control - from.point) * (2.0 * (1.0 - t)) + (to.point - control) * (2.0 * t);
            const qreal length = qMax<qreal>(1.0, QLineF(QPointF(), tangent).length());
            tangent /= length;
            const QPointF normal(-tangent.y(), tangent.x());
            const QString kind = selectedRelation ? (fromId == m_selectedId ? toNode.kind : fromNode.kind)
                                : (fromId == m_hoveredId ? toNode.kind : fromNode.kind);
            int kindIndex = 6;
            for (int index = 0; index < static_cast<int>(relationKinds.size()) - 1; ++index) {
                if (kind == QLatin1String(relationKinds.at(index))) {
                    kindIndex = index;
                    break;
                }
            }
            const int arrowStyle = (selectedRelation ? 0 : static_cast<int>(relationKinds.size())) + kindIndex;
            QPainterPath &arrow = arrowPaths[arrowStyle];
            arrow.moveTo(arrowTip);
            arrow.lineTo(arrowTip - tangent * 5.2 + normal * 2.6);
            arrow.lineTo(arrowTip - tangent * 5.2 - normal * 2.6);
            arrow.closeSubpath();
        }
    }

    painter->setBrush(Qt::NoBrush);
    for (int style = 0; style < relationStyleCount; ++style) {
        if (relationPaths[style].isEmpty()) continue;
        if (dark && style >= baselineStyleCount && style < baselineStyleCount + 2 * static_cast<int>(relationKinds.size())) {
            QColor glowCol = relationColors[style];
            glowCol.setAlpha(64);
            painter->setPen(QPen(glowCol, relationWidths[style] * 2.4, Qt::SolidLine, Qt::RoundCap));
            painter->drawPath(relationPaths[style]);
        }
        painter->setPen(QPen(relationColors[style], relationWidths[style], Qt::SolidLine, Qt::RoundCap));
        painter->drawPath(relationPaths[style]);
    }
    painter->setPen(Qt::NoPen);
    for (int style = 0; style < static_cast<int>(arrowPaths.size()); ++style) {
        if (arrowPaths[style].isEmpty()) continue;
        painter->setBrush(arrowColors[style]);
        painter->drawPath(arrowPaths[style]);
    }

    constexpr int nodeAlphaBuckets = 5;
    constexpr int nodeRadiusBuckets = 3;
    constexpr int nodeStyleCount = static_cast<int>(relationKinds.size()) * nodeAlphaBuckets * nodeRadiusBuckets;
    std::array<QVector<QPointF>, nodeStyleCount> nodePointBuckets;
    individualNodes.reserve(96);
    for (const auto &entry : projectedNodes) {
        const Projection projection = entry.first;
        const RenderNode &node = m_renderNodes.at(entry.second);
        const QString &id = node.id;
        const bool selected = id == m_selectedId;
        const bool hovered = id == m_hoveredId;
        const bool selectedRelated = selectedFocus.isEmpty() || selectedFocus.contains(id);
        const bool hoveredRelated = hoveredFocus.isEmpty() || hoveredFocus.contains(id);
        const QString &originalKind = node.kind;
        const qreal visibleOpacity = visibleKindOpacity(node);
        if (visibleOpacity <= 0.001) continue;
        const bool kindHighlighted = node.aggregate
            ? (m_hoveredKind.isEmpty() || aggregateMatchesKinds(node, {m_hoveredKind}))
            : (m_hoveredKind.isEmpty() || originalKind == m_hoveredKind);
        const bool searchMatched = m_searchQuery.isEmpty() || nodeMatchesSearch(node);
        const bool hasSearchMatch = !m_searchQuery.isEmpty() && searchMatched;
        const bool focused = selectedRelated && hoveredRelated && kindHighlighted && searchMatched;
        if (!projection.valid) continue;
        if (node.aggregate) {
            individualNodes.append(entry);
            continue;
        }
        QString kind = originalKind;
        if (!m_themeTokens.contains(kind)) kind = QStringLiteral("unknown");
        QColor color = themeColor(kind, themeColor(QStringLiteral("neutral"), lineToken));
        qreal alpha = dark ? 0.72 + projection.depth * 0.23 : 0.80 + projection.depth * 0.20;
        if (!m_reducedMotion && m_autoRotate) {
            const qreal period = dark ? 4.3 : 6.0;
            const qreal amplitude = dark ? 0.07 : 0.03;
            alpha *= 1.0 + amplitude * qSin(m_time * (2.0 * kPi / period));
        }
        if (!focused) alpha *= dark ? 0.42 : 0.32;
        if (selected || hovered || hasSearchMatch) alpha = 1.0;
        alpha *= visibleOpacity * highlightedKindOpacity(node, dark ? 0.16 : 0.22);
        alpha = qBound<qreal>(0.0, alpha, 1.0);
        const bool important = node.primary || node.radius >= 5.0;
        const qreal baseRadius = important ? (dark ? 4.0 : 4.1) : (dark ? 1.9 : 2.25);
        const qreal perspectiveScale = qBound<qreal>(0.78, 0.78 + projection.perspective * 0.22, 1.12);
        const qreal emphasis = selected ? (dark ? 1.65 : 1.45) : (hovered ? (dark ? 1.35 : 1.25) : 1.0);
        const qreal dotRadius = baseRadius * perspectiveScale * emphasis;
        if (selected || hovered || hasSearchMatch || (dark && important) || (dark && focused && focusActive)) {
            individualNodes.append(entry);
            continue;
        }
        int kindIndex = 6;
        for (int index = 0; index < static_cast<int>(relationKinds.size()) - 1; ++index) {
            if (kind == QLatin1String(relationKinds.at(index))) {
                kindIndex = index;
                break;
            }
        }
        const int alphaBucket = qBound(0, qRound(alpha * (nodeAlphaBuckets - 1)), nodeAlphaBuckets - 1);
        const int radiusBucket = dotRadius < 2.6 ? 0 : (dotRadius < 3.5 ? 1 : 2);
        const int style = (kindIndex * nodeAlphaBuckets + alphaBucket) * nodeRadiusBuckets + radiusBucket;
        nodePointBuckets[style].append(projection.point);
    }
    for (int style = 0; style < nodeStyleCount; ++style) {
        const QVector<QPointF> &points = nodePointBuckets[style];
        if (points.isEmpty()) continue;
        const int radiusBucket = style % nodeRadiusBuckets;
        const int alphaBucket = (style / nodeRadiusBuckets) % nodeAlphaBuckets;
        const int kindIndex = style / (nodeRadiusBuckets * nodeAlphaBuckets);
        QColor color = themeColor(QString::fromLatin1(relationKinds.at(kindIndex)),
                                  themeColor(QStringLiteral("neutral"), lineToken));
        color.setAlpha(qRound(alphaBucket * 255.0 / (nodeAlphaBuckets - 1)));
        painter->setPen(QPen(color, 4.0 + radiusBucket * 2.0, Qt::SolidLine, Qt::RoundCap));
        painter->drawPoints(points.constData(), points.size());
    }
}
