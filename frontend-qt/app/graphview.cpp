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

GraphView::GraphView(QQuickItem *parent) : QQuickPaintedItem(parent), m_animation(this) {
    setAcceptedMouseButtons(Qt::LeftButton);
    setAcceptHoverEvents(true);
    seedParticles();
    m_clock.start();
    m_lastFrameMs = m_clock.elapsed();
    m_animation.setInterval(16);
    connect(&m_animation, &QTimer::timeout, this, &GraphView::animate);
    connect(this, &QQuickItem::visibleChanged, this, [this]() {
        if (isVisible() && animationActive()) m_animation.start();
        else m_animation.stop();
    });
    if (isVisible() && animationActive()) m_animation.start();
    else m_animation.stop();
}

void GraphView::itemChange(ItemChange change, const ItemChangeData &value) {
    QQuickPaintedItem::itemChange(change, value);
    if (change == QQuickItem::ItemVisibleHasChanged || change == QQuickItem::ItemSceneChange) {
        if (isVisible() && animationActive()) {
            m_lastFrameMs = m_clock.elapsed();
            m_animation.start();
        } else {
            m_animation.stop();
        }
    }
}

void GraphView::setNodes(const QVariantList &nodes) {
    if (m_nodes == nodes) return;
    m_nodes = nodes;
    m_renderNodes.clear();
    m_renderNodeIndexes.clear();
    m_renderNodes.reserve(m_nodes.size());
    for (int index = 0; index < m_nodes.size(); ++index) {
        const QVariantMap values = m_nodes.at(index).toMap();
        const qreal x = values.value(QStringLiteral("x")).toDouble();
        const qreal y = values.value(QStringLiteral("y")).toDouble();
        qreal z = values.value(QStringLiteral("z")).toDouble();
        if (!values.contains(QStringLiteral("z"))) {
            z = qSqrt(qMax<qreal>(0.02, 0.98 - qMin<qreal>(0.94, x * x + y * y)));
        }
        QVector3D position(x, y, z);
        if (position.length() > 1.12) position = position.normalized() * 1.08;
        RenderNode node;
        node.id = values.value(QStringLiteral("id")).toString();
        node.kind = values.value(QStringLiteral("kind")).toString();
        node.label = values.value(QStringLiteral("label")).toString();
        node.searchText = values.value(QStringLiteral("searchText")).toString();
        node.position = position;
        node.radius = values.value(QStringLiteral("radius")).toDouble();
        node.primary = values.value(QStringLiteral("primary")).toBool();
        node.aggregate = values.value(QStringLiteral("aggregate")).toBool();
        node.aggregateCount = values.value(QStringLiteral("aggregateCount")).toInt();
        node.project = values.value(QStringLiteral("project")).toString();
        const QVariantMap aggregateCounts = values.value(QStringLiteral("aggregateCountsByKind")).toMap();
        for (auto count = aggregateCounts.cbegin(); count != aggregateCounts.cend(); ++count)
            node.aggregateCountsByKind.insert(count.key(), qMax(0, count.value().toInt()));
        m_renderNodeIndexes.insert(node.id, index);
        m_renderNodes.append(std::move(node));
    }
    rebuildRenderEdges();
    emit nodesChanged();
    if (isVisible() && animationActive() && !m_animation.isActive()) {
        m_lastFrameMs = m_clock.elapsed();
        m_animation.start();
    }
    update();
}

void GraphView::setEdges(const QVariantList &edges) {
    if (m_edges == edges) return;
    m_edges = edges;
    rebuildRenderEdges();
    emit edgesChanged();
    update();
}

void GraphView::setThemeTokens(const QVariantMap &tokens) {
    if (m_themeTokens == tokens) return;

    const bool firstTheme = m_themeTokens.isEmpty();
    QVariantMap current = m_themeTokens;
    if (m_themeProgress < 1.0) {
        current = m_themeFromTokens;
        for (auto it = m_themeTokens.cbegin(); it != m_themeTokens.cend(); ++it) {
            const QColor from(m_themeFromTokens.value(it.key()).toString());
            const QColor to(it.value().toString());
            if (!from.isValid() || !to.isValid()) continue;
            const qreal p = m_themeProgress;
            current.insert(it.key(), QColor::fromRgbF(from.redF() + (to.redF() - from.redF()) * p,
                                                       from.greenF() + (to.greenF() - from.greenF()) * p,
                                                       from.blueF() + (to.blueF() - from.blueF()) * p,
                                                       from.alphaF() + (to.alphaF() - from.alphaF()) * p).name(QColor::HexArgb));
        }
    }

    const bool wasReduced = m_reducedMotion;
    const bool wasRotating = m_autoRotate;
    m_themeFromTokens = current;
    m_themeTokens = tokens;
    m_reducedMotion = tokens.value(QStringLiteral("reducedMotion")).toBool();
    m_themeProgress = (m_reducedMotion || firstTheme) ? 1.0 : 0.0;
    if (m_reducedMotion) {
        m_autoRotate = false;
        m_focusProgress = 1.0;
        m_highlightProgress = 1.0;
        m_visibilityProgress = 1.0;
    }
    emit themeTokensChanged();
    if (wasRotating != m_autoRotate) emit autoRotateChanged();
    if (wasReduced != m_reducedMotion && m_reducedMotion) m_animation.stop();
    else if (isVisible() && animationActive()) m_animation.start();
    update();
}

void GraphView::setSelectedId(const QString &id) {
    if (m_selectedId == id) return;
    m_selectedId = id;
    emit selectedIdChanged();
    if (m_selectedId.isEmpty() && isVisible() && animationActive() && !m_animation.isActive()) {
        m_lastFrameMs = m_clock.elapsed();
        m_animation.start();
    }
    update();
}

void GraphView::setHoveredKind(const QString &kind) {
    if (m_hoveredKind == kind) return;
    m_hoveredKind = kind;
    emit hoveredKindChanged();
    update();
}

void GraphView::setHighlightKinds(const QStringList &kinds) {
    QStringList normalized = kinds;
    normalized.removeDuplicates();
    if (m_highlightKinds == normalized) return;
    m_highlightKindsFrom = m_highlightKinds;
    m_highlightKinds = normalized;
    m_highlightProgress = m_reducedMotion ? 1.0 : 0.0;
    emit highlightKindsChanged();
    if (isVisible() && animationActive()) m_animation.start();
    update();
}

void GraphView::setVisibleKinds(const QStringList &kinds) {
    QStringList normalized = kinds;
    normalized.removeDuplicates();
    if (m_visibleKinds == normalized) return;
    m_visibleKindsFrom = m_visibleKinds;
    m_visibleKinds = normalized;
    m_visibilityProgress = m_reducedMotion ? 1.0 : 0.0;
    emit visibleKindsChanged();
    if (isVisible() && animationActive()) m_animation.start();
    update();
}

void GraphView::setSearchQuery(const QString &query) {
    const QString normalized = query.trimmed();
    if (m_searchQuery == normalized) return;
    m_searchQuery = normalized;
    emit searchQueryChanged();
    update();
}

void GraphView::setAutoRotate(bool enabled) {
    m_userPausedAutoRotate = !enabled;
    enabled = enabled && !m_reducedMotion;
    if (m_autoRotate == enabled) return;
    m_autoRotate = enabled;
    emit autoRotateChanged();
    if (isVisible() && animationActive()) {
        m_lastFrameMs = m_clock.elapsed();
        m_animation.start();
    } else {
        m_animation.stop();
    }
    update();
}

void GraphView::setLocalMode(bool enabled) {
    if (m_localMode == enabled) return;
    m_localMode = enabled;
    emit localModeChanged();
    if (isVisible() && animationActive() && !m_animation.isActive()) {
        m_lastFrameMs = m_clock.elapsed();
        m_animation.start();
    }
    update();
}

void GraphView::setLocalDepth(int depth) {
    const int bounded = qBound(1, depth, 3);
    if (m_localDepth == bounded) return;
    m_localDepth = bounded;
    emit localDepthChanged();
    update();
}

void GraphView::setRelationFilter(const QString &filter) {
    const QString normalized = filter.isEmpty() ? QStringLiteral("all") : filter;
    if (m_relationFilter == normalized) return;
    m_relationFilter = normalized;
    emit relationFilterChanged();
    update();
}

void GraphView::setQualityMode(int mode) {
    const int bounded = qBound(0, mode, 3);
    if (m_qualityMode == bounded) return;
    m_qualityMode = bounded;
    m_slowFrameCount = 0;
    m_fastFrameCount = 0;
    emit qualityModeChanged();
    emit qualityLevelChanged();
    update();
}

void GraphView::setSafeTopInset(qreal inset) {
    const qreal clamped = qMax<qreal>(0.0, inset);
    if (qFuzzyCompare(m_safeTopInset + 1.0, clamped + 1.0)) return;
    m_safeTopInset = clamped;
    emit safeInsetsChanged();
    update();
}

void GraphView::setSafeBottomInset(qreal inset) {
    const qreal clamped = qMax<qreal>(0.0, inset);
    if (qFuzzyCompare(m_safeBottomInset + 1.0, clamped + 1.0)) return;
    m_safeBottomInset = clamped;
    emit safeInsetsChanged();
    update();
}

void GraphView::setSafeLeftInset(qreal inset) {
    const qreal clamped = qMax<qreal>(0.0, inset);
    if (qFuzzyCompare(m_safeLeftInset + 1.0, clamped + 1.0)) return;
    m_safeLeftInset = clamped;
    emit safeInsetsChanged();
    update();
}

void GraphView::setSafeRightInset(qreal inset) {
    const qreal clamped = qMax<qreal>(0.0, inset);
    if (qFuzzyCompare(m_safeRightInset + 1.0, clamped + 1.0)) return;
    m_safeRightInset = clamped;
    emit safeInsetsChanged();
    update();
}

void GraphView::setMinimalBackdrop(bool enabled) {
    if (m_minimalBackdrop == enabled) return;
    m_minimalBackdrop = enabled;
    emit minimalBackdropChanged();
    update();
}

void GraphView::setLabelDensity(const QString &density) {
    QString normalized = density.trimmed().toLower();
    if (normalized != QStringLiteral("hover") && normalized != QStringLiteral("all"))
        normalized = QStringLiteral("top5");
    if (m_labelDensity == normalized) return;
    m_labelDensity = normalized;
    emit labelDensityChanged();
    update();
}

QRectF GraphView::safeViewportRect() const {
    const qreal w = qMax<qreal>(1.0, width());
    const qreal h = qMax<qreal>(1.0, height());
    const qreal left = qBound<qreal>(0.0, m_safeLeftInset, qMax<qreal>(0.0, w - 40.0));
    const qreal right = qBound<qreal>(0.0, m_safeRightInset, qMax<qreal>(0.0, w - left - 40.0));
    const qreal top = qBound<qreal>(0.0, m_safeTopInset, qMax<qreal>(0.0, h - 40.0));
    const qreal bottom = qBound<qreal>(0.0, m_safeBottomInset, qMax<qreal>(0.0, h - top - 40.0));
    return QRectF(left, top, qMax<qreal>(1.0, w - left - right), qMax<qreal>(1.0, h - top - bottom));
}

QPointF GraphView::viewportCenter() const {
    if (m_safeLeftInset <= 0.0 && m_safeRightInset <= 0.0
        && m_safeTopInset <= 0.0 && m_safeBottomInset <= 0.0) {
        return QPointF(width() * 0.48, height() * 0.50);
    }
    return safeViewportRect().center();
}

qreal GraphView::viewportExtent() const {
    if (m_safeLeftInset <= 0.0 && m_safeRightInset <= 0.0
        && m_safeTopInset <= 0.0 && m_safeBottomInset <= 0.0) {
        return qMin(width(), height());
    }
    const QRectF safe = safeViewportRect();
    return qMin(safe.width(), safe.height());
}

QVector3D GraphView::rotatePoint(const QVector3D &point) const {
    if (!m_rotationCacheValid || m_cachedYaw != m_yaw || m_cachedPitch != m_pitch) {
        m_cachedYaw = m_yaw;
        m_cachedPitch = m_pitch;
        m_cachedYawCos = qCos(m_yaw);
        m_cachedYawSin = qSin(m_yaw);
        m_cachedPitchCos = qCos(m_pitch);
        m_cachedPitchSin = qSin(m_pitch);
        m_rotationCacheValid = true;
    }
    const qreal x = m_cachedYawCos * point.x() - m_cachedYawSin * point.z();
    const qreal z = m_cachedYawSin * point.x() + m_cachedYawCos * point.z();
    return QVector3D(x, m_cachedPitchCos * point.y() - m_cachedPitchSin * z,
                     m_cachedPitchSin * point.y() + m_cachedPitchCos * z);
}

GraphView::Projection GraphView::projectPoint(const QVector3D &point) const {
    if (width() <= 0.0 || height() <= 0.0) return {};
    const QVector3D rotated = rotatePoint(point);
    const qreal focalLength = 2.7;
    const qreal perspective = focalLength / qMax<qreal>(0.7, focalLength - rotated.z() * 0.82);
    const qreal scale = viewportExtent() * 0.39 * m_zoom;
    const QPointF center = viewportCenter();
    return {center + QPointF(rotated.x() * scale * perspective,
                             rotated.y() * scale * perspective),
            qBound<qreal>(0.0, (rotated.z() + 1.18) / 2.36, 1.0), rotated.z(), perspective, true};
}

QVector3D GraphView::bandPoint(qreal angle, qreal latitude, qreal tilt, qreal radius) const {
    const qreal y = qBound<qreal>(-0.96, latitude, 0.96) * radius;
    const qreal ring = qSqrt(qMax<qreal>(0.0, radius * radius - y * y));
    const QVector3D point(ring * qCos(angle), y, ring * qSin(angle));
    const qreal tiltCos = qCos(tilt);
    const qreal tiltSin = qSin(tilt);
    return QVector3D(point.x() * tiltCos - point.y() * tiltSin,
                     point.x() * tiltSin + point.y() * tiltCos, point.z());
}

QSet<QString> GraphView::relatedIds(const QString &originId, int depth) const {
    QSet<QString> result;
    if (originId.isEmpty()) return result;
    result.insert(originId);
    for (int hop = 0; hop < qMax(0, depth); ++hop) {
        QSet<QString> next;
        for (const RenderEdge &edge : m_renderEdges) {
            if (!edgeMatches(edge)) continue;
            if (edge.from < 0 || edge.to < 0) continue;
            const QString &from = m_renderNodes.at(edge.from).id;
            const QString &to = m_renderNodes.at(edge.to).id;
            if (result.contains(from)) next.insert(to);
            if (result.contains(to)) next.insert(from);
        }
        result.unite(next);
    }
    return result;
}

bool GraphView::edgeMatches(const RenderEdge &edge) const {
    return m_relationFilter == QStringLiteral("all")
        || edge.type.isEmpty()
        || edge.type == m_relationFilter;
}

QVariantMap GraphView::nodeAt(const QPointF &point) const {
    // Aggregate and individual callout labels are painted as part of the graph
    // canvas, so reuse the exact rectangles drawn in the last frame as hit targets.
    for (auto region = m_aggregateLabelHitRegions.crbegin();
         region != m_aggregateLabelHitRegions.crend(); ++region) {
        if (!region->bounds.adjusted(-4.0, -3.0, 4.0, 3.0).contains(point)) continue;
        const int index = m_renderNodeIndexes.value(region->id, -1);
        if (index < 0 || index >= m_renderNodes.size()) continue;
        const RenderNode &node = m_renderNodes.at(index);
        if (!aggregateMatchesKinds(node, m_visibleKinds)) continue;
        return m_nodes.at(index).toMap();
    }

    QVariantMap closest;
    qreal distance = 18.0;
    for (int index = 0; index < m_renderNodes.size(); ++index) {
        const RenderNode &node = m_renderNodes.at(index);
        if (!aggregateMatchesKinds(node, m_visibleKinds)) continue;
        const Projection projection = projectPoint(node.position);
        if (!projection.valid) continue;
        const qreal current = QLineF(point, projection.point).length();
        const qreal hitRadius = 10.0 + node.radius * 0.7;
        if (current <= qMax(distance, hitRadius)) {
            distance = current;
            closest = m_nodes.at(index).toMap();
        }
    }
    return closest;
}

bool GraphView::nodeMatchesSearch(const RenderNode &node) const {
    if (m_searchQuery.isEmpty()) return true;
    const QString haystack = node.searchText + QLatin1Char(' ') + node.label + QLatin1Char(' ') + node.kind;
    return haystack.contains(m_searchQuery, Qt::CaseInsensitive);
}

void GraphView::rebuildRenderEdges() {
    m_renderEdges.clear();
    m_renderEdges.reserve(m_edges.size());
    for (const QVariant &value : m_edges) {
        const QVariantMap edge = value.toMap();
        RenderEdge renderEdge;
        renderEdge.from = m_renderNodeIndexes.value(edge.value(QStringLiteral("from")).toString(), -1);
        renderEdge.to = m_renderNodeIndexes.value(edge.value(QStringLiteral("to")).toString(), -1);
        renderEdge.type = edge.value(QStringLiteral("type")).toString();
        m_renderEdges.append(std::move(renderEdge));
    }
}

QColor GraphView::themeColor(const QString &key, const QColor &fallback) const {
    const QColor target(m_themeTokens.value(key).toString());
    if (!target.isValid()) return fallback;
    if (m_reducedMotion || m_themeProgress >= 1.0 || m_themeFromTokens.isEmpty()) return target;
    const QColor from(m_themeFromTokens.value(key).toString());
    if (!from.isValid()) return target;
    const qreal p = qBound<qreal>(0.0, m_themeProgress, 1.0);
    return QColor::fromRgbF(from.redF() + (target.redF() - from.redF()) * p,
                            from.greenF() + (target.greenF() - from.greenF()) * p,
                            from.blueF() + (target.blueF() - from.blueF()) * p,
                            from.alphaF() + (target.alphaF() - from.alphaF()) * p);
}

bool GraphView::animationActive() const {
    return !m_reducedMotion && (m_autoRotate || m_focusProgress < 1.0 || m_themeProgress < 1.0
                                || m_highlightProgress < 1.0 || m_visibilityProgress < 1.0);
}

qreal GraphView::visibleKindOpacity(const QString &kind) const {
    const auto includes = [&kind](const QStringList &kinds) {
        return kinds.isEmpty() || kinds.contains(kind);
    };
    const qreal from = includes(m_visibleKindsFrom) ? 1.0 : 0.0;
    const qreal to = includes(m_visibleKinds) ? 1.0 : 0.0;
    const qreal p = qBound<qreal>(0.0, m_visibilityProgress, 1.0);
    const qreal eased = p * p * (3.0 - 2.0 * p);
    return from + (to - from) * eased;
}

bool GraphView::aggregateMatchesKinds(const RenderNode &node, const QStringList &kinds) const {
    if (kinds.isEmpty()) return true;
    if (!node.aggregate || node.aggregateCountsByKind.isEmpty()) return kinds.contains(node.kind);
    for (const QString &kind : kinds)
        if (node.aggregateCountsByKind.value(kind, 0) > 0) return true;
    return false;
}

int GraphView::aggregateCountForKinds(const RenderNode &node, const QStringList &kinds) const {
    if (kinds.isEmpty()) return node.aggregateCount;
    if (node.aggregateCountsByKind.isEmpty()) return kinds.contains(node.kind) ? node.aggregateCount : 0;
    int total = 0;
    for (const QString &kind : kinds) total += node.aggregateCountsByKind.value(kind, 0);
    return total;
}

QString GraphView::aggregateDisplayKind(const RenderNode &node, const QStringList &kinds) const {
    static const std::array<const char *, 7> order{
        "task", "experience", "skill", "evidence", "knowledge", "workflow", "unknown"
    };
    QString dominant = node.kind;
    int maximum = 0;
    for (const char *rawKind : order) {
        const QString kind = QString::fromLatin1(rawKind);
        if (!kinds.isEmpty() && !kinds.contains(kind)) continue;
        const int count = node.aggregateCountsByKind.value(kind, 0);
        if (count > maximum) {
            maximum = count;
            dominant = kind;
        }
    }
    return maximum > 0 ? dominant : node.kind;
}

qreal GraphView::visibleKindOpacity(const RenderNode &node) const {
    const qreal from = aggregateMatchesKinds(node, m_visibleKindsFrom) ? 1.0 : 0.0;
    const qreal to = aggregateMatchesKinds(node, m_visibleKinds) ? 1.0 : 0.0;
    const qreal p = qBound<qreal>(0.0, m_visibilityProgress, 1.0);
    const qreal eased = p * p * (3.0 - 2.0 * p);
    return from + (to - from) * eased;
}

qreal GraphView::highlightedKindOpacity(const QString &kind, qreal dimOpacity) const {
    const auto opacityFor = [kind, dimOpacity](const QStringList &kinds) {
        return kinds.isEmpty() || kinds.contains(kind) ? 1.0 : dimOpacity;
    };
    const qreal from = opacityFor(m_highlightKindsFrom);
    const qreal to = opacityFor(m_highlightKinds);
    const qreal p = qBound<qreal>(0.0, m_highlightProgress, 1.0);
    const qreal eased = p * p * (3.0 - 2.0 * p);
    return from + (to - from) * eased;
}

qreal GraphView::highlightedKindOpacity(const RenderNode &node, qreal dimOpacity) const {
    const qreal from = aggregateMatchesKinds(node, m_highlightKindsFrom) ? 1.0 : dimOpacity;
    const qreal to = aggregateMatchesKinds(node, m_highlightKinds) ? 1.0 : dimOpacity;
    const qreal p = qBound<qreal>(0.0, m_highlightProgress, 1.0);
    const qreal eased = p * p * (3.0 - 2.0 * p);
    return from + (to - from) * eased;
}

void GraphView::recordPaintDuration(qreal elapsedMs) {
    if (m_qualityMode != 0 || !qIsFinite(elapsedMs) || elapsedMs <= 0.0) return;
    m_frameTimeEwmaMs = m_frameTimeEwmaMs <= 0.0
        ? elapsedMs : m_frameTimeEwmaMs * 0.88 + elapsedMs * 0.12;
    if (elapsedMs >= 17.0 || m_frameTimeEwmaMs >= 16.8) {
        ++m_slowFrameCount;
        m_fastFrameCount = 0;
    } else if (elapsedMs <= 11.0 && m_frameTimeEwmaMs <= 12.0) {
        ++m_fastFrameCount;
        m_slowFrameCount = 0;
    } else {
        m_slowFrameCount = 0;
        m_fastFrameCount = 0;
    }

    int nextLevel = m_autoQualityLevel;
    if (m_slowFrameCount >= 3 && nextLevel > 0) {
        --nextLevel;
    } else if (m_fastFrameCount >= 150 && nextLevel < 2) {
        ++nextLevel;
    }
    if (nextLevel == m_autoQualityLevel) return;
    m_autoQualityLevel = nextLevel;
    m_slowFrameCount = 0;
    m_fastFrameCount = 0;
    emit qualityLevelChanged();
    update();
}

void GraphView::seedParticles() {
    m_particles.clear();
    m_streams.clear();
    m_particles.reserve(1850);

    for (int index = 0; index < 1300; ++index) {
        const qreal fraction = (index + 0.5) / 1300.0;
        const qreal y = 1.0 - 2.0 * fraction;
        const qreal ring = qSqrt(qMax<qreal>(0.0, 1.0 - y * y));
        const qreal angle = index * kGoldenAngle;
        const qreal radius = 0.88 + unitValue(static_cast<quint32>(index * 17 + 3)) * 0.18;
        Particle particle;
        particle.position = QVector3D(radius * ring * qCos(angle), radius * y,
                                      radius * ring * qSin(angle));
        particle.size = 0.40 + unitValue(static_cast<quint32>(index * 23 + 7)) * 0.88;
        particle.alpha = 94.0 + unitValue(static_cast<quint32>(index * 31 + 11)) * 156.0;
        particle.phase = unitValue(static_cast<quint32>(index * 41 + 17)) * 2.0 * kPi;
        particle.accent = index % 97 == 0;
        m_particles.append(particle);
    }

    for (int index = 0; index < 550; ++index) {
        const qreal fraction = unitValue(static_cast<quint32>(index * 47 + 29));
        const qreal y = 1.0 - 2.0 * fraction;
        const qreal ring = qSqrt(qMax<qreal>(0.0, 1.0 - y * y));
        const qreal angle = index * kGoldenAngle * 1.07;
        const qreal radius = 0.16 + qPow(unitValue(static_cast<quint32>(index * 53 + 37)), 0.48) * 0.72;
        Particle particle;
        particle.position = QVector3D(radius * ring * qCos(angle), radius * y,
                                      radius * ring * qSin(angle));
        particle.size = 0.34 + unitValue(static_cast<quint32>(index * 59 + 43)) * 0.78;
        particle.alpha = 22.0 + unitValue(static_cast<quint32>(index * 61 + 47)) * 86.0;
        particle.phase = unitValue(static_cast<quint32>(index * 67 + 53)) * 2.0 * kPi;
        particle.accent = index % 211 == 0;
        m_particles.append(particle);
    }

    for (int index = 0; index < 30; ++index) {
        Stream stream;
        stream.phase = unitValue(static_cast<quint32>(index * 71 + 61)) * 2.0 * kPi;
        stream.speed = 0.10 + unitValue(static_cast<quint32>(index * 73 + 67)) * 0.16;
        stream.latitude = -0.74 + unitValue(static_cast<quint32>(index * 79 + 71)) * 1.48;
        stream.tilt = -0.9 + unitValue(static_cast<quint32>(index * 83 + 73)) * 1.8;
        stream.radius = 0.96 + unitValue(static_cast<quint32>(index * 89 + 79)) * 0.10;
        m_streams.append(stream);
    }
}

void GraphView::centerView() {
    m_zoom = 1.0;
    m_yaw = 0.0;
    m_pitch = -0.10;
    m_focusStartYaw = m_yaw;
    m_focusStartPitch = m_pitch;
    m_targetYaw = m_yaw;
    m_targetPitch = m_pitch;
    m_focusProgress = 1.0;
    m_localMode = false;
    if (!m_userPausedAutoRotate && !m_reducedMotion) setAutoRotate(true);
    if (isVisible() && animationActive() && !m_animation.isActive()) {
        m_lastFrameMs = m_clock.elapsed();
        m_animation.start();
    }
    emit localModeChanged();
    updateView();
}

void GraphView::zoomIn() {
    m_zoom = qMin<qreal>(2.25, m_zoom * 1.15);
    updateView();
}

void GraphView::zoomOut() {
    m_zoom = qMax<qreal>(0.55, m_zoom / 1.15);
    updateView();
}

void GraphView::toggleAutoRotate() {
    const bool next = !m_autoRotate;
    m_userPausedAutoRotate = !next;
    setAutoRotate(next);
}

void GraphView::toggleLocalMode() {
    if (m_selectedId.isEmpty()) return;
    setLocalMode(!m_localMode);
}

void GraphView::focusNode(const QVariantMap &node) {
    const qreal x = node.value(QStringLiteral("x")).toDouble();
    const qreal y = node.value(QStringLiteral("y")).toDouble();
    const qreal z = node.value(QStringLiteral("z")).toDouble();
    const QVector3D point(x, y, node.contains(QStringLiteral("z")) ? z : qSqrt(qMax<qreal>(0.02, 0.98 - x * x - y * y)));
    m_focusStartYaw = m_yaw;
    m_focusStartPitch = m_pitch;
    m_targetYaw = qAtan2(point.x(), point.z());
    const qreal rotatedZ = qSqrt(point.x() * point.x() + point.z() * point.z());
    m_targetPitch = qBound<qreal>(-1.0, qAtan2(point.y(), qMax<qreal>(0.05, rotatedZ)), 1.0);
    m_focusProgress = m_reducedMotion ? 1.0 : 0.0;
    if (m_reducedMotion) {
        m_yaw = m_targetYaw;
        m_pitch = m_targetPitch;
    } else if (isVisible()) {
        m_animation.start();
    }
    updateView();
}

void GraphView::focusNodeById(const QString &id) {
    const auto found = m_renderNodeIndexes.constFind(id);
    if (found == m_renderNodeIndexes.cend()) return;
    if (!aggregateMatchesKinds(m_renderNodes.at(found.value()), m_visibleKinds)) return;
    focusNode(m_nodes.at(found.value()).toMap());
}

void GraphView::hoverMoveEvent(QHoverEvent *event) {
    m_hoverPoint = event->position();
    const QVariantMap hovered = nodeAt(m_hoverPoint);
    const QString id = hovered.value(QStringLiteral("id")).toString();
    if (m_hoveredId == id) return;
    m_hoveredId = id;
    emit nodeHovered(m_hoveredId, m_hoverPoint.x(), m_hoverPoint.y());
    update();
}

void GraphView::hoverLeaveEvent(QHoverEvent *event) {
    QQuickPaintedItem::hoverLeaveEvent(event);
    if (m_hoveredId.isEmpty()) return;
    m_hoveredId.clear();
    emit nodeHovered(QString(), 0.0, 0.0);
    update();
}

void GraphView::mousePressEvent(QMouseEvent *event) {
    const QVariantMap selected = nodeAt(event->position());
    if (!selected.isEmpty()) {
        setSelectedId(selected.value(QStringLiteral("id")).toString());
        focusNode(selected);
        emit nodeSelected(m_selectedId);
        event->accept();
        return;
    }
    setSelectedId(QString());
    emit nodeSelected(QString());
    m_dragging = true;
    m_dragStart = event->position();
    m_dragYawStart = m_yaw;
    m_dragPitchStart = m_pitch;
    m_focusProgress = 1.0;
    event->accept();
}

void GraphView::mouseMoveEvent(QMouseEvent *event) {
    if (!m_dragging) return;
    const QPointF delta = event->position() - m_dragStart;
    m_yaw = m_dragYawStart + delta.x() * 0.0075;
    m_pitch = qBound<qreal>(-1.18, m_dragPitchStart - delta.y() * 0.0065, 1.18);
    updateView();
}

void GraphView::mouseReleaseEvent(QMouseEvent *event) {
    m_dragging = false;
    event->accept();
}

void GraphView::mouseDoubleClickEvent(QMouseEvent *event) {
    const QVariantMap selected = nodeAt(event->position());
    if (selected.isEmpty()) {
        centerView();
        event->accept();
        return;
    }
    setSelectedId(selected.value(QStringLiteral("id")).toString());
    emit nodeSelected(m_selectedId);
    focusNode(selected);
    event->accept();
}

void GraphView::wheelEvent(QWheelEvent *event) {
    if (event->angleDelta().y() > 0) zoomIn();
    if (event->angleDelta().y() < 0) zoomOut();
    event->accept();
}

void GraphView::updateView() {
    emit viewChanged();
    update();
}

void GraphView::animate() {
    const qint64 now = m_clock.elapsed();
    const qreal delta = qBound<qreal>(0.001, (now - m_lastFrameMs) / 1000.0, 0.05);
    m_lastFrameMs = now;
    if (m_reducedMotion) {
        m_animation.stop();
        return;
    }
    m_time += delta;
    if (m_themeProgress < 1.0) m_themeProgress = qMin<qreal>(1.0, m_themeProgress + delta / 0.42);
    if (m_highlightProgress < 1.0) m_highlightProgress = qMin<qreal>(1.0, m_highlightProgress + delta / 0.28);
    if (m_visibilityProgress < 1.0) m_visibilityProgress = qMin<qreal>(1.0, m_visibilityProgress + delta / 0.28);
    if (m_focusProgress < 1.0) {
        const qreal focusDuration = qMax<qreal>(1.0, m_themeTokens.value(QStringLiteral("focusDurationMs"), 850).toReal()) / 1000.0;
        m_focusProgress = qMin<qreal>(1.0, m_focusProgress + delta / focusDuration);
        const qreal eased = m_focusProgress * m_focusProgress * (3.0 - 2.0 * m_focusProgress);
        m_yaw = m_focusStartYaw + shortestAngle(m_focusStartYaw, m_targetYaw) * eased;
        m_pitch = m_focusStartPitch + (m_targetPitch - m_focusStartPitch) * eased;
    } else if (m_autoRotate && !m_dragging && m_selectedId.isEmpty()) {
        m_yaw += delta * m_themeTokens.value(QStringLiteral("rotationSpeed"), 0.08).toReal();
    }
    update();
    if (!animationActive()) m_animation.stop();
}
