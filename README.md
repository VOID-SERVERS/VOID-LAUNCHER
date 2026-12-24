# Void Launcher

Лаунчер проекта Void Servers (Void VRPG): Rust + Qt 6.8 (QML), Windows и Linux. Открытый репозиторий: в нём нет секретов, конфигурацию берёт у панели. Требования и решения: `docs/LAUNCHER.md` в репозитории проекта.

## Состав

- `crates/core` — привязка устройства, ключ запуска, синхронизация сборки, Java, Modrinth, постпроверка, обновление лаунчера, статус в Discord.
- `crates/cli` — консольный клиент `vrpg` (link, status, launch, manifest, sync, content, play) для отладки.
- `crates/ui` — интерфейс (cxx-qt + QML), русский и английский.
- `packaging` — значок, скрипты Windows (zip и NSIS) и Linux (deb, AppImage, PKGBUILD).

## Сборка

Нужны Rust, Qt 6.8.3 (`QMAKE` указывает на qmake) и MSVC (Windows).

```powershell
cargo test --workspace
powershell -File packaging\windows\build.ps1   # dist\void-launcher-*.zip и установщик, если есть NSIS
```

Linux: `bash packaging/linux/build.sh`.

## Оформление сборки

В ветке сборки можно положить `.vrpg/cover.png` (обложка, PNG до 2 МБ) и `.vrpg/changelog.md` (изменения, новые сверху, выпуски под заголовками `## …`). Выпуск сборок: `publish.ps1` в репозитории сборок.

## Настройки сборки релиза (переменные окружения)

- `VOID_DEFAULT_PANEL_URL` — адрес панели, вшивается в программу.
- `VOID_DEFAULT_UPDATE_URL` — адрес `latest.json` (`{channel}` заменяется на `stable` или `beta`).
- `VOID_DEFAULT_UPDATE_KEY` — открытый ключ ed25519 (hex). Файл обновления подписывается закрытым ключом по SHA-256.

Без адреса и ключа обновлений проверка отключена.

## Проверка полного цикла без игры

`vrpg play <источник> <каталог>` выполняет то же, что кнопка «Играть»: проверка файлов, докачка, запуск уже установленной Java и постпроверка. Источник — каталог с `manifest.json` (его создаёт `vrpg manifest`), например `python -m http.server`.
