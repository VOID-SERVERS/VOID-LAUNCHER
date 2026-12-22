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
    readonly property var shown: Ui.hideIncompatible ? hits.filter(function (h) { return h.compatible }) : hits

    function parseList(s) { try { return s ? JSON.parse(s) : [] } catch (e) { return [] } }
    function openIt() {
        opacity = 1
        Content.clearPlan()
        Content.search(JSON.stringify(build), kind, query.text, 0)
    }
    function openPlan() { opacity = 1 }
    function closeIt() { if (!Content.installing) opacity = 0 }
    function doSearch() { Content.search(JSON.stringify(build), kind, query.text, 0) }
    function sizeText(n) { return n > 1048576 ? (n / 1048576).toFixed(1) + " " + qsTr("МБ") : Math.max(1, Math.round(n / 1024)) + " " + qsTr("КБ") }

    Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.55 * root.opacity }
    MouseArea { anchors.fill: parent; onClicked: root.closeIt() }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: Math.max(480, Math.min(Ui.contentW > 0 ? Ui.contentW : 760, parent.width - 48))
        height: Math.max(360, Math.min(Ui.contentH > 0 ? Ui.contentH : 560, parent.height - 40))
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

        // ----- поиск -----
        Column {
            id: searchPane
            visible: !root.planning && !Content.installing
            x: 22
            anchors.top: top.bottom
            anchors.topMargin: 12
            width: parent.width - 44
            spacing: 10

            Row {
                spacing: 8
                Repeater {
                    model: [{ k: "mod", n: qsTr("Моды") }, { k: "resourcepack", n: qsTr("Ресурспаки") }, { k: "shader", n: qsTr("Шейдеры") }]
                    delegate: Rectangle {
                        required property var modelData
                        readonly property bool on: root.kind === modelData.k
                        width: 100
                        height: 30
                        radius: 15
                        color: on ? Ui.sel : "transparent"
                        border.color: on ? Ui.accent : Ui.line
                        Behavior on color { ColorAnimation { duration: 140 } }
                        Text { anchors.centerIn: parent; text: modelData.n; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: { root.kind = modelData.k; root.doSearch() } }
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
                height: card.height - 160
                clip: true
                spacing: 6
                model: root.shown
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
                        text: modelData.banned ? qsTr("Запрещено в этой сборке") : (modelData.compatible ? "" : qsTr("Не подходит этой сборке"))
                        color: modelData.banned ? "#ef5b6b" : Ui.muted
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: modelData.compatible
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: { root.selectedId = modelData.project_id; Content.resolve(JSON.stringify(root.build), root.kind, modelData.project_id) }
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: root.shown.length === 0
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
