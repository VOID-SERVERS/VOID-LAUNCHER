// Переводчик интерфейса: таблица «русская строка -> перевод» из JSON, язык переключается на лету.
// QML вызывает qsTr(), Qt спрашивает установленные переводчики; здесь ответ берётся из таблицы.
#include <QByteArray>
#include <QCoreApplication>
#include <QHash>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QQmlApplicationEngine>
#include <QString>
#include <QTranslator>

namespace {

class MapTranslator : public QTranslator {
public:
    QHash<QString, QString> table;
    bool active = false;

    QString translate(const char *context, const char *sourceText, const char *disambiguation, int n) const override {
        Q_UNUSED(context);
        Q_UNUSED(disambiguation);
        Q_UNUSED(n);
        if (!active || !sourceText) {
            return QString();
        }
        auto it = table.constFind(QString::fromUtf8(sourceText));
        return it == table.constEnd() ? QString() : it.value();
    }
    bool isEmpty() const override { return false; }
};

MapTranslator *translator = nullptr;
QQmlApplicationEngine *engine = nullptr;

} // namespace

extern "C" {

// Устанавливает переводчик с таблицей из JSON (UTF-8). Возвращает false при ошибке разбора.
bool vrpg_install_translations(const char *json, int len) {
    QJsonParseError err;
    QJsonDocument doc = QJsonDocument::fromJson(QByteArray(json, len), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        return false;
    }
    if (!translator) {
        translator = new MapTranslator();
        QCoreApplication::installTranslator(translator);
    }
    translator->table.clear();
    const QJsonObject obj = doc.object();
    for (auto it = obj.begin(); it != obj.end(); ++it) {
        translator->table.insert(it.key(), it.value().toString());
    }
    return true;
}

// lang: "ru", "en" или "auto" (по языку системы). Для русского перевод выключается.
void vrpg_set_language(const char *lang) {
    if (!translator) {
        return;
    }
    QString l = QString::fromUtf8(lang);
    if (l == QLatin1String("auto")) {
        l = QLocale::system().name().startsWith(QLatin1String("ru")) ? QStringLiteral("ru") : QStringLiteral("en");
    }
    translator->active = (l != QLatin1String("ru"));
    if (engine) {
        engine->retranslate();
    }
}

// Запоминает движок QML, чтобы после смены языка обновить уже созданные строки.
void vrpg_register_engine(void *e) {
    engine = static_cast<QQmlApplicationEngine *>(e);
}

}
