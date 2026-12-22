#include "appregistry.h"
#include "standaloneapp.h"

#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocalSocket>
#include <QNetworkAccessManager>
#include <QNetworkProxy>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQueue>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QTcpSocket>
#include <QThread>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <QUrl>
#include <QUrlQuery>

#include <algorithm>
#include <cmath>
#include <limits>

#include "appregistry_internal.h"
#include "mipo_i18n.h"

namespace {
using namespace AppRegistryInternal;

QString modelProvidersFilePath()
{
    return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("model-providers.json"));
}

QString normalizeModelProviderProtocol(const QString &raw)
{
    const QString p = raw.trimmed().toLower();
    if (p == QStringLiteral("anthropic") || p == QStringLiteral("claude")) return QStringLiteral("anthropic");
    if (p == QStringLiteral("gemini") || p == QStringLiteral("google")) return QStringLiteral("gemini");
    if (p == QStringLiteral("ollama")) return QStringLiteral("ollama");
    return QStringLiteral("openai");
}

QString maskProviderApiKey(const QString &key)
{
    const QString trimmed = key.trimmed();
    if (trimmed.isEmpty()) return {};
    if (trimmed.size() <= 8) return QStringLiteral("••••");
    return trimmed.left(4) + QStringLiteral("••••") + trimmed.right(4);
}

QStringList parseModelListInput(const QVariant &raw)
{
    QStringList out;
    auto pushUnique = [&out](const QString &item) {
        const QString s = item.trimmed();
        if (!s.isEmpty() && !out.contains(s)) out.append(s);
    };
    if (raw.typeId() == QMetaType::QStringList || raw.typeId() == QMetaType::QVariantList) {
        const QVariantList list = raw.toList();
        for (const QVariant &v : list) pushUnique(v.toString());
        return out;
    }
    const QString text = raw.toString();
    const QStringList parts = text.split(QRegularExpression(QStringLiteral("[,\\n\\r]+")), Qt::SkipEmptyParts);
    for (const QString &part : parts) pushUnique(part);
    return out;
}

QString normalizedProviderBaseUrl(const QString &rawUrl)
{
    QString url = rawUrl.trimmed();
    while (url.endsWith(QLatin1Char('/'))) url.chop(1);
    return url;
}

QString normalizeGeminiApiRoot(const QString &rawBaseUrl)
{
    QString root = normalizedProviderBaseUrl(rawBaseUrl);
    // Strip common endpoint suffixes users paste from Google AI Studio / Interactions API docs
    static const QRegularExpression suffixRe(
        QStringLiteral("/(interactions|models(?:/[^/?#]+)?(?::[a-zA-Z]+)?|chat/completions|responses)$"),
        QRegularExpression::CaseInsensitiveOption);
    root.remove(suffixRe);
    while (root.endsWith(QLatin1Char('/'))) root.chop(1);
    static const QRegularExpression verRe(QStringLiteral("/v1(?:beta|alpha)?$"), QRegularExpression::CaseInsensitiveOption);
    if (!verRe.match(root).hasMatch()) {
        root += QStringLiteral("/v1beta");
    }
    return root;
}

QString normalizeOpenAiApiRoot(const QString &rawBaseUrl)
{
    QString root = normalizedProviderBaseUrl(rawBaseUrl);
    static const QRegularExpression suffixRe(
        QStringLiteral("/(chat/completions|completions|responses|models)$"),
        QRegularExpression::CaseInsensitiveOption);
    root.remove(suffixRe);
    while (root.endsWith(QLatin1Char('/'))) root.chop(1);
    return root;
}

QString normalizeAnthropicApiRoot(const QString &rawBaseUrl)
{
    QString root = normalizedProviderBaseUrl(rawBaseUrl);
    static const QRegularExpression suffixRe(
        QStringLiteral("/(messages|models)$"),
        QRegularExpression::CaseInsensitiveOption);
    root.remove(suffixRe);
    while (root.endsWith(QLatin1Char('/'))) root.chop(1);
    return root.endsWith(QStringLiteral("/v1"), Qt::CaseInsensitive) ? root : (root + QStringLiteral("/v1"));
}

struct ModelProviderStore {
    int version = 1;
    QString activeProviderId;
    QString activeModel;
    QList<QVariantMap> providers;
};

ModelProviderStore loadModelProviderStore()
{
    ModelProviderStore store;
    QFile file(modelProvidersFilePath());
    if (!file.exists() || !file.open(QIODevice::ReadOnly)) return store;
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) return store;
    const QJsonObject root = doc.object();
    store.version = qMax(1, root.value(QStringLiteral("version")).toInt(1));
    store.activeProviderId = root.value(QStringLiteral("activeProviderId")).toString().trimmed();
    store.activeModel = root.value(QStringLiteral("activeModel")).toString().trimmed();
    const QJsonArray arr = root.value(QStringLiteral("providers")).toArray();
    for (const QJsonValue &v : arr) {
        if (!v.isObject()) continue;
        QVariantMap map = v.toObject().toVariantMap();
        if (map.value(QStringLiteral("id")).toString().trimmed().isEmpty()) continue;
        map.insert(QStringLiteral("protocol"), normalizeModelProviderProtocol(map.value(QStringLiteral("protocol")).toString()));
        map.insert(QStringLiteral("baseUrl"), normalizedProviderBaseUrl(map.value(QStringLiteral("baseUrl")).toString()));
        map.insert(QStringLiteral("models"), parseModelListInput(map.value(QStringLiteral("models"))));
        if (!map.contains(QStringLiteral("enabled"))) map.insert(QStringLiteral("enabled"), true);
        store.providers.append(map);
    }
    return store;
}

bool saveModelProviderStore(const ModelProviderStore &store)
{
    const QString path = modelProvidersFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    QJsonArray providersArr;
    for (const QVariantMap &p : store.providers) {
        QJsonObject obj = QJsonObject::fromVariantMap(p);
        providersArr.append(obj);
    }
    QJsonObject root{
        {QStringLiteral("version"), store.version},
        {QStringLiteral("activeProviderId"), store.activeProviderId},
        {QStringLiteral("activeModel"), store.activeModel},
        {QStringLiteral("providers"), providersArr}
    };
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) return false;
    const QByteArray payload = QJsonDocument(root).toJson(QJsonDocument::Indented);
    if (file.write(payload) != payload.size()) return false;
    file.close();
#ifndef Q_OS_WIN
    QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
#endif
    return true;
}

QVariantMap sanitizeModelProviderForUi(const QVariantMap &raw, const QString &activeProviderId, const QString &activeModel)
{
    QVariantMap out = raw;
    const QString rawKey = out.take(QStringLiteral("apiKey")).toString().trimmed();
    const QStringList models = parseModelListInput(out.value(QStringLiteral("models")));
    const QString id = out.value(QStringLiteral("id")).toString().trimmed();
    const bool enabled = out.value(QStringLiteral("enabled"), true).toBool();
    QString defaultModel = out.value(QStringLiteral("defaultModel")).toString().trimmed();
    if (defaultModel.isEmpty() && !models.isEmpty()) defaultModel = models.first();

    out.insert(QStringLiteral("hasApiKey"), !rawKey.isEmpty());
    out.insert(QStringLiteral("apiKeyMasked"), maskProviderApiKey(rawKey));
    out.insert(QStringLiteral("models"), models);
    out.insert(QStringLiteral("modelCount"), models.size());
    out.insert(QStringLiteral("defaultModel"), defaultModel);
    out.insert(QStringLiteral("enabled"), enabled);
    out.insert(QStringLiteral("isActive"), enabled && !activeProviderId.isEmpty() && id == activeProviderId);
    out.insert(QStringLiteral("activeModel"), (enabled && id == activeProviderId) ? activeModel : QString());
    return out;
}

void reconcileActiveSelection(ModelProviderStore &store)
{
    auto findEnabledById = [&store](const QString &id) -> int {
        for (int i = 0; i < store.providers.size(); ++i) {
            if (store.providers.at(i).value(QStringLiteral("id")).toString() == id
                && store.providers.at(i).value(QStringLiteral("enabled"), true).toBool()) {
                return i;
            }
        }
        return -1;
    };

    int idx = store.activeProviderId.isEmpty() ? -1 : findEnabledById(store.activeProviderId);
    if (idx < 0) {
        store.activeProviderId.clear();
        store.activeModel.clear();
        for (int i = 0; i < store.providers.size(); ++i) {
            if (store.providers.at(i).value(QStringLiteral("enabled"), true).toBool()) {
                idx = i;
                store.activeProviderId = store.providers.at(i).value(QStringLiteral("id")).toString();
                break;
            }
        }
    }
    if (idx >= 0) {
        const QVariantMap &prov = store.providers.at(idx);
        const QStringList models = parseModelListInput(prov.value(QStringLiteral("models")));
        const QString defaultModel = prov.value(QStringLiteral("defaultModel")).toString().trimmed();
        if (store.activeModel.isEmpty() || (!models.isEmpty() && !models.contains(store.activeModel))) {
            store.activeModel = !defaultModel.isEmpty() ? defaultModel : (models.isEmpty() ? QString() : models.first());
        }
    }
}

QString extractHttpErrorSummary(const HttpResponseData &res)
{
    if (!res.bodyBytes.isEmpty()) {
        QJsonParseError err{};
        const QJsonDocument doc = QJsonDocument::fromJson(res.bodyBytes, &err);
        if (err.error == QJsonParseError::NoError && doc.isObject()) {
            const QJsonObject obj = doc.object();
            const QJsonValue errVal = obj.value(QStringLiteral("error"));
            if (errVal.isObject()) {
                const QString msg = errVal.toObject().value(QStringLiteral("message")).toString().trimmed();
                if (!msg.isEmpty()) return msg;
            } else if (errVal.isString() && !errVal.toString().trimmed().isEmpty()) {
                return errVal.toString().trimmed();
            }
            const QString msg = obj.value(QStringLiteral("message")).toString().trimmed();
            if (!msg.isEmpty()) return msg;
        }
        const QString plain = QString::fromUtf8(res.bodyBytes.left(240)).trimmed();
        if (!plain.isEmpty()) return plain;
    }
    return res.error.isEmpty() ? res.reasonPhrase : res.error;
}

} // namespace

QVariantList AppRegistry::modelProviderPresets() const
{
    auto preset = [](const QString &id, const QString &name, const QString &protocol,
                     const QString &baseUrl, bool requiresApiKey, const QStringList &models,
                     const QString &hint) -> QVariantMap {
        return {
            {QStringLiteral("preset"), id},
            {QStringLiteral("name"), name},
            {QStringLiteral("protocol"), protocol},
            {QStringLiteral("baseUrl"), baseUrl},
            {QStringLiteral("requiresApiKey"), requiresApiKey},
            {QStringLiteral("models"), models},
            {QStringLiteral("defaultModel"), models.isEmpty() ? QString() : models.first()},
            {QStringLiteral("hint"), hint}
        };
    };
    return {
        preset(QStringLiteral("openai"), QStringLiteral("OpenAI"), QStringLiteral("openai"),
               QStringLiteral("https://api.openai.com/v1"), true,
               {QStringLiteral("gpt-4.1"), QStringLiteral("gpt-4.1-mini"), QStringLiteral("o4-mini")},
               mipoTr(QStringLiteral("官方 OpenAI Chat/Responses 接口与 GPT 系列模型"))),
        preset(QStringLiteral("anthropic"), QStringLiteral("Anthropic"), QStringLiteral("anthropic"),
               QStringLiteral("https://api.anthropic.com"), true,
               {QStringLiteral("claude-sonnet-4-5"), QStringLiteral("claude-opus-4-1"), QStringLiteral("claude-haiku-3-5")},
               mipoTr(QStringLiteral("Anthropic Messages API 与 Claude 系列模型"))),
        preset(QStringLiteral("gemini"), QStringLiteral("Google Gemini"), QStringLiteral("gemini"),
               QStringLiteral("https://generativelanguage.googleapis.com/v1beta"), true,
               {QStringLiteral("gemini-2.5-pro"), QStringLiteral("gemini-2.5-flash")},
               mipoTr(QStringLiteral("Google Generative Language API 与 Gemini 模型"))),
        preset(QStringLiteral("deepseek"), QStringLiteral("DeepSeek"), QStringLiteral("openai"),
               QStringLiteral("https://api.deepseek.com/v1"), true,
               {QStringLiteral("deepseek-chat"), QStringLiteral("deepseek-reasoner")},
               mipoTr(QStringLiteral("DeepSeek V3 / R1 兼容 OpenAI 协议接口"))),
        preset(QStringLiteral("openrouter"), QStringLiteral("OpenRouter"), QStringLiteral("openai"),
               QStringLiteral("https://openrouter.ai/api/v1"), true,
               {QStringLiteral("openai/gpt-4.1"), QStringLiteral("anthropic/claude-sonnet-4"), QStringLiteral("google/gemini-2.5-pro")},
               mipoTr(QStringLiteral("统一聚合网关，支持多厂商模型路由"))),
        preset(QStringLiteral("ollama"), mipoTr(QStringLiteral("Ollama（本机）")), QStringLiteral("ollama"),
               QStringLiteral("http://127.0.0.1:11434"), false,
               {QStringLiteral("qwen2.5:14b"), QStringLiteral("llama3.3"), QStringLiteral("deepseek-r1:14b")},
               mipoTr(QStringLiteral("本机或局域网私有部署开源大模型，无需 API Key"))),
        preset(QStringLiteral("custom"), mipoTr(QStringLiteral("自定义 OpenAI 兼容")), QStringLiteral("openai"),
               QStringLiteral("https://api.example.com/v1"), true,
               {QStringLiteral("custom-model")},
               mipoTr(QStringLiteral("接入 vLLM、OneAPI、LiteLLM 或自建兼容网关")))
    };
}

QVariantList AppRegistry::listModelProviders() const
{
    const ModelProviderStore store = loadModelProviderStore();
    QVariantList out;
    out.reserve(store.providers.size());
    for (const QVariantMap &p : store.providers) {
        out.append(sanitizeModelProviderForUi(p, store.activeProviderId, store.activeModel));
    }
    return out;
}

QVariantMap AppRegistry::saveModelProvider(const QVariantMap &provider)
{
    const QString name = provider.value(QStringLiteral("name")).toString().trimmed();
    if (name.isEmpty()) {
        return failure(QStringLiteral("INVALID_NAME"), mipoTr(QStringLiteral("请填写提供商名称")));
    }
    const QString baseUrl = normalizedProviderBaseUrl(provider.value(QStringLiteral("baseUrl")).toString());
    const QUrl parsedUrl(baseUrl);
    const QString scheme = parsedUrl.scheme().toLower();
    if (!parsedUrl.isValid() || (scheme != QStringLiteral("http") && scheme != QStringLiteral("https"))
        || parsedUrl.host().trimmed().isEmpty()) {
        return failure(QStringLiteral("INVALID_URL"), mipoTr(QStringLiteral("请输入合法的 http:// 或 https:// 接口地址")));
    }

    const QString protocol = normalizeModelProviderProtocol(provider.value(QStringLiteral("protocol")).toString());
    QStringList models = parseModelListInput(provider.value(QStringLiteral("models")));
    QString defaultModel = provider.value(QStringLiteral("defaultModel")).toString().trimmed();
    if (!defaultModel.isEmpty() && !models.contains(defaultModel)) {
        models.prepend(defaultModel);
    }
    if (defaultModel.isEmpty() && !models.isEmpty()) {
        defaultModel = models.first();
    }

    ModelProviderStore store = loadModelProviderStore();
    const QString incomingId = provider.value(QStringLiteral("id")).toString().trimmed();
    int existingIdx = -1;
    if (!incomingId.isEmpty()) {
        for (int i = 0; i < store.providers.size(); ++i) {
            if (store.providers.at(i).value(QStringLiteral("id")).toString() == incomingId) {
                existingIdx = i;
                break;
            }
        }
    }

    QVariantMap record = existingIdx >= 0 ? store.providers.at(existingIdx) : QVariantMap{};
    const QString prevUrl = record.value(QStringLiteral("baseUrl")).toString();
    const QString prevProtocol = record.value(QStringLiteral("protocol")).toString();
    const QString prevApiKey = record.value(QStringLiteral("apiKey")).toString();

    const QString id = existingIdx >= 0
        ? incomingId
        : (QStringLiteral("prov_") + QUuid::createUuid().toString(QUuid::WithoutBraces).left(10));
    const QString incomingKey = provider.value(QStringLiteral("apiKey")).toString().trimmed();
    const bool clearKey = provider.value(QStringLiteral("clearApiKey")).toBool();
    const QString resolvedKey = clearKey
        ? QString()
        : (incomingKey.isEmpty() && existingIdx >= 0 ? prevApiKey : incomingKey);

    const bool endpointChanged = existingIdx >= 0
        && (prevUrl != baseUrl || prevProtocol != protocol || prevApiKey != resolvedKey);
    if (endpointChanged) {
        record.remove(QStringLiteral("lastTestOk"));
        record.remove(QStringLiteral("lastTestMessage"));
        record.remove(QStringLiteral("lastTestedAt"));
        record.remove(QStringLiteral("lastLatencyMs"));
    }

    const bool enabled = provider.contains(QStringLiteral("enabled"))
        ? provider.value(QStringLiteral("enabled")).toBool()
        : record.value(QStringLiteral("enabled"), true).toBool();

    record.insert(QStringLiteral("id"), id);
    record.insert(QStringLiteral("name"), name);
    record.insert(QStringLiteral("preset"), provider.value(QStringLiteral("preset"),
                                                           record.value(QStringLiteral("preset"), protocol)).toString().trimmed());
    record.insert(QStringLiteral("protocol"), protocol);
    record.insert(QStringLiteral("baseUrl"), baseUrl);
    record.insert(QStringLiteral("apiKey"), resolvedKey);
    record.insert(QStringLiteral("enabled"), enabled);
    record.insert(QStringLiteral("models"), models);
    record.insert(QStringLiteral("defaultModel"), defaultModel);
    record.insert(QStringLiteral("updatedAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));

    if (existingIdx >= 0) {
        store.providers[existingIdx] = record;
    } else {
        store.providers.append(record);
    }

    reconcileActiveSelection(store);
    if (!saveModelProviderStore(store)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("无法写入本地模型提供商配置文件")));
    }

    emit modelProvidersChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("provider"), sanitizeModelProviderForUi(record, store.activeProviderId, store.activeModel)},
        {QStringLiteral("active"), activeModelSelection()}
    };
}

QVariantMap AppRegistry::deleteModelProvider(const QString &providerId)
{
    const QString targetId = providerId.trimmed();
    if (targetId.isEmpty()) {
        return failure(QStringLiteral("INVALID_ID"), mipoTr(QStringLiteral("缺少提供商 ID")));
    }
    ModelProviderStore store = loadModelProviderStore();
    bool removed = false;
    for (int i = 0; i < store.providers.size(); ++i) {
        if (store.providers.at(i).value(QStringLiteral("id")).toString() == targetId) {
            store.providers.removeAt(i);
            removed = true;
            break;
        }
    }
    if (!removed) {
        return failure(QStringLiteral("NOT_FOUND"), mipoTr(QStringLiteral("未找到指定的模型提供商")));
    }
    reconcileActiveSelection(store);
    if (!saveModelProviderStore(store)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("删除后保存配置失败")));
    }
    emit modelProvidersChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("active"), activeModelSelection()}
    };
}

QVariantMap AppRegistry::setModelProviderEnabled(const QString &providerId, bool enabled)
{
    const QString targetId = providerId.trimmed();
    ModelProviderStore store = loadModelProviderStore();
    int idx = -1;
    for (int i = 0; i < store.providers.size(); ++i) {
        if (store.providers.at(i).value(QStringLiteral("id")).toString() == targetId) {
            idx = i;
            break;
        }
    }
    if (idx < 0) {
        return failure(QStringLiteral("NOT_FOUND"), mipoTr(QStringLiteral("未找到指定的模型提供商")));
    }
    store.providers[idx].insert(QStringLiteral("enabled"), enabled);
    store.providers[idx].insert(QStringLiteral("updatedAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
    reconcileActiveSelection(store);
    if (!saveModelProviderStore(store)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("更新提供商状态失败")));
    }
    emit modelProvidersChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("provider"), sanitizeModelProviderForUi(store.providers.at(idx), store.activeProviderId, store.activeModel)},
        {QStringLiteral("active"), activeModelSelection()}
    };
}

QVariantMap AppRegistry::activeModelSelection() const
{
    ModelProviderStore store = loadModelProviderStore();
    reconcileActiveSelection(store);
    if (store.activeProviderId.isEmpty()) {
        return {
            {QStringLiteral("configured"), false},
            {QStringLiteral("providerId"), QString()},
            {QStringLiteral("providerName"), QString()},
            {QStringLiteral("protocol"), QString()},
            {QStringLiteral("baseUrl"), QString()},
            {QStringLiteral("model"), QString()}
        };
    }
    for (const QVariantMap &p : store.providers) {
        if (p.value(QStringLiteral("id")).toString() == store.activeProviderId) {
            return {
                {QStringLiteral("configured"), true},
                {QStringLiteral("providerId"), store.activeProviderId},
                {QStringLiteral("providerName"), p.value(QStringLiteral("name")).toString()},
                {QStringLiteral("protocol"), p.value(QStringLiteral("protocol")).toString()},
                {QStringLiteral("baseUrl"), p.value(QStringLiteral("baseUrl")).toString()},
                {QStringLiteral("model"), store.activeModel}
            };
        }
    }
    return {{QStringLiteral("configured"), false}};
}

QVariantMap AppRegistry::setActiveModelSelection(const QString &providerId, const QString &model)
{
    const QString targetId = providerId.trimmed();
    const QString trimmedModel = model.trimmed();
    ModelProviderStore store = loadModelProviderStore();
    int idx = -1;
    for (int i = 0; i < store.providers.size(); ++i) {
        if (store.providers.at(i).value(QStringLiteral("id")).toString() == targetId) {
            idx = i;
            break;
        }
    }
    if (idx < 0) {
        return failure(QStringLiteral("NOT_FOUND"), mipoTr(QStringLiteral("未找到指定的模型提供商")));
    }
    if (!store.providers.at(idx).value(QStringLiteral("enabled"), true).toBool()) {
        return failure(QStringLiteral("PROVIDER_DISABLED"), mipoTr(QStringLiteral("该提供商已停用，请先启用后再设为默认模型")));
    }

    QStringList models = parseModelListInput(store.providers.at(idx).value(QStringLiteral("models")));
    QString resolvedModel = trimmedModel;
    if (resolvedModel.isEmpty()) {
        resolvedModel = store.providers.at(idx).value(QStringLiteral("defaultModel")).toString().trimmed();
        if (resolvedModel.isEmpty() && !models.isEmpty()) resolvedModel = models.first();
    } else if (!models.contains(resolvedModel)) {
        models.append(resolvedModel);
        store.providers[idx].insert(QStringLiteral("models"), models);
    }

    store.activeProviderId = targetId;
    store.activeModel = resolvedModel;
    store.providers[idx].insert(QStringLiteral("defaultModel"), resolvedModel);
    store.providers[idx].insert(QStringLiteral("updatedAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));

    if (!saveModelProviderStore(store)) {
        return failure(QStringLiteral("SAVE_FAILED"), mipoTr(QStringLiteral("保存默认模型选择失败")));
    }
    emit modelProvidersChanged();
    return {
        {QStringLiteral("ok"), true},
        {QStringLiteral("selection"), activeModelSelection()}
    };
}

QVariantMap AppRegistry::testModelProvider(const QString &providerId)
{
    const QString targetId = providerId.trimmed();
    ModelProviderStore store = loadModelProviderStore();
    int idx = -1;
    for (int i = 0; i < store.providers.size(); ++i) {
        if (store.providers.at(i).value(QStringLiteral("id")).toString() == targetId) {
            idx = i;
            break;
        }
    }
    if (idx < 0) {
        return failure(QStringLiteral("NOT_FOUND"), mipoTr(QStringLiteral("未找到指定的模型提供商")));
    }

    QVariantMap &prov = store.providers[idx];
    const QString protocol = normalizeModelProviderProtocol(prov.value(QStringLiteral("protocol")).toString());
    const QString baseUrl = normalizedProviderBaseUrl(prov.value(QStringLiteral("baseUrl")).toString());
    const QString apiKey = prov.value(QStringLiteral("apiKey")).toString().trimmed();

    QString probeUrl;
    QVariantMap headers{{QStringLiteral("Accept"), QStringLiteral("application/json")}};
    if (protocol == QStringLiteral("ollama")) {
        QString ollamaRoot = baseUrl;
        if (ollamaRoot.endsWith(QStringLiteral("/v1"))) ollamaRoot.chop(3);
        probeUrl = ollamaRoot + QStringLiteral("/api/tags");
    } else if (protocol == QStringLiteral("anthropic")) {
        const QString v1Base = normalizeAnthropicApiRoot(baseUrl);
        probeUrl = v1Base + QStringLiteral("/models");
        if (!apiKey.isEmpty()) headers.insert(QStringLiteral("x-api-key"), apiKey);
        headers.insert(QStringLiteral("anthropic-version"), QStringLiteral("2023-06-01"));
    } else if (protocol == QStringLiteral("gemini")) {
        const QString geminiRoot = normalizeGeminiApiRoot(baseUrl);
        QUrl url(geminiRoot + QStringLiteral("/models"));
        if (!apiKey.isEmpty()) {
            headers.insert(QStringLiteral("x-goog-api-key"), apiKey);
            QUrlQuery query(url);
            query.addQueryItem(QStringLiteral("key"), apiKey);
            url.setQuery(query);
        }
        probeUrl = url.toString();
    } else {
        const QString openAiRoot = normalizeOpenAiApiRoot(baseUrl);
        probeUrl = openAiRoot + QStringLiteral("/models");
        if (!apiKey.isEmpty()) headers.insert(QStringLiteral("Authorization"), QStringLiteral("Bearer ") + apiKey);
    }

    const QUrl parsedProbeUrl(probeUrl);
    if (!parsedProbeUrl.isValid()) {
        return failure(QStringLiteral("INVALID_URL"), mipoTr(QStringLiteral("探测地址无效：%1")).arg(probeUrl));
    }

    const HttpResponseData res = performHttpRequest(
        QStringLiteral("GET"), parsedProbeUrl, headers, QByteArray(), 15000, QStringLiteral("MIPO-Client/1.5"));

    QStringList discoveredModels;
    const bool ok = res.ok && res.statusCode >= 200 && res.statusCode < 300;
    if (ok && !res.bodyBytes.isEmpty()) {
        QJsonParseError err{};
        const QJsonDocument doc = QJsonDocument::fromJson(res.bodyBytes, &err);
        if (err.error == QJsonParseError::NoError && doc.isObject()) {
            const QJsonObject root = doc.object();
            if (protocol == QStringLiteral("ollama")) {
                const QJsonArray modelsArr = root.value(QStringLiteral("models")).toArray();
                for (const QJsonValue &v : modelsArr) {
                    const QString mName = v.toObject().value(QStringLiteral("name")).toString().trimmed();
                    if (!mName.isEmpty() && !discoveredModels.contains(mName)) discoveredModels.append(mName);
                }
            } else if (protocol == QStringLiteral("gemini")) {
                const QJsonArray modelsArr = root.value(QStringLiteral("models")).toArray();
                for (const QJsonValue &v : modelsArr) {
                    QString mName = v.toObject().value(QStringLiteral("name")).toString().trimmed();
                    if (mName.startsWith(QStringLiteral("models/"))) mName = mName.mid(7);
                    if (!mName.isEmpty() && !discoveredModels.contains(mName)) discoveredModels.append(mName);
                }
            } else {
                const QJsonArray dataArr = root.value(QStringLiteral("data")).toArray();
                for (const QJsonValue &v : dataArr) {
                    const QString mId = v.toObject().value(QStringLiteral("id")).toString().trimmed();
                    if (!mId.isEmpty() && !discoveredModels.contains(mId)) discoveredModels.append(mId);
                }
            }
        }
    }
    if (discoveredModels.size() > 50) discoveredModels = discoveredModels.mid(0, 50);

    QString summary;
    if (ok) {
        summary = discoveredModels.isEmpty()
            ? mipoTr(QStringLiteral("连接正常（HTTP %1 · %2 ms）")).arg(res.statusCode).arg(res.durationMs)
            : mipoTr(QStringLiteral("连接正常（HTTP %1 · %2 ms），发现 %3 个模型"))
                  .arg(res.statusCode)
                  .arg(res.durationMs)
                  .arg(discoveredModels.size());
    } else {
        const QString errDetail = extractHttpErrorSummary(res);
        summary = res.statusCode > 0
            ? mipoTr(QStringLiteral("连接失败（HTTP %1）：%2")).arg(res.statusCode).arg(errDetail)
            : mipoTr(QStringLiteral("网络异常：%1")).arg(errDetail);
    }

    if (ok && !discoveredModels.isEmpty()) {
        QStringList currentModels = parseModelListInput(prov.value(QStringLiteral("models")));
        if (currentModels.isEmpty()) {
            currentModels = discoveredModels.mid(0, 12);
            prov.insert(QStringLiteral("models"), currentModels);
            if (prov.value(QStringLiteral("defaultModel")).toString().trimmed().isEmpty() && !currentModels.isEmpty()) {
                prov.insert(QStringLiteral("defaultModel"), currentModels.first());
            }
        }
    }

    prov.insert(QStringLiteral("lastTestOk"), ok);
    prov.insert(QStringLiteral("lastTestMessage"), summary);
    prov.insert(QStringLiteral("lastTestedAt"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
    prov.insert(QStringLiteral("lastLatencyMs"), res.durationMs);
    reconcileActiveSelection(store);
    saveModelProviderStore(store);
    emit modelProvidersChanged();

    return {
        {QStringLiteral("ok"), ok},
        {QStringLiteral("statusCode"), res.statusCode},
        {QStringLiteral("latencyMs"), res.durationMs},
        {QStringLiteral("message"), summary},
        {QStringLiteral("discoveredModels"), discoveredModels},
        {QStringLiteral("modelCount"), discoveredModels.size()}
    };
}

