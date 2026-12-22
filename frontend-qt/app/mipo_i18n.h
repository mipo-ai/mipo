#pragma once

#include <QCoreApplication>
#include <QString>

inline QString mipoCurrentLanguage()
{
    const QString lang = QCoreApplication::translate("MipoMeta", "__lang__");
    return (lang.isEmpty() || lang == QLatin1String("__lang__"))
        ? QStringLiteral("zh-CN")
        : lang;
}

inline QString mipoTr(const QString &source)
{
    if (source.isEmpty()) return source;
    const QByteArray utf8 = source.toUtf8();
    const QString translated = QCoreApplication::translate("Mipo", utf8.constData());
    return translated.isEmpty() ? source : translated;
}
