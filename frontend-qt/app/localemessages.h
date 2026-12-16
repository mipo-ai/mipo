#pragma once

#include <QString>
#include <QVariantMap>

namespace LocaleMessages {

QString translateMessage(const QString &language, const QString &code, const QString &rawMessage);
QVariantMap settingsCatalogPatch(const QString &language);

} // namespace LocaleMessages
