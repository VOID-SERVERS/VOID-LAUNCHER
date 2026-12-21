import QtQuick
import org.voidservers.launcher

// Пункт бокового меню: иконка и подпись, при свёрнутом меню только иконка.
Rectangle {
    id: root
    property url icon
    property string label
    property bool active: false
    property bool collapsed: false
    signal clicked

    height: 38
    radius: 9
    color: active ? Ui.sel : (area.containsMouse ? Ui.panel2 : "transparent")
    Behavior on color { ColorAnimation { duration: 150 } }

    Rectangle {
        width: 3
        height: parent.height - 14
        radius: 2
        anchors.verticalCenter: parent.verticalCenter
        color: Ui.accent
        opacity: root.active ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 150 } }
    }
    Icon {
        id: ic
        width: 20
        height: 20
        x: 22 - width / 2 + 0
        anchors.verticalCenter: parent.verticalCenter
        source: root.icon
        tint: root.active ? Ui.text : Ui.muted
    }
    Text {
        anchors.left: ic.right
        anchors.leftMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        text: root.label
        color: root.active ? Ui.text : Ui.muted
        font.pixelSize: 14
        opacity: root.collapsed ? 0 : 1
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 150 } }
    }
    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
