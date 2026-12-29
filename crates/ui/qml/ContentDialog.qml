import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Окно «Установить контент»: моды, ресурспаки, шейдеры. Один проект без зависимостей ставится сразу,
// несколько или с зависимостями — после подтверждения списка.
Item {
    id: root
    property var build: null
    property string kind: "mod"
    property string selectedId: ""
    property string picture: ""

    anchors.fill: parent
    visible: opacity > 0
    opacity: 0
    Behavior on opacity { NumberAnimation { duration: 180 } }

    readonly property var hits: parseList(Content.results)
    readonly property var steps: parseList(Content.plan)
    readonly property bool planning: steps.length > 0 || Content.resolving
    // ----- отбор на боковой панели -----
    property var picked: []
    property string sort: ""
    property bool clientOnly: true
    property bool compatibleOnly: true
    property bool locked: false
    property bool hideInstalled: false
    // отмеченное для установки разом: [{kind, id}]
    property var selected: []
    // только что поставленное: в открытом списке помечается без нового поиска, чтобы не терять место
    property var added: []
    property bool fromUpdates: false
    function isSelected(id) { return selected.some(function (s) { return s.id === id }) }
    function toggleSelected(id) {
        var next = selected.filter(function (s) { return s.id !== id })
        if (next.length === selected.length) next.push({ kind: kind, id: id })
        selected = next
    }
    onBuildChanged: { selected = []; added = [] }
    readonly property bool wide: card.width >= 620
    readonly property var categories: {
        "mod": [["optimization", qsTr("Оптимизация")], ["utility", qsTr("Утилиты")], ["decoration", qsTr("Декор")], ["adventure", qsTr("Приключения")], ["equipment", qsTr("Снаряжение")], ["food", qsTr("Еда")], ["game-mechanics", qsTr("Механики")], ["magic", qsTr("Магия")], ["management", qsTr("Управление")], ["mobs", qsTr("Мобы")], ["social", qsTr("Общение")], ["storage", qsTr("Хранение")], ["technology", qsTr("Техника")], ["transportation", qsTr("Транспорт")], ["worldgen", qsTr("Генерация мира")], ["library", qsTr("Библиотеки")]],
        "resourcepack": [["16x", "16x"], ["32x", "32x"], ["64x", "64x"], ["128x", "128x"], ["vanilla-like", qsTr("Как ваниль")], ["simplistic", qsTr("Простые")], ["realistic", qsTr("Реализм")], ["themed", qsTr("Тематические")], ["tweaks", qsTr("Мелкие правки")], ["gui", qsTr("Интерфейс")], ["blocks", qsTr("Блоки")], ["items", qsTr("Предметы")], ["entities", qsTr("Существа")], ["environment", qsTr("Окружение")]],
        "shader": [["vanilla-like", qsTr("Как ваниль")], ["semi-realistic", qsTr("Полуреализм")], ["realistic", qsTr("Реализм")], ["fantasy", qsTr("Фэнтези")], ["cartoon", qsTr("Мультяшные")], ["potato", qsTr("Для слабых ПК")], ["low", qsTr("Лёгкие")], ["medium", qsTr("Средние")], ["high", qsTr("Тяжёлые")]]
    }
    function filter() { return JSON.stringify({ categories: picked, sort: sort, compatible: compatibleOnly, clientOnly: clientOnly, hideInstalled: hideInstalled }) }
    function pickKind(k) { if (kind !== k) { kind = k; picked = [] } }
    function toggleCategory(c) {
        var next = picked.filter(function (p) { return p !== c })
        if (next.length === picked.length) next.push(c)
        picked = next
        doSearch()
    }

    // ----- страница проекта -----
    readonly property var page: { try { return Content.page ? JSON.parse(Content.page) : null } catch (e) { return null } }
    readonly property bool viewing: page !== null || Content.loadingPage
    function view(id) { pageScroll.contentY = 0; Content.openProject(JSON.stringify(build), id) }
    function openProject(k, id) { if (k) pickKind(k); fromUpdates = false; selected = []; added = []; opacity = 1; Content.clearPlan(); doSearch(); view(id) }
    function install(k, id, version) { selectedId = id; Content.resolve(JSON.stringify(build), k, id, version) }
    property int versionIndex: 0
    readonly property var choice: page && page.choices && page.choices.length > 0 ? page.choices[Math.min(versionIndex, page.choices.length - 1)] : null
    onPageChanged: {
        if (!page) return
        // открывается на включённой версии, а если мода нет — на той, что поставит кнопка без выбора
        var at = page.choices.findIndex(function (v) { return v.active })
        if (at < 0) at = page.choices.findIndex(function (v) { return v.channel === "release" })
        var pick = Math.max(0, at)
        versionIndex = pick
        Qt.callLater(function () { versionBox.currentIndex = pick })
    }
    function act() {
        if (choice.path.length > 0) {
            Content.setFileEnabled(JSON.stringify(build), choice.path, true)
            if (Content.error.length === 0) Content.openProject(JSON.stringify(build), page.id)
        } else {
            install(page.project_type, page.id, choice.id)
        }
    }
    function count(n) { return n >= 1000000 ? (n / 1000000).toFixed(1) + " " + qsTr("млн") : n >= 1000 ? Math.round(n / 1000) + " " + qsTr("тыс.") : n }
    function parseList(s) { try { return s ? JSON.parse(s) : [] } catch (e) { return [] } }
    function openIt(k) {
        if (k) pickKind(k)
        // запрещённый сборкой тип заменяется первым разрешённым
        if (!allows(kind)) pickKind(["mod", "resourcepack", "shader"].find(allows) || kind)
        fromUpdates = false
        selected = []
        added = []
        opacity = 1
        Content.clearPlan()
        Content.closeProject()
        doSearch()
    }
    function openPlan() { fromUpdates = true; opacity = 1 }
    function allows(k) {
        var r = build && build.rules ? build.rules : {}
        return !(k === "mod" ? r.noUserMods : k === "resourcepack" ? r.noUserResourcepacks : r.noUserShaders)
    }
    function closeIt() { if (!Content.installing) { picture = ""; opacity = 0 } }
    function doSearch() { list.positionViewAtBeginning(); Content.search(JSON.stringify(build), kind, query.text, filter(), 0) }
    function more() { Content.search(JSON.stringify(build), kind, query.text, filter(), hits.length) }
    function sizeText(n) { return n > 1048576 ? (n / 1048576).toFixed(1) + " " + qsTr("МБ") : Math.max(1, Math.round(n / 1024)) + " " + qsTr("КБ") }

    Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.55 * root.opacity }
    MouseArea { anchors.fill: parent; onClicked: root.closeIt(); onWheel: function (w) { w.accepted = true } }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: Math.min(Math.max(720, Ui.contentW > 0 ? Ui.contentW : 980), parent.width - 48)
        height: Math.min(Math.max(420, Ui.contentH > 0 ? Ui.contentH : 640), parent.height - 40)
        radius: 14
        color: Ui.panel
        border.color: Ui.line
        scale: 0.95 + 0.05 * root.opacity
        MouseArea { anchors.fill: parent }

        // уголок изменения размера; окно растёт из центра, поэтому смещение удваивается
        Text {
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 6
            text: "◢"
            color: Ui.muted
            font.pixelSize: 11
            z: 3
            MouseArea {
                anchors.fill: parent
                anchors.margins: -6
                cursorShape: Qt.SizeFDiagCursor
                property point start
                property size from
                onPressed: function (m) { start = mapToItem(root, m.x, m.y); from = Qt.size(card.width, card.height) }
                onPositionChanged: function (m) {
                    var p = mapToItem(root, m.x, m.y)
                    Ui.contentW = Math.round(from.width + 2 * (p.x - start.x))
                    Ui.contentH = Math.round(from.height + 2 * (p.y - start.y))
                }
                onReleased: Ui.saveContentSize(card.width, card.height)
            }
        }

        Item {
            id: top
            x: 22
            y: 18
            width: parent.width - 44
            height: 30
            Text { text: qsTr("Установить контент"); color: Ui.text; font.pixelSize: 18; font.bold: true; anchors.verticalCenter: parent.verticalCenter }
            Text {
                text: "✕"
                color: Ui.muted
                font.pixelSize: 16
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                MouseArea { anchors.fill: parent; anchors.margins: -8; cursorShape: Qt.PointingHandCursor; onClicked: root.closeIt() }
            }
        }

        // ----- боковая панель отбора -----
        Flickable {
            id: side
            visible: searchPane.visible && root.wide
            x: 22
            anchors.top: top.bottom
            anchors.topMargin: 12
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 18
            width: 190
            clip: true
            contentHeight: filters.height
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: filters
                width: side.width
                spacing: 2

                component Heading: Text { color: Ui.muted; font.pixelSize: 11; font.bold: true; topPadding: 10; bottomPadding: 4 }
                component Choice: Rectangle {
                    property string label: ""
                    property bool on: false
                    signal picked()
                    width: filters.width - 6
                    height: 28
                    radius: 8
                    color: on ? Ui.sel : (hover.containsMouse ? Ui.panel2 : "transparent")
                    Behavior on color { ColorAnimation { duration: 120 } }
                    Text { x: 10; anchors.verticalCenter: parent.verticalCenter; text: parent.label; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 12 }
                    MouseArea { id: hover; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: parent.picked() }
                }

                Heading { text: qsTr("Тип"); topPadding: 0 }
                Repeater {
                    model: [{ k: "mod", n: qsTr("Моды") }, { k: "resourcepack", n: qsTr("Ресурспаки") }, { k: "shader", n: qsTr("Шейдеры") }]
                    delegate: Choice {
                        required property var modelData
                        visible: root.allows(modelData.k)
                        label: modelData.n
                        on: root.kind === modelData.k
                        onPicked: { root.pickKind(modelData.k); root.doSearch() }
                    }
                }
                Heading { text: qsTr("Отбор") }
                Choice {
                    label: (on ? "✓  " : "") + qsTr("Подходит сборке")
                    on: root.compatibleOnly
                    onPicked: { root.compatibleOnly = !root.compatibleOnly; root.doSearch() }
                }
                Choice {
                    visible: root.kind === "mod"
                    label: (on ? "✓  " : "") + qsTr("Только клиентские")
                    on: root.clientOnly
                    onPicked: { root.clientOnly = !root.clientOnly; root.doSearch() }
                }
                Choice {
                    label: (on ? "✓  " : "") + qsTr("Скрывать установленные")
                    on: root.hideInstalled
                    onPicked: { root.hideInstalled = !root.hideInstalled; root.doSearch() }
                }
                Heading { text: qsTr("Сортировка") }
                Repeater {
                    model: [{ k: "", n: qsTr("По умолчанию") }, { k: "downloads", n: qsTr("По скачиваниям") }, { k: "updated", n: qsTr("Недавно обновлённые") }, { k: "newest", n: qsTr("Новые") }]
                    delegate: Choice {
                        required property var modelData
                        label: modelData.n
                        on: root.sort === modelData.k
                        onPicked: { root.sort = modelData.k; root.doSearch() }
                    }
                }
                Heading { text: qsTr("Категории") }
                Repeater {
                    model: root.categories[root.kind]
                    delegate: Choice {
                        required property var modelData
                        label: modelData[1]
                        on: root.picked.indexOf(modelData[0]) >= 0
                        onPicked: root.toggleCategory(modelData[0])
                    }
                }
            }
        }

        // ----- поиск -----
        Column {
            id: searchPane
            visible: !root.planning && !Content.installing && !root.viewing
            x: root.wide ? 22 + side.width + 14 : 22
            anchors.top: top.bottom
            anchors.topMargin: 12
            width: parent.width - x - 22
            spacing: 10

            // в узком окне вместо боковой панели остаётся выбор типа
            Row {
                visible: !root.wide
                spacing: 8
                Repeater {
                    model: [{ k: "mod", n: qsTr("Моды") }, { k: "resourcepack", n: qsTr("Ресурспаки") }, { k: "shader", n: qsTr("Шейдеры") }]
                    delegate: AppButton {
                        required property var modelData
                        height: 30
                        text: modelData.n
                        primary: root.kind === modelData.k
                        onClicked: { root.pickKind(modelData.k); root.doSearch() }
                    }
                }
            }
            TextField {
                id: query
                width: parent.width
                placeholderText: qsTr("Поиск на Modrinth")
                color: Ui.text
                onTextChanged: debounce.restart()
                background: Rectangle { radius: 10; color: Ui.bg; border.color: query.activeFocus ? Ui.accent : Ui.line }
                Timer { id: debounce; interval: 450; onTriggered: root.doSearch() }
            }
            Text {
                visible: Content.error.length > 0
                width: parent.width
                text: Content.error
                color: "#ef5b6b"
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }

            Row {
                id: bulk
                visible: root.selected.length > 0
                spacing: 10
                Text { anchors.verticalCenter: parent.verticalCenter; text: qsTr("Выбрано: %1").arg(root.selected.length); color: Ui.text; font.pixelSize: 13 }
                AppButton { height: 32; primary: true; enabled: !root.locked && !Content.resolving; text: qsTr("Установить выбранные"); onClicked: Content.resolveMany(JSON.stringify(root.build), JSON.stringify(root.selected)) }
                AppButton { height: 32; text: qsTr("Снять выбор"); onClicked: root.selected = [] }
            }
            ListView {
                id: list
                width: parent.width
                height: card.height - (root.wide ? 124 : 164) - (bulk.visible ? 42 : 0)
                clip: true
                spacing: 6
                model: root.hits
                footer: Item {
                    width: list.width - 12
                    height: more.visible ? 44 : 0
                    AppButton {
                        id: more
                        anchors.centerIn: parent
                        height: 32
                        visible: root.hits.length > 0 && root.hits.length < Content.total
                        enabled: !Content.searching
                        text: qsTr("Показать ещё")
                        onClicked: root.more()
                    }
                }
                // новая порция дописывается в конец: место в списке сохраняется
                property real keep: 0
                onContentYChanged: if (!Content.searching) keep = contentY - originY
                onCountChanged: if (count > 20) { forceLayout(); contentY = originY + keep }
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {
                    policy: list.contentHeight > list.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                    contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                    background: Item {}
                }
                delegate: Rectangle {
                    required property var modelData
                    width: list.width - 12
                    height: 68
                    radius: 10
                    color: area.containsMouse && modelData.compatible ? Ui.panel2 : Ui.bg
                    border.color: Ui.line
                    opacity: modelData.compatible ? 1 : 0.45
                    Behavior on color { ColorAnimation { duration: 120 } }
                    Rectangle {
                        id: ico
                        x: 10
                        anchors.verticalCenter: parent.verticalCenter
                        width: 46
                        height: 46
                        radius: 9
                        color: Ui.sel
                        clip: true
                        Image {
                            anchors.fill: parent
                            source: modelData.icon_path ? "file:///" + modelData.icon_path : ""
                            asynchronous: true
                            fillMode: Image.PreserveAspectCrop
                            sourceSize.width: 92
                            sourceSize.height: 92
                        }
                    }
                    readonly property bool have: modelData.installed || root.added.indexOf(modelData.project_id) >= 0
                    readonly property bool selectable: modelData.compatible && !modelData.banned && !have && !root.locked
                    Column {
                        anchors.left: ico.right
                        anchors.leftMargin: 12
                        anchors.right: status.left
                        anchors.rightMargin: 10
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 2
                        Text { width: parent.width; text: modelData.title + (modelData.author ? "  ·  " + modelData.author : ""); color: Ui.text; font.pixelSize: 14; font.bold: true; elide: Text.ElideRight }
                        Text { width: parent.width; text: modelData.description; color: Ui.muted; font.pixelSize: 12; elide: Text.ElideRight }
                    }
                    Text {
                        id: status
                        anchors.right: parent.right
                        anchors.rightMargin: parent.selectable ? 50 : 12
                        anchors.verticalCenter: parent.verticalCenter
                        text: modelData.banned ? qsTr("Запрещено в этой сборке") : parent.have ? qsTr("Уже есть") : (modelData.compatible ? "" : qsTr("Не подходит этой сборке"))
                        color: modelData.banned ? "#ef5b6b" : Ui.muted
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.view(modelData.project_id)
                    }
                    // поверх щелчка по строке: отметка для установки нескольких сразу
                    Rectangle {
                        readonly property bool on: root.isSelected(modelData.project_id)
                        visible: parent.selectable
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        width: 28
                        height: 28
                        radius: 8
                        color: on ? Ui.accent : "transparent"
                        border.color: on || tick.containsMouse ? Ui.accent : Ui.line
                        Behavior on color { ColorAnimation { duration: 120 } }
                        Text { anchors.centerIn: parent; text: parent.on ? "✓" : "+"; color: parent.on ? Ui.bg : Ui.muted; font.pixelSize: 15; font.bold: true }
                        MouseArea { id: tick; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.toggleSelected(modelData.project_id) }
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: root.hits.length === 0
                    text: Content.searching ? qsTr("Ищем…") : qsTr("Ничего не найдено")
                    color: Ui.muted
                    font.pixelSize: 13
                }
            }
        }

        // ----- страница проекта -----
        Item {
            visible: root.viewing && !root.planning && !Content.installing
            x: 22
            anchors.top: top.bottom
            anchors.topMargin: 12
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 18
            width: parent.width - 44

            AppButton { id: back; height: 30; icon: "back"; text: qsTr("Назад к поиску"); onClicked: Content.closeProject() }
            AppButton {
                id: site
                anchors.left: back.right
                anchors.leftMargin: 8
                height: 30
                visible: root.page !== null
                text: qsTr("Открыть на Modrinth")
                icon: "external"
                onClicked: Qt.openUrlExternally("https://modrinth.com/project/" + root.page.id)
            }
            AppButton {
                anchors.right: parent.right
                height: 30
                primary: true
                visible: root.page !== null
                id: actionButton
                enabled: !root.locked && root.choice !== null && root.page.compatible && !root.page.locked && !root.choice.active
                text: root.page === null ? "" : root.page.banned ? qsTr("Запрещено в этой сборке") : root.page.locked ? qsTr("Закреплено сборкой")
                    : !root.page.compatible || root.choice === null ? qsTr("Не подходит этой сборке")
                    : root.choice.active ? qsTr("Уже есть") : root.choice.path.length > 0 ? qsTr("Включить эту версию") : qsTr("Установить")
                onClicked: root.act()
            }
            VersionBox {
                visible: root.choice !== null && !root.page.locked && !root.page.banned
                anchors.right: actionButton.left
                anchors.rightMargin: 8
                height: 30
                width: Math.min(290, parent.width - back.width - site.width - actionButton.width - 40)
                model: root.page === null ? [] : root.page.choices.map(function (v) {
                    return { label: v.version + (v.channel === "release" ? "" : " (" + v.channel + ")") + "  ·  " + v.date.slice(0, 10) + (v.path.length > 0 ? "  ✓" : "") }
                })
                id: versionBox
                onActivated: function (index) { root.versionIndex = index }
            }
            Text {
                anchors.centerIn: parent
                visible: Content.loadingPage || Content.error.length > 0
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: Content.error.length > 0 ? Content.error : qsTr("Загружаем страницу…")
                color: Ui.muted
                font.pixelSize: 13
            }
            Flickable {
                id: pageScroll
                anchors.top: back.bottom
                anchors.topMargin: 12
                anchors.bottom: parent.bottom
                width: parent.width
                clip: true
                contentHeight: article.height
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {
                    contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                    background: Item {}
                }
                Column {
                    id: article
                    width: pageScroll.width - 14
                    spacing: 14
                    visible: root.page !== null

                    Row {
                        spacing: 14
                        Rectangle {
                            width: 72
                            height: 72
                            radius: 14
                            color: Ui.sel
                            clip: true
                            Image { anchors.fill: parent; source: root.page && root.page.icon_path ? "file:///" + root.page.icon_path : ""; fillMode: Image.PreserveAspectCrop; sourceSize.width: 144; sourceSize.height: 144 }
                        }
                        Column {
                            width: article.width - 86
                            spacing: 4
                            Text { width: parent.width; elide: Text.ElideRight; textFormat: Text.PlainText; text: root.page ? root.page.title : ""; color: Ui.text; font.pixelSize: 20; font.bold: true }
                            Text { width: parent.width; wrapMode: Text.WordWrap; textFormat: Text.PlainText; text: root.page ? root.page.description : ""; color: Ui.muted; font.pixelSize: 13 }
                            Text {
                                width: parent.width
                                wrapMode: Text.WordWrap
                                textFormat: Text.PlainText
                                text: root.page ? qsTr("Скачиваний: ") + root.count(root.page.downloads) + "  ·  " + qsTr("подписчиков: ") + root.count(root.page.followers) + "  ·  " + qsTr("обновлён ") + root.page.updated.slice(0, 10) + (root.page.categories.length > 0 ? "  ·  " + root.page.categories.join(", ") : "") : ""
                                color: Ui.muted
                                font.pixelSize: 11
                            }
                        }
                    }
                    ListView {
                        visible: count > 0
                        width: article.width
                        height: visible ? 150 : 0
                        orientation: ListView.Horizontal
                        spacing: 8
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: root.page ? root.page.pictures : []
                        delegate: Rectangle {
                            required property var modelData
                            width: 260
                            height: 146
                            radius: 10
                            color: Ui.bg
                            border.color: Ui.line
                            Image { anchors.fill: parent; anchors.margins: 1; source: "file:///" + modelData; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 1040 }
                            // по щелчку картинка открывается во всё окно
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.picture = parent.modelData }
                        }
                    }
                    Text {
                        width: article.width
                        wrapMode: Text.Wrap
                        textFormat: Text.MarkdownText
                        text: root.page ? root.page.body : ""
                        color: Ui.text
                        linkColor: Ui.accent
                        font.pixelSize: 13
                        onLinkActivated: function (link) { if (link.indexOf("https://") === 0) Qt.openUrlExternally(link) }
                        HoverHandler { cursorShape: parent.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor }
                    }
                }
            }
        }

        Rectangle {
            visible: root.picture.length > 0 && root.viewing
            anchors.fill: parent
            radius: 14
            color: "#e6000000"
            z: 4
            Image { anchors.fill: parent; anchors.margins: 24; source: root.picture ? "file:///" + root.picture : ""; fillMode: Image.PreserveAspectFit }
            MouseArea { anchors.fill: parent; onClicked: root.picture = ""; onWheel: function (w) { w.accepted = true } }
        }

        // ----- подтверждение списка -----
        Column {
            visible: root.planning && !Content.installing
            x: 22
            anchors.top: top.bottom
            anchors.topMargin: 14
            width: parent.width - 44
            spacing: 12
            Text { text: Content.resolving ? qsTr("Собираем список…") : qsTr("Будет установлено:"); color: Ui.text; font.pixelSize: 14; font.bold: true }
            ListView {
                width: parent.width
                height: Math.min(contentHeight, card.height - 190)
                spacing: 8
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {
                    contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                    background: Item {}
                }
                model: root.steps
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width - 12
                    height: 46
                    radius: 10
                    color: Ui.bg
                    border.color: Ui.line
                    Text { x: 14; anchors.verticalCenter: parent.verticalCenter; text: modelData.title + "  " + modelData.version; color: Ui.text; font.pixelSize: 13 }
                    Text {
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        text: (modelData.dependency ? qsTr("зависимость  ·  ") : "") + root.sizeText(modelData.size)
                        color: Ui.muted
                        font.pixelSize: 12
                    }
                }
            }
            Row {
                spacing: 10
                anchors.right: parent.right
                AppButton { text: qsTr("Назад"); onClicked: Content.clearPlan() }
                AppButton {
                    text: qsTr("Установить")
                    primary: true
                    enabled: !root.locked && !Content.resolving && root.steps.length > 0
                    onClicked: Content.installPlan(JSON.stringify(root.build))
                }
            }
            Text { visible: Content.error.length > 0; width: parent.width; text: Content.error; color: "#ef5b6b"; font.pixelSize: 12; wrapMode: Text.WordWrap }
        }

        // ----- прогресс установки -----
        Column {
            visible: Content.installing
            anchors.centerIn: parent
            width: parent.width - 120
            spacing: 12
            Text { text: qsTr("Установка…"); color: Ui.text; font.pixelSize: 16; font.bold: true; anchors.horizontalCenter: parent.horizontalCenter }
            Rectangle {
                width: parent.width
                height: 6
                radius: 3
                color: Ui.line
                Rectangle {
                    height: parent.height
                    radius: 3
                    width: parent.width * Content.progress
                    color: Ui.accent
                    Behavior on width { NumberAnimation { duration: 180 } }
                }
            }
            Text { text: Content.detail; color: Ui.muted; font.pixelSize: 12; anchors.horizontalCenter: parent.horizontalCenter }
        }
    }

    // Обновления после установки закрывают окно. Из поиска окно остаётся открытым: можно ставить дальше
    Connections {
        target: Content
        function onInstallingChanged() {
            if (Content.installing || Content.error.length > 0 || root.opacity === 0) return
            if (root.fromUpdates) { root.opacity = 0; return }
            // план очищается следом за этим сигналом, пока в нём видно, что поставлено
            var done = root.steps.map(function (s) { return s.project_id })
            root.added = root.added.concat(done)
            root.selected = root.selected.filter(function (s) { return done.indexOf(s.id) < 0 })
            if (root.page !== null) Content.openProject(JSON.stringify(root.build), root.page.id)
        }
    }
}
