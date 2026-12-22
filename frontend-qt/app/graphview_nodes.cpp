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
#include "mipo_i18n.h"

using namespace GraphViewInternal;

void GraphView::paintIndividualNodesAndLabels(QPainter *painter, const GraphPaintContext &ctx) {
    const bool dark = ctx.dark;
    const int quality = ctx.quality;
    const QColor lineToken = ctx.lineToken;
    const QColor accentToken = ctx.accentToken;
    const QPointF center = ctx.center;
    const qreal sphereRadius = ctx.sphereRadius;
    const auto &individualNodes = ctx.individualNodes;
    const auto &selectedFocus = ctx.selectedFocus;
    const auto &hoveredFocus = ctx.hoveredFocus;
    const bool focusActive = ctx.focusActive;
    struct AggregateLabel {
        QString id;
        QString title;
        QString subtitle;
        QRectF bounds;
        int count = 0;
        qreal depth = 0.0;
        bool forced = false;
    };
    QVector<AggregateLabel> aggregateLabels;
    aggregateLabels.reserve(individualNodes.size());
    QFont aggregateTitleFont = painter->font();
    aggregateTitleFont.setPixelSize(12);
    aggregateTitleFont.setWeight(QFont::DemiBold);
    const QFontMetricsF aggregateTitleMetrics(aggregateTitleFont);
    QFont aggregateSubFont = painter->font();
    aggregateSubFont.setPixelSize(11);
    aggregateSubFont.setWeight(QFont::Medium);
    const QFontMetricsF aggregateSubMetrics(aggregateSubFont);
    const QRectF safeBounds = safeViewportRect().adjusted(12.0, 10.0, -12.0, -10.0);

    auto computeAggregateCard = [&](const RenderNode &node, const Projection &projection,
                                    const QString &kind, int count, qreal cloudRadius) {
        QString title = node.id.startsWith(QStringLiteral("cluster:type:"))
            ? graphKindClusterTitle(kind) : node.label;
        if (title.size() > 16) title = title.left(15) + QStringLiteral("…");
        const QString subtitle = QLocale().toString(count);
        const qreal titleW = aggregateTitleMetrics.horizontalAdvance(title);
        const qreal countW = aggregateSubMetrics.horizontalAdvance(subtitle);
        const qreal cardW = qBound<qreal>(84.0, 22.0 + titleW + 10.0 + countW + 12.0, 206.0);
        const qreal cardH = 28.0;
        const QPointF direction = projection.point - center;
        const qreal directionLength = qMax<qreal>(1.0, QLineF(QPointF(), direction).length());
        const qreal offsetDist = qMin<qreal>(cloudRadius * 0.65 + 16.0, sphereRadius * 0.36);
        const QPointF anchor = projection.point + direction / directionLength * offsetDist;
        const qreal minCx = safeBounds.left() + cardW * 0.5;
        const qreal maxCx = qMax<qreal>(minCx, safeBounds.right() - cardW * 0.5);
        const qreal minCy = safeBounds.top() + cardH * 0.5;
        const qreal maxCy = qMax<qreal>(minCy, safeBounds.bottom() - cardH * 0.5);
        const qreal cx = qBound<qreal>(minCx, anchor.x(), maxCx);
        const qreal cy = qBound<qreal>(minCy, anchor.y(), maxCy);
        return std::tuple<QString, QString, QRectF>{
            title, subtitle, QRectF(cx - cardW * 0.5, cy - cardH * 0.5, cardW, cardH)
        };
    };

    for (const auto &entry : individualNodes) {
        const Projection &projection = entry.first;
        const RenderNode &node = m_renderNodes.at(entry.second);
        if (!node.aggregate || !projection.valid || visibleKindOpacity(node) <= 0.001) continue;
        const int count = qMax(0, aggregateCountForKinds(node, m_visibleKinds));
        if (count <= 0) continue;
        const QString kind = aggregateDisplayKind(node, m_visibleKinds);
        const qreal cloudRadius = qBound<qreal>(26.0, 14.0 + qSqrt(static_cast<qreal>(count))
                                                * (dark ? 2.75 : 2.65),
                                                dark ? 148.0 : 124.0)
                                  * qBound<qreal>(0.8, projection.perspective, 1.12);
        const auto [title, subtitle, bounds] = computeAggregateCard(node, projection, kind, count, cloudRadius);
        const bool forced = node.id == m_selectedId || node.id == m_hoveredId
            || (!m_searchQuery.isEmpty() && nodeMatchesSearch(node));
        aggregateLabels.append({node.id, title, subtitle, bounds, count, projection.depth, forced});
    }
    std::stable_sort(aggregateLabels.begin(), aggregateLabels.end(), [](const AggregateLabel &left,
                                                                         const AggregateLabel &right) {
        if (left.forced != right.forced) return left.forced;
        if (left.count != right.count) return left.count > right.count;
        return left.depth > right.depth;
    });
    int ordinaryLabelLimit = 5;
    if (m_labelDensity == QStringLiteral("hover")) {
        ordinaryLabelLimit = 0;
    } else if (m_labelDensity == QStringLiteral("all")) {
        ordinaryLabelLimit = m_localMode ? 20 : (m_zoom < 1.35 ? 8 : (m_zoom < 1.9 ? 13 : 20));
    } else {
        ordinaryLabelLimit = m_localMode ? 12 : (m_zoom < 1.35 ? 5 : (m_zoom < 1.9 ? 9 : 14));
    }
    QSet<QString> visibleAggregateLabels;
    QHash<QString, AggregateLabel> chosenAggregateLabels;
    QVector<QRectF> occupiedLabelBounds;
    int ordinaryLabelsShown = 0;
    for (const AggregateLabel &label : std::as_const(aggregateLabels)) {
        bool overlaps = false;
        const QRectF paddedBounds = label.bounds.adjusted(-6, -5, 6, 5);
        if (!label.forced) {
            for (const QRectF &occupied : std::as_const(occupiedLabelBounds)) {
                if (paddedBounds.intersects(occupied)) {
                    overlaps = true;
                    break;
                }
            }
            if (!overlaps) {
                for (const auto &entry : individualNodes) {
                    const Projection &otherProjection = entry.first;
                    const RenderNode &otherNode = m_renderNodes.at(entry.second);
                    if (!otherNode.aggregate || otherNode.id == label.id || !otherProjection.valid) continue;
                    const QRectF markerBounds(otherProjection.point.x() - 16.0,
                                              otherProjection.point.y() - 16.0, 32.0, 32.0);
                    if (paddedBounds.intersects(markerBounds)) {
                        overlaps = true;
                        break;
                    }
                }
            }
            if (overlaps || ordinaryLabelsShown >= ordinaryLabelLimit) continue;
            ++ordinaryLabelsShown;
        }
        visibleAggregateLabels.insert(label.id);
        chosenAggregateLabels.insert(label.id, label);
        occupiedLabelBounds.append(paddedBounds);
    }
    painter->setPen(Qt::NoPen);
    for (const auto &entry : individualNodes) {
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
        const qreal highlightOpacity = highlightedKindOpacity(node, dark ? 0.13 : 0.18);
        const bool kindHighlighted = node.aggregate
            ? (m_hoveredKind.isEmpty() || aggregateMatchesKinds(node, {m_hoveredKind}))
            : (m_hoveredKind.isEmpty() || originalKind == m_hoveredKind);
        const bool searchMatched = m_searchQuery.isEmpty() || nodeMatchesSearch(node);
        const bool hasSearchMatch = !m_searchQuery.isEmpty() && searchMatched;
        const bool focused = selectedRelated && hoveredRelated && kindHighlighted && searchMatched;
        QString kind = node.aggregate ? aggregateDisplayKind(node, m_visibleKinds) : originalKind;
        if (!m_themeTokens.contains(kind)) kind = QStringLiteral("unknown");
        QColor color = themeColor(kind, themeColor(QStringLiteral("neutral"), lineToken));
        if (node.aggregate) {
            const int count = qMax(0, aggregateCountForKinds(node, m_visibleKinds));
            qreal alpha = (dark ? 0.96 : 0.96) * visibleOpacity * highlightOpacity;
            if (!focused) alpha *= dark ? 0.16 : 0.22;
            if (selected || hovered || hasSearchMatch) alpha = visibleOpacity * highlightOpacity;
            const qreal cloudRadius = qBound<qreal>(26.0, 14.0 + qSqrt(static_cast<qreal>(count))
                                                    * (dark ? 2.75 : 2.65),
                                                    dark ? 148.0 : 124.0)
                                      * qBound<qreal>(0.8, projection.perspective, 1.12);

            // Cosmic energy tether + traveling neural pulse from galaxy core to cluster nebula
            if (quality > 0) {
                painter->save();
                if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
                const QPointF mid = (center + projection.point) * 0.5;
                const QPointF perp(-(projection.point.y() - center.y()) * 0.08, (projection.point.x() - center.x()) * 0.08);
                const QPointF ctrl = mid + perp;
                QLinearGradient tetherGrad(center, projection.point);
                tetherGrad.setColorAt(0.0, QColor(accentToken.red(), accentToken.green(), accentToken.blue(), qRound((dark ? 58 : 48) * alpha)));
                tetherGrad.setColorAt(0.55, QColor(color.red(), color.green(), color.blue(), qRound((dark ? 44 : 40) * alpha)));
                tetherGrad.setColorAt(1.0, QColor(color.red(), color.green(), color.blue(), qRound((dark ? 98 : 88) * alpha)));
                QPainterPath tether;
                tether.moveTo(center);
                tether.quadTo(ctrl, projection.point);
                painter->setBrush(Qt::NoBrush);
                painter->setPen(QPen(QBrush(tetherGrad), dark ? 1.05 : 1.0, Qt::SolidLine, Qt::RoundCap));
                painter->drawPath(tether);

                if (!m_reducedMotion) {
                    const qreal phase = static_cast<qreal>(stableStringHash(node.id) % 100) / 100.0;
                    const qreal t = std::fmod(m_time * 0.35 + phase, 1.0);
                    const qreal omt = 1.0 - t;
                    const QPointF pulsePos = (omt * omt) * center + (2.0 * omt * t) * ctrl + (t * t) * projection.point;
                    QRadialGradient pulseHalo(pulsePos, 6.5);
                    QColor pCol = dark ? color.lighter(135) : color;
                    pCol.setAlpha(qRound((dark ? 190 : 155) * alpha));
                    pulseHalo.setColorAt(0.0, dark ? QColor(255, 252, 240, qRound(235 * alpha)) : pCol);
                    pulseHalo.setColorAt(0.45, pCol);
                    pCol.setAlpha(0);
                    pulseHalo.setColorAt(1.0, pCol);
                    painter->setPen(Qt::NoPen);
                    painter->setBrush(pulseHalo);
                    painter->drawEllipse(pulsePos, 6.5, 6.5);
                }
                painter->restore();
            }

            QColor hazeColor = color;
            hazeColor.setAlpha(qRound((dark ? 48 : 28) * alpha));
            QRadialGradient haze(projection.point, cloudRadius * 1.9);
            haze.setColorAt(0.0, hazeColor);
            hazeColor.setAlpha(qRound((dark ? 20 : 12) * alpha));
            haze.setColorAt(0.46, hazeColor);
            hazeColor.setAlpha(0);
            haze.setColorAt(1.0, hazeColor);
            painter->save();
            if (dark) painter->setCompositionMode(QPainter::CompositionMode_Screen);
            painter->setPen(Qt::NoPen);
            painter->setBrush(haze);
            painter->drawEllipse(projection.point, cloudRadius * 1.9, cloudRadius * 1.9);

            const qreal wispBase = (stableStringHash(node.id) % 360) * (kPi / 180.0);
            for (int wisp = 0; wisp < 4; ++wisp) {
                const qreal angle = wispBase + wisp * (2.0 * kPi / 4.0);
                const qreal wispRadius = cloudRadius * 0.46;
                const QPointF wispCenter = projection.point
                    + QPointF(qCos(angle) * cloudRadius * 0.36, qSin(angle) * cloudRadius * 0.28);
                QColor wispColor = color;
                wispColor.setAlpha(qRound((dark ? 46 : 30) * alpha));
                QRadialGradient wispGlow(wispCenter, wispRadius);
                wispGlow.setColorAt(0.0, wispColor);
                wispColor.setAlpha(qRound((dark ? 18 : 12) * alpha));
                wispGlow.setColorAt(0.52, wispColor);
                wispColor.setAlpha(0);
                wispGlow.setColorAt(1.0, wispColor);
                painter->setBrush(wispGlow);
                painter->drawEllipse(wispCenter, wispRadius, wispRadius);
            }

            QColor cloudColor = color;
            cloudColor.setAlpha(qRound((dark ? 176 : 142) * alpha));
            QRadialGradient cloud(projection.point, cloudRadius);
            cloud.setColorAt(0.0, dark ? QColor(255, 252, 245, qRound(180 * alpha)) : cloudColor);
            cloud.setColorAt(0.16, cloudColor);
            cloudColor.setAlpha(qRound((dark ? 92 : 76) * alpha));
            cloud.setColorAt(0.38, cloudColor);
            cloudColor.setAlpha(qRound((dark ? 28 : 24) * alpha));
            cloud.setColorAt(0.72, cloudColor);
            cloudColor.setAlpha(0);
            cloud.setColorAt(1.0, cloudColor);
            painter->setPen(Qt::NoPen);
            painter->setBrush(cloud);
            painter->drawEllipse(projection.point, cloudRadius, cloudRadius);

            // Micro-star burst & gossamer constellation web inside each aggregate nebula
            if (quality > 0) {
                const int microCount = quality == 2 ? 18 : 12;
                const quint32 baseSeed = stableStringHash(node.id);
                QVector<QPointF> microPts;
                microPts.reserve(microCount);
                for (int m = 0; m < microCount; ++m) {
                    const qreal ang = unitValue(baseSeed + static_cast<quint32>(m * 37 + 11)) * 2.0 * kPi
                                    + (m_reducedMotion ? 0.0 : m_time * 0.06 * ((m % 2 == 0) ? 1.0 : -1.0));
                    const qreal dist = (0.20 + qPow(unitValue(baseSeed + static_cast<quint32>(m * 53 + 17)), 0.72) * 0.78) * cloudRadius;
                    microPts.append(projection.point + QPointF(qCos(ang) * dist, qSin(ang) * dist * 0.84));
                }
                QColor webCol = color.lighter(dark ? 135 : 110);
                webCol.setAlpha(qRound((dark ? 62 : 42) * alpha));
                painter->setPen(QPen(webCol, 0.7));
                const int linkCount = qMin(microPts.size() - 1, quality == 2 ? 7 : 4);
                for (int l = 0; l < linkCount; ++l) {
                    painter->drawLine(projection.point, microPts.at(l));
                    if (l + 1 < microPts.size()) painter->drawLine(microPts.at(l), microPts.at((l * 2 + 1) % microPts.size()));
                }
                painter->setPen(Qt::NoPen);
                for (int m = 0; m < microPts.size(); ++m) {
                    const qreal rStar = (m % 4 == 0) ? 2.1 : 1.25;
                    QColor starCol = (m % 3 == 0 && dark) ? QColor(255, 252, 245, qRound(225 * alpha))
                                                          : QColor(color.red(), color.green(), color.blue(), qRound((dark ? 210 : 185) * alpha));
                    painter->setBrush(starCol);
                    painter->drawEllipse(microPts.at(m), rStar, rStar);
                }
            }
            painter->restore();

            painter->save();
            painter->translate(projection.point);
            const qreal orbitAngle = (stableStringHash(kind) % 51) - 25.0;
            painter->rotate(orbitAngle);
            painter->setBrush(Qt::NoBrush);
            QColor orbitColor = color;
            orbitColor.setAlpha(qRound((dark ? 152 : 168) * alpha));
            painter->setPen(QPen(orbitColor, dark ? 0.95 : 0.85));
            painter->drawEllipse(QRectF(-cloudRadius * 0.88, -cloudRadius * 0.23,
                                        cloudRadius * 1.76, cloudRadius * 0.46));
            // Orbiting micro-satellite on primary ring
            const qreal satTheta = m_reducedMotion ? 0.9 : (m_time * 0.85 + (stableStringHash(node.id) % 628) / 100.0);
            const QPointF satPos(qCos(satTheta) * cloudRadius * 0.88, qSin(satTheta) * cloudRadius * 0.23);
            painter->setPen(Qt::NoPen);
            painter->setBrush(dark ? QColor(255, 250, 232, qRound(225 * alpha)) : color);
            painter->drawEllipse(satPos, 1.9, 1.9);

            // Second counter-tilted dashed quantum orbit ring
            painter->rotate(52.0);
            painter->setBrush(Qt::NoBrush);
            QColor secondaryOrbit = dark ? QColor(56, 189, 248) : QColor(14, 165, 233);
            secondaryOrbit.setAlpha(qRound((dark ? 102 : 112) * alpha));
            QPen secPen(secondaryOrbit, 0.72, Qt::DashLine);
            secPen.setDashPattern({3.0, 4.0});
            painter->setPen(secPen);
            painter->drawEllipse(QRectF(-cloudRadius * 0.68, -cloudRadius * 0.19,
                                        cloudRadius * 1.36, cloudRadius * 0.38));
            painter->restore();

            QColor coreColor = color;
            coreColor.setAlpha(qRound((dark ? 88 : 92) * alpha));
            QRadialGradient clusterCore(projection.point, dark ? 20.0 : 15.0);
            clusterCore.setColorAt(0.0, coreColor);
            coreColor.setAlpha(qRound((dark ? 24 : 30) * alpha));
            clusterCore.setColorAt(0.45, coreColor);
            coreColor.setAlpha(0);
            clusterCore.setColorAt(1.0, coreColor);
            painter->setPen(Qt::NoPen);
            painter->setBrush(clusterCore);
            painter->drawEllipse(projection.point, dark ? 20.0 : 15.0, dark ? 20.0 : 15.0);
            color.setAlpha(qRound(255.0 * alpha));
            painter->setBrush(dark ? color.lighter(128) : color);
            painter->drawEllipse(projection.point, dark ? 5.2 : 4.5, dark ? 5.2 : 4.5);
            painter->setBrush(Qt::NoBrush);
            QColor markerRing = color.lighter(dark ? 138 : 118);
            markerRing.setAlpha(qRound((dark ? 228 : 190) * alpha));
            painter->setPen(QPen(markerRing, dark ? 1.2 : 1.0));
            painter->drawEllipse(projection.point, dark ? 8.5 : 7.0, dark ? 8.5 : 7.0);

            if (!node.aggregateCountsByKind.isEmpty()) {
                static const std::array<const char *, 7> compositionOrder{
                    "task", "experience", "skill", "evidence", "knowledge", "workflow", "unknown"
                };
                int compositionTotal = 0;
                for (const char *rawKind : compositionOrder)
                    compositionTotal += node.aggregateCountsByKind.value(QString::fromLatin1(rawKind), 0);
                if (compositionTotal > 0) {
                    int angle = 90 * 16;
                    const QRectF compositionRing(-12.0, -12.0, 24.0, 24.0);
                    painter->save();
                    painter->translate(projection.point);
                    painter->setBrush(Qt::NoBrush);
                    for (const char *rawKind : compositionOrder) {
                        const QString compositionKind = QString::fromLatin1(rawKind);
                        const int value = node.aggregateCountsByKind.value(compositionKind, 0);
                        if (value <= 0) continue;
                        const int span = qMax(1, qRound(360.0 * 16.0 * value / compositionTotal));
                        QColor segmentColor = themeColor(compositionKind, color);
                        segmentColor.setAlpha(qRound((dark ? 232 : 205) * alpha));
                        painter->setPen(QPen(segmentColor, dark ? 1.6 : 1.35, Qt::SolidLine, Qt::FlatCap));
                        painter->drawArc(compositionRing, angle, -span);
                        angle -= span;
                    }
                    painter->restore();
                }
            }

            if (!visibleAggregateLabels.contains(node.id)) continue;
            const AggregateLabel chosen = chosenAggregateLabels.value(node.id);
            const QRectF bubble = chosen.bounds;

            // Fine holographic leader line connecting planet core to HUD callout card
            const QPointF clampedEdge(
                qBound(bubble.left(), projection.point.x(), bubble.right()),
                qBound(bubble.top(), projection.point.y(), bubble.bottom()));
            if (QLineF(projection.point, clampedEdge).length() > 6.0) {
                QColor leaderCol = color;
                leaderCol.setAlpha(qRound((dark ? 132 : 120) * alpha));
                QPen leaderPen(leaderCol, 0.85, Qt::DashLine);
                leaderPen.setDashPattern({2.5, 3.0});
                painter->setPen(leaderPen);
                painter->drawLine(projection.point, clampedEdge);
            }

            // Clean single-line glass pill for aggregate clusters (decluttered, safe-viewport clamped)
            const qreal pillRadius = bubble.height() * 0.5;
            if (selected || hovered) {
                QColor glowBorder = color;
                glowBorder.setAlpha(qRound((dark ? 74 : 46) * alpha));
                painter->setBrush(Qt::NoBrush);
                painter->setPen(QPen(glowBorder, 4.0));
                painter->drawRoundedRect(bubble, pillRadius, pillRadius);
            }
            QColor bubbleColor = themeColor(QStringLiteral("tooltipBackground"), QColor(QStringLiteral("#101729")));
            bubbleColor.setAlpha(qRound((dark ? 228 : 244) * alpha));
            QColor bubbleBorder = color;
            bubbleBorder.setAlpha(qRound((selected || hovered ? 245 : (dark ? 155 : 145)) * alpha));
            painter->setBrush(bubbleColor);
            painter->setPen(QPen(bubbleBorder, selected || hovered ? 1.45 : 1.0));
            painter->drawRoundedRect(bubble, pillRadius, pillRadius);

            // Colored cluster dot on left
            const QPointF dotCenter(bubble.left() + 12.0, bubble.center().y());
            QColor dotColor = dark ? color.lighter(118) : color;
            dotColor.setAlpha(qRound(250 * alpha));
            painter->setPen(Qt::NoPen);
            painter->setBrush(dotColor);
            painter->drawEllipse(dotCenter, 3.2, 3.2);

            // Single-line typography: Title + right-aligned count
            const qreal countDrawW = aggregateSubMetrics.horizontalAdvance(chosen.subtitle) + 2.0;
            const QRectF countRect(bubble.right() - countDrawW - 11.0, bubble.top(), countDrawW, bubble.height());
            const QRectF titleRect(bubble.left() + 21.0, bubble.top(),
                                   qMax<qreal>(16.0, countRect.left() - (bubble.left() + 21.0) - 7.0), bubble.height());
            painter->setFont(aggregateTitleFont);
            QColor titleColor = themeColor(QStringLiteral("textPrimary"), QColor(QStringLiteral("#F2F6FF")));
            titleColor.setAlpha(qRound(255.0 * alpha));
            painter->setPen(titleColor);
            painter->drawText(titleRect, Qt::AlignLeft | Qt::AlignVCenter,
                              aggregateTitleMetrics.elidedText(chosen.title, Qt::ElideRight, titleRect.width()));

            painter->setFont(aggregateSubFont);
            QColor subColor = selected || hovered ? dotColor : themeColor(QStringLiteral("textSecondary"), QColor(QStringLiteral("#95A4C0")));
            subColor.setAlpha(qRound(235.0 * alpha));
            painter->setPen(subColor);
            painter->drawText(countRect, Qt::AlignRight | Qt::AlignVCenter, chosen.subtitle);

            m_aggregateLabelHitRegions.append({node.id, bubble});
            continue;
        }
        qreal alpha = dark ? 0.72 + projection.depth * 0.23 : 0.80 + projection.depth * 0.20;
        if (!m_reducedMotion && m_autoRotate) {
            const qreal period = dark ? 4.3 : 6.0;
            const qreal amplitude = dark ? 0.07 : 0.03;
            alpha *= 1.0 + amplitude * qSin(m_time * (2.0 * kPi / period));
        }
        if (!focused) alpha *= dark ? 0.42 : 0.32;
        if (selected || hovered || hasSearchMatch) alpha = 1.0;
        alpha *= visibleOpacity * highlightedKindOpacity(originalKind, dark ? 0.16 : 0.22);
        color.setAlpha(qBound(1, qRound(alpha * 255.0), 255));
        const bool important = node.primary || node.radius >= 5.0;
        const qreal baseRadius = important ? (dark ? 4.0 : 4.1) : (dark ? 1.9 : 2.25);
        const qreal perspectiveScale = qBound<qreal>(0.78, 0.78 + projection.perspective * 0.22, 1.12);
        const qreal emphasis = selected ? (dark ? 1.65 : 1.45) : (hovered ? (dark ? 1.35 : 1.25) : 1.0);
        const qreal dotRadius = baseRadius * perspectiveScale * emphasis;
        painter->setPen(Qt::NoPen);

        if (dark && !selected && !hovered && (important || (focused && focusActive))) {
            QColor glowColor = color;
            glowColor.setAlpha(focused && focusActive ? 64 : 28);
            QRadialGradient defaultGlow(projection.point, 6.2);
            defaultGlow.setColorAt(0.0, glowColor);
            glowColor.setAlpha(0);
            defaultGlow.setColorAt(1.0, glowColor);
            painter->setBrush(defaultGlow);
            painter->drawEllipse(projection.point, 6.2, 6.2);
        }
        if (selected || hovered) {
            const qreal glowRadius = selected ? (dark ? 16.0 : 9.0) : (dark ? 12.0 : 7.0);
            QColor glowColor = selected ? themeColor(QStringLiteral("selectedRing"), accentToken) : color;
            glowColor.setAlpha(dark ? (selected ? 88 : 54) : (selected ? 22 : 14));
            QRadialGradient glow(projection.point, glowRadius);
            glow.setColorAt(0.0, glowColor);
            glowColor.setAlpha(0);
            glow.setColorAt(1.0, glowColor);
            painter->setBrush(glow);
            painter->drawEllipse(projection.point, glowRadius, glowRadius);
        }
        painter->setBrush(selected && dark ? accentToken : color);
        painter->drawEllipse(projection.point, dotRadius, dotRadius);
        if (selected || hovered || (searchMatched && !m_searchQuery.isEmpty())) {
            QColor ringColor = selected ? themeColor(QStringLiteral("selectedRing"), accentToken) : color;
            painter->setBrush(Qt::NoBrush);
            ringColor.setAlpha(selected ? 245 : 205);
            painter->setPen(QPen(ringColor, selected ? 1.55 : 1.1));
            const qreal ringOffset = selected ? (dark ? 5.2 : 4.2) : (dark ? 3.6 : 3.0);
            painter->drawEllipse(projection.point, dotRadius + ringOffset, dotRadius + ringOffset);
            if (selected && dark) {
                QColor outerRing = ringColor;
                outerRing.setAlpha(110);
                painter->setPen(QPen(outerRing, 0.95));
                painter->drawEllipse(projection.point, dotRadius + ringOffset + 3.4, dotRadius + ringOffset + 3.4);
            }
        }
        if (selected || hovered) {
            QString label = node.label.left(34);
            if (node.label.size() > 34) label += QStringLiteral("…");
            if (kind == QStringLiteral("unknown")) label = mipoTr(QStringLiteral("未知类型 · ")) + label;
            QFont labelFont = painter->font();
            labelFont.setPixelSize(12);
            labelFont.setBold(true);
            painter->setFont(labelFont);
            const QFontMetricsF fm(labelFont);
            const qreal textW = fm.horizontalAdvance(label);
            const qreal pillW = textW + 24.0;
            const qreal pillH = 28.0;
            const qreal rawX = projection.point.x() + dotRadius + 12.0;
            const qreal minX = safeBounds.left();
            const qreal maxX = qMax<qreal>(minX, safeBounds.right() - pillW);
            const qreal clampedX = (rawX + pillW > safeBounds.right())
                ? qBound<qreal>(minX, projection.point.x() - dotRadius - 12.0 - pillW, maxX)
                : qBound<qreal>(minX, rawX, maxX);
            const qreal clampedY = qBound<qreal>(safeBounds.top(), projection.point.y() - pillH * 0.5,
                                                 qMax<qreal>(safeBounds.top(), safeBounds.bottom() - pillH));
            const QRectF bubble(clampedX, clampedY, pillW, pillH);
            if (dark) {
                QColor pillGlow = selected ? themeColor(QStringLiteral("selectedRing"), accentToken) : color;
                pillGlow.setAlpha(selected ? 72 : 44);
                painter->setBrush(Qt::NoBrush);
                painter->setPen(QPen(pillGlow, 3.6));
                painter->drawRoundedRect(bubble, 9, 9);
            }
            QColor bubbleColor = themeColor(QStringLiteral("tooltipBackground"), QColor(QStringLiteral("#121826")));
            bubbleColor.setAlpha(dark ? 238 : 246);
            QColor bubbleBorder = selected ? themeColor(QStringLiteral("selectedRing"), accentToken) : color;
            bubbleBorder.setAlpha(dark ? (selected ? 235 : 185) : (selected ? 225 : 175));
            painter->setBrush(bubbleColor);
            painter->setPen(QPen(bubbleBorder, selected ? 1.25 : 1.0));
            painter->drawRoundedRect(bubble, 9, 9);
            QColor labelColor = themeColor(QStringLiteral("textPrimary"), QColor(QStringLiteral("#F3F6FC")));
            painter->setPen(labelColor);
            painter->drawText(bubble.adjusted(12.0, 0.0, -12.0, 0.0), Qt::AlignVCenter | Qt::AlignLeft, label);
        }
    }
}
