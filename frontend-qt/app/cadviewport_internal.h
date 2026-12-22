#pragma once

#include "cadviewport.h"

#include <QPointF>
#include <QString>

#include <algorithm>
#include <cmath>

namespace MipoCadViewInternal {

constexpr double kPi = 3.14159265358979323846;
constexpr double kFovDeg = 38.0;

inline double clampD(double v, double lo, double hi)
{
    return std::max(lo, std::min(hi, v));
}

struct CameraBasis {
    MipoCad::Vec3 pos;
    MipoCad::Vec3 right;
    MipoCad::Vec3 up;
    MipoCad::Vec3 forward;
    double focal = 800.0;
    double orthoScale = 3.0;
    double cx = 400.0;
    double cy = 300.0;
    bool ortho = false;
};

inline CameraBasis computeCamera(double yawDeg, double pitchDeg, double distance,
                                 const MipoCad::Vec3 &target, double width, double height, bool ortho)
{
    const double yaw = yawDeg * kPi / 180.0;
    const double pitch = clampD(pitchDeg, -89.4, 89.4) * kPi / 180.0;

    const MipoCad::Vec3 dirFromTarget{
        std::cos(pitch) * std::cos(yaw),
        std::cos(pitch) * std::sin(yaw),
        std::sin(pitch)
    };
    const MipoCad::Vec3 pos = target + dirFromTarget * distance;
    const MipoCad::Vec3 forward = (-dirFromTarget).normalized();
    const MipoCad::Vec3 worldUp{0.0, 0.0, 1.0};
    MipoCad::Vec3 right = forward.cross(worldUp).normalized();
    if (right.lengthSquared() < 1e-8) {
        right = MipoCad::Vec3{1.0, 0.0, 0.0};
    }
    const MipoCad::Vec3 up = right.cross(forward).normalized();

    const double tanHalf = std::tan((kFovDeg * 0.5) * kPi / 180.0);
    const double h = std::max(1.0, height);
    const double focal = (h * 0.5) / tanHalf;
    const double orthoScale = (h * 0.5) / (std::max(5.0, distance) * tanHalf);
    return {pos, right, up, forward, focal, orthoScale, width * 0.5, height * 0.5, ortho};
}

inline bool projectPoint(const CameraBasis &cam, const MipoCad::Vec3 &wp, QPointF &screenOut, double &zOut)
{
    const MipoCad::Vec3 d = wp - cam.pos;
    const double vx = d.dot(cam.right);
    const double vy = d.dot(cam.up);
    const double vz = d.dot(cam.forward);
    if (!cam.ortho && vz <= 0.35) return false;
    const double s = cam.ortho ? cam.orthoScale : (cam.focal / vz);
    screenOut = QPointF(cam.cx + vx * s, cam.cy - vy * s);
    zOut = vz;
    return true;
}

inline double sectionCoord(const MipoCad::Vec3 &p, const QString &axis)
{
    if (axis == QStringLiteral("X")) return p.x;
    if (axis == QStringLiteral("Y")) return p.y;
    return p.z;
}

} // namespace MipoCadViewInternal
