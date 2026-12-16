#include "theme.h"
#include "accessibility.h"

#include <QGuiApplication>
#include <QEvent>
#include <QPalette>
#include <QSettings>
#include <QStyleHints>

ThemeManager::ThemeManager(QObject *parent) : QObject(parent) {
    QSettings settings;
    m_mode = settings.value(QStringLiteral("appearance/theme"), QStringLiteral("dark")).toString();
    if (m_mode != QStringLiteral("system") && m_mode != QStringLiteral("light") && m_mode != QStringLiteral("dark"))
        m_mode = QStringLiteral("dark");
    m_systemReducedMotion = systemPrefersReducedMotion();
    m_reducedMotionPreference = settings.value(QStringLiteral("accessibility/reducedMotion"), false).toBool();
    const qreal savedSpeed = settings.value(QStringLiteral("graph/rotationSpeed"), 1.0).toReal();
    m_graphRotationSpeed = qRound(qBound<qreal>(0.2, savedSpeed > 0.0 ? savedSpeed : 1.0, 3.0) * 100.0) / 100.0;
    observeSystemReducedMotion(this, [this](bool enabled) {
        if (m_systemReducedMotion == enabled) return;
        m_systemReducedMotion = enabled;
        refresh();
    });
    connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this,
            [this](Qt::ColorScheme) { refresh(); });
    qGuiApp->installEventFilter(this);
    refresh();
}

bool ThemeManager::eventFilter(QObject *watched, QEvent *event) {
    if (watched == qGuiApp && event->type() == QEvent::ApplicationPaletteChange) refresh();
    return QObject::eventFilter(watched, event);
}

void ThemeManager::setMode(const QString &mode) {
    if (mode != QStringLiteral("system") && mode != QStringLiteral("light") && mode != QStringLiteral("dark"))
        return;
    if (m_mode == mode) return;
    m_mode = mode;
    QSettings().setValue(QStringLiteral("appearance/theme"), m_mode);
    refresh();
}

void ThemeManager::setReducedMotionPreference(bool enabled) {
    if (m_reducedMotionPreference == enabled) return;
    m_reducedMotionPreference = enabled;
    QSettings().setValue(QStringLiteral("accessibility/reducedMotion"), enabled);
    refresh();
}

void ThemeManager::setGraphRotationSpeed(qreal speed) {
    const qreal clamped = qRound(qBound<qreal>(0.2, speed, 3.0) * 100.0) / 100.0;
    if (qFuzzyCompare(m_graphRotationSpeed, clamped)) return;
    m_graphRotationSpeed = clamped;
    QSettings().setValue(QStringLiteral("graph/rotationSpeed"), m_graphRotationSpeed);
    refresh();
}

QString ThemeManager::graphKindColor(const QString &kind) const {
    QString normalized = kind.trimmed().toLower();
    if (normalized == QStringLiteral("case")) normalized = QStringLiteral("task");
    else if (normalized == QStringLiteral("handoff")) normalized = QStringLiteral("workflow");
    else if (normalized == QStringLiteral("fact") || normalized == QStringLiteral("decision")
             || normalized == QStringLiteral("preference")) normalized = QStringLiteral("knowledge");
    if (!m_graphTokens.contains(normalized)) normalized = QStringLiteral("unknown");
    return m_graphTokens.value(normalized, m_graphTokens.value(QStringLiteral("unknown"))).toString();
}

void ThemeManager::refresh() {
    bool dark = m_dark;
    if (m_mode == QStringLiteral("light")) dark = false;
    else if (m_mode == QStringLiteral("dark")) dark = true;
    else {
        const Qt::ColorScheme scheme = QGuiApplication::styleHints()->colorScheme();
        if (scheme == Qt::ColorScheme::Dark) dark = true;
        else if (scheme == Qt::ColorScheme::Light) dark = false;
        else dark = QGuiApplication::palette().color(QPalette::Window).lightness() < 128;
    }
    const bool reducedMotion = m_systemReducedMotion || m_reducedMotionPreference;
    const QVariantMap next = dark ? QVariantMap{
        {"canvas", "#070B16"}, {"canvasTop", "#0C1326"}, {"canvasBottom", "#050811"},
        {"chrome", "#090E1D"}, {"chromeGlow", "#162040"}, {"sidebar", "#090E1C"},
        {"surface", "#0E1529"}, {"surfaceRaised", "#131C35"}, {"surfaceElevated", "#182342"}, {"surfaceMuted", "#141D36"},
        {"cardHighlight", "#1F2D52"}, {"input", "#0B1122"}, {"inputFocus", "#111A33"},
        {"hover", "#1A2544"}, {"active", "#223059"},
        {"border", "#202C4D"}, {"borderSubtle", "#161F38"}, {"borderStrong", "#314372"},
        {"windowBorder", "#334574"}, {"windowBorderInactive", "#202C4D"}, {"windowInnerHighlight", "#18ffffff"},
        {"text", "#F3F6FE"}, {"textSecondary", "#CBD5EC"}, {"muted", "#8A99BC"}, {"faint", "#6F80A8"},
        {"accent", "#6382FF"}, {"accentHover", "#7B97FF"}, {"accentText", "#C4D4FF"},
        {"accentSurface", "#141D3D"}, {"accentSurfaceStrong", "#1C2A57"}, {"accentBorder", "#3B529E"},
        {"accentSolid", "#4F6EF7"}, {"accentOnSolid", "#FFFFFF"},
        {"brandGradientStart", "#11182E"}, {"brandGradientEnd", "#253B7A"}, {"brandGlow", "#F5C469"},
        {"info", "#68A8FF"}, {"infoSurface", "#101E38"}, {"infoBorder", "#2B4E8A"},
        {"purple", "#8E95FF"}, {"purpleSurface", "#181A3D"}, {"purpleBorder", "#484E9C"},
        {"success", "#42C49E"}, {"successSurface", "#0F2426"}, {"successBorder", "#25665C"},
        {"warning", "#F5C469"}, {"warningSurface", "#241D14"}, {"warningBorder", "#7A5D28"},
        {"danger", "#E86A7D"}, {"dangerText", "#FFB5C0"},
        {"dangerSurface", "#281520"}, {"dangerBorder", "#7D3045"},
        {"badgeNeutral", "#141D36"}, {"badgeNeutralBorder", "#26345C"},
        {"scrollbar", "#273459"}, {"scrollbarHover", "#3B4D7D"},
        {"shadow", "#a0000000"}, {"overlay", "#c4050812"}
    } : QVariantMap{
        {"canvas", "#F3F6FC"}, {"canvasTop", "#F8FAFF"}, {"canvasBottom", "#EBF0FA"},
        {"chrome", "#FFFFFF"}, {"chromeGlow", "#EDF2FC"}, {"sidebar", "#F6F8FD"},
        {"surface", "#FFFFFF"}, {"surfaceRaised", "#F7F9FE"}, {"surfaceElevated", "#EEF2FA"}, {"surfaceMuted", "#EDF1FA"},
        {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
        {"hover", "#E8EEFA"}, {"active", "#DCE5F7"},
        {"border", "#DDE4F2"}, {"borderSubtle", "#E9EEF8"}, {"borderStrong", "#C2CEE6"},
        {"windowBorder", "#B0BDD6"}, {"windowBorderInactive", "#CAD4E6"}, {"windowInnerHighlight", "#70ffffff"},
        {"text", "#0F172A"}, {"textSecondary", "#36425C"}, {"muted", "#61708F"}, {"faint", "#8795B3"},
        {"accent", "#3D5AF1"}, {"accentHover", "#2F4AE0"}, {"accentText", "#2B44C4"},
        {"accentSurface", "#EDF1FF"}, {"accentSurfaceStrong", "#DDE5FF"}, {"accentBorder", "#A8B9F8"},
        {"accentSolid", "#3D5AF1"}, {"accentOnSolid", "#FFFFFF"},
        {"brandGradientStart", "#4A409C"}, {"brandGradientEnd", "#245DBB"}, {"brandGlow", "#B87A14"},
        {"info", "#2B6BE0"}, {"infoSurface", "#EBF3FF"}, {"infoBorder", "#A5C6FA"},
        {"purple", "#5A5CE0"}, {"purpleSurface", "#EFEFFF"}, {"purpleBorder", "#BBBDF5"},
        {"success", "#1D8A6B"}, {"successSurface", "#E8F7F2"}, {"successBorder", "#9BD6C4"},
        {"warning", "#B87A14"}, {"warningSurface", "#FDF5E4"}, {"warningBorder", "#E6C682"},
        {"danger", "#C83E52"}, {"dangerText", "#A42C3E"},
        {"dangerSurface", "#FCECEF"}, {"dangerBorder", "#E8AEB7"},
        {"badgeNeutral", "#EDF1FA"}, {"badgeNeutralBorder", "#D2DBEE"},
        {"scrollbar", "#C5D0E6"}, {"scrollbarHover", "#9FAFD1"},
        {"shadow", "#260f172a"}, {"overlay", "#7a0a1020"}
    };
    const qreal rotationSpeed = (dark ? 0.08 : 0.06) * m_graphRotationSpeed;
    const QVariantMap graph = dark ? QVariantMap{
        {"dark", true}, {"reducedMotion", reducedMotion}, {"rotationSpeed", rotationSpeed},
        {"focusDurationMs", 850}, {"hoverDurationMs", 180}, {"selectionDurationMs", 280},
        {"background", "#060A16"}, {"backgroundCenter", "#0F1836"},
        {"surface", "#0E1529"}, {"surfaceHover", "#172240"}, {"border", "#25345C"},
        {"textPrimary", "#F3F6FE"}, {"textSecondary", "#95A4C8"}, {"accent", "#6C8BFF"},
        {"selectedRing", "#F5C469"}, {"tooltipBackground", "#101830"}, {"line", "#6E82B4"},
        {"particle", "#7C97FF"}, {"core", "#F5C469"}, {"neutral", "#8A99BC"},
        {"unknown", "#8A99BC"},
        {"task", "#F5C469"}, {"experience", "#8E95FF"}, {"skill", "#68A8FF"},
        {"evidence", "#E86A7D"}, {"knowledge", "#42C49E"}, {"workflow", "#5B7CFA"}
    } : QVariantMap{
        {"dark", false}, {"reducedMotion", reducedMotion}, {"rotationSpeed", rotationSpeed},
        {"focusDurationMs", 650}, {"hoverDurationMs", 150}, {"selectionDurationMs", 220},
        {"background", "#F5F8FE"}, {"backgroundCenter", "#EBF1FC"},
        {"surface", "#FFFFFF"}, {"surfaceHover", "#EEF3FC"}, {"border", "#D8E2F2"},
        {"textPrimary", "#131D33"}, {"textSecondary", "#5E6E8E"}, {"accent", "#3D5AF1"},
        {"selectedRing", "#B87A14"}, {"tooltipBackground", "#FFFFFF"}, {"line", "#7D8FB0"},
        {"particle", "#8FA4CC"}, {"core", "#3D5AF1"}, {"neutral", "#61708F"},
        {"unknown", "#61708F"},
        {"task", "#B87A14"}, {"experience", "#5A5CE0"}, {"skill", "#2B6BE0"},
        {"evidence", "#C83E52"}, {"knowledge", "#1D8A6B"}, {"workflow", "#3D5AF1"}
    };
    if (m_dark == dark && m_colors == next && m_graphTokens == graph && m_reducedMotion == reducedMotion) return;
    m_dark = dark;
    m_colors = next;
    m_graphTokens = graph;
    m_reducedMotion = reducedMotion;
    emit themeChanged();
}
