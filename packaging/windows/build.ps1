# Сборка Windows-версии: релизная сборка, windeployqt, переносимый zip и (если установлен NSIS) установщик.
# Запуск из корня репозитория: powershell -File packaging\windows\build.ps1
# Переменные: QT_DIR (по умолчанию E:\Qt\6.8.3\msvc2022_64), VOID_DEFAULT_PANEL_URL (адрес панели, вшивается в exe).
param(
  [string]$QtDir = $(if ($env:QT_DIR) { $env:QT_DIR } else { "E:\Qt\6.8.3\msvc2022_64" }),
  [string]$Version = "0.1.10"
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $root
$env:Path = "$QtDir\bin;$env:USERPROFILE\.cargo\bin;" + $env:Path
$env:QMAKE = "$QtDir\bin\qmake.exe"

cargo build --release -p vrpg-ui -p vrpg-cli
if ($LASTEXITCODE -ne 0) { throw "cargo build не удалась" }

$dist = Join-Path $root "dist\void-launcher"
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $dist -Force | Out-Null
Copy-Item "$root\target\release\void-launcher.exe" $dist
Copy-Item "$root\target\release\vrpg.exe" $dist

# Библиотеки Qt и модули QML, которые использует интерфейс
& "$QtDir\bin\windeployqt.exe" --release --qmldir "$root\crates\ui\qml" --no-translations --no-system-d3d-compiler --no-opengl-sw "$dist\void-launcher.exe"
if ($LASTEXITCODE -ne 0) { throw "windeployqt не удалась" }

# Qt Labs Platform (значок в трее) и диалоги выбора папки подтягиваем явно, если windeployqt их не увидел
foreach ($m in "Qt\labs\platform") {
  if (-not (Test-Path "$dist\qml\$m")) { Copy-Item "$QtDir\qml\$m" "$dist\qml\$m" -Recurse }
}

$zip = Join-Path $root "dist\void-launcher-$Version-windows-portable.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$dist\*" -DestinationPath $zip
"Переносимая версия: $zip"

$nsis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $nsis) { $nsis = Get-Item "C:\Program Files (x86)\NSIS\makensis.exe", "C:\Program Files\NSIS\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 }
if ($nsis) {
  $exe = if ($nsis.Source) { $nsis.Source } else { $nsis.FullName }
  & $exe "/DVERSION=$Version" "/DDISTDIR=$dist" "/DOUTFILE=$root\dist\VoidLauncher-$Version-setup.exe" "$PSScriptRoot\installer.nsi"
  if ($LASTEXITCODE -ne 0) { throw "makensis не удалась" }
  "Установщик: $root\dist\VoidLauncher-$Version-setup.exe"
} else {
  "NSIS не найден: установщик не собран (установите NSIS и повторите запуск)."
}
