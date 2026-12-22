import QtQuick
import org.voidservers.launcher
import QtQuick.Controls
import Qt.labs.platform as Platform

ApplicationWindow {
    id: win
    width: 1040
    height: 660
    minimumWidth: 900
    minimumHeight: 580
    visible: true
    title: "Void Launcher"
    color: "transparent"
    flags: Qt.Window | Qt.FramelessWindowHint

    property string page: "home"
    readonly property string lang: Ui.lang === "auto" ? (Qt.locale().name.indexOf("ru") === 0 ? "ru" : "en") : Ui.lang
    onLangChanged: Qt.uiLanguage = lang
    property var allBuilds: parseJson(Launcher.buildsJson)
    // Закреплённые сверху, скрытые не показываем
    property var buildList: {
        var pinned = parseJson(Ui.pinnedJson), hidden = parseJson(Ui.hiddenJson), a = [], b = []
        var order = parseJson(Ui.orderJson)
        function at(x) { var i = order.indexOf(x.slug); return i < 0 ? order.length : i }
        var sorted = allBuilds.slice().sort(function (x, y) { return at(x) - at(y) })
        for (var i = 0; i < sorted.length; i++) {
            var s = sorted[i]
            if (hidden.indexOf(s.slug) >= 0) continue
            if (pinned.indexOf(s.slug) >= 0) a.push(s); else b.push(s)
        }
        return a.concat(b)
    }
    // статусы сборок (нужны значки обновления в боковом меню)
    onAllBuildsChanged: { for (var i = 0; i < allBuilds.length; i++) Game.check(JSON.stringify(allBuilds[i])) }
    property var newsList: parseJson(Launcher.newsJson)
    function parseJson(s) {
        try { return s ? JSON.parse(s) : [] } catch (e) { return [] }
    }
    function pick(obj, l) { return (obj && (obj[l] || obj.ru)) || "" }
    function openBuild(slug) { page = "build:" + slug }
    readonly property bool maximized: visibility === Window.Maximized
    readonly property int edge: 6

    // Для проверки внешнего вида без участия человека: --snapshot=файл.png [--page=settings]
    function argValue(name) {
        var a = Qt.application.arguments
        for (var i = 0; i < a.length; i++) {
            if (a[i].indexOf("--" + name + "=") === 0) return a[i].substring(name.length + 3)
        }
        return ""
    }

    function restoreGeometry() {
        if (Ui.winW >= minimumWidth && Ui.winH >= minimumHeight) {
            width = Ui.winW
            height = Ui.winH
            // позицию применяем только если окно хотя бы частично попадает на один из экранов
            var screens = Qt.application.screens
            for (var i = 0; i < screens.length; i++) {
                var g = { x: screens[i].virtualX, y: screens[i].virtualY, width: screens[i].width, height: screens[i].height }
                if (Ui.winX + 100 > g.x && Ui.winX + 100 < g.x + g.width && Ui.winY + 20 > g.y && Ui.winY + 20 < g.y + g.height) {
                    x = Ui.winX
                    y = Ui.winY
                    break
                }
            }
        }
        if (Ui.winMax) visibility = Window.Maximized
    }

    Component.onCompleted: {
        restoreGeometry()
        Launcher.checkUpdate()
        var p = argValue("page")
        if (p) page = p
        if (argValue("theme")) Ui.applyDark(argValue("theme") !== "light")
        if (argValue("accent")) Ui.applyAccent(argValue("accent"))
        if (argValue("collapse")) Ui.applyCollapsed(argValue("collapse") === "1")
        if (argValue("lang")) Ui.applyPrefs(Ui.hideIncompatible, Ui.afterLaunch, argValue("lang"))
        if (argValue("startlink")) Launcher.startLink()
        if (argValue("fakedata")) {
            Launcher.buildsJson = JSON.stringify([
                { slug: "void-vrpg", title: "Void VRPG", subtitle: "Void VanillaRPG", mcVersion: "26.4.1", loader: "neoforge", java: 25, main: true,
                  description: { ru: "Ванильная RPG с общим миром, профессиями и сезонами.", en: "Vanilla RPG with a shared world, professions and seasons." } },
                { slug: "creative", title: "Творческий", subtitle: "Void Creative", mcVersion: "26.4.1", loader: "neoforge", java: 25, main: false, description: { ru: "Строительство без ограничений." } }
            ])
            Game.statuses = JSON.stringify({ "void-vrpg": argValue("fakestatus") || "ready", creative: "notinstalled" })
            if (argValue("fakecover")) {
                Game.extras = JSON.stringify({ "void-vrpg": { cover: "qrc:/qt/qml/org/voidservers/launcher/assets/void-logo.svg", changes: argValue("fakecover") === "2" ? "0.9.2\n- исправлен вылет при телепорте\n- новые шейдеры в списке" : "" } })
                Launcher.serverStatus = JSON.stringify({ online: 3, proxyAlive: true })
            }
            Launcher.newsJson = JSON.stringify([
                { id: 2, title: { ru: "Сезон 3 стартует в субботу" }, body: { ru: "Новая карта мира, обновлённые профессии и баланс экономики." }, publishedAt: "2026-12-18T10:00:00Z" },
                { id: 1, title: { ru: "Запуск Void Launcher" }, body: { ru: "Теперь играть можно через лаунчер: быстрый вход и автоматические обновления." }, publishedAt: "2026-12-10T10:00:00Z" }
            ])
        }
        if (argValue("fakerun")) fakeRun.start()
        if (argValue("snapshot")) snapTimer.start()
    }

    Connections {
        target: Launcher
        enabled: win.argValue("logstate") !== ""
        function onLinkUrlChanged() { console.log("STATE linkUrl=" + Launcher.linkUrl) }
        function onLinkedChanged() { console.log("STATE linked=" + Launcher.linked) }
        function onSteamIdChanged() { console.log("STATE steamId=" + Launcher.steamId) }
        function onWaitingChanged() { console.log("STATE waiting=" + Launcher.waiting) }
        function onErrorChanged() { console.log("STATE error=" + Launcher.error) }
    }

    Connections {
        target: Content
        enabled: win.argValue("logstate") !== ""
        function onResultsChanged() { console.log("STATE results=" + Content.results.length) }
        function onErrorChanged() { console.log("STATE content error=" + Content.error) }
        function onSearchingChanged() { console.log("STATE searching=" + Content.searching) }
    }

    // ----- поведение после запуска игры -----
    property bool hiddenForGame: false
    property bool trayWanted: false

    function afterStart() {
        if (Ui.afterLaunch === "window") {
            logWin.show()
            logWin.raise()
            hiddenForGame = true
            hide()
        } else if (Ui.afterLaunch === "tray") {
            trayWanted = true
            hiddenForGame = true
            hide()
        }
    }
    function restore() {
        hiddenForGame = false
        trayWanted = false
        show()
        raise()
        requestActivate()
        logWin.close()
    }

    // ----- уведомления Windows (со звуком системы) -----
    property bool ran: false
    property bool working: false
    property bool notifying: false
    function notify(text) {
        if (!Ui.notifications) return
        notifying = true
        tray.showMessage("Void Launcher", text)
        notifyDone.restart()
    }
    Timer { id: notifyDone; interval: 8000; onTriggered: win.notifying = false }
    Connections {
        target: Launcher
        function onUpdateVersionChanged() { if (Launcher.updateVersion.length > 0) win.notify(qsTr("Новая версия лаунчера готова")) }
    }

    Connections {
        target: Game
        function onPhaseChanged() {
            // Звук: ошибка и конец долгой работы. Отмена молчит; если всплывает уведомление, оно звучит само
            if (Game.phase === "error") { if (!(win.ran && Ui.notifications)) Ui.playSound("error") }
            else if (Game.phase === "idle" && win.working && !(win.ran && Ui.notifications) && Game.message !== "Загрузка отменена") Ui.playSound("done")
            win.working = Game.phase !== "idle" && Game.phase !== "error"
            if (Game.phase === "running") { win.ran = true; Ui.reread(); win.afterStart() }
            else if (Game.phase === "idle" || Game.phase === "error") {
                if (win.ran) win.notify(Game.phase === "error" ? qsTr("Игра остановлена с ошибкой") : qsTr("Игра закрыта"))
                win.ran = false
                if (win.hiddenForGame) win.restore()
            }
        }
    }

    LogWindow {
        id: logWin
        onOpenLauncher: win.restore()
        onClosing: function (close) { if (win.hiddenForGame) win.restore() }
    }

    Platform.SystemTrayIcon {
        id: tray
        visible: win.trayWanted || win.notifying
        icon.source: "qrc:/qt/qml/org/voidservers/launcher/assets/void-logo.svg"
        tooltip: "Void Launcher"
        onActivated: win.restore()
        menu: Platform.Menu {
            Platform.MenuItem { text: qsTr("Открыть лаунчер"); onTriggered: win.restore() }
            Platform.MenuItem { text: qsTr("Остановить игру"); onTriggered: Game.stop() }
        }
    }

    onClosing: function (close) {
        // Пока игра запущена, лаунчер должен следить за файлами: закрытие окна только прячет его в трей
        if (Game.phase === "running" && !hiddenForGame) {
            close.accepted = false
            trayWanted = true
            hiddenForGame = true
            hide()
            return
        }
        Ui.saveWindow(x, y, width, height, maximized)
    }

    // Для проверки без запуска игры: имитирует запущенную игру с журналом
    Timer {
        id: fakeRun
        interval: 500
        onTriggered: {
            Game.log = "[лаунчер] проверка файлов
[лаунчер] запуск Java 25
[Render thread/INFO] Setting user: Player
[Render thread/INFO] Backend library: LWJGL version 3.3.6"
            Game.phase = "running"
        }
    }

    Timer {
        id: snapTimer
        interval: 1500
        onTriggered: (win.argValue("snaptarget") === "log" ? logWin.contentItem : frame).grabToImage(function (r) {
            r.saveToFile(win.argValue("snapshot"))
            Qt.quit()
        })
    }

    Rectangle {
        id: frame
        anchors.fill: parent
        anchors.margins: win.maximized ? 0 : 1
        radius: win.maximized ? 0 : 12
        color: Ui.bg
        border.color: Ui.line
        border.width: win.maximized ? 0 : 1
        clip: true
        Behavior on color { ColorAnimation { duration: 200 } }

        TitleBar {
            id: titleBar
            win: win
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
        }

        WelcomePage {
            anchors.top: titleBar.bottom
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            visible: !Launcher.linked && win.argValue("forcelinked") === ""
        }

        Row {
            visible: Launcher.linked || win.argValue("forcelinked") !== ""
            anchors.top: titleBar.bottom
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right

            Sidebar {
                id: sidebar
                height: parent.height
                page: win.page
                buildList: win.buildList
                onNavigate: function (p) { win.page = p }
                onRefreshRequested: Launcher.refresh()
            }

            Item {
                width: parent.width - sidebar.width
                height: parent.height
                clip: true

                Loader {
                    anchors.fill: parent
                    sourceComponent: win.page === "settings" ? settingsPage : (win.page === "home" ? homePage : buildStub)
                }
                Rectangle {
                    id: updateBanner
                    visible: Launcher.updateVersion.length > 0 || win.argValue("fakeupdate") !== ""
                    anchors.bottom: parent.bottom
                    anchors.right: parent.right
                    anchors.margins: 16
                    width: bannerRow.implicitWidth + 32
                    height: 52
                    radius: 12
                    color: Ui.panel
                    border.color: Ui.accent
                    Row {
                        id: bannerRow
                        anchors.centerIn: parent
                        spacing: 14
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            color: Ui.text
                            font.pixelSize: 13
                            text: qsTr("Новая версия лаунчера готова") + " " + Launcher.updateVersion
                        }
                        AppButton {
                            anchors.verticalCenter: parent.verticalCenter
                            primary: true
                            enabled: !Launcher.updating
                            text: Launcher.updating ? qsTr("Установка…") : qsTr("Обновить")
                            onClicked: Launcher.installUpdate()
                        }
                    }
                }
                Component {
                    id: homePage
                    HomePage {
                        builds: win.buildList
                        news: win.newsList
                        lang: win.lang
                        onOpenBuild: function (s) { win.openBuild(s) }
                        // «Играть» с главной: открываем профиль (там прогресс) и запускаем
                        onPlayBuild: function (b) { win.openBuild(b.slug); Game.play(JSON.stringify(b)) }
                    }
                }
                Component { id: settingsPage; SettingsPage { builds: win.allBuilds } }
                Component {
                    id: buildStub
                    BuildPage {
                        lang: win.lang
                        tab: win.argValue("tab") || "overview"
                        demoContent: win.argValue("opencontent") !== ""
                        build: {
                            var slug = win.page.substring(6)
                            for (var i = 0; i < win.buildList.length; i++)
                                if (win.buildList[i].slug === slug) return win.buildList[i]
                            return null
                        }
                    }
                }
            }
        }
    }

    // Согласие с политикой конфиденциальности при первом запуске
    Rectangle {
        parent: frame
        z: 100
        visible: !Ui.privacyAccepted || win.argValue("consent") !== ""
        anchors.fill: parent
        anchors.topMargin: titleBar.height
        color: Qt.rgba(0, 0, 0, 0.72)
        MouseArea { anchors.fill: parent; hoverEnabled: true }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 500)
            height: col.implicitHeight + 48
            radius: 14
            color: Ui.panel
            border.color: Ui.line
            Column {
                id: col
                anchors.fill: parent
                anchors.margins: 24
                spacing: 14
                Text { text: qsTr("Перед началом"); color: Ui.text; font.pixelSize: 20; font.bold: true }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    color: Ui.muted
                    font.pixelSize: 13
                    text: qsTr("Лаунчер и игра передают на серверы Void Servers данные, нужные для игры: идентификатор Steam, сведения об устройстве и список установленных модов. Данные хранятся 12 месяцев и используются только для работы сервера и защиты от нечестной игры. Подробности — в политике конфиденциальности на сайте.")
                }
                Row {
                    spacing: 10
                    AppButton { text: qsTr("Принять"); primary: true; onClicked: Ui.acceptPrivacy() }
                    AppButton { text: qsTr("Выйти"); onClicked: Qt.quit() }
                }
            }
        }
    }

    // Края для изменения размера безрамочного окна
    Repeater {
        model: [
            { e: Qt.LeftEdge, l: true, t: false, r: false, b: false, c: Qt.SizeHorCursor },
            { e: Qt.RightEdge, l: false, t: false, r: true, b: false, c: Qt.SizeHorCursor },
            { e: Qt.TopEdge, l: false, t: true, r: false, b: false, c: Qt.SizeVerCursor },
            { e: Qt.BottomEdge, l: false, t: false, r: false, b: true, c: Qt.SizeVerCursor },
            { e: Qt.LeftEdge | Qt.TopEdge, l: true, t: true, r: false, b: false, c: Qt.SizeFDiagCursor },
            { e: Qt.RightEdge | Qt.BottomEdge, l: false, t: false, r: true, b: true, c: Qt.SizeFDiagCursor },
            { e: Qt.RightEdge | Qt.TopEdge, l: false, t: true, r: true, b: false, c: Qt.SizeBDiagCursor },
            { e: Qt.LeftEdge | Qt.BottomEdge, l: true, t: false, r: false, b: true, c: Qt.SizeBDiagCursor }
        ]
        delegate: MouseArea {
            required property var modelData
            enabled: !win.maximized
            hoverEnabled: true
            cursorShape: modelData.c
            x: modelData.l ? 0 : (modelData.r ? win.width - win.edge : win.edge * (modelData.t || modelData.b ? 1 : 0))
            y: modelData.t ? 0 : (modelData.b ? win.height - win.edge : win.edge * (modelData.l || modelData.r ? 1 : 0))
            width: (modelData.l || modelData.r) ? win.edge : win.width - win.edge * 2
            height: (modelData.t || modelData.b) ? win.edge : win.height - win.edge * 2
            onPressed: win.startSystemResize(modelData.e)
        }
    }
}
