#include "cadviewport.h"

#include <QBuffer>
#include <QByteArray>
#include <QFont>
#include <QHoverEvent>
#include <QIODevice>
#include <QLinearGradient>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QWheelEvent>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <limits>
#include <QSet>


#include "cadviewport_internal.h"

using namespace MipoCadViewInternal;

CadViewport::CadViewport(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAcceptedMouseButtons(Qt::AllButtons);
    setAcceptHoverEvents(true);
    setAntialiasing(true);
    setClip(true);
}

QVariantMap CadViewport::measureResult() const
{
    double dist = 0.0, dx = 0.0, dy = 0.0, dz = 0.0;
    if (m_hasPointA && m_hasPointB) {
        dx = m_pointB.x - m_pointA.x;
        dy = m_pointB.y - m_pointA.y;
        dz = m_pointB.z - m_pointA.z;
        dist = std::sqrt(dx * dx + dy * dy + dz * dz);
    }
    return {
        {QStringLiteral("active"), m_measureMode},
        {QStringLiteral("hasPointA"), m_hasPointA},
        {QStringLiteral("hasPointB"), m_hasPointB},
        {QStringLiteral("ax"), m_pointA.x},
        {QStringLiteral("ay"), m_pointA.y},
        {QStringLiteral("az"), m_pointA.z},
        {QStringLiteral("bx"), m_pointB.x},
        {QStringLiteral("by"), m_pointB.y},
        {QStringLiteral("bz"), m_pointB.z},
        {QStringLiteral("distance"), dist},
        {QStringLiteral("dx"), dx},
        {QStringLiteral("dy"), dy},
        {QStringLiteral("dz"), dz},
    };
}

void CadViewport::setDocument(const QVariantMap &doc)
{
    m_document = doc;
    emit documentChanged();
    update();
}

void CadViewport::setDark(bool dark)
{
    if (m_dark == dark) return;
    m_dark = dark;
    emit darkChanged();
    update();
}

void CadViewport::setRenderMode(const QString &mode)
{
    const QString m = mode.trimmed().toLower();
    if (m_renderMode == m || m.isEmpty()) return;
    m_renderMode = m;
    emit renderModeChanged();
    update();
}

void CadViewport::setOrthographic(bool ortho)
{
    if (m_orthographic == ortho) return;
    m_orthographic = ortho;
    emit orthographicChanged();
    update();
}

void CadViewport::setShowGrid(bool show)
{
    if (m_showGrid == show) return;
    m_showGrid = show;
    emit showGridChanged();
    update();
}

void CadViewport::setShowSketches(bool show)
{
    if (m_showSketches == show) return;
    m_showSketches = show;
    emit showSketchesChanged();
    update();
}

void CadViewport::setShowOriginAxes(bool show)
{
    if (m_showOriginAxes == show) return;
    m_showOriginAxes = show;
    emit showOriginAxesChanged();
    update();
}

void CadViewport::setSelectedBodyId(const QString &id)
{
    if (m_selectedBodyId == id) return;
    m_selectedBodyId = id;
    emit selectedBodyIdChanged();
    update();
}

void CadViewport::setSelectedFeatureId(const QString &id)
{
    if (m_selectedFeatureId == id) return;
    m_selectedFeatureId = id;
    emit selectedFeatureIdChanged();
    update();
}

void CadViewport::setSketchMode(bool enabled)
{
    if (m_sketchMode == enabled) return;
    m_sketchMode = enabled;
    m_skDrawing = false;
    m_polylineDraft.clear();
    emit sketchModeChanged();
    update();
}

void CadViewport::setActiveSketchId(const QString &id)
{
    if (m_activeSketchId == id) return;
    m_activeSketchId = id;
    m_selectedSketchEntityId.clear();
    m_polylineDraft.clear();
    emit activeSketchIdChanged();
    update();
}

void CadViewport::setSketchTool(const QString &tool)
{
    const QString t = tool.trimmed().toLower();
    if (m_sketchTool == t) return;
    m_sketchTool = t;
    m_skDrawing = false;
    m_polylineDraft.clear();
    emit sketchToolChanged();
    update();
}

void CadViewport::setSnapToGrid(bool snap)
{
    if (m_snapToGrid == snap) return;
    m_snapToGrid = snap;
    emit snapToGridChanged();
}

void CadViewport::setSketchGridStep(double step)
{
    const double s = clampD(step, 0.5, 50.0);
    if (std::abs(m_sketchGridStep - s) < 1e-6) return;
    m_sketchGridStep = s;
    emit sketchGridStepChanged();
    update();
}

void CadViewport::setSectionEnabled(bool enabled)
{
    if (m_sectionEnabled == enabled) return;
    m_sectionEnabled = enabled;
    emit sectionChanged();
    update();
}

void CadViewport::setSectionAxis(const QString &axis)
{
    const QString ax = axis.trimmed().toUpper();
    if (m_sectionAxis == ax) return;
    m_sectionAxis = ax;
    updateSectionBounds();
    emit sectionChanged();
    update();
}

void CadViewport::setSectionOffset(double offset)
{
    if (std::abs(m_sectionOffset - offset) < 1e-6) return;
    m_sectionOffset = offset;
    emit sectionChanged();
    update();
}

void CadViewport::setMeasureMode(bool enabled)
{
    if (m_measureMode == enabled) return;
    m_measureMode = enabled;
    if (!enabled) clearMeasure();
    emit measureModeChanged();
    emit measureResultChanged();
    update();
}

void CadViewport::clearMeasure()
{
    m_hasPointA = false;
    m_hasPointB = false;
    m_pointA = {};
    m_pointB = {};
    emit measureResultChanged();
    update();
}

void CadViewport::setCameraPreset(const QString &preset)
{
    const QString p = preset.trimmed().toLower();
    if (p == QStringLiteral("front")) {
        m_yawDeg = -90.0;
        m_pitchDeg = 0.0;
    } else if (p == QStringLiteral("back")) {
        m_yawDeg = 90.0;
        m_pitchDeg = 0.0;
    } else if (p == QStringLiteral("right")) {
        m_yawDeg = 0.0;
        m_pitchDeg = 0.0;
    } else if (p == QStringLiteral("left")) {
        m_yawDeg = 180.0;
        m_pitchDeg = 0.0;
    } else if (p == QStringLiteral("top")) {
        m_yawDeg = -90.0;
        m_pitchDeg = 89.2;
    } else if (p == QStringLiteral("bottom")) {
        m_yawDeg = -90.0;
        m_pitchDeg = -89.2;
    } else {
        m_yawDeg = -52.0;
        m_pitchDeg = 28.0;
    }
    update();
}

void CadViewport::fitToView()
{
    if (m_sketchMode) {
        m_skPanX = 0.0;
        m_skPanY = 0.0;
        m_skZoom = 3.8;
        update();
        return;
    }
    if (m_eval.bodies.empty()) {
        m_target = {0.0, 0.0, 10.0};
        m_distance = 175.0;
        update();
        return;
    }
    MipoCad::Vec3 bMin{1e9, 1e9, 1e9}, bMax{-1e9, -1e9, -1e9};
    bool any = false;
    for (const MipoCad::Body &b : m_eval.bodies) {
        if (!b.visible || b.tris.empty()) continue;
        any = true;
        bMin.x = std::min(bMin.x, b.bbMin.x);
        bMin.y = std::min(bMin.y, b.bbMin.y);
        bMin.z = std::min(bMin.z, b.bbMin.z);
        bMax.x = std::max(bMax.x, b.bbMax.x);
        bMax.y = std::max(bMax.y, b.bbMax.y);
        bMax.z = std::max(bMax.z, b.bbMax.z);
    }
    if (!any) {
        m_target = {0.0, 0.0, 10.0};
        m_distance = 175.0;
    } else {
        m_target = (bMin + bMax) * 0.5;
        const double diag = (bMax - bMin).length();
        m_distance = clampD(diag * 1.9, 55.0, 800.0);
    }
    update();
}

void CadViewport::zoomIn()
{
    if (m_sketchMode) {
        m_skZoom = clampD(m_skZoom * 1.2, 0.5, 40.0);
    } else {
        m_distance = clampD(m_distance * 0.84, 15.0, 1400.0);
    }
    update();
}

void CadViewport::zoomOut()
{
    if (m_sketchMode) {
        m_skZoom = clampD(m_skZoom * 0.84, 0.5, 40.0);
    } else {
        m_distance = clampD(m_distance * 1.2, 15.0, 1400.0);
    }
    update();
}

QString CadViewport::capturePngDataUrl()
{
    const int w = std::max(64, qRound(width()));
    const int h = std::max(64, qRound(height()));
    QImage img(w, h, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);
    QPainter painter(&img);
    painter.setRenderHints(QPainter::Antialiasing | QPainter::TextAntialiasing);
    paint(&painter);
    painter.end();

    QByteArray pngBytes;
    QBuffer buffer(&pngBytes);
    buffer.open(QIODevice::WriteOnly);
    img.save(&buffer, "PNG");
    return QStringLiteral("data:image/png;base64,") + QString::fromLatin1(pngBytes.toBase64());
}

void CadViewport::setEvaluatedScene(const QVariantMap &scene)
{
    m_eval = {};
    m_eval.rebuildMs = scene.value(QStringLiteral("rebuildMs")).toDouble();
    m_eval.totalMetrics = scene.value(QStringLiteral("totalMetrics")).toMap();
    for (const QVariant &wv : scene.value(QStringLiteral("warnings")).toList()) {
        m_eval.warnings.append(wv.toString());
    }

    const QVariantList hiddenList = m_document.value(QStringLiteral("hiddenBodyIds")).toList();
    QSet<QString> hidden;
    for (const QVariant &v : hiddenList) hidden.insert(v.toString());

    auto readF32 = [](const char *ptr) -> double {
        float f = 0.0f;
        std::memcpy(&f, ptr, sizeof(float));
        return static_cast<double>(f);
    };

    const QVariantList bodyVars = scene.value(QStringLiteral("bodies")).toList();
    m_eval.bodies.reserve(static_cast<size_t>(bodyVars.size()));
    for (const QVariant &bv : bodyVars) {
        const QVariantMap bm = bv.toMap();
        MipoCad::Body b;
        b.id = bm.value(QStringLiteral("id")).toString();
        b.name = bm.value(QStringLiteral("name")).toString();
        b.featureId = bm.value(QStringLiteral("featureId")).toString();
        b.materialId = bm.value(QStringLiteral("materialId")).toString();
        b.color = QColor(bm.value(QStringLiteral("color")).toString());
        if (!b.color.isValid()) b.color = QColor(QStringLiteral("#b8c4d0"));
        b.visible = bm.value(QStringLiteral("visible"), true).toBool() && !hidden.contains(b.id);
        b.volumeMm3 = bm.value(QStringLiteral("volumeMm3")).toDouble();
        b.areaMm2 = bm.value(QStringLiteral("areaMm2")).toDouble();
        b.massGrams = bm.value(QStringLiteral("massGrams")).toDouble();

        const QVariantList bbMinList = bm.value(QStringLiteral("bbMin")).toList();
        const QVariantList bbMaxList = bm.value(QStringLiteral("bbMax")).toList();
        if (bbMinList.size() >= 3) {
            b.bbMin = {bbMinList[0].toDouble(), bbMinList[1].toDouble(), bbMinList[2].toDouble()};
        }
        if (bbMaxList.size() >= 3) {
            b.bbMax = {bbMaxList[0].toDouble(), bbMaxList[1].toDouble(), bbMaxList[2].toDouble()};
        }

        const QByteArray triRaw = QByteArray::fromBase64(bm.value(QStringLiteral("trianglesB64")).toByteArray());
        const int triCount = triRaw.size() / (12 * static_cast<int>(sizeof(float)));
        b.tris.reserve(static_cast<size_t>(triCount));
        const char *tp = triRaw.constData();
        for (int i = 0; i < triCount; ++i) {
            const char *p = tp + static_cast<size_t>(i) * 12 * sizeof(float);
            MipoCad::Triangle t;
            t.a = {readF32(p + 0), readF32(p + 4), readF32(p + 8)};
            t.b = {readF32(p + 12), readF32(p + 16), readF32(p + 20)};
            t.c = {readF32(p + 24), readF32(p + 28), readF32(p + 32)};
            t.normal = {readF32(p + 36), readF32(p + 40), readF32(p + 44)};
            b.tris.push_back(t);
        }

        const QByteArray edgeRaw = QByteArray::fromBase64(bm.value(QStringLiteral("edgesB64")).toByteArray());
        const int edgeCount = edgeRaw.size() / (7 * static_cast<int>(sizeof(float)));
        b.edges.reserve(static_cast<size_t>(edgeCount));
        const char *ep = edgeRaw.constData();
        for (int i = 0; i < edgeCount; ++i) {
            const char *p = ep + static_cast<size_t>(i) * 7 * sizeof(float);
            MipoCad::EdgeSegment e;
            e.a = {readF32(p + 0), readF32(p + 4), readF32(p + 8)};
            e.b = {readF32(p + 12), readF32(p + 16), readF32(p + 20)};
            e.isCrease = readF32(p + 24) > 0.5;
            b.edges.push_back(e);
        }

        m_eval.bodies.push_back(std::move(b));
    }

    const QVariantList skVars = scene.value(QStringLiteral("sketches")).toList();
    m_eval.sketches.reserve(static_cast<size_t>(skVars.size()));
    for (const QVariant &svVar : skVars) {
        const QVariantMap sm = svVar.toMap();
        MipoCad::SketchVisual sv;
        sv.id = sm.value(QStringLiteral("id")).toString();
        sv.name = sm.value(QStringLiteral("name")).toString();
        sv.plane = sm.value(QStringLiteral("plane"), QStringLiteral("XY")).toString();
        sv.planeOffset = sm.value(QStringLiteral("planeOffset")).toDouble();
        sv.entities = sm.value(QStringLiteral("entities")).toList();
        for (const QVariant &lv : sm.value(QStringLiteral("loops")).toList()) {
            const QVariantMap lm = lv.toMap();
            MipoCad::SketchLoop loop;
            loop.entityId = lm.value(QStringLiteral("entityId")).toString();
            loop.role = lm.value(QStringLiteral("role"), QStringLiteral("outer")).toString();
            for (const QVariant &pv : lm.value(QStringLiteral("pts")).toList()) {
                const QVariantList pair = pv.toList();
                if (pair.size() >= 2) {
                    loop.pts.emplace_back(pair[0].toDouble(), pair[1].toDouble());
                }
            }
            if (!loop.pts.empty()) sv.loops.push_back(std::move(loop));
        }
        m_eval.sketches.push_back(std::move(sv));
    }

    m_evaluatedBodies.clear();
    for (const MipoCad::Body &b : m_eval.bodies) {
        m_evaluatedBodies.append(QVariantMap{
            {QStringLiteral("id"), b.id},
            {QStringLiteral("name"), b.name},
            {QStringLiteral("featureId"), b.featureId},
            {QStringLiteral("materialId"), b.materialId},
            {QStringLiteral("color"), b.color.name()},
            {QStringLiteral("visible"), b.visible},
            {QStringLiteral("volumeMm3"), b.volumeMm3},
            {QStringLiteral("volumeCm3"), b.volumeMm3 * 0.001},
            {QStringLiteral("areaMm2"), b.areaMm2},
            {QStringLiteral("massGrams"), b.massGrams},
            {QStringLiteral("triangles"), static_cast<int>(b.tris.size())},
            {QStringLiteral("size"), QVariantList{b.bbMax.x - b.bbMin.x, b.bbMax.y - b.bbMin.y, b.bbMax.z - b.bbMin.z}},
        });
    }

    m_evaluatedSketches.clear();
    for (const MipoCad::SketchVisual &s : m_eval.sketches) {
        m_evaluatedSketches.append(QVariantMap{
            {QStringLiteral("id"), s.id},
            {QStringLiteral("name"), s.name},
            {QStringLiteral("plane"), s.plane},
            {QStringLiteral("planeOffset"), s.planeOffset},
            {QStringLiteral("entityCount"), s.entities.size()},
        });
    }

    updateSectionBounds();
    emit modelRebuilt();
    update();
}

void CadViewport::updateSectionBounds()
{
    double minVal = 0.0;
    double maxVal = 30.0;
    bool first = true;
    for (const MipoCad::Body &b : m_eval.bodies) {
        if (b.tris.empty()) continue;
        const double lo = sectionCoord(b.bbMin, m_sectionAxis);
        const double hi = sectionCoord(b.bbMax, m_sectionAxis);
        if (first) {
            minVal = lo;
            maxVal = hi;
            first = false;
        } else {
            minVal = std::min(minVal, lo);
            maxVal = std::max(maxVal, hi);
        }
    }
    m_sectionBounds = {{QStringLiteral("min"), minVal - 1.0}, {QStringLiteral("max"), maxVal + 1.0}};
}

bool CadViewport::projectWorldPoint(const MipoCad::Vec3 &wp, QPointF &outScreen, double &outCamZ) const
{
    const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, width(), height(), m_orthographic);
    return projectPoint(cam, wp, outScreen, outCamZ);
}

bool CadViewport::unprojectPixel(const QPointF &screenPos, MipoCad::Vec3 &outWorld) const
{
    const int px = static_cast<int>(std::floor(screenPos.x()));
    const int py = static_cast<int>(std::floor(screenPos.y()));
    const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, width(), height(), m_orthographic);
    const double dx = screenPos.x() - cam.cx;
    const double dy = cam.cy - screenPos.y();

    if (px >= 0 && px < m_bufWidth && py >= 0 && py < m_bufHeight) {
        const float zVal = m_zBuffer[static_cast<size_t>(py) * m_bufWidth + px];
        if (std::isfinite(zVal) && zVal > 0.2f && zVal < 1e7f) {
            if (cam.ortho) {
                const double vx = dx / cam.orthoScale;
                const double vy = dy / cam.orthoScale;
                outWorld = cam.pos + cam.right * vx + cam.up * vy + cam.forward * static_cast<double>(zVal);
            } else {
                const double vx = (dx / cam.focal) * zVal;
                const double vy = (dy / cam.focal) * zVal;
                outWorld = cam.pos + cam.right * vx + cam.up * vy + cam.forward * static_cast<double>(zVal);
            }
            return true;
        }
    }

    // Fallback: intersect XY ground plane (z = 0)
    MipoCad::Vec3 rayOrigin, rayDir;
    if (cam.ortho) {
        rayOrigin = cam.pos + cam.right * (dx / cam.orthoScale) + cam.up * (dy / cam.orthoScale);
        rayDir = cam.forward;
    } else {
        rayOrigin = cam.pos;
        rayDir = (cam.forward * cam.focal + cam.right * dx + cam.up * dy).normalized();
    }
    if (std::abs(rayDir.z) < 1e-6) return false;
    const double t = -rayOrigin.z / rayDir.z;
    if (t < 0.0) return false;
    outWorld = rayOrigin + rayDir * t;
    return true;
}

const MipoCad::SketchVisual *CadViewport::findActiveSketch() const
{
    for (const MipoCad::SketchVisual &s : m_eval.sketches) {
        if (s.id == m_activeSketchId) return &s;
    }
    return m_eval.sketches.empty() ? nullptr : &m_eval.sketches.back();
}

QPointF CadViewport::screenToSketch2D(const QPointF &screenPos, bool applySnap) const
{
    double u = (screenPos.x() - width() * 0.5) / m_skZoom + m_skPanX;
    double v = (height() * 0.5 - screenPos.y()) / m_skZoom + m_skPanY;
    if (applySnap && m_snapToGrid && m_sketchGridStep > 0.0) {
        u = std::round(u / m_sketchGridStep) * m_sketchGridStep;
        v = std::round(v / m_sketchGridStep) * m_sketchGridStep;
    }
    return {u, v};
}

QPointF CadViewport::sketch2DToScreen(const QPointF &pt2d) const
{
    return {width() * 0.5 + (pt2d.x() - m_skPanX) * m_skZoom,
            height() * 0.5 - (pt2d.y() - m_skPanY) * m_skZoom};
}

void CadViewport::mousePressEvent(QMouseEvent *event)
{
    m_pressPos = event->position();
    m_lastMousePos = event->position();
    m_dragButton = event->button();
    m_dragMoved = false;

    if (m_sketchMode && event->button() == Qt::LeftButton) {
        const QPointF p2d = screenToSketch2D(event->position(), true);
        m_skCursor2D = p2d;
        if (m_sketchTool == QStringLiteral("polyline")) {
            if (m_polylineDraft.size() >= 3) {
                const QPointF firstScr = sketch2DToScreen(m_polylineDraft.front());
                if (std::hypot(event->position().x() - firstScr.x(), event->position().y() - firstScr.y()) <= 10.0) {
                    QVariantList ptsVar;
                    for (const QPointF &pt : m_polylineDraft) ptsVar.append(QVariantList{pt.x(), pt.y()});
                    emit sketchEntityAdded(m_activeSketchId, QVariantMap{
                        {QStringLiteral("kind"), QStringLiteral("polyline")},
                        {QStringLiteral("role"), QStringLiteral("outer")},
                        {QStringLiteral("points"), ptsVar},
                    });
                    m_polylineDraft.clear();
                    update();
                    return;
                }
            }
            m_polylineDraft.push_back(p2d);
            update();
            return;
        }
        if (m_sketchTool == QStringLiteral("select")) {
            const MipoCad::SketchVisual *sv = findActiveSketch();
            m_selectedSketchEntityId.clear();
            m_skDraggingEntity = false;
            if (sv) {
                const QPointF raw2D = screenToSketch2D(event->position(), false);
                double bestDist = 24.0 / std::max(0.5, m_skZoom);
                for (const MipoCad::SketchLoop &loop : sv->loops) {
                    QPointF cen(0.0, 0.0);
                    for (const QPointF &pt : loop.pts) cen += pt;
                    if (!loop.pts.empty()) cen /= static_cast<double>(loop.pts.size());
                    const double d = std::hypot(raw2D.x() - cen.x(), raw2D.y() - cen.y());
                    if (d < bestDist || d < 8.0) {
                        bestDist = d;
                        m_selectedSketchEntityId = loop.entityId;
                        m_skDragOrigCenter = cen;
                    }
                }
                if (!m_selectedSketchEntityId.isEmpty()) m_skDraggingEntity = true;
            }
            update();
            return;
        }
        m_skDrawing = true;
        m_skStart2D = p2d;
        update();
        return;
    }
    event->accept();
}

void CadViewport::mouseMoveEvent(QMouseEvent *event)
{
    const QPointF delta = event->position() - m_lastMousePos;
    if ((event->position() - m_pressPos).manhattanLength() > 4.0) m_dragMoved = true;

    if (m_sketchMode) {
        m_skCursor2D = screenToSketch2D(event->position(), true);
        if (m_dragButton == Qt::RightButton || m_dragButton == Qt::MiddleButton ||
            (m_dragButton == Qt::LeftButton && (event->modifiers() & Qt::ShiftModifier))) {
            m_skPanX -= delta.x() / m_skZoom;
            m_skPanY += delta.y() / m_skZoom;
        }
        m_lastMousePos = event->position();
        update();
        return;
    }

    if (m_dragButton == Qt::RightButton || m_dragButton == Qt::MiddleButton ||
        (m_dragButton == Qt::LeftButton && (event->modifiers() & Qt::ShiftModifier))) {
        const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, width(), height(), m_orthographic);
        const double worldPerPx = m_distance / std::max(1.0, height()) * 0.72;
        m_target = m_target - cam.right * (delta.x() * worldPerPx) + cam.up * (delta.y() * worldPerPx);
        update();
    } else if (m_dragButton == Qt::LeftButton) {
        m_yawDeg -= delta.x() * 0.45;
        m_pitchDeg = clampD(m_pitchDeg + delta.y() * 0.42, -89.2, 89.2);
        update();
    }
    m_lastMousePos = event->position();
}

void CadViewport::mouseReleaseEvent(QMouseEvent *event)
{
    if (m_sketchMode) {
        if (m_skDraggingEntity && m_dragMoved && !m_selectedSketchEntityId.isEmpty()) {
            const QPointF end2D = screenToSketch2D(event->position(), true);
            const QPointF start2D = screenToSketch2D(m_pressPos, true);
            const QPointF move = end2D - start2D;
            if (std::hypot(move.x(), move.y()) >= 0.5) {
                emit sketchEntityUpdated(m_activeSketchId, m_selectedSketchEntityId, QVariantMap{
                    {QStringLiteral("cx"), m_skDragOrigCenter.x() + move.x()},
                    {QStringLiteral("cy"), m_skDragOrigCenter.y() + move.y()},
                    {QStringLiteral("centered"), false},
                });
            }
            m_skDraggingEntity = false;
            m_dragButton = Qt::NoButton;
            update();
            return;
        }
        m_skDraggingEntity = false;

        if (m_skDrawing) {
            m_skDrawing = false;
            const QPointF end2D = screenToSketch2D(event->position(), true);
            if (m_sketchTool == QStringLiteral("rect")) {
                const double w = std::abs(end2D.x() - m_skStart2D.x());
                const double h = std::abs(end2D.y() - m_skStart2D.y());
                if (w >= 1.0 && h >= 1.0) {
                    emit sketchEntityAdded(m_activeSketchId, QVariantMap{
                        {QStringLiteral("kind"), QStringLiteral("rect")},
                        {QStringLiteral("role"), QStringLiteral("outer")},
                        {QStringLiteral("cx"), 0.5 * (m_skStart2D.x() + end2D.x())},
                        {QStringLiteral("cy"), 0.5 * (m_skStart2D.y() + end2D.y())},
                        {QStringLiteral("w"), w},
                        {QStringLiteral("h"), h},
                        {QStringLiteral("cornerRadius"), 0.0},
                    });
                }
            } else if (m_sketchTool == QStringLiteral("circle")) {
                const double r = std::hypot(end2D.x() - m_skStart2D.x(), end2D.y() - m_skStart2D.y());
                if (r >= 1.0) {
                    emit sketchEntityAdded(m_activeSketchId, QVariantMap{
                        {QStringLiteral("kind"), QStringLiteral("circle")},
                        {QStringLiteral("role"), QStringLiteral("outer")},
                        {QStringLiteral("cx"), m_skStart2D.x()},
                        {QStringLiteral("cy"), m_skStart2D.y()},
                        {QStringLiteral("radius"), r},
                        {QStringLiteral("segments"), 24},
                    });
                }
            } else if (m_sketchTool == QStringLiteral("polygon")) {
                const double r = std::hypot(end2D.x() - m_skStart2D.x(), end2D.y() - m_skStart2D.y());
                if (r >= 1.0) {
                    emit sketchEntityAdded(m_activeSketchId, QVariantMap{
                        {QStringLiteral("kind"), QStringLiteral("polygon")},
                        {QStringLiteral("role"), QStringLiteral("outer")},
                        {QStringLiteral("cx"), m_skStart2D.x()},
                        {QStringLiteral("cy"), m_skStart2D.y()},
                        {QStringLiteral("radius"), r},
                        {QStringLiteral("sides"), 6},
                    });
                }
            } else if (m_sketchTool == QStringLiteral("slot")) {
                const double dx = end2D.x() - m_skStart2D.x();
                const double dy = end2D.y() - m_skStart2D.y();
                const double dist = std::hypot(dx, dy);
                if (dist >= 2.0) {
                    const double rot = std::atan2(dy, dx) * 180.0 / kPi;
                    const double width = clampD(dist * 0.42, 4.0, 20.0);
                    emit sketchEntityAdded(m_activeSketchId, QVariantMap{
                        {QStringLiteral("kind"), QStringLiteral("slot")},
                        {QStringLiteral("role"), QStringLiteral("outer")},
                        {QStringLiteral("cx"), 0.5 * (m_skStart2D.x() + end2D.x())},
                        {QStringLiteral("cy"), 0.5 * (m_skStart2D.y() + end2D.y())},
                        {QStringLiteral("length"), dist + width},
                        {QStringLiteral("width"), width},
                        {QStringLiteral("rotation"), rot},
                    });
                }
            }
            update();
        }
        m_dragButton = Qt::NoButton;
        return;
    }

    if (event->button() == Qt::LeftButton && !m_dragMoved) {
        // Check ViewCube hits first
        for (const ViewCubeHit &hit : m_viewCubeHits) {
            if (hit.rect.contains(event->position())) {
                setCameraPreset(hit.preset);
                m_dragButton = Qt::NoButton;
                return;
            }
        }

        if (m_measureMode) {
            MipoCad::Vec3 picked;
            if (unprojectPixel(event->position(), picked)) {
                if (!m_hasPointA || (m_hasPointA && m_hasPointB)) {
                    m_pointA = picked;
                    m_hasPointA = true;
                    m_hasPointB = false;
                } else {
                    m_pointB = picked;
                    m_hasPointB = true;
                }
                emit measureResultChanged();
                update();
            }
            m_dragButton = Qt::NoButton;
            return;
        }

        const int px = static_cast<int>(std::floor(event->position().x()));
        const int py = static_cast<int>(std::floor(event->position().y()));
        int hitIdx = -1;
        if (px >= 0 && px < m_bufWidth && py >= 0 && py < m_bufHeight) {
            hitIdx = m_idBuffer[static_cast<size_t>(py) * m_bufWidth + px];
        }
        if (hitIdx >= 0 && hitIdx < static_cast<int>(m_eval.bodies.size())) {
            const MipoCad::Body &b = m_eval.bodies[hitIdx];
            m_selectedBodyId = b.id;
            m_selectedFeatureId = b.featureId;
            emit selectedBodyIdChanged();
            emit selectedFeatureIdChanged();
            emit bodyClicked(b.id, b.featureId);
        } else {
            m_selectedBodyId.clear();
            emit selectedBodyIdChanged();
        }
        update();
    }
    m_dragButton = Qt::NoButton;
}

void CadViewport::mouseDoubleClickEvent(QMouseEvent *event)
{
    if (m_sketchMode && m_sketchTool == QStringLiteral("polyline") && m_polylineDraft.size() >= 3) {
        QVariantList ptsVar;
        for (const QPointF &pt : m_polylineDraft) ptsVar.append(QVariantList{pt.x(), pt.y()});
        emit sketchEntityAdded(m_activeSketchId, QVariantMap{
            {QStringLiteral("kind"), QStringLiteral("polyline")},
            {QStringLiteral("role"), QStringLiteral("outer")},
            {QStringLiteral("points"), ptsVar},
        });
        m_polylineDraft.clear();
        update();
        event->accept();
        return;
    }
    QQuickPaintedItem::mouseDoubleClickEvent(event);
}

void CadViewport::wheelEvent(QWheelEvent *event)
{
    const double delta = event->angleDelta().y();
    if (std::abs(delta) < 1e-3) return;
    const double factor = std::pow(0.9985, delta);
    if (m_sketchMode) {
        m_skZoom = clampD(m_skZoom / factor, 0.5, 40.0);
    } else {
        m_distance = clampD(m_distance * factor, 15.0, 1400.0);
    }
    update();
    event->accept();
}

void CadViewport::hoverMoveEvent(QHoverEvent *event)
{
    if (m_sketchMode) {
        m_skCursor2D = screenToSketch2D(event->position(), true);
        update();
    }
}
