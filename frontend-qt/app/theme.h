#pragma once

#include <QObject>
#include <QVariantMap>

class ThemeManager final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString mode READ mode WRITE setMode NOTIFY themeChanged)
    Q_PROPERTY(bool dark READ dark NOTIFY themeChanged)
    Q_PROPERTY(QString stylePreset READ stylePreset WRITE setStylePreset NOTIFY themeChanged)
    Q_PROPERTY(QString homeLayout READ homeLayout WRITE setHomeLayout NOTIFY themeChanged)
    Q_PROPERTY(bool usesLeftRail READ usesLeftRail NOTIFY themeChanged)
    Q_PROPERTY(bool sidebarCollapsed READ sidebarCollapsed WRITE setSidebarCollapsed NOTIFY themeChanged)
    Q_PROPERTY(bool showHomeBranchPulse READ showHomeBranchPulse WRITE setShowHomeBranchPulse NOTIFY themeChanged)
    Q_PROPERTY(QString startupPage READ startupPage WRITE setStartupPage NOTIFY themeChanged)
    Q_PROPERTY(int cardRadius READ cardRadius NOTIFY themeChanged)
    Q_PROPERTY(int buttonRadius READ buttonRadius NOTIFY themeChanged)
    Q_PROPERTY(qreal cardBorderWidth READ cardBorderWidth NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap colors READ colors NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap styleTokens READ styleTokens NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap graphTokens READ graphTokens NOTIFY themeChanged)
    Q_PROPERTY(QVariantList pluginThemes READ pluginThemes NOTIFY themeChanged)
    Q_PROPERTY(bool reducedMotion READ reducedMotion NOTIFY themeChanged)
    Q_PROPERTY(bool systemReducedMotion READ systemReducedMotion NOTIFY themeChanged)
    Q_PROPERTY(bool reducedMotionPreference READ reducedMotionPreference WRITE setReducedMotionPreference NOTIFY themeChanged)
    Q_PROPERTY(qreal graphRotationSpeed READ graphRotationSpeed WRITE setGraphRotationSpeed NOTIFY themeChanged)

public:
    explicit ThemeManager(QObject *parent = nullptr);

    QString mode() const { return m_mode; }
    bool dark() const { return m_dark; }
    QString stylePreset() const { return m_stylePreset; }
    QString homeLayout() const { return m_homeLayout; }
    bool usesLeftRail() const;
    bool sidebarCollapsed() const { return m_sidebarCollapsed; }
    bool showHomeBranchPulse() const { return m_showHomeBranchPulse; }
    QString startupPage() const { return m_startupPage; }
    int cardRadius() const { return m_cardRadius; }
    int buttonRadius() const { return m_buttonRadius; }
    qreal cardBorderWidth() const { return m_cardBorderWidth; }
    QVariantMap colors() const { return m_colors; }
    QVariantMap styleTokens() const { return m_styleTokens; }
    QVariantMap graphTokens() const { return m_graphTokens; }
    QVariantList pluginThemes() const { return m_pluginThemes; }
    bool reducedMotion() const { return m_reducedMotion; }
    bool systemReducedMotion() const { return m_systemReducedMotion; }
    bool reducedMotionPreference() const { return m_reducedMotionPreference; }
    qreal graphRotationSpeed() const { return m_graphRotationSpeed; }

    void setMode(const QString &mode);
    void setStylePreset(const QString &preset);
    Q_INVOKABLE void applyStylePreset(const QString &preset);
    void setHomeLayout(const QString &layout);
    void setSidebarCollapsed(bool collapsed);
    void setShowHomeBranchPulse(bool visible);
    void setStartupPage(const QString &page);
    void setReducedMotionPreference(bool enabled);
    void setGraphRotationSpeed(qreal speed);
    Q_INVOKABLE void resetAppearanceDefaults();
    Q_INVOKABLE QString graphKindColor(const QString &kind) const;
    Q_INVOKABLE void registerPluginThemes(const QVariantList &themes);

signals:
    void themeChanged();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    void refresh();
    bool isValidPresetId(const QString &preset) const;
    QString m_mode = QStringLiteral("system");
    bool m_dark = true;
    QString m_stylePreset = QStringLiteral("apple_studio");
    QString m_homeLayout = QStringLiteral("dock_island");
    bool m_sidebarCollapsed = false;
    bool m_showHomeBranchPulse = true;
    QString m_startupPage = QStringLiteral("platform.home");
    int m_cardRadius = 14;
    int m_buttonRadius = 9;
    qreal m_cardBorderWidth = 1.0;
    bool m_systemReducedMotion = false;
    bool m_reducedMotionPreference = false;
    bool m_reducedMotion = false;
    qreal m_graphRotationSpeed = 1.0;
    QVariantMap m_colors;
    QVariantMap m_styleTokens;
    QVariantMap m_graphTokens;
    QVariantList m_pluginThemes;
};
