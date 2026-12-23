#!/usr/bin/env bash
# Проверка пакета: программа запускается без экрана, держится и не ругается на недостающие модули QML.
# Использование: smoke.sh <команда или путь к AppImage>
set -u
log=$(mktemp)
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software timeout 15 "$@" >"$log" 2>&1
code=$?
cat "$log"
if [ "$code" -ne 124 ]; then
  echo "программа завершилась сама с кодом $code"
  exit 1
fi
if grep -qiE 'is not installed|failed to load component|is not a type|cannot load library|Cannot open:' "$log"; then
  echo "интерфейс загрузился с ошибками"
  exit 1
fi
echo "запуск проверен"
