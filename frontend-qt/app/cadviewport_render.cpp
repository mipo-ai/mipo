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
#include <limits>


#include "cadviewport_internal.h"
#include "mipo_i18n.h"

namespace {
using namespace MipoCadViewInternal;

QRgb shadeSurfaceColor(const QColor &base, const MipoCad::Vec3 &normal,
                       const MipoCad::Vec3 &viewDir, bool selected, bool backCutTint,
                       double alphaScale = 1.0)
{
    double r = base.redF();
    double g = base.greenF();
    double b = base.blueF();

    if (backCutTint) {
        r = 0.84;
        g = 0.45;
        b = 0.14;
    } else if (selected) {
        r = clampD(r * 0.78 + 0.96 * 0.22, 0.0, 1.0);
        g = clampD(g * 0.78 + 0.65 * 0.22, 0.0, 1.0);
        b = clampD(b * 0.78 + 0.15 * 0.22, 0.0, 1.0);
    }

    MipoCad::Vec3 n = normal;
    if (n.dot(viewDir) < 0.0) n = -n;

    const MipoCad::Vec3 keyDir = MipoCad::Vec3{-0.45, -0.55, 0.70}.normalized();
    const MipoCad::Vec3 fillDir = MipoCad::Vec3{0.62, 0.35, 0.35}.normalized();
    const MipoCad::Vec3 rimDir = MipoCad::Vec3{0.10, 0.78, -0.45}.normalized();

    const double diffKey = std::max(0.0, n.dot(keyDir));
    const double diffFill = std::max(0.0, n.dot(fillDir));
    const double diffRim = std::max(0.0, n.dot(rimDir));
    const double hemi = 0.5 + 0.5 * n.z;

    const MipoCad::Vec3 halfVec = (keyDir + viewDir).normalized();
    const double spec = std::pow(std::max(0.0, n.dot(halfVec)), 36.0) * 0.32;
    const double fresnel = std::pow(1.0 - clampD(n.dot(viewDir), 0.0, 1.0), 2.4) * 0.12;

    const double shade = 0.26 + 0.14 * hemi + 0.58 * diffKey + 0.22 * diffFill;
    const double sr = clampD(r * shade + 0.10 * diffFill + 0.12 * diffRim + spec + fresnel, 0.0, 1.0);
    const double sg = clampD(g * shade + 0.11 * diffFill + 0.10 * diffRim + spec + fresnel, 0.0, 1.0);
    const double sb = clampD(b * shade + 0.14 * diffFill + 0.10 * diffRim + spec + fresnel * 1.15, 0.0, 1.0);

    const int a = static_cast<int>(clampD(alphaScale * 255.0, 0.0, 255.0));
    return qRgba(static_cast<int>(sr * a), static_cast<int>(sg * a), static_cast<int>(sb * a), a);
}

} // namespace

void CadViewport::paint(QPainter *painter)
{
    const QRectF bounds(0.0, 0.0, width(), height());
    if (bounds.width() < 4.0 || bounds.height() < 4.0) return;
    if (m_sketchMode) {
        render2DSketch(painter, bounds);
    } else {
        render3DScene(painter, bounds);
    }
}

void CadViewport::render3DScene(QPainter *painter, const QRectF &bounds)
{
    // Studio gradient background
    QLinearGradient bg(0.0, 0.0, 0.0, bounds.height());
    if (m_dark) {
        bg.setColorAt(0.0, QColor(15, 20, 31));
        bg.setColorAt(1.0, QColor(9, 13, 22));
    } else {
        bg.setColorAt(0.0, QColor(242, 245, 250));
        bg.setColorAt(1.0, QColor(225, 231, 241));
    }
    painter->fillRect(bounds, bg);

    const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, bounds.width(), bounds.height(), m_orthographic);

    // Reference ground XY grid
    if (m_showGrid) {
        constexpr int kHalfExtent = 120;
        constexpr int kStep = 10;
        const QColor minorCol = m_dark ? QColor(255, 255, 255, 16) : QColor(15, 23, 42, 18);
        const QColor majorCol = m_dark ? QColor(255, 255, 255, 34) : QColor(15, 23, 42, 36);
        for (int g = -kHalfExtent; g <= kHalfExtent; g += kStep) {
            const bool isMajor = (g % 50 == 0);
            painter->setPen(QPen(isMajor ? majorCol : minorCol, isMajor ? 1.2 : 1.0));
            QPointF a, b;
            double za, zb;
            if (projectPoint(cam, {static_cast<double>(g), -kHalfExtent, 0.0}, a, za) &&
                projectPoint(cam, {static_cast<double>(g), kHalfExtent, 0.0}, b, zb)) {
                painter->drawLine(a, b);
            }
            if (projectPoint(cam, {-kHalfExtent, static_cast<double>(g), 0.0}, a, za) &&
                projectPoint(cam, {kHalfExtent, static_cast<double>(g), 0.0}, b, zb)) {
                painter->drawLine(a, b);
            }
        }
        // World origin X/Y axes on ground plane
        QPointF p0, px, py;
        double z0, zx, zy;
        if (projectPoint(cam, {0, 0, 0}, p0, z0)) {
            if (projectPoint(cam, {70, 0, 0}, px, zx)) {
                painter->setPen(QPen(QColor(239, 68, 68, 175), 1.6));
                painter->drawLine(p0, px);
            }
            if (projectPoint(cam, {0, 70, 0}, py, zy)) {
                painter->setPen(QPen(QColor(34, 197, 94, 175), 1.6));
                painter->drawLine(p0, py);
            }
        }
    }

    // Rasterize shaded solids with Z-buffer & per-pixel section plane
    const int W = std::max(1, static_cast<int>(std::floor(bounds.width())));
    const int H = std::max(1, static_cast<int>(std::floor(bounds.height())));
    if (m_bufWidth != W || m_bufHeight != H) {
        m_bufWidth = W;
        m_bufHeight = H;
        m_rasterImage = QImage(W, H, QImage::Format_ARGB32_Premultiplied);
        m_zBuffer.resize(static_cast<size_t>(W) * H);
        m_idBuffer.resize(static_cast<size_t>(W) * H);
    }
    m_rasterImage.fill(0);
    std::fill(m_zBuffer.begin(), m_zBuffer.end(), std::numeric_limits<float>::infinity());
    std::fill(m_idBuffer.begin(), m_idBuffer.end(), -1);

    const bool drawSolidFaces = (m_renderMode != QStringLiteral("wireframe"));
    const bool isXray = (m_renderMode == QStringLiteral("xray"));

    if (drawSolidFaces) {
        for (int bIdx = 0; bIdx < static_cast<int>(m_eval.bodies.size()); ++bIdx) {
            const MipoCad::Body &body = m_eval.bodies[bIdx];
            if (!body.visible) continue;
            const bool isSelected = (body.id == m_selectedBodyId) || (!m_selectedFeatureId.isEmpty() && body.featureId == m_selectedFeatureId);

            for (const MipoCad::Triangle &tri : body.tris) {
                const MipoCad::Vec3 viewDir = cam.ortho ? (-cam.forward) : (cam.pos - tri.a).normalized();
                const double facing = tri.normal.dot(viewDir);
                if (!m_sectionEnabled && !isXray && facing <= -1e-4) continue;

                QPointF s0, s1, s2;
                double z0 = 0.0, z1 = 0.0, z2 = 0.0;
                if (!projectPoint(cam, tri.a, s0, z0) ||
                    !projectPoint(cam, tri.b, s1, z1) ||
                    !projectPoint(cam, tri.c, s2, z2)) {
                    continue;
                }

                double area2 = (s1.x() - s0.x()) * (s2.y() - s0.y()) - (s1.y() - s0.y()) * (s2.x() - s0.x());
                if (std::abs(area2) < 0.08) continue;

                const double minXf = std::max(0.0, std::min({s0.x(), s1.x(), s2.x()}));
                const double maxXf = std::min(static_cast<double>(W - 1), std::max({s0.x(), s1.x(), s2.x()}));
                const double minYf = std::max(0.0, std::min({s0.y(), s1.y(), s2.y()}));
                const double maxYf = std::min(static_cast<double>(H - 1), std::max({s0.y(), s1.y(), s2.y()}));
                const int minX = static_cast<int>(std::floor(minXf));
                const int maxX = static_cast<int>(std::ceil(maxXf));
                const int minY = static_cast<int>(std::floor(minYf));
                const int maxY = static_cast<int>(std::ceil(maxYf));
                if (minX > maxX || minY > maxY) continue;

                const bool isBackExposed = m_sectionEnabled && facing < 0.0;
                const QRgb shadedRgb = shadeSurfaceColor(
                    body.color, tri.normal, viewDir, isSelected, isBackExposed, isXray ? 0.34 : 1.0);

                const double invZ0 = cam.ortho ? z0 : (1.0 / z0);
                const double invZ1 = cam.ortho ? z1 : (1.0 / z1);
                const double invZ2 = cam.ortho ? z2 : (1.0 / z2);
                const double sc0 = m_sectionEnabled ? (sectionCoord(tri.a, m_sectionAxis) * (cam.ortho ? 1.0 : invZ0)) : 0.0;
                const double sc1 = m_sectionEnabled ? (sectionCoord(tri.b, m_sectionAxis) * (cam.ortho ? 1.0 : invZ1)) : 0.0;
                const double sc2 = m_sectionEnabled ? (sectionCoord(tri.c, m_sectionAxis) * (cam.ortho ? 1.0 : invZ2)) : 0.0;

                const double invArea = 1.0 / area2;
                const double sgn = (area2 > 0.0) ? 1.0 : -1.0;

                for (int y = minY; y <= maxY; ++y) {
                    QRgb *row = reinterpret_cast<QRgb *>(m_rasterImage.scanLine(y));
                    const double py = y + 0.5;
                    for (int x = minX; x <= maxX; ++x) {
                        const double px = x + 0.5;
                        const double w0 = ((s2.x() - s1.x()) * (py - s1.y()) - (s2.y() - s1.y()) * (px - s1.x())) * sgn;
                        const double w1 = ((s0.x() - s2.x()) * (py - s2.y()) - (s0.y() - s2.y()) * (px - s2.x())) * sgn;
                        const double w2 = ((s1.x() - s0.x()) * (py - s0.y()) - (s1.y() - s0.y()) * (px - s0.x())) * sgn;
                        if (w0 < -0.01 || w1 < -0.01 || w2 < -0.01) continue;

                        const double b0 = w0 * std::abs(invArea);
                        const double b1 = w1 * std::abs(invArea);
                        const double b2 = w2 * std::abs(invArea);

                        const double zInterp = b0 * invZ0 + b1 * invZ1 + b2 * invZ2;
                        const float depth = cam.ortho ? static_cast<float>(zInterp) : static_cast<float>(1.0 / zInterp);
                        if (m_sectionEnabled) {
                            const double scInterp = (b0 * sc0 + b1 * sc1 + b2 * sc2) * (cam.ortho ? 1.0 : static_cast<double>(depth));
                            if (scInterp > m_sectionOffset) continue;
                        }

                        const size_t idx = static_cast<size_t>(y) * W + x;
                        if (isXray) {
                            const QRgb dst = row[x];
                            if (qAlpha(dst) == 0) {
                                row[x] = shadedRgb;
                                m_zBuffer[idx] = depth;
                                m_idBuffer[idx] = bIdx;
                            } else {
                                // Soft additive premultiplied blend for X-ray mode
                                const int nr = std::min(255, qRed(dst) / 2 + qRed(shadedRgb));
                                const int ng = std::min(255, qGreen(dst) / 2 + qGreen(shadedRgb));
                                const int nb = std::min(255, qBlue(dst) / 2 + qBlue(shadedRgb));
                                const int na = std::min(255, qAlpha(dst) / 2 + qAlpha(shadedRgb));
                                row[x] = qRgba(nr, ng, nb, na);
                                if (depth < m_zBuffer[idx]) {
                                    m_zBuffer[idx] = depth;
                                    m_idBuffer[idx] = bIdx;
                                }
                            }
                        } else if (depth < m_zBuffer[idx]) {
                            m_zBuffer[idx] = depth;
                            m_idBuffer[idx] = bIdx;
                            row[x] = shadedRgb;
                        }
                    }
                }
            }
        }
        painter->drawImage(QRectF(0.0, 0.0, W, H), m_rasterImage);
    }

    // Draw CAD crease edges (depth-tested against zBuffer when shaded)
    const bool drawEdges = (m_renderMode == QStringLiteral("shaded_edges") ||
                            m_renderMode == QStringLiteral("wireframe") ||
                            m_renderMode == QStringLiteral("xray"));
    if (drawEdges) {
        const bool depthTest = (m_renderMode == QStringLiteral("shaded_edges"));
        for (int bIdx = 0; bIdx < static_cast<int>(m_eval.bodies.size()); ++bIdx) {
            const MipoCad::Body &body = m_eval.bodies[bIdx];
            if (!body.visible) continue;
            const bool isSelected = (body.id == m_selectedBodyId) || (!m_selectedFeatureId.isEmpty() && body.featureId == m_selectedFeatureId);
            QColor edgeCol = isSelected
                ? QColor(245, 158, 11, 240)
                : (m_renderMode == QStringLiteral("wireframe")
                       ? (m_dark ? QColor(148, 197, 255, 210) : QColor(30, 64, 175, 200))
                       : (m_dark ? QColor(15, 23, 42, 205) : QColor(30, 41, 59, 175)));
            painter->setPen(QPen(edgeCol, isSelected ? 1.8 : 1.15));

            for (const MipoCad::EdgeSegment &seg : body.edges) {
                MipoCad::Vec3 ea = seg.a;
                MipoCad::Vec3 eb = seg.b;
                if (m_sectionEnabled) {
                    const double da = sectionCoord(ea, m_sectionAxis) - m_sectionOffset;
                    const double db = sectionCoord(eb, m_sectionAxis) - m_sectionOffset;
                    if (da > 0.0 && db > 0.0) continue;
                    if (da > 0.0 || db > 0.0) {
                        const double t = da / (da - db);
                        const MipoCad::Vec3 clipPt = ea + (eb - ea) * clampD(t, 0.0, 1.0);
                        if (da > 0.0) ea = clipPt;
                        else eb = clipPt;
                    }
                }
                QPointF pA, pB;
                double zA = 0.0, zB = 0.0;
                if (!projectPoint(cam, ea, pA, zA) || !projectPoint(cam, eb, pB, zB)) continue;
                if (depthTest) {
                    const QPointF mid = (pA + pB) * 0.5;
                    const int mx = static_cast<int>(mid.x());
                    const int my = static_cast<int>(mid.y());
                    if (mx >= 0 && mx < m_bufWidth && my >= 0 && my < m_bufHeight) {
                        const float zb = m_zBuffer[static_cast<size_t>(my) * m_bufWidth + mx];
                        const double zMid = 0.5 * (zA + zB);
                        if (std::isfinite(zb) && zMid > static_cast<double>(zb) + 1.8) continue;
                    }
                }
                painter->drawLine(pA, pB);
            }
        }
    }

    // Draw 3D Sketch wireframes
    if (m_showSketches) {
        for (const MipoCad::SketchVisual &sv : m_eval.sketches) {
            const bool isSel = (sv.id == m_selectedFeatureId || sv.id == m_activeSketchId);
            const MipoCad::PlaneFrame frame = MipoCad::planeFrameFor(sv.plane, sv.planeOffset);
            for (const MipoCad::SketchLoop &loop : sv.loops) {
                const bool isInner = (loop.role == QStringLiteral("inner"));
                QColor col = isSel ? QColor(245, 158, 11, 220)
                                   : (isInner ? QColor(251, 146, 60, 170) : QColor(56, 189, 248, 175));
                QPen pen(col, isSel ? 1.7 : 1.15, isInner ? Qt::DashLine : Qt::SolidLine);
                painter->setPen(pen);
                for (size_t i = 0; i < loop.pts.size(); ++i) {
                    const size_t j = (i + 1) % loop.pts.size();
                    QPointF sA, sB;
                    double zA, zB;
                    if (projectPoint(cam, MipoCad::mapSketchPoint(frame, loop.pts[i]), sA, zA) &&
                        projectPoint(cam, MipoCad::mapSketchPoint(frame, loop.pts[j]), sB, zB)) {
                        painter->drawLine(sA, sB);
                    }
                }
            }
        }
    }

    // Measure overlay
    if (m_measureMode && (m_hasPointA || m_hasPointB)) {
        QPointF sA, sB;
        double zA, zB;
        const bool okA = m_hasPointA && projectPoint(cam, m_pointA, sA, zA);
        const bool okB = m_hasPointB && projectPoint(cam, m_pointB, sB, zB);
        if (okA) {
            painter->setBrush(QColor(245, 158, 11));
            painter->setPen(QPen(Qt::white, 1.5));
            painter->drawEllipse(sA, 5.0, 5.0);
        }
        if (okB) {
            painter->setBrush(QColor(16, 185, 129));
            painter->setPen(QPen(Qt::white, 1.5));
            painter->drawEllipse(sB, 5.0, 5.0);
        }
        if (okA && okB) {
            painter->setPen(QPen(QColor(245, 158, 11), 2.0, Qt::DashLine));
            painter->drawLine(sA, sB);
            const double dist = (m_pointB - m_pointA).length();
            const QPointF mid = (sA + sB) * 0.5;
            const QString tag = QStringLiteral("%1 mm").arg(dist, 0, 'f', 2);
            QFont f = painter->font();
            f.setPixelSize(11);
            f.setBold(true);
            painter->setFont(f);
            const QRectF pill(mid.x() - 40, mid.y() - 24, 80, 20);
            painter->setBrush(QColor(15, 23, 42, 220));
            painter->setPen(QPen(QColor(245, 158, 11), 1.2));
            painter->drawRoundedRect(pill, 6, 6);
            painter->setPen(QColor(254, 243, 199));
            painter->drawText(pill, Qt::AlignCenter, tag);
        }
    }

    if (m_showOriginAxes) drawOriginTriad(painter, bounds);
    drawViewCube(painter, bounds);
}

void CadViewport::render2DSketch(QPainter *painter, const QRectF &bounds)
{
    painter->fillRect(bounds, m_dark ? QColor(12, 18, 30) : QColor(248, 250, 252));
    const MipoCad::SketchVisual *sv = findActiveSketch();

    // Determine nice grid spacing in pixels
    const double stepMm = std::max(1.0, m_sketchGridStep);
    const double minorPx = stepMm * m_skZoom;
    const double gridMm = minorPx < 8.0 ? stepMm * 5.0 : stepMm;
    const double halfW = (bounds.width() * 0.5) / m_skZoom;
    const double halfH = (bounds.height() * 0.5) / m_skZoom;
    const int minU = static_cast<int>(std::floor((m_skPanX - halfW) / gridMm));
    const int maxU = static_cast<int>(std::ceil((m_skPanX + halfW) / gridMm));
    const int minV = static_cast<int>(std::floor((m_skPanY - halfH) / gridMm));
    const int maxV = static_cast<int>(std::ceil((m_skPanY + halfH) / gridMm));

    const QColor minorCol = m_dark ? QColor(255, 255, 255, 14) : QColor(15, 23, 42, 14);
    const QColor majorCol = m_dark ? QColor(255, 255, 255, 32) : QColor(15, 23, 42, 34);
    for (int i = minU; i <= maxU; ++i) {
        const double u = i * gridMm;
        const double sx = sketch2DToScreen({u, 0.0}).x();
        const bool major = (i % 5 == 0);
        painter->setPen(QPen(major ? majorCol : minorCol, 1.0));
        painter->drawLine(QPointF(sx, 0.0), QPointF(sx, bounds.height()));
    }
    for (int j = minV; j <= maxV; ++j) {
        const double v = j * gridMm;
        const double sy = sketch2DToScreen({0.0, v}).y();
        const bool major = (j % 5 == 0);
        painter->setPen(QPen(major ? majorCol : minorCol, 1.0));
        painter->drawLine(QPointF(0.0, sy), QPointF(bounds.width(), sy));
    }

    // Axes
    const QPointF originScr = sketch2DToScreen({0.0, 0.0});
    painter->setPen(QPen(QColor(239, 68, 68, 175), 1.6));
    painter->drawLine(QPointF(0.0, originScr.y()), QPointF(bounds.width(), originScr.y()));
    painter->setPen(QPen(QColor(34, 197, 94, 175), 1.6));
    painter->drawLine(QPointF(originScr.x(), 0.0), QPointF(originScr.x(), bounds.height()));
    painter->setBrush(QColor(245, 158, 11));
    painter->setPen(QPen(Qt::white, 1.2));
    painter->drawEllipse(originScr, 4.0, 4.0);

    // Draw sketch loops and dimension labels
    if (sv) {
        for (size_t i = 0; i < sv->loops.size(); ++i) {
            const MipoCad::SketchLoop &loop = sv->loops[i];
            if (loop.pts.size() < 3) continue;
            const bool isSelected = (loop.entityId == m_selectedSketchEntityId);
            const bool isInner = (loop.role == QStringLiteral("inner"));

            QPainterPath path;
            path.moveTo(sketch2DToScreen(loop.pts[0]));
            QPointF centroid(0.0, 0.0);
            double minX = loop.pts[0].x(), maxX = loop.pts[0].x();
            double minY = loop.pts[0].y(), maxY = loop.pts[0].y();
            for (size_t k = 0; k < loop.pts.size(); ++k) {
                centroid += loop.pts[k];
                minX = std::min(minX, loop.pts[k].x());
                maxX = std::max(maxX, loop.pts[k].x());
                minY = std::min(minY, loop.pts[k].y());
                maxY = std::max(maxY, loop.pts[k].y());
                if (k > 0) path.lineTo(sketch2DToScreen(loop.pts[k]));
            }
            path.closeSubpath();
            centroid /= static_cast<double>(loop.pts.size());
            const double spanW = maxX - minX;
            const double spanH = maxY - minY;
            const double firstRad = std::hypot(loop.pts[0].x() - centroid.x(), loop.pts[0].y() - centroid.y());

            const QColor stroke = isSelected
                ? QColor(245, 158, 11)
                : (isInner ? QColor(251, 146, 60) : QColor(56, 189, 248));
            const QColor fill = isInner
                ? QColor(251, 146, 60, 28)
                : QColor(56, 189, 248, isSelected ? 52 : 34);
            painter->setBrush(fill);
            painter->setPen(QPen(stroke, isSelected ? 2.4 : 1.7, isInner ? Qt::DashLine : Qt::SolidLine));
            painter->drawPath(path);

            // Vertices / center handle
            const QPointF cScr = sketch2DToScreen(centroid);
            painter->setBrush(stroke);
            painter->drawEllipse(cScr, 3.5, 3.5);

            // Dimension badge from matching entity metadata & evaluated 2D loop bounds
            if (i < static_cast<size_t>(sv->entities.size())) {
                const QVariantMap ent = sv->entities[static_cast<int>(i)].toMap();
                const QString kind = ent.value(QStringLiteral("kind")).toString().toLower();
                QString badgeText;
                if (kind == QStringLiteral("rect")) {
                    badgeText = QStringLiteral("%1 × %2").arg(spanW, 0, 'f', 1).arg(spanH, 0, 'f', 1);
                } else if (kind == QStringLiteral("circle")) {
                    badgeText = QStringLiteral("Ø%1").arg(firstRad * 2.0, 0, 'f', 1);
                } else if (kind == QStringLiteral("slot")) {
                    badgeText = QStringLiteral("L%1×W%2").arg(std::max(spanW, spanH), 0, 'f', 1).arg(std::min(spanW, spanH), 0, 'f', 1);
                } else if (kind == QStringLiteral("polygon")) {
                    badgeText = mipoTr(QStringLiteral("%1边形 R%2")).arg(static_cast<int>(loop.pts.size())).arg(firstRad, 0, 'f', 1);
                }
                if (ent.value(QStringLiteral("centered"), false).toBool()) badgeText += mipoTr(QStringLiteral(" [居中]"));
                if (ent.value(QStringLiteral("equal"), false).toBool()) badgeText += mipoTr(QStringLiteral(" [等边]"));

                if (!badgeText.isEmpty()) {
                    QFont f = painter->font();
                    f.setPixelSize(11);
                    painter->setFont(f);
                    const QRectF tr(cScr.x() - 64, cScr.y() + 8, 128, 20);
                    painter->setPen(m_dark ? QColor(226, 232, 240) : QColor(15, 23, 42));
                    painter->drawText(tr, Qt::AlignCenter, badgeText);
                }
            }
        }
    }

    // Live drawing preview
    if (m_skDrawing && m_sketchTool != QStringLiteral("select")) {
        painter->setPen(QPen(QColor(245, 158, 11), 2.0, Qt::DashLine));
        painter->setBrush(QColor(245, 158, 11, 30));
        if (m_sketchTool == QStringLiteral("rect")) {
            const QRectF r(sketch2DToScreen(m_skStart2D), sketch2DToScreen(m_skCursor2D));
            painter->drawRect(r.normalized());
        } else if (m_sketchTool == QStringLiteral("circle") || m_sketchTool == QStringLiteral("polygon")) {
            const double radMm = std::hypot(m_skCursor2D.x() - m_skStart2D.x(), m_skCursor2D.y() - m_skStart2D.y());
            const QPointF cScr = sketch2DToScreen(m_skStart2D);
            const double radPx = radMm * m_skZoom;
            painter->drawEllipse(cScr, radPx, radPx);
        } else if (m_sketchTool == QStringLiteral("slot")) {
            painter->drawLine(sketch2DToScreen(m_skStart2D), sketch2DToScreen(m_skCursor2D));
        }
    }

    if (m_sketchTool == QStringLiteral("polyline") && !m_polylineDraft.empty()) {
        painter->setPen(QPen(QColor(245, 158, 11), 2.0));
        for (size_t i = 0; i + 1 < m_polylineDraft.size(); ++i) {
            painter->drawLine(sketch2DToScreen(m_polylineDraft[i]), sketch2DToScreen(m_polylineDraft[i + 1]));
        }
        painter->setPen(QPen(QColor(245, 158, 11, 160), 1.5, Qt::DashLine));
        painter->drawLine(sketch2DToScreen(m_polylineDraft.back()), sketch2DToScreen(m_skCursor2D));
        for (const QPointF &pt : m_polylineDraft) {
            painter->setBrush(QColor(245, 158, 11));
            painter->drawEllipse(sketch2DToScreen(pt), 4.0, 4.0);
        }
    }

    // Cursor coordinate badge
    QFont f = painter->font();
    f.setPixelSize(11);
    painter->setFont(f);
    const QString planeName = sv ? sv->plane : QStringLiteral("XY");
    const QString coordStr = mipoTr(QStringLiteral("%1 平面 · U: %2 mm  V: %3 mm%4"))
                                 .arg(planeName)
                                 .arg(m_skCursor2D.x(), 0, 'f', 1)
                                 .arg(m_skCursor2D.y(), 0, 'f', 1)
                                 .arg(m_snapToGrid ? mipoTr(QStringLiteral(" [吸附]")) : QString());
    const QRectF hud(14, bounds.height() - 34, 290, 22);
    painter->setBrush(m_dark ? QColor(15, 23, 42, 210) : QColor(255, 255, 255, 230));
    painter->setPen(m_dark ? QColor(51, 65, 85) : QColor(203, 213, 225));
    painter->drawRoundedRect(hud, 6, 6);
    painter->setPen(m_dark ? QColor(226, 232, 240) : QColor(15, 23, 42));
    painter->drawText(hud.adjusted(8, 0, -8, 0), Qt::AlignVCenter | Qt::AlignLeft, coordStr);
}

void CadViewport::drawOriginTriad(QPainter *painter, const QRectF &bounds) const
{
    const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, bounds.width(), bounds.height(), m_orthographic);
    const QPointF center(42.0, bounds.height() - 42.0);
    constexpr double kLen = 24.0;
    const struct AxisDef {
        MipoCad::Vec3 vec;
        QColor color;
        const char *label;
    } axes[3] = {
        {{1, 0, 0}, QColor(239, 68, 68), "X"},
        {{0, 1, 0}, QColor(34, 197, 94), "Y"},
        {{0, 0, 1}, QColor(59, 130, 246), "Z"},
    };
    QFont f = painter->font();
    f.setPixelSize(11);
    f.setBold(true);
    painter->setFont(f);
    for (const AxisDef &a : axes) {
        const double sx = a.vec.dot(cam.right);
        const double sy = a.vec.dot(cam.up);
        const QPointF tip(center.x() + sx * kLen, center.y() - sy * kLen);
        painter->setPen(QPen(a.color, 2.0, Qt::SolidLine, Qt::RoundCap));
        painter->drawLine(center, tip);
        painter->drawText(QRectF(tip.x() - 8, tip.y() - 8, 16, 16), Qt::AlignCenter, QString::fromLatin1(a.label));
    }
}

void CadViewport::drawViewCube(QPainter *painter, const QRectF &bounds)
{
    m_viewCubeHits.clear();
    const CameraBasis cam = computeCamera(m_yawDeg, m_pitchDeg, m_distance, m_target, bounds.width(), bounds.height(), true);
    const QPointF c(bounds.width() - 56.0, 56.0);
    constexpr double kR = 20.0;

    // Project rotating 3D orientation cube faces
    struct FaceDef {
        MipoCad::Vec3 normal;
        std::array<MipoCad::Vec3, 4> corners;
        QString label;
        QString preset;
    };
    const std::array<FaceDef, 6> faces{{
        {{0, -1, 0}, {{{-1, -1, -1}, {1, -1, -1}, {1, -1, 1}, {-1, -1, 1}}}, mipoTr(QStringLiteral("前")), QStringLiteral("front")},
        {{0, 1, 0}, {{{1, 1, -1}, {-1, 1, -1}, {-1, 1, 1}, {1, 1, 1}}}, mipoTr(QStringLiteral("后")), QStringLiteral("back")},
        {{1, 0, 0}, {{{1, -1, -1}, {1, 1, -1}, {1, 1, 1}, {1, -1, 1}}}, mipoTr(QStringLiteral("右")), QStringLiteral("right")},
        {{-1, 0, 0}, {{{-1, 1, -1}, {-1, -1, -1}, {-1, -1, 1}, {-1, 1, 1}}}, mipoTr(QStringLiteral("左")), QStringLiteral("left")},
        {{0, 0, 1}, {{{-1, -1, 1}, {1, -1, 1}, {1, 1, 1}, {-1, 1, 1}}}, mipoTr(QStringLiteral("顶")), QStringLiteral("top")},
        {{0, 0, -1}, {{{-1, 1, -1}, {1, 1, -1}, {1, -1, -1}, {-1, -1, -1}}}, mipoTr(QStringLiteral("底")), QStringLiteral("bottom")},
    }};

    QFont f = painter->font();
    f.setPixelSize(11);
    f.setBold(true);
    painter->setFont(f);

    for (const FaceDef &face : faces) {
        const double depth = face.normal.dot(-cam.forward);
        if (depth <= 0.05) continue;
        QPolygonF poly;
        QPointF avg(0, 0);
        for (const MipoCad::Vec3 &pt : face.corners) {
            const QPointF p(c.x() + pt.dot(cam.right) * kR, c.y() - pt.dot(cam.up) * kR);
            poly << p;
            avg += p;
        }
        avg /= 4.0;
        const int shade = m_dark ? static_cast<int>(38 + depth * 32) : static_cast<int>(215 + depth * 35);
        painter->setBrush(QColor(shade, shade + 6, shade + 16, 225));
        painter->setPen(QPen(m_dark ? QColor(148, 163, 184, 150) : QColor(100, 116, 139, 170), 1.1));
        painter->drawPolygon(poly);
        painter->setPen(m_dark ? QColor(241, 245, 249) : QColor(15, 23, 42));
        painter->drawText(QRectF(avg.x() - 12, avg.y() - 9, 24, 18), Qt::AlignCenter, face.label);
        m_viewCubeHits.push_back({poly.boundingRect(), face.preset});
    }

    // Small Isometric quick button just beneath ViewCube
    const QRectF isoRect(c.x() - 22.0, c.y() + 31.0, 44.0, 18.0);
    painter->setBrush(m_dark ? QColor(30, 41, 59, 215) : QColor(255, 255, 255, 230));
    painter->setPen(QPen(m_dark ? QColor(71, 85, 105) : QColor(203, 213, 225), 1.0));
    painter->drawRoundedRect(isoRect, 5, 5);
    f.setPixelSize(10);
    painter->setFont(f);
    painter->setPen(m_dark ? QColor(245, 158, 11) : QColor(180, 83, 9));
    painter->drawText(isoRect, Qt::AlignCenter, mipoTr(QStringLiteral("等轴")));
    m_viewCubeHits.push_back({isoRect, QStringLiteral("iso")});
}

// ---------- Mouse & Wheel Events ----------

