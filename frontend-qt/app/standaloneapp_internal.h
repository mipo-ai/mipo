#pragma once

#include <QString>
#include <QVariantMap>

namespace StandaloneAppInternal {

inline QVariantMap makeError(const QString &code, const QString &message)
{
    return {
        {QStringLiteral("ok"), false},
        {QStringLiteral("code"), code},
        {QStringLiteral("message"), message},
    };
}

} // namespace StandaloneAppInternal
