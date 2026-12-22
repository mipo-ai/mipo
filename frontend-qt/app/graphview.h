#pragma once

#include <QColor>
#include <QHash>
#include <QElapsedTimer>
#include <QImage>
#include <QPointF>
#include <QRectF>
#include <QQuickPaintedItem>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVector>
#include <QVector3D>

class QHoverEvent;
class QEvent;
class QMouseEvent;
class QWheelEvent;

class GraphView : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QVariantList nodes READ nodes WRITE setNodes NOTIFY nodesChanged)
    Q_PROPERTY(QVariantList edges READ edges WRITE setEdges NOTIFY edgesChanged)
    Q_PROPERTY(QVariantMap themeTokens READ themeTokens WRITE setThemeTokens NOTIFY themeTokensChanged)
    Q_PROPERTY(QString selectedId READ selectedId WRITE setSelectedId NOTIFY selectedIdChanged)
    Q_PROPERTY(QString hoveredKind READ hoveredKind WRITE setHoveredKind NOTIFY hoveredKindChanged)
    Q_PROPERTY(QStringList highlightKinds READ highlightKinds WRITE setHighlightKinds NOTIFY highlightKindsChanged)
    Q_PROPERTY(QStringList visibleKinds READ visibleKinds WRITE setVisibleKinds NOTIFY visibleKindsChanged)
    Q_PROPERTY(QString searchQuery READ searchQuery WRITE setSearchQuery NOTIFY searchQueryChanged)
    Q_PROPERTY(qreal zoom READ zoom NOTIFY viewChanged)
    Q_PROPERTY(bool autoRotate READ autoRotate WRITE setAutoRotate NOTIFY autoRotateChanged)
    Q_PROPERTY(bool localMode READ localMode WRITE setLocalMode NOTIFY localModeChanged)
    Q_PROPERTY(int localDepth READ localDepth WRITE setLocalDepth NOTIFY localDepthChanged)
    Q_PROPERTY(QString relationFilter READ relationFilter WRITE setRelationFilter NOTIFY relationFilterChanged)
    Q_PROPERTY(int qualityMode READ qualityMode WRITE setQualityMode NOTIFY qualityModeChanged)
    Q_PROPERTY(int qualityLevel READ qualityLevel NOTIFY qualityLevelChanged)
    Q_PROPERTY(qreal safeTopInset READ safeTopInset WRITE setSafeTopInset NOTIFY safeInsetsChanged)
    Q_PROPERTY(qreal safeBottomInset READ safeBottomInset WRITE setSafeBottomInset NOTIFY safeInsetsChanged)
    Q_PROPERTY(qreal safeLeftInset READ safeLeftInset WRITE setSafeLeftInset NOTIFY safeInsetsChanged)
    Q_PROPERTY(qreal safeRightInset READ safeRightInset WRITE setSafeRightInset NOTIFY safeInsetsChanged)
    Q_PROPERTY(bool minimalBackdrop READ minimalBackdrop WRITE setMinimalBackdrop NOTIFY minimalBackdropChanged)
    Q_PROPERTY(QString labelDensity READ labelDensity WRITE setLabelDensity NOTIFY labelDensityChanged)

public:
    explicit GraphView(QQuickItem *parent = nullptr);

    QVariantList nodes() const { return m_nodes; }
    QVariantList edges() const { return m_edges; }
    QVariantMap themeTokens() const { return m_themeTokens; }
    QString selectedId() const { return m_selectedId; }
    QString hoveredKind() const { return m_hoveredKind; }
    QStringList highlightKinds() const { return m_highlightKinds; }
    QStringList visibleKinds() const { return m_visibleKinds; }
    QString searchQuery() const { return m_searchQuery; }
    qreal zoom() const { return m_zoom; }
    bool autoRotate() const { return m_autoRotate; }
    bool localMode() const { return m_localMode; }
    int localDepth() const { return m_localDepth; }
    QString relationFilter() const { return m_relationFilter; }
    int qualityMode() const { return m_qualityMode; }
    int qualityLevel() const { return m_qualityMode == 0 ? m_autoQualityLevel : 3 - m_qualityMode; }
    qreal safeTopInset() const { return m_safeTopInset; }
    qreal safeBottomInset() const { return m_safeBottomInset; }
    qreal safeLeftInset() const { return m_safeLeftInset; }
    qreal safeRightInset() const { return m_safeRightInset; }
    bool minimalBackdrop() const { return m_minimalBackdrop; }
    QString labelDensity() const { return m_labelDensity; }

    void setNodes(const QVariantList &nodes);
    void setEdges(const QVariantList &edges);
    void setThemeTokens(const QVariantMap &tokens);
    void setSelectedId(const QString &id);
    void setHoveredKind(const QString &kind);
    void setHighlightKinds(const QStringList &kinds);
    void setVisibleKinds(const QStringList &kinds);
    void setSearchQuery(const QString &query);
    Q_INVOKABLE void setAutoRotate(bool enabled);
    Q_INVOKABLE void setLocalMode(bool enabled);
    void setLocalDepth(int depth);
    void setRelationFilter(const QString &filter);
    void setQualityMode(int mode);
    void setSafeTopInset(qreal inset);
    void setSafeBottomInset(qreal inset);
    void setSafeLeftInset(qreal inset);
    void setSafeRightInset(qreal inset);
    void setMinimalBackdrop(bool enabled);
    void setLabelDensity(const QString &density);
    void paint(QPainter *painter) override;

    friend class GraphViewTest;

    Q_INVOKABLE void centerView();
    Q_INVOKABLE void zoomIn();
    Q_INVOKABLE void zoomOut();
    Q_INVOKABLE void toggleAutoRotate();
    Q_INVOKABLE void toggleLocalMode();
    Q_INVOKABLE void focusNodeById(const QString &id);
    Q_INVOKABLE void retranslate() { update(); }

signals:
    void nodesChanged();
    void edgesChanged();
    void themeTokensChanged();
    void selectedIdChanged();
    void hoveredKindChanged();
    void highlightKindsChanged();
    void visibleKindsChanged();
    void searchQueryChanged();
    void autoRotateChanged();
    void localModeChanged();
    void localDepthChanged();
    void relationFilterChanged();
    void qualityModeChanged();
    void qualityLevelChanged();
    void safeInsetsChanged();
    void minimalBackdropChanged();
    void labelDensityChanged();
    void viewChanged();
    void nodeSelected(const QString &id);
    void nodeHovered(const QString &id, qreal x, qreal y);

protected:
    void itemChange(ItemChange change, const ItemChangeData &value) override;
    void hoverMoveEvent(QHoverEvent *event) override;
    void hoverLeaveEvent(QHoverEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;

private:
    struct Particle {
        QVector3D position;
        qreal size = 1.0;
        qreal alpha = 60.0;
        qreal phase = 0.0;
        bool accent = false;
    };

    struct Stream {
        qreal phase = 0.0;
        qreal speed = 0.2;
        qreal latitude = 0.0;
        qreal tilt = 0.0;
        qreal radius = 1.0;
    };

    struct Projection {
        QPointF point;
        qreal depth = 0.0;
        qreal z = 0.0;
        qreal perspective = 1.0;
        bool valid = false;
    };

    struct RenderNode {
        QString id;
        QString kind;
        QString label;
        QString searchText;
        QVector3D position;
        qreal radius = 0.0;
        bool primary = false;
        bool aggregate = false;
        int aggregateCount = 0;
        QString project;
        QHash<QString, int> aggregateCountsByKind;
    };

    struct RenderEdge {
        int from = -1;
        int to = -1;
        QString type;
    };

    struct LabelHitRegion {
        QString id;
        QRectF bounds;
    };

    Projection projectPoint(const QVector3D &point) const;
    QRectF safeViewportRect() const;
    QPointF viewportCenter() const;
    qreal viewportExtent() const;
    QVector3D rotatePoint(const QVector3D &point) const;
    QVector3D bandPoint(qreal angle, qreal latitude, qreal tilt, qreal radius) const;
    QVariantMap nodeAt(const QPointF &point) const;
    QSet<QString> relatedIds(const QString &originId, int depth = 1) const;
    bool edgeMatches(const RenderEdge &edge) const;
    bool nodeMatchesSearch(const RenderNode &node) const;
    qreal visibleKindOpacity(const QString &kind) const;
    qreal visibleKindOpacity(const RenderNode &node) const;
    qreal highlightedKindOpacity(const QString &kind, qreal dimOpacity) const;
    qreal highlightedKindOpacity(const RenderNode &node, qreal dimOpacity) const;
    bool aggregateMatchesKinds(const RenderNode &node, const QStringList &kinds) const;
    int aggregateCountForKinds(const RenderNode &node, const QStringList &kinds) const;
    QString aggregateDisplayKind(const RenderNode &node, const QStringList &kinds) const;
    void recordPaintDuration(qreal elapsedMs);
    void rebuildRenderEdges();
    QColor themeColor(const QString &key, const QColor &fallback) const;
    bool animationActive() const;
    void seedParticles();
    void focusNode(const QVariantMap &node);
    struct GraphPaintContext {
        bool dark = true;
        int quality = 1;
        qreal decorationOpacity = 0.78;
        QColor backgroundColor;
        QColor backgroundCenter;
        QColor lineToken;
        QColor particleToken;
        QColor accentToken;
        QPointF center;
        qreal sphereRadius = 1.0;
        QVector<QPair<Projection, int>> individualNodes;
        QSet<QString> selectedFocus;
        QSet<QString> hoveredFocus;
        bool focusActive = false;
    };

    void paintBackdropAndCore(QPainter *painter, const GraphPaintContext &ctx);
    void paintEdgesAndPointClouds(QPainter *painter, GraphPaintContext &ctx);
    void paintIndividualNodesAndLabels(QPainter *painter, const GraphPaintContext &ctx);
    void updateView();
    void animate();

    QVariantList m_nodes;
    QVariantList m_edges;
    QVector<RenderNode> m_renderNodes;
    QVector<RenderEdge> m_renderEdges;
    QVector<LabelHitRegion> m_aggregateLabelHitRegions;
    QHash<QString, int> m_renderNodeIndexes;
    QVariantMap m_themeTokens;
    QVariantMap m_themeFromTokens;
    QString m_selectedId;
    QString m_hoveredId;
    QString m_hoveredKind;
    QStringList m_highlightKinds;
    QStringList m_highlightKindsFrom;
    QStringList m_visibleKinds;
    QStringList m_visibleKindsFrom;
    QString m_searchQuery;
    qreal m_zoom = 1.0;
    qreal m_yaw = 0.0;
    qreal m_pitch = -0.10;
    qreal m_targetYaw = 0.0;
    qreal m_targetPitch = -0.10;
    qreal m_focusStartYaw = 0.0;
    qreal m_focusStartPitch = -0.10;
    mutable qreal m_cachedYaw = 0.0;
    mutable qreal m_cachedPitch = 0.0;
    mutable qreal m_cachedYawCos = 1.0;
    mutable qreal m_cachedYawSin = 0.0;
    mutable qreal m_cachedPitchCos = 1.0;
    mutable qreal m_cachedPitchSin = 0.0;
    mutable bool m_rotationCacheValid = false;
    qreal m_focusProgress = 1.0;
    qreal m_themeProgress = 1.0;
    qreal m_highlightProgress = 1.0;
    qreal m_visibilityProgress = 1.0;
    qreal m_frameTimeEwmaMs = 0.0;
    qreal m_time = 0.0;
    bool m_dragging = false;
    bool m_autoRotate = true;
    bool m_userPausedAutoRotate = false;
    bool m_reducedMotion = false;
    bool m_localMode = false;
    int m_qualityMode = 0;
    int m_autoQualityLevel = 1;
    int m_slowFrameCount = 0;
    int m_fastFrameCount = 0;
    int m_localDepth = 1;
    QString m_relationFilter = QStringLiteral("all");
    QPointF m_dragStart;
    qreal m_dragYawStart = 0.0;
    qreal m_dragPitchStart = 0.0;
    QPointF m_hoverPoint;
    QTimer m_animation;
    QElapsedTimer m_clock;
    qint64 m_lastFrameMs = 0;
    QVector<Particle> m_particles;
    QVector<Stream> m_streams;
    QImage m_backgroundCache;
    QColor m_backgroundCacheCenter;
    QColor m_backgroundCacheOuter;
    QPointF m_backgroundCacheCenterPos;
    qreal m_backgroundCacheExtent = 0.0;
    bool m_backgroundCacheMinimal = true;
    qreal m_safeTopInset = 0.0;
    qreal m_safeBottomInset = 0.0;
    qreal m_safeLeftInset = 0.0;
    qreal m_safeRightInset = 0.0;
    bool m_minimalBackdrop = true;
    QString m_labelDensity = QStringLiteral("top5");
};
