import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Кнопка. primary — залитая акцентом, иначе контурная. С icon — квадратная со значком, а text уходит в подсказку.
Rectangle {
    id: root
    property string text: ""
    property bool primary: false
    property bool danger: false
    property string icon: ""
    signal clicked()

    implicitWidth: icon.length > 0 ? height : label.implicitWidth + 36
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
        visible: root.icon.length === 0
        text: root.text
        color: root.primary ? (Qt.color(Ui.accent).hslLightness > 0.62 ? "#1b1c1e" : "white") : (root.danger ? "#ef5b6b" : Ui.text)
        font.pixelSize: 14
        font.bold: root.primary
    }
    Icon {
        visible: root.icon.length > 0
        anchors.centerIn: parent
        width: 16
        height: 16
        source: root.icon.length > 0 ? "qrc:/qt/qml/org/voidservers/launcher/assets/icons/" + root.icon + ".svg" : ""
        tint: label.color
    }
    ToolTip {
        visible: root.icon.length > 0 && area.containsMouse
        delay: 400
        text: root.text
        contentItem: Text { text: root.text; color: Ui.text; font.pixelSize: 12 }
        background: Rectangle { radius: 6; color: Ui.panel; border.color: Ui.line }
    }
    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
