// Системный заголовок окна в цвет темы Windows. Qt 6.8 со стилем Basic оставляет его белым и при тёмной теме,
// поэтому тему читаем из реестра и сообщаем окну через DWM.
#include <QtGlobal>

#ifdef Q_OS_WIN
#include <QCoreApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QStyleHints>
#include <QWindow>
#include <windows.h>
#include <dwmapi.h>
#pragma comment(lib, "dwmapi.lib")
#pragma comment(lib, "advapi32.lib")

namespace {

void apply(QWindow *window) {
    DWORD light = 1;
    DWORD size = sizeof light;
    RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light, &size);
    const BOOL dark = light == 0;
    // 20 — DWMWA_USE_IMMERSIVE_DARK_MODE
    DwmSetWindowAttribute(reinterpret_cast<HWND>(window->winId()), 20, &dark, sizeof dark);
}

class TitleBarTheme : public QObject {
public:
    bool eventFilter(QObject *object, QEvent *event) override {
        if (event->type() == QEvent::Show) {
            auto *window = qobject_cast<QWindow *>(object);
            if (window && window->isTopLevel()) {
                apply(window);
            }
        }
        return false;
    }
};

} // namespace
#endif

extern "C" void vrpg_theme_title_bars() {
#ifdef Q_OS_WIN
    QCoreApplication::instance()->installEventFilter(new TitleBarTheme());
    // пользователь сменил тему, пока лаунчер открыт
    QObject::connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, [] {
        for (QWindow *window : QGuiApplication::topLevelWindows()) {
            apply(window);
        }
    });
#endif
}
