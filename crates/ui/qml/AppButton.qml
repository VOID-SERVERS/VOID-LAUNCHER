import QtQuick
import org.voidservers.launcher

// Кнопка. primary — залитая акцентом, иначе контурная.
Rectangle {
    id: root
    property string text: ""
    property bool primary: false
    property bool danger: false
    signal clicked()

    implicitWidth: label.implicitWidth + 36
    implicitHeight: 38
    radius: 8
    opacity: enabled ? 1 : 0.45
    scale: area.pressed ? 0.97 : 1
    Behavior on scale { NumberAnimation { duration: 90 } }
    color: primary ? "transparent" : (area.containsMouse ? Ui.sel : "transparent")
    border.color: primary ? "transparent" : (danger ? "#ef5b6b" : Ui.line)
    Behavior on color { ColorAnimation { duration: 140 } }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        visible: root.primary
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: area.containsMouse ? Ui.accentLight : Ui.accent }
            GradientStop { position: 1; color: Ui.accent2 }
        }
    }
    Text {
        id: label
        anchors.centerIn: parent
        text: root.text
        color: root.primary ? (Qt.color(Ui.accent).hslLightness > 0.62 ? "#1b1c1e" : "white") : (root.danger ? "#ef5b6b" : Ui.text)
        font.pixelSize: 14
        font.bold: root.primary
    }
    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
