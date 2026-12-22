#pragma once

#include <QObject>
#include <QVariantList>
#include <QVariantMap>

class MipoTranslator;

class LocaleManager final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString language READ language WRITE setLanguage NOTIFY languageChanged)
    Q_PROPERTY(bool followsSystemLanguage READ followsSystemLanguage NOTIFY languageChanged)
    Q_PROPERTY(QVariantMap catalog READ catalog NOTIFY languageChanged)

public:
    explicit LocaleManager(QObject *parent = nullptr);
    ~LocaleManager() override;

    QString language() const { return m_language; }
    bool followsSystemLanguage() const { return m_followsSystemLanguage; }
    QVariantMap catalog() const;
    Q_INVOKABLE void setLanguage(const QString &language);
    Q_INVOKABLE QVariantList supportedLanguages() const;
    Q_INVOKABLE QString t(const QString &source) const;
    Q_INVOKABLE QString translateMessage(const QString &code, const QString &rawMessage = QString()) const;
    Q_INVOKABLE QString translateText(const QString &rawMessage) const;
    Q_INVOKABLE bool registerAppTranslations(const QString &appId,
                                             const QString &appDir,
                                             const QString &i18nRelDir = QStringLiteral("i18n"));
    Q_INVOKABLE void unregisterAppTranslations(const QString &appId);
    Q_INVOKABLE void syncAppTranslations(const QVariantList &installedApps);

signals:
    void languageChanged();

private:
    void syncTranslator();

    QString m_language;
    bool m_followsSystemLanguage = true;
    MipoTranslator *m_translator = nullptr;
};
