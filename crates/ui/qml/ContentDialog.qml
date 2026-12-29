import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Окно «Установить контент»: моды, ресурспаки, шейдеры. Сначала список с зависимостями, скачивание после подтверждения.
Item {
    id: root
    property var build: null
    property string kind: "mod"
    property string selectedId: ""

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
    readonly property bool wide: card.width >= 620
    readonly property var categories: {
        "mod": [["optimization", qsTr("Оптимизация")], ["utility", qsTr("Утилиты")], ["decoration", qsTr("Декор")], ["adventure", qsTr("Приключения")], ["equipment", qsTr("Снаряжение")], ["food", qsTr("Еда")], ["game-mechanics", qsTr("Механики")], ["magic", qsTr("Магия")], ["management", qsTr("Управление")], ["mobs", qsTr("Мобы")], ["social", qsTr("Общение")], ["storage", qsTr("Хранение")], ["technology", qsTr("Техника")], ["transportation", qsTr("Транспорт")], ["worldgen", qsTr("Генерация мира")], ["library", qsTr("Библиотеки")]],
        "resourcepack": [["16x", "16x"], ["32x", "32x"], ["64x", "64x"], ["128x", "128x"], ["vanilla-like", qsTr("Как ваниль")], ["simplistic", qsTr("Простые")], ["realistic", qsTr("Реализм")], ["themed", qsTr("Тематические")], ["tweaks", qsTr("Мелкие правки")], ["gui", qsTr("Интерфейс")], ["blocks", qsTr("Блоки")], ["items", qsTr("Предметы")], ["entities", qsTr("Существа")], ["environment", qsTr("Окружение")]],
        "shader": [["vanilla-like", qsTr("Как ваниль")], ["semi-realistic", qsTr("Полуреализм")], ["realistic", qsTr("Реализм")], ["fantasy", qsTr("Фэнтези")], ["cartoon", qsTr("Мультяшные")], ["potato", qsTr("Для слабых ПК")], ["low", qsTr("Лёгкие")], ["medium", qsTr("Средние")], ["high", qsTr("Тяжёлые")]]
    }
    function filter() { return JSON.stringify({ categories: picked, sort: sort, compatible: compatibleOnly, clientOnly: clientOnly }) }
    function pickKind(k) { if (kind !== k) { kind = k; picked = [] } }
    function toggleCategory(c) {
        var next = picked.filter(function (p) { return p !== c })
        if (next.length === picked.length) next.push(c)
        picked = next
        doSearch()
    }

    function parseList(s) { try { return s ? JSON.parse(s) : [] } catch (e) { return [] } }
    function openIt(k) {
        if (k) pickKind(k)
        opacity = 1
        Content.clearPlan()
        doSearch()
    }
    function openPlan() { opacity = 1 }
    function closeIt() { if (!Content.installing) opacity = 0 }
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
            visible: !root.planning && !Content.installing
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

            ListView {
                id: list
                width: parent.width
                height: card.height - (root.wide ? 124 : 164)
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
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        text: modelData.banned ? qsTr("Запрещено в этой сборке") : modelData.installed ? qsTr("Уже есть") : (modelData.compatible ? "" : qsTr("Не подходит этой сборке"))
                        color: modelData.banned ? "#ef5b6b" : Ui.muted
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: modelData.compatible && !modelData.installed
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: { root.selectedId = modelData.project_id; Content.resolve(JSON.stringify(root.build), root.kind, modelData.project_id) }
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

        // ----- подтверждение списка -----
        Column {
            visible: root.planning && !Content.installing
            x: 22
            anchors.top: top.bottom
            anchors.topMargin: 14
            width: parent.width - 44
            spacing: 12
            Text { text: Content.resolving ? qsTr("Собираем список…") : qsTr("Будет установлено:"); color: Ui.text; font.pixelSize: 14; font.bold: true }
            Repeater {
                model: root.steps
                delegate: Rectangle {
                    required property var modelData
                    width: parent.width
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
                    enabled: !Content.resolving && root.steps.length > 0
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

    // После успешной установки список закрывается и обновляется
    Connections {
        target: Content
        function onInstallingChanged() {
            if (!Content.installing && Content.error.length === 0 && root.opacity > 0) root.opacity = 0
        }
    }
}
