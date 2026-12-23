import QtQuick
import QtQuick.Effects
import QtQuick.Controls
import org.voidservers.launcher

// Боковое меню: свёртка, «Главная», список сборок с кнопкой обновления, «Настройки» и аккаунт внизу.
Rectangle {
    id: root
    property string page: "home"
    readonly property bool collapsed: Ui.sideCollapsed
    signal navigate(string page)
    signal refreshRequested

    width: collapsed ? 64 : 230
    color: Ui.panel
    Behavior on width { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }

    Rectangle {
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: Ui.line
    }

    // Список сборок приходит из панели (массив объектов с slug, title, subtitle)
    property var buildList: []
    property var statuses: { try { return Game.statuses ? JSON.parse(Game.statuses) : {} } catch (e) { return {} } }

    property var extras: { try { return Game.extras ? JSON.parse(Game.extras) : {} } catch (e) { return {} } }

    function move(key, delta) {
        var order = buildList.map(function (b) { return b.slug })
        var i = order.indexOf(key), j = i + delta
        if (i < 0 || j < 0 || j >= order.length) return
        order.splice(i, 1)
        order.splice(j, 0, key)
        Ui.saveOrder(JSON.stringify(order))
    }

    Column {
        id: top
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: 10
        spacing: 4

        Item {
            width: parent.width
            height: 26
            Rectangle {
                id: collapseBtn
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: 26
                height: 26
                radius: 7
                color: collapseArea.containsMouse ? Ui.sel : "transparent"
                Icon {
                    anchors.centerIn: parent
                    width: 16
                    height: 16
                    source: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/chevron.svg"
                    tint: Ui.muted
                    rotation: root.collapsed ? 180 : 0
                    Behavior on rotation { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
                }
                MouseArea {
                    id: collapseArea
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: Ui.applyCollapsed(!root.collapsed)
                }
            }
        }

        NavItem {
            width: parent.width
            icon: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/home.svg"
            label: qsTr("Главная")
            collapsed: root.collapsed
            active: root.page === "home"
            onClicked: root.navigate("home")
        }

        Item {
            width: parent.width
            height: 30
            opacity: root.collapsed ? 0 : 1
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: 150 } }
            Text {
                anchors.left: parent.left
                anchors.leftMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("СБОРКИ")
                color: Ui.muted
                font.pixelSize: 11
                font.letterSpacing: 1
            }
            Rectangle {
                id: refreshBtn
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: 24
                height: 24
                radius: 7
                color: refreshArea.containsMouse ? Ui.sel : "transparent"
                Icon {
                    id: refreshIcon
                    anchors.centerIn: parent
                    width: 15
                    height: 15
                    source: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/refresh.svg"
                    tint: refreshArea.containsMouse ? Ui.text : Ui.muted
                    RotationAnimation on rotation {
                        id: spin
                        running: false
                        from: 0
                        to: 360
                        duration: 500
                        easing.type: Easing.OutCubic
                    }
                }
                MouseArea {
                    id: refreshArea
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        spin.restart()
                        root.refreshRequested()
                    }
                }
            }
        }
    }

    ListView {
        id: list
        anchors.top: top.bottom
        anchors.topMargin: 2
        anchors.bottom: bottom.top
        anchors.bottomMargin: 6
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: 10
        anchors.rightMargin: 10
        spacing: 3
        clip: true
        model: root.buildList
        boundsBehavior: Flickable.StopAtBounds
        delegate: Rectangle {
            required property var modelData
            readonly property string key: modelData.slug
            readonly property string title: modelData.title
            readonly property string subtitle: modelData.subtitle || ''
            width: list.width
            height: 48
            radius: 9
            readonly property bool active: root.page === "build:" + key
            color: active ? Ui.sel : (itemArea.containsMouse ? Ui.panel2 : "transparent")
            Behavior on color { ColorAnimation { duration: 150 } }
            Rectangle {
                width: 3
                height: parent.height - 16
                radius: 2
                anchors.verticalCenter: parent.verticalCenter
                color: Ui.accent
                opacity: parent.active ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 150 } }
            }
            Rectangle {
                id: cover
                x: 22 - 17
                anchors.verticalCenter: parent.verticalCenter
                width: 34
                height: 34
                radius: 8
                color: Ui.panel2
                border.color: Ui.line
                // буква видна, пока обложки нет
                Text { anchors.centerIn: parent; visible: art.status !== Image.Ready; text: title.charAt(0).toUpperCase(); color: Ui.text; font.pixelSize: 16; font.bold: true }
                Image {
                    id: art
                    anchors.fill: parent
                    anchors.margins: 3
                    source: (root.extras[key] && root.extras[key].cover) || ""
                    fillMode: Image.PreserveAspectCrop
                    clip: true
                    asynchronous: true
                    sourceSize: Qt.size(68, 68)
                }
                Rectangle {
                    visible: root.statuses[key] === "update"
                    width: 10
                    height: 10
                    radius: 5
                    color: "#f5b042"
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: -3
                }
            }
            Column {
                anchors.left: cover.right
                anchors.leftMargin: 10
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                opacity: root.collapsed ? 0 : 1
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 150 } }
                ScrollText { width: parent.width; text: title; color: Ui.text; font.pixelSize: 14; font.bold: true }
                ScrollText { width: parent.width; text: subtitle; color: Ui.muted; font.pixelSize: 11 }
            }
            MouseArea {
                id: itemArea
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: function (m) {
                    if (m.button === Qt.RightButton) menu.popup()
                    else root.navigate("build:" + key)
                }
            }
            Menu {
                id: menu
                readonly property bool pinned: Ui.pinnedJson.indexOf('"' + key + '"') >= 0
                MenuItem { text: menu.pinned ? qsTr("Открепить") : qsTr("Закрепить"); onTriggered: Ui.togglePinned(key) }
                MenuItem { text: qsTr("Выше"); onTriggered: root.move(key, -1) }
                MenuItem { text: qsTr("Ниже"); onTriggered: root.move(key, 1) }
                MenuItem { text: qsTr("Скрыть"); onTriggered: Ui.toggleHidden(key) }
            }
            Text {
                visible: Ui.pinnedJson.indexOf('"' + key + '"') >= 0 && !root.collapsed
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                text: "•"
                color: Ui.accent
                font.pixelSize: 16
            }
        }
    }

    Column {
        id: bottom
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: 10
        spacing: 6

        NavItem {
            width: parent.width
            icon: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/gear.svg"
            label: qsTr("Настройки")
            collapsed: root.collapsed
            active: root.page === "settings"
            onClicked: root.navigate("settings")
        }
        Rectangle { width: parent.width; height: 1; color: Ui.line }
        Item {
            width: parent.width
            height: 40
            Rectangle {
                id: avatar
                x: 22 - 16
                anchors.verticalCenter: parent.verticalCenter
                width: 32
                height: 32
                radius: 16
                color: Ui.panel2
                border.color: Ui.line
                Text { anchors.centerIn: parent; visible: picture.status !== Image.Ready; text: Ui.steamId.length > 0 ? "S" : "?"; color: Ui.muted; font.pixelSize: 13; font.bold: true }
                Image { id: picture; anchors.fill: parent; anchors.margins: 1; source: Ui.avatar; asynchronous: true; visible: false }
                // квадратная картинка Steam обрезается по кругу рамки
                Item {
                    id: round
                    anchors.fill: picture
                    layer.enabled: true
                    visible: false
                    Rectangle { anchors.fill: parent; radius: width / 2 }
                }
                MultiEffect {
                    anchors.fill: picture
                    source: picture
                    visible: picture.status === Image.Ready
                    maskEnabled: true
                    maskSource: round
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1.0
                }
                Rectangle {
                    width: 9
                    height: 9
                    radius: 5
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    color: Launcher.online ? "#59d499" : "#ef5b6b"
                    border.color: Ui.panel
                }
            }
            Column {
                anchors.left: avatar.right
                anchors.leftMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                opacity: root.collapsed ? 0 : 1
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 150 } }
                Text { text: Ui.steamName.length > 0 ? Ui.steamName : (Ui.steamId.length > 0 ? qsTr("Steam %1").arg(Ui.steamId.slice(-6)) : qsTr("Steam не найден")); textFormat: Text.PlainText; elide: Text.ElideRight; width: Math.max(0, parent.parent.width - x - parent.x - 8); color: Ui.text; font.pixelSize: 12 }
                Text { text: Launcher.steamId.length === 0 ? qsTr("проверяем привязку…") : (Launcher.steamId === Ui.steamId ? qsTr("аккаунт совпадает") : qsTr("не совпадает с привязкой")); color: (Launcher.steamId.length > 0 && Launcher.steamId !== Ui.steamId) ? "#ef5b6b" : Ui.muted; font.pixelSize: 11 }
            }
        }
        Text {
            visible: !root.collapsed
            text: (Launcher.online ? qsTr("в сети") : qsTr("нет связи")) + "  ·  v" + Ui.version
            color: Ui.muted
            font.pixelSize: 10
        }
    }
}
