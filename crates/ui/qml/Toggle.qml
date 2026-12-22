import QtQuick
import org.voidservers.launcher

// Переключатель с подписью.
Row {
    id: root
    property string text: ""
    property bool checked: false
    signal toggled(bool on)
    spacing: 12

    Rectangle {
        width: 42
        height: 24
        radius: 12
        color: root.checked ? Ui.accent : Ui.line
        Behavior on color { ColorAnimation { duration: 150 } }
        Rectangle {
            x: root.checked ? parent.width - width - 3 : 3
            anchors.verticalCenter: parent.verticalCenter
            width: 18
            height: 18
            radius: 9
            color: root.checked && Qt.color(Ui.accent).hslLightness > 0.62 ? "#1b1c1e" : "white"
            Behavior on x { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
        }
        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.toggled(!root.checked) }
    }
    Text { text: root.text; color: Ui.text; font.pixelSize: 13; anchors.verticalCenter: parent.verticalCenter }
}
