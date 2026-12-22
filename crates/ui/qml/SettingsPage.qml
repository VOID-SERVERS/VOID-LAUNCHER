import QtQuick
import org.voidservers.launcher
import QtQuick.Controls

// Настройки. Внешний вид настраивается только так: тема и акцентный цвет.
Flickable {
    id: root
    contentHeight: col.height + 48
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {
        policy: root.contentHeight > root.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.accent; opacity: 0.55 }
        background: Item {}
    }

    property var builds: []
    readonly property var hiddenBuilds: {
        var h = []
        try { h = JSON.parse(Ui.hiddenJson) } catch (e) {}
        return builds.filter(function (b) { return h.indexOf(b.slug) >= 0 })
    }

    readonly property var swatches: ["#e6e6e6", "#63a1ff", "#59d499", "#f2b45a", "#ff6363", "#a78bfa"]

    Column {
        id: col
        x: 24
        y: 22
        width: root.width - 48
        spacing: 14

        Text { text: qsTr("Настройки"); color: Ui.text; font.pixelSize: 22; font.bold: true }
        Text { text: qsTr("Общие для всех сборок"); color: Ui.muted; font.pixelSize: 13 }

        Rectangle {
            width: parent.width
            height: card.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line

            Column {
                id: card
                x: 16
                y: 14
                width: parent.width - 32
                spacing: 12

                Text { text: qsTr("Оформление"); color: Ui.text; font.pixelSize: 15; font.bold: true }

                Text { text: qsTr("Тема"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ name: qsTr("Тёмная"), dark: true }, { name: qsTr("Светлая"), dark: false }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.dark === modelData.dark
                            width: 96
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { anchors.centerIn: parent; text: modelData.name; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: Ui.applyDark(modelData.dark)
                            }
                        }
                    }
                }

                Text { text: qsTr("Акцентный цвет"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 10
                    Repeater {
                        model: root.swatches
                        delegate: Rectangle {
                            required property string modelData
                            width: 28
                            height: 28
                            radius: 14
                            color: modelData
                            border.width: 2
                            border.color: Ui.accent.toString().toLowerCase() === modelData ? Ui.text : "transparent"
                            scale: swArea.containsMouse ? 1.1 : 1
                            Behavior on scale { NumberAnimation { duration: 120 } }
                            MouseArea {
                                id: swArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: { hex.text = modelData; Ui.applyAccent(modelData) }
                            }
                        }
                    }
                }

                Row {
                    spacing: 10
                    Text { text: qsTr("Свой цвет"); color: Ui.muted; font.pixelSize: 12; anchors.verticalCenter: parent.verticalCenter }
                    Rectangle {
                        width: 110
                        height: 30
                        radius: 8
                        color: Ui.panel2
                        border.color: hex.activeFocus ? Ui.accent : Ui.line
                        TextInput {
                            id: hex
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            verticalAlignment: TextInput.AlignVCenter
                            color: Ui.text
                            font.pixelSize: 13
                            maximumLength: 7
                            selectByMouse: true
                            text: Ui.accent
                            onAccepted: Ui.applyAccent(text)
                            onEditingFinished: Ui.applyAccent(text)
                        }
                    }
                    Rectangle {
                        width: 30
                        height: 30
                        radius: 8
                        color: Ui.accent
                        border.color: Ui.line
                    }
                }

                Text {
                    text: qsTr("Это единственные настройки внешнего вида.")
                    color: Ui.muted
                    font.pixelSize: 12
                }
            }
        }

        // Скрытые сборки: вернуть в список
        Rectangle {
            visible: root.hiddenBuilds.length > 0
            width: parent.width
            height: hid.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line
            Column {
                id: hid
                x: 18
                y: 14
                width: parent.width - 36
                spacing: 10
                Text { text: qsTr("Скрытые сборки"); color: Ui.text; font.pixelSize: 15; font.bold: true }
                Repeater {
                    model: root.hiddenBuilds
                    delegate: Row {
                        required property var modelData
                        spacing: 12
                        Text { width: hid.width - 120; anchors.verticalCenter: parent.verticalCenter; text: modelData.title; color: Ui.text; font.pixelSize: 13; elide: Text.ElideRight }
                        AppButton { text: qsTr("Показать"); onClicked: Ui.toggleHidden(modelData.slug) }
                    }
                }
            }
        }

        // Поведение: после запуска, язык, поиск контента
        Rectangle {
            width: parent.width
            height: beh.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line

            Column {
                id: beh
                x: 16
                y: 14
                width: parent.width - 32
                spacing: 12

                Text { text: qsTr("Поведение"); color: Ui.text; font.pixelSize: 15; font.bold: true }

                Text { text: qsTr("После запуска игры"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ k: "stay", n: qsTr("Остаться открытым") }, { k: "window", n: qsTr("Только окно журнала") }, { k: "tray", n: qsTr("Свернуть в трей") }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.afterLaunch === modelData.k
                            width: label.implicitWidth + 28
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { id: label; anchors.centerIn: parent; text: modelData.n; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Ui.applyPrefs(Ui.hideIncompatible, modelData.k, Ui.lang) }
                        }
                    }
                }

                Text { text: qsTr("Язык"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ k: "auto", n: qsTr("Как в системе") }, { k: "ru", n: "Русский" }, { k: "en", n: "English" }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.lang === modelData.k
                            width: lbl.implicitWidth + 28
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { id: lbl; anchors.centerIn: parent; text: modelData.n; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Ui.applyPrefs(Ui.hideIncompatible, Ui.afterLaunch, modelData.k) }
                        }
                    }
                }

                Row {
                    spacing: 12
                    Rectangle {
                        id: sw
                        width: 42
                        height: 24
                        radius: 12
                        color: Ui.hideIncompatible ? Ui.accent : Ui.line
                        Behavior on color { ColorAnimation { duration: 150 } }
                        Rectangle {
                            x: Ui.hideIncompatible ? parent.width - width - 3 : 3
                            anchors.verticalCenter: parent.verticalCenter
                            width: 18
                            height: 18
                            radius: 9
                            color: "white"
                            Behavior on x { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                        }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Ui.applyPrefs(!Ui.hideIncompatible, Ui.afterLaunch, Ui.lang) }
                    }
                    Text { text: qsTr("Скрывать в поиске контента то, что не подходит сборке"); color: Ui.text; font.pixelSize: 13; anchors.verticalCenter: parent.verticalCenter }
                }
            }
        }
        Text { text: "Void Launcher " + Ui.version; color: Ui.muted; font.pixelSize: 12 }
    }
}
