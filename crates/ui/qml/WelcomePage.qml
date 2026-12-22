import QtQuick
import org.voidservers.launcher

// Первый запуск: привязка устройства к аккаунту через сайт. Пока не привязано, остальное недоступно.
Item {
    id: root
    property int secondsLeft: 300

    Timer {
        interval: 1000
        repeat: true
        running: Launcher.waiting
        onRunningChanged: if (running) root.secondsLeft = 300
        onTriggered: if (root.secondsLeft > 0) root.secondsLeft--
    }

    function clock(s) {
        return Math.floor(s / 60) + ":" + (s % 60 < 10 ? "0" : "") + (s % 60)
    }

    // Скрытое поле нужно только для копирования ссылки в буфер обмена
    TextEdit {
        id: clip
        visible: false
        text: Launcher.linkUrl
    }

    Column {
        anchors.centerIn: parent
        spacing: 14
        width: Math.min(parent.width - 48, 460)

        Icon {
            width: 84
            height: 84
            anchors.horizontalCenter: parent.horizontalCenter
            source: "qrc:/qt/qml/org/voidservers/launcher/assets/void-logo.svg"
            tint: Ui.text
            boost: Ui.dark ? 1.0 : 0
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Void Launcher"
            color: Ui.text
            font.pixelSize: 26
            font.bold: true
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            color: Ui.muted
            font.pixelSize: 13
            text: qsTr("Откроется сайт Void Servers. Войдите через Steam и подтвердите привязку. Играть можно только через лаунчер, устройства можно отвязать в личном кабинете на сайте.")
        }

        Rectangle {
            id: btn
            anchors.horizontalCenter: parent.horizontalCenter
            width: 230
            height: 48
            radius: 10
            visible: !Launcher.waiting
            opacity: area.containsMouse ? 0.92 : 1
            scale: area.pressed ? 0.98 : 1
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Ui.accent }
                GradientStop { position: 1; color: Ui.accent2 }
            }
            Behavior on scale { NumberAnimation { duration: 80 } }
            Text { anchors.centerIn: parent; text: qsTr("Войти через Steam"); color: (Qt.color(Ui.accent).hslLightness > 0.62 ? "#1b1c1e" : "white"); font.pixelSize: 15; font.bold: true }
            MouseArea {
                id: area
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: Launcher.startLink()
            }
        }

        Rectangle {
            width: parent.width
            height: waitCol.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line
            visible: Launcher.waiting
            Column {
                id: waitCol
                x: 16
                y: 14
                width: parent.width - 32
                spacing: 8
                Row {
                    spacing: 10
                    Text { text: qsTr("Ждём подтверждения на сайте…"); color: Ui.text; font.pixelSize: 13 }
                    Rectangle {
                        height: 20
                        width: left.width + 16
                        radius: 10
                        color: "transparent"
                        border.color: "#f5b042"
                        Text { id: left; anchors.centerIn: parent; text: qsTr("осталось %1").arg(root.clock(root.secondsLeft)); color: "#f5b042"; font.pixelSize: 11 }
                    }
                }
                Row {
                    spacing: 16
                    Text {
                        text: qsTr("Скопировать ссылку")
                        color: Ui.accent
                        font.pixelSize: 12
                        font.underline: true
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: { clip.selectAll(); clip.copy(); }
                        }
                    }
                    Text {
                        text: qsTr("Отмена")
                        color: Ui.muted
                        font.pixelSize: 12
                        font.underline: true
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: Launcher.cancelLink()
                        }
                    }
                }
            }
        }

        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            visible: Launcher.error.length > 0
            text: qsTr(Launcher.error)
            color: "#ef5b6b"
            font.pixelSize: 12
        }
    }
}
