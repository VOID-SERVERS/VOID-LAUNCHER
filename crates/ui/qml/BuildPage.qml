import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import org.voidservers.launcher

// Профиль сборки: шапка с главной кнопкой и вкладки Обзор / Контент / Файлы / Настройки сборки / Журнал.
Item {
    id: root
    property var build: null
    property string lang: "ru"
    property string tab: "overview"
    // подвкладка «Контента» и раскрытые папки «Файлов» переживают переключение вкладок
    property string contentKind: "mod"
    property var openDirs: ({})
    property string startTab: ""
    property string startProject: ""
    property bool demoContent: false

    readonly property string slug: build ? build.slug : ""
    readonly property var statusMap: parse(Game.statuses)
    readonly property var dirMap: parse(Game.dirs)
    readonly property string status: statusMap[slug] || ""
    readonly property bool mine: Game.activeSlug === slug
    readonly property string phase: mine ? Game.phase : "idle"
    readonly property bool busy: phase !== "idle" && phase !== "error"
    readonly property string dir: dirMap[slug] || ""

    function parse(s) { try { return s ? JSON.parse(s) : {} } catch (e) { return {} } }
    function loaderName(l) { return ({ neoforge: "NeoForge", fabric: "Fabric", forge: "Forge", quilt: "Quilt", vanilla: "Vanilla" })[l] || l }
    function text(obj) { return (obj && (obj[lang] || obj.ru)) || "" }
    function msg(m) {
        var p = "Восстановлено файлов: "
        if (m.indexOf(p) === 0) return qsTr("Восстановлено файлов: %1").arg(m.substring(p.length))
        return qsTr(m)
    }
    function request() { if (build) Game.check(JSON.stringify(build)) }
    function play() { Game.play(JSON.stringify(build)) }
    function update() { Game.update(JSON.stringify(build)) }

    onBuildChanged: request()
    Component.onCompleted: { request(); if (startTab) tab = startTab; if (demoContent) { tab = "content"; Qt.callLater(function () { contentDialog.openIt(); if (startProject) contentDialog.view(startProject) }) } }

    function phaseTitle() {
        switch (phase) {
        case "checking": return qsTr("Проверка файлов")
        case "removing": return qsTr("Удаление лишнего")
        case "uninstalling": return qsTr("Удаление сборки")
        case "downloading": return qsTr("Докачка файлов")
        case "java": return qsTr("Установка Java")
        case "minecraft": return qsTr("Установка Minecraft")
        case "launching": return qsTr("Запуск игры")
        case "running": return qsTr("Игра запущена")
        }
        return ""
    }

    // ---------- шапка ----------
    Item {
        id: head
        x: 28
        y: 26
        width: parent.width - 56
        readonly property string banner: {
            try {
                var e = Game.extras ? JSON.parse(Game.extras)[root.build.slug] : null
                return (e && e.banner) || ""
            } catch (err) { return "" }
        }
        // с баннером шапка выше и получает фон с затемнением под текстом
        height: banner.length > 0 ? 140 : 84

        RoundedImage { anchors.fill: parent; radius: 14; source: head.banner }
        Rectangle {
            anchors.fill: parent
            radius: 14
            visible: head.banner.length > 0
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.rgba(Ui.panel.r, Ui.panel.g, Ui.panel.b, 0.92) }
                GradientStop { position: 1; color: Qt.rgba(Ui.panel.r, Ui.panel.g, Ui.panel.b, 0.55) }
            }
        }

        Rectangle {
            id: cover
            x: head.banner.length > 0 ? 18 : 0
            width: 72
            height: 72
            radius: 16
            anchors.verticalCenter: parent.verticalCenter
            color: Ui.panel2
            border.color: Ui.line
            Text { anchors.centerIn: parent; visible: art.status !== Image.Ready; text: root.build ? root.build.title.charAt(0).toUpperCase() : ""; color: Ui.text; font.pixelSize: 30; font.bold: true }
            RoundedImage {
                id: art
                anchors.fill: parent
                anchors.margins: 1
                radius: 15
                source: {
                    try {
                        var e = Game.extras ? JSON.parse(Game.extras)[root.build.slug] : null
                        return (e && e.cover) || ""
                    } catch (err) { return "" }
                }
                sourceSize: Qt.size(144, 144)
            }
        }
        Column {
            anchors.left: cover.right
            anchors.leftMargin: 18
            // название и подпись не заезжают под кнопку и прогресс загрузки
            anchors.right: action.left
            anchors.rightMargin: 16
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            Text { width: parent.width; elide: Text.ElideRight; text: root.build ? root.build.title : ""; color: Ui.text; font.pixelSize: 24; font.bold: true }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: root.build ? [root.build.subtitle, root.build.mcVersion ? "Minecraft " + root.build.mcVersion : "", root.build.loader ? root.loaderName(root.build.loader) : ""].filter(function (x) { return x }).join("  ·  ") : ""
                color: Ui.muted
                font.pixelSize: 13
            }
        }

        // Главная кнопка: одновременно показывается только одно состояние
        Item {
            id: action
            anchors.right: parent.right
            anchors.rightMargin: head.banner.length > 0 ? 18 : 0
            anchors.verticalCenter: parent.verticalCenter
            width: root.busy ? 260 : 170
            height: 56

            AppButton {
                visible: !root.busy
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: 170
                height: 48
                primary: true
                enabled: root.status !== ""
                text: root.status === "notinstalled" ? qsTr("Установить") : (root.status === "update" ? qsTr("Обновить") : (root.status === "ready" ? qsTr("Играть") : qsTr("Проверяем…")))
                onClicked: root.status === "notinstalled" ? installDialog.openIt() : (root.status === "update" ? root.update() : root.play())
            }

            Column {
                visible: root.busy
                anchors.fill: parent
                spacing: 6
                Item {
                    width: parent.width
                    height: 18
                    Text { text: root.phaseTitle(); color: Ui.text; font.pixelSize: 13; font.bold: true; anchors.left: parent.left }
                    Text {
                        visible: Game.progress >= 0 && root.phase !== "running" && root.phase !== "launching"
                        text: Math.round(Game.progress * 100) + "%"
                        color: Ui.muted
                        font.pixelSize: 12
                        anchors.right: parent.right
                    }
                }
                Rectangle {
                    width: parent.width
                    height: 6
                    radius: 3
                    color: Ui.line
                    clip: true
                    Rectangle {
                        id: fill
                        height: parent.height
                        radius: 3
                        width: Game.progress >= 0 ? parent.width * Game.progress : parent.width * 0.3
                        color: Ui.accent
                        Behavior on width { enabled: Game.progress >= 0; NumberAnimation { duration: 180 } }
                        SequentialAnimation on x {
                            running: Game.progress < 0 && root.busy
                            loops: Animation.Infinite
                            // остановленная анимация оставляет сдвиг: с процентами полоска растёт от левого края
                            onRunningChanged: if (!running) fill.x = 0
                            NumberAnimation { from: -fill.width; to: fill.parent.width; duration: 1100; easing.type: Easing.InOutQuad }
                        }
                    }
                }
                Item {
                    width: parent.width
                    height: 18
                    Text {
                        width: parent.width - (stopBtn.visible ? 64 : 0)
                        text: Game.detail
                        color: Ui.muted
                        font.pixelSize: 11
                        elide: Text.ElideMiddle
                    }
                    Text {
                        id: stopBtn
                        visible: root.busy && root.phase !== "uninstalling"
                        text: root.phase === "running" ? qsTr("Остановить") : qsTr("Отменить")
                        color: "#ef5b6b"
                        font.pixelSize: 12
                        anchors.right: parent.right
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Game.stop() }
                    }
                }
            }
        }
    }

    // Сообщение об ошибке или итоге
    Rectangle {
        id: note
        visible: root.mine && Game.message.length > 0
        x: 28
        anchors.top: head.bottom
        anchors.topMargin: 6
        width: parent.width - 56
        height: noteCol.implicitHeight + 22
        radius: 10
        readonly property bool bad: Game.phase === "error"
        color: bad ? Qt.rgba(0.94, 0.36, 0.42, 0.12) : Qt.rgba(0.96, 0.69, 0.26, 0.12)
        border.color: bad ? "#ef5b6b" : "#f5b042"
        property bool details: false
        Column {
            id: noteCol
            x: 14
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 28
            spacing: 8
            Text {
                width: parent.width
                text: root.msg(Game.message)
                color: Ui.text
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
            TextEdit {
                id: detailText
                visible: note.bad && note.details
                width: parent.width
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.Wrap
                text: Game.errorDetail
                color: Ui.muted
                font.pixelSize: 11
                font.family: "Consolas"
            }
            Row {
                visible: note.bad
                spacing: 16
                Repeater {
                    model: [
                        { k: "details", n: note.details ? qsTr("Скрыть подробности") : qsTr("Подробности") },
                        { k: "copy", n: qsTr("Скопировать для поддержки") },
                        { k: "report", n: qsTr("Отправить отчёт") }
                    ]
                    delegate: Text {
                        required property var modelData
                        text: modelData.n
                        color: Ui.text
                        font.pixelSize: 12
                        font.underline: true
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (modelData.k === "details") note.details = !note.details
                                else if (modelData.k === "report") reportDialog.openIt()
                                else {
                                    clip.text = "Void Launcher " + Ui.version + "\n" + root.slug + "\n" + Game.message + "\n" + Game.errorDetail
                                    clip.selectAll(); clip.copy()
                                }
                            }
                        }
                    }
                }
            }
        }
        TextEdit { id: clip; visible: false }
    }

    // ---------- вкладки ----------
    Row {
        id: tabs
        x: 28
        anchors.top: note.visible ? note.bottom : head.bottom
        anchors.topMargin: 14
        spacing: 22
        Repeater {
            model: [
                { key: "overview", name: qsTr("Обзор") },
                { key: "content", name: qsTr("Контент") },
                { key: "files", name: qsTr("Файлы") },
                { key: "settings", name: qsTr("Настройки сборки") },
                { key: "log", name: qsTr("Журнал") }
            ]
            delegate: Item {
                required property var modelData
                width: tabText.implicitWidth
                height: 34
                readonly property bool on: root.tab === modelData.key
                Text {
                    id: tabText
                    anchors.verticalCenter: parent.verticalCenter
                    text: modelData.name
                    color: parent.on ? Ui.text : Ui.muted
                    font.pixelSize: 14
                    font.bold: parent.on
                    Behavior on color { ColorAnimation { duration: 140 } }
                }
                Rectangle {
                    anchors.bottom: parent.bottom
                    anchors.horizontalCenter: parent.horizontalCenter
                    height: 2
                    radius: 1
                    color: Ui.accent
                    width: parent.on ? parent.width : 0
                    Behavior on width { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }
                }
                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.tab = modelData.key }
            }
        }
    }
    Rectangle { x: 28; anchors.top: tabs.bottom; width: parent.width - 56; height: 1; color: Ui.line }

    Item {
        id: body
        x: 28
        anchors.top: tabs.bottom
        anchors.topMargin: 16
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 20
        width: parent.width - 56
        clip: true

        Loader {
            anchors.fill: parent
            sourceComponent: root.tab === "overview" ? overview : (root.tab === "content" ? contentTab : (root.tab === "files" ? filesTab : (root.tab === "settings" ? settingsTab : logTab)))
            onLoaded: { item.opacity = 0; fadeIn.target = item; fadeIn.restart() }
            NumberAnimation { id: fadeIn; property: "opacity"; to: 1; duration: 220 }
        }
    }

    // ---------- Обзор ----------
    Component {
        id: overview
        Column {
            spacing: 14
            Text {
                width: body.width
                text: root.build ? (root.text(root.build.description) || qsTr("Описание не добавлено")) : ""
                color: Ui.text
                font.pixelSize: 14
                wrapMode: Text.WordWrap
                lineHeight: 1.25
            }
            Rectangle {
                width: body.width
                height: facts.height + 28
                radius: 12
                color: Ui.panel
                border.color: Ui.line
                Grid {
                    id: facts
                    x: 18
                    y: 14
                    columns: 2
                    columnSpacing: 40
                    rowSpacing: 8
                    Text { text: qsTr("Версия Minecraft"); color: Ui.muted; font.pixelSize: 13 }
                    Text { text: root.build ? root.build.mcVersion : ""; color: Ui.text; font.pixelSize: 13 }
                    Text { text: qsTr("Загрузчик"); color: Ui.muted; font.pixelSize: 13 }
                    Text { text: root.build ? (root.loaderName(root.build.loader) + " " + (root.build.loaderVersion || "")) : ""; color: Ui.text; font.pixelSize: 13 }
                    Text { text: qsTr("Java"); color: Ui.muted; font.pixelSize: 13 }
                    Text { text: root.build ? root.build.java : ""; color: Ui.text; font.pixelSize: 13 }
                    Text { visible: serverNames.visible; text: qsTr("Серверы"); color: Ui.muted; font.pixelSize: 13 }
                    Text { id: serverNames; visible: text.length > 0; text: root.build && root.build.servers ? root.build.servers.join(", ") : ""; color: Ui.text; font.pixelSize: 13; textFormat: Text.PlainText }
                }
            }
        }
    }

    Component {
        id: contentTab
        ContentTab {
            build: root.build
            locked: root.phase === "running" || root.busy
            kind: root.contentKind
            onKindPicked: function (k) { root.contentKind = k }
            onInstall: function (k) { contentDialog.openIt(k) }
            onShowPlan: contentDialog.openPlan()
            onViewProject: function (k, id) { contentDialog.openProject(k, id) }
        }
    }

    ContentDialog { id: contentDialog; build: root.build; locked: root.phase === "running" || root.busy; z: 5 }
    ReportDialog { id: reportDialog; z: 6 }
    RemoveDialog { id: removeDialog; build: root.build; z: 6 }
    // ---------- Файлы ----------
    Component {
        id: filesTab
        Item {
            id: ft
            property var rows: []
            function load() {
                // jar модов и сами паки живут на вкладке «Контент»
                rows = JSON.parse(Game.files(JSON.stringify(root.build))).filter(function (f) {
                    return !/^(mods\/[^\/]+\.jar|(resourcepacks|shaderpacks)\/[^\/]+\.zip)(\.disabled)?$/i.test(f.path)
                })
            }
            // дерево разворачивается в плоский список видимых строк
            readonly property var tree: {
                var top = { dirs: {}, files: [] }
                rows.forEach(function (f) {
                    var parts = f.path.split("/")
                    var at = top
                    for (var i = 0; i < parts.length - 1; i++) {
                        if (!at.dirs.hasOwnProperty(parts[i])) at.dirs[parts[i]] = { dirs: {}, files: [] }
                        at = at.dirs[parts[i]]
                    }
                    at.files.push({ name: parts[parts.length - 1], file: f })
                })
                function total(d) { return Object.keys(d.dirs).reduce(function (n, k) { return n + total(d.dirs[k]) }, d.files.length) }
                var out = []
                var open = root.openDirs
                function walk(d, prefix, depth) {
                    Object.keys(d.dirs).sort().forEach(function (name) {
                        var path = prefix + name
                        out.push({ dir: true, name: name, path: path, depth: depth, open: open[path] === true, count: total(d.dirs[name]) })
                        if (open[path] === true) walk(d.dirs[name], path + "/", depth + 1)
                    })
                    d.files.forEach(function (f) { out.push({ dir: false, name: f.name, path: f.file.path, depth: depth, locked: f.file.locked, own: f.file.own }) })
                }
                walk(top, "", 0)
                return out
            }
            function flip(path) {
                var at = list.contentY - list.originY
                var next = Object.assign({}, root.openDirs)
                next[path] = !next[path]
                root.openDirs = next
                list.forceLayout()
                list.contentY = list.originY + Math.max(0, Math.min(at, list.contentHeight - list.height))
            }
            Component.onCompleted: load()
            readonly property var build: root.build
            onBuildChanged: load()
            Connections { target: Game; function onPhaseChanged() { if (Game.phase === "idle" || Game.phase === "error") ft.load() } }

            Column {
                id: ftop
                width: parent.width
                spacing: 8
                Text { width: parent.width; text: root.dir; color: Ui.muted; font.pixelSize: 12; elide: Text.ElideMiddle }
                Row {
                    spacing: 10
                    AppButton { text: qsTr("Открыть в проводнике"); onClicked: Game.openDir(root.slug) }
                    AppButton { text: qsTr("Изменить папку"); enabled: !root.busy; onClicked: folderDialog.open() }
                    AppButton { text: qsTr("Проверить целостность"); enabled: !root.busy; onClicked: Game.verify(JSON.stringify(root.build)) }
                    AppButton { text: qsTr("Удалить сборку"); danger: true; enabled: !root.busy && root.status !== "" && root.status !== "notinstalled"; onClicked: removeDialog.openIt() }
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    color: Ui.muted
                    font.pixelSize: 12
                    text: ft.rows.length > 0 ? qsTr("Файлы с замком при каждом запуске возвращаются к версии сборки. Остальные можно менять.") : qsTr("Список появится после установки сборки.")
                }
            }
            ListView {
                id: list
                anchors.top: ftop.bottom
                anchors.topMargin: 10
                anchors.bottom: parent.bottom
                width: parent.width
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {
                    contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                    background: Item {}
                }
                model: ft.tree
                delegate: Rectangle {
                    id: line
                    required property var modelData
                    readonly property int indent: 8 + modelData.depth * 18
                    width: ListView.view.width - 12
                    height: 30
                    radius: 6
                    color: over.containsMouse ? Ui.panel : "transparent"
                    MouseArea {
                        id: over
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: line.modelData.dir ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: if (line.modelData.dir) ft.flip(line.modelData.path)
                    }
                    // направляющие уровней
                    Repeater {
                        model: line.modelData.depth
                        delegate: Rectangle { required property int index; x: 15 + index * 18; width: 1; height: line.height; color: Ui.line }
                    }
                    Icon {
                        visible: line.modelData.dir
                        x: line.indent
                        anchors.verticalCenter: parent.verticalCenter
                        width: 14
                        height: 14
                        source: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/chevron.svg"
                        tint: Ui.muted
                        rotation: line.modelData.open ? 270 : 180
                        Behavior on rotation { NumberAnimation { duration: 140 } }
                    }
                    Text {
                        x: line.indent + 22
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - x - 200
                        elide: Text.ElideMiddle
                        textFormat: Text.PlainText
                        text: line.modelData.name
                        color: line.modelData.locked ? Ui.muted : Ui.text
                        font.pixelSize: line.modelData.dir ? 13 : 12
                        font.bold: line.modelData.dir
                    }
                    Text {
                        visible: line.modelData.dir
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        text: line.modelData.dir ? line.modelData.count : ""
                        color: Ui.muted
                        font.pixelSize: 11
                    }
                    Icon {
                        visible: line.modelData.locked === true
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        width: 14
                        height: 14
                        source: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/lock.svg"
                        tint: Ui.muted
                    }
                    Text {
                        visible: !line.modelData.dir && !line.modelData.locked
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        text: line.modelData.own ? qsTr("свой файл") : qsTr("Сбросить к версии сборки")
                        color: line.modelData.own ? Ui.muted : Ui.text
                        font.pixelSize: 11
                        font.underline: !line.modelData.own
                        MouseArea {
                            anchors.fill: parent
                            enabled: !line.modelData.own && !root.busy
                            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: Game.resetFile(JSON.stringify(root.build), line.modelData.path)
                        }
                    }
                }
            }
        }
    }

    // ---------- Настройки сборки ----------
    Component {
        id: settingsTab
        Column {
            id: sc
            spacing: 14
            property var s: JSON.parse(Game.buildSettings(root.slug))
            property bool own: s.own
            property bool safe: s.safeMode
            property bool full: s.fullscreen
            function save() {
                Game.saveBuildSettings(root.slug, JSON.stringify({
                    memoryMb: parseInt(mem.text) || 0, jvmArgs: jvm.text, safeMode: safe, own: own,
                    width: parseInt(winW.text) || 0, height: parseInt(winH.text) || 0, fullscreen: full }))
            }
            Toggle { text: qsTr("Безопасный режим: запуск без своих модов"); checked: sc.safe; onToggled: function (on) { sc.safe = on; sc.save() } }
            Toggle { text: qsTr("Персональные настройки сборки"); checked: sc.own; onToggled: function (on) { sc.own = on; sc.save() } }
            Text { visible: !sc.own; text: qsTr("Используются общие настройки игры из раздела «Настройки»."); color: Ui.muted; font.pixelSize: 12 }
            Column {
                visible: sc.own
                spacing: 10
                Text { text: qsTr("Память Java, МБ (пусто — автоматически)"); color: Ui.muted; font.pixelSize: 12 }
                Field { id: mem; width: 220; text: sc.s.memoryMb > 0 ? sc.s.memoryMb : ""; placeholderText: "4096"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: sc.save() }
                Text { text: qsTr("Дополнительные аргументы JVM"); color: Ui.muted; font.pixelSize: 12 }
                Field { id: jvm; width: body.width; text: sc.s.jvmArgs; onTextEdited: sc.save() }
                Text { text: qsTr("Разрешение окна игры (пусто — как решит игра)"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Field { id: winW; width: 100; text: sc.s.width > 0 ? sc.s.width : ""; placeholderText: "1280"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: sc.save() }
                    Text { text: "×"; color: Ui.muted; anchors.verticalCenter: parent.verticalCenter }
                    Field { id: winH; width: 100; text: sc.s.height > 0 ? sc.s.height : ""; placeholderText: "720"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: sc.save() }
                }
                Toggle { text: qsTr("Полный экран"); checked: sc.full; onToggled: function (on) { sc.full = on; sc.save() } }
            }
        }
    }

    // ---------- Журнал ----------
    Component {
        id: logTab
        Item {
            Row {
                id: logBar
                spacing: 10
                AppButton { text: qsTr("Очистить"); icon: "trash"; onClicked: Game.clearLog() }
                AppButton { text: qsTr("Копировать"); icon: "copy"; onClicked: { logView.selectAll(); logView.copy(); logView.deselect() } }
            }
            Rectangle {
                anchors.top: logBar.bottom
                anchors.topMargin: 10
                anchors.bottom: parent.bottom
                width: parent.width
                radius: 10
                color: Ui.panel
                border.color: Ui.line
                Flickable {
                    id: lf
                    anchors.fill: parent
                    anchors.margins: 10
                    contentHeight: logView.height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: ScrollBar {
                        policy: lf.contentHeight > lf.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                        contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                        background: Item {}
                    }
                    TextEdit {
                        id: logView
                        width: lf.width - 12
                        readOnly: true
                        selectByMouse: true
                        wrapMode: TextEdit.Wrap
                        color: Ui.text
                        font.family: "Consolas"
                        font.pixelSize: 12
                        text: Game.log.length > 0 ? Game.log : qsTr("Журнал появится после запуска игры")
                        onTextChanged: if (lf.contentHeight > lf.height) lf.contentY = lf.contentHeight - lf.height
                    }
                }
            }
        }
    }

    FolderDialog {
        id: folderDialog
        title: qsTr("Папка игры")
        onAccepted: {
            Game.setDir(root.slug, selectedFolder.toString())
            Game.check(JSON.stringify(root.build))
        }
    }

    // ---------- Диалог установки с выбором папки ----------
    Item {
        id: installDialog
        anchors.fill: parent
        visible: opacity > 0
        opacity: 0
        Behavior on opacity { NumberAnimation { duration: 180 } }
        function openIt() { opacity = 1 }
        function closeIt() { opacity = 0 }

        Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.5 * installDialog.opacity }
        MouseArea { anchors.fill: parent; onClicked: installDialog.closeIt(); onWheel: function (w) { w.accepted = true } }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 60)
            height: dlgCol.height + 44
            radius: 14
            color: Ui.panel
            border.color: Ui.line
            scale: 0.94 + 0.06 * installDialog.opacity
            MouseArea { anchors.fill: parent }
            Column {
                id: dlgCol
                x: 22
                y: 22
                width: parent.width - 44
                spacing: 14
                Text { text: qsTr("Установка: %1").arg(root.build ? root.build.title : ""); color: Ui.text; font.pixelSize: 18; font.bold: true }
                Text { text: qsTr("Папка для игры"); color: Ui.muted; font.pixelSize: 12 }
                Rectangle {
                    width: parent.width
                    height: 42
                    radius: 10
                    color: Ui.bg
                    border.color: Ui.line
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 12
                        width: parent.width - 24
                        text: root.dir
                        color: Ui.text
                        font.pixelSize: 13
                        elide: Text.ElideMiddle
                    }
                }
                Row {
                    spacing: 10
                    anchors.right: parent.right
                    AppButton { text: qsTr("Выбрать папку"); onClicked: folderDialog.open() }
                    AppButton { text: qsTr("Отмена"); onClicked: installDialog.closeIt() }
                    AppButton { text: qsTr("Установить"); primary: true; onClicked: { installDialog.closeIt(); root.update() } }
                }
            }
        }
    }
}
