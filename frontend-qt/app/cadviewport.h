#pragma once

#include <QColor>
#include <QImage>
#include <QPointF>
#include <QQuickPaintedItem>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

#include <cmath>
#include <cstdint>
#include <vector>

class QHoverEvent;
class QMouseEvent;
class QWheelEvent;

namespace MipoCad {

struct Vec3 {
    double x = 0.0;
    double y = 0.0;
    double z = 0.0;

    Vec3 operator+(const Vec3 &o) const { return {x + o.x, y + o.y, z + o.z}; }
    Vec3 operator-(const Vec3 &o) const { return {x - o.x, y - o.y, z - o.z}; }
    Vec3 operator*(double s) const { return {x * s, y * s, z * s}; }
    Vec3 operator/(double s) const { return s != 0.0 ? Vec3{x / s, y / s, z / s} : Vec3{}; }
    Vec3 operator-() const { return {-x, -y, -z}; }

    double dot(const Vec3 &o) const { return x * o.x + y * o.y + z * o.z; }
    Vec3 cross(const Vec3 &o) const
    {
        return {y * o.z - z * o.y, z * o.x - x * o.z, x * o.y - y * o.x};
    }
    double lengthSquared() const { return x * x + y * y + z * z; }
    double length() const { return std::sqrt(lengthSquared()); }
    Vec3 normalized() const
    {
        const double len = length();
        return len > 1e-12 ? (*this / len) : Vec3{};
    }
};

struct Triangle {
    Vec3 a;
    Vec3 b;
    Vec3 c;
    Vec3 normal;
};

struct EdgeSegment {
    Vec3 a;
    Vec3 b;
    bool isCrease = true;
};

struct Body {
    QString id;
    QString name;
    QString featureId;
    QString materialId;
    QColor color;
    bool visible = true;
    std::vector<Triangle> tris;
    std::vector<EdgeSegment> edges;
    double volumeMm3 = 0.0;
    double areaMm2 = 0.0;
    double massGrams = 0.0;
    Vec3 bbMin;
    Vec3 bbMax;
};

struct SketchLoop {
    QString entityId;
    QString role; // "outer" | "inner"
    std::vector<QPointF> pts;
};

struct SketchVisual {
    QString id;
    QString name;
    QString plane; // "XY" | "XZ" | "YZ"
    double planeOffset = 0.0;
    std::vector<SketchLoop> loops;
    QVariantList entities;
};

struct PlaneFrame {
    Vec3 origin;
    Vec3 axisU;
    Vec3 axisV;
    Vec3 normal;
};

struct EvalResult {
    std::vector<Body> bodies;
    std::vector<SketchVisual> sketches;
    QStringList warnings;
    double rebuildMs = 0.0;
    QVariantMap totalMetrics;
};

inline PlaneFrame planeFrameFor(const QString &planeName, double offset)
{
    const QString p = planeName.trimmed().toUpper();
    if (p == QStringLiteral("XZ")) {
        return {Vec3{0.0, offset, 0.0}, Vec3{1.0, 0.0, 0.0}, Vec3{0.0, 0.0, 1.0}, Vec3{0.0, 1.0, 0.0}};
    }
    if (p == QStringLiteral("YZ")) {
        return {Vec3{offset, 0.0, 0.0}, Vec3{0.0, 1.0, 0.0}, Vec3{0.0, 0.0, 1.0}, Vec3{1.0, 0.0, 0.0}};
    }
    return {Vec3{0.0, 0.0, offset}, Vec3{1.0, 0.0, 0.0}, Vec3{0.0, 1.0, 0.0}, Vec3{0.0, 0.0, 1.0}};
}

inline Vec3 mapSketchPoint(const PlaneFrame &frame, const QPointF &pt2d, double normalShift = 0.0)
{
    return frame.origin + frame.axisU * pt2d.x() + frame.axisV * pt2d.y() + frame.normal * normalShift;
}

} // namespace MipoCad

class CadViewport : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QVariantMap document READ document WRITE setDocument NOTIFY documentChanged)
    Q_PROPERTY(bool dark READ dark WRITE setDark NOTIFY darkChanged)
    Q_PROPERTY(QString renderMode READ renderMode WRITE setRenderMode NOTIFY renderModeChanged)
    Q_PROPERTY(bool orthographic READ orthographic WRITE setOrthographic NOTIFY orthographicChanged)
    Q_PROPERTY(bool showGrid READ showGrid WRITE setShowGrid NOTIFY showGridChanged)
    Q_PROPERTY(bool showSketches READ showSketches WRITE setShowSketches NOTIFY showSketchesChanged)
    Q_PROPERTY(bool showOriginAxes READ showOriginAxes WRITE setShowOriginAxes NOTIFY showOriginAxesChanged)
    Q_PROPERTY(QString selectedBodyId READ selectedBodyId WRITE setSelectedBodyId NOTIFY selectedBodyIdChanged)
    Q_PROPERTY(QString selectedFeatureId READ selectedFeatureId WRITE setSelectedFeatureId NOTIFY selectedFeatureIdChanged)
    Q_PROPERTY(bool sketchMode READ sketchMode WRITE setSketchMode NOTIFY sketchModeChanged)
    Q_PROPERTY(QString activeSketchId READ activeSketchId WRITE setActiveSketchId NOTIFY activeSketchIdChanged)
    Q_PROPERTY(QString sketchTool READ sketchTool WRITE setSketchTool NOTIFY sketchToolChanged)
    Q_PROPERTY(bool snapToGrid READ snapToGrid WRITE setSnapToGrid NOTIFY snapToGridChanged)
    Q_PROPERTY(double sketchGridStep READ sketchGridStep WRITE setSketchGridStep NOTIFY sketchGridStepChanged)
    Q_PROPERTY(bool sectionEnabled READ sectionEnabled WRITE setSectionEnabled NOTIFY sectionChanged)
    Q_PROPERTY(QString sectionAxis READ sectionAxis WRITE setSectionAxis NOTIFY sectionChanged)
    Q_PROPERTY(double sectionOffset READ sectionOffset WRITE setSectionOffset NOTIFY sectionChanged)
    Q_PROPERTY(bool measureMode READ measureMode WRITE setMeasureMode NOTIFY measureModeChanged)
    Q_PROPERTY(QVariantMap measureResult READ measureResult NOTIFY measureResultChanged)

    Q_PROPERTY(QVariantList evaluatedBodies READ evaluatedBodies NOTIFY modelRebuilt)
    Q_PROPERTY(QVariantList evaluatedSketches READ evaluatedSketches NOTIFY modelRebuilt)
    Q_PROPERTY(QVariantMap evaluatedMetrics READ evaluatedMetrics NOTIFY modelRebuilt)
    Q_PROPERTY(QStringList evaluationWarnings READ evaluationWarnings NOTIFY modelRebuilt)
    Q_PROPERTY(QVariantMap sectionBounds READ sectionBounds NOTIFY modelRebuilt)

public:
    explicit CadViewport(QQuickItem *parent = nullptr);

    QVariantMap document() const { return m_document; }
    bool dark() const { return m_dark; }
    QString renderMode() const { return m_renderMode; }
    bool orthographic() const { return m_orthographic; }
    bool showGrid() const { return m_showGrid; }
    bool showSketches() const { return m_showSketches; }
    bool showOriginAxes() const { return m_showOriginAxes; }
    QString selectedBodyId() const { return m_selectedBodyId; }
    QString selectedFeatureId() const { return m_selectedFeatureId; }
    bool sketchMode() const { return m_sketchMode; }
    QString activeSketchId() const { return m_activeSketchId; }
    QString sketchTool() const { return m_sketchTool; }
    bool snapToGrid() const { return m_snapToGrid; }
    double sketchGridStep() const { return m_sketchGridStep; }
    bool sectionEnabled() const { return m_sectionEnabled; }
    QString sectionAxis() const { return m_sectionAxis; }
    double sectionOffset() const { return m_sectionOffset; }
    bool measureMode() const { return m_measureMode; }
    QVariantMap measureResult() const;

    QVariantList evaluatedBodies() const { return m_evaluatedBodies; }
    QVariantList evaluatedSketches() const { return m_evaluatedSketches; }
    QVariantMap evaluatedMetrics() const { return m_eval.totalMetrics; }
    QStringList evaluationWarnings() const { return m_eval.warnings; }
    QVariantMap sectionBounds() const { return m_sectionBounds; }

    void setDocument(const QVariantMap &doc);
    void setDark(bool dark);
    void setRenderMode(const QString &mode);
    void setOrthographic(bool ortho);
    void setShowGrid(bool show);
    void setShowSketches(bool show);
    void setShowOriginAxes(bool show);
    void setSelectedBodyId(const QString &id);
    void setSelectedFeatureId(const QString &id);
    void setSketchMode(bool enabled);
    void setActiveSketchId(const QString &id);
    void setSketchTool(const QString &tool);
    void setSnapToGrid(bool snap);
    void setSketchGridStep(double step);
    void setSectionEnabled(bool enabled);
    void setSectionAxis(const QString &axis);
    void setSectionOffset(double offset);
    void setMeasureMode(bool enabled);

    void paint(QPainter *painter) override;

    Q_INVOKABLE void setEvaluatedScene(const QVariantMap &scene);
    Q_INVOKABLE void setCameraPreset(const QString &preset);
    Q_INVOKABLE void fitToView();
    Q_INVOKABLE void zoomIn();
    Q_INVOKABLE void zoomOut();
    Q_INVOKABLE void clearMeasure();
    Q_INVOKABLE QString capturePngDataUrl();

signals:
    void documentChanged();
    void darkChanged();
    void renderModeChanged();
    void orthographicChanged();
    void showGridChanged();
    void showSketchesChanged();
    void showOriginAxesChanged();
    void selectedBodyIdChanged();
    void selectedFeatureIdChanged();
    void sketchModeChanged();
    void activeSketchIdChanged();
    void sketchToolChanged();
    void snapToGridChanged();
    void sketchGridStepChanged();
    void sectionChanged();
    void measureModeChanged();
    void measureResultChanged();
    void modelRebuilt();

    void bodyClicked(const QString &bodyId, const QString &featureId);
    void sketchEntityAdded(const QString &sketchId, const QVariantMap &entity);
    void sketchEntityUpdated(const QString &sketchId, const QString &entityId, const QVariantMap &patch);

protected:
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;
    void hoverMoveEvent(QHoverEvent *event) override;

private:
    struct ViewCubeHit {
        QRectF rect;
        QString preset;
    };

    void updateSectionBounds();
    void render3DScene(QPainter *painter, const QRectF &bounds);
    void render2DSketch(QPainter *painter, const QRectF &bounds);
    void drawViewCube(QPainter *painter, const QRectF &bounds);
    void drawOriginTriad(QPainter *painter, const QRectF &bounds) const;

    bool projectWorldPoint(const MipoCad::Vec3 &wp, QPointF &outScreen, double &outCamZ) const;
    bool unprojectPixel(const QPointF &screenPos, MipoCad::Vec3 &outWorld) const;
    QPointF screenToSketch2D(const QPointF &screenPos, bool applySnap) const;
    QPointF sketch2DToScreen(const QPointF &pt2d) const;
    const MipoCad::SketchVisual *findActiveSketch() const;

    QVariantMap m_document;
    MipoCad::EvalResult m_eval;
    QVariantList m_evaluatedBodies;
    QVariantList m_evaluatedSketches;
    QVariantMap m_sectionBounds;

    bool m_dark = true;
    QString m_renderMode = QStringLiteral("shaded_edges");
    bool m_orthographic = false;
    bool m_showGrid = true;
    bool m_showSketches = true;
    bool m_showOriginAxes = true;
    QString m_selectedBodyId;
    QString m_selectedFeatureId;

    // Camera orbit parameters (Z-up CAD frame)
    double m_yawDeg = -52.0;
    double m_pitchDeg = 28.0;
    double m_distance = 175.0;
    MipoCad::Vec3 m_target{0.0, 0.0, 10.0};

    // Cached raster buffers for pixel picking & depth edge tests
    QImage m_rasterImage;
    std::vector<float> m_zBuffer;
    std::vector<int32_t> m_idBuffer;
    int m_bufWidth = 0;
    int m_bufHeight = 0;

    // 2D Sketch editor state
    bool m_sketchMode = false;
    QString m_activeSketchId;
    QString m_sketchTool = QStringLiteral("select");
    bool m_snapToGrid = true;
    double m_sketchGridStep = 2.0;
    double m_skPanX = 0.0;
    double m_skPanY = 0.0;
    double m_skZoom = 3.8; // px per mm
    QPointF m_skCursor2D;
    bool m_skDrawing = false;
    QPointF m_skStart2D;
    std::vector<QPointF> m_polylineDraft;
    QString m_selectedSketchEntityId;
    bool m_skDraggingEntity = false;
    QPointF m_skDragOrigCenter;

    // Section plane state
    bool m_sectionEnabled = false;
    QString m_sectionAxis = QStringLiteral("Z");
    double m_sectionOffset = 10.0;

    // Measure tool state
    bool m_measureMode = false;
    bool m_hasPointA = false;
    bool m_hasPointB = false;
    MipoCad::Vec3 m_pointA;
    MipoCad::Vec3 m_pointB;

    // Mouse interaction state
    QPointF m_pressPos;
    QPointF m_lastMousePos;
    Qt::MouseButton m_dragButton = Qt::NoButton;
    bool m_dragMoved = false;
    int m_hoveredBodyIdx = -1;
    std::vector<ViewCubeHit> m_viewCubeHits;
};
