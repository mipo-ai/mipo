#pragma once

#include <QObject>
#include <QVariantMap>

class ThemeManager final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString mode READ mode WRITE setMode NOTIFY themeChanged)
    Q_PROPERTY(bool dark READ dark NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap colors READ colors NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap graphTokens READ graphTokens NOTIFY themeChanged)
    Q_PROPERTY(bool reducedMotion READ reducedMotion NOTIFY themeChanged)
    Q_PROPERTY(bool systemReducedMotion READ systemReducedMotion NOTIFY themeChanged)
    Q_PROPERTY(bool reducedMotionPreference READ reducedMotionPreference WRITE setReducedMotionPreference NOTIFY themeChanged)
    Q_PROPERTY(qreal graphRotationSpeed READ graphRotationSpeed WRITE setGraphRotationSpeed NOTIFY themeChanged)

public:
    explicit ThemeManager(QObject *parent = nullptr);

    QString mode() const { return m_mode; }
    bool dark() const { return m_dark; }
    QVariantMap colors() const { return m_colors; }
    QVariantMap graphTokens() const { return m_graphTokens; }
    bool reducedMotion() const { return m_reducedMotion; }
    bool systemReducedMotion() const { return m_systemReducedMotion; }
    bool reducedMotionPreference() const { return m_reducedMotionPreference; }
    qreal graphRotationSpeed() const { return m_graphRotationSpeed; }

    void setMode(const QString &mode);
    void setReducedMotionPreference(bool enabled);
    void setGraphRotationSpeed(qreal speed);
    Q_INVOKABLE QString graphKindColor(const QString &kind) const;

signals:
    void themeChanged();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    void refresh();
    QString m_mode = QStringLiteral("system");
    bool m_dark = true;
    bool m_systemReducedMotion = false;
    bool m_reducedMotionPreference = false;
    bool m_reducedMotion = false;
    qreal m_graphRotationSpeed = 1.0;
    QVariantMap m_colors;
    QVariantMap m_graphTokens;
};
