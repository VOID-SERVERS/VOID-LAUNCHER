import QtQuick
import org.voidservers.launcher
import QtQuick.Effects

// Однотонная иконка: SVG рисуется белой, затем перекрашивается в нужный цвет темы.
Item {
    id: root
    property url source
    property color tint: "white"
    // Подсветка для цветных исходников (логотип): иначе после перекраски в светлый цвет он тусклый.
    property real boost: 0
    implicitWidth: 20
    implicitHeight: 20

    Image {
        id: img
        anchors.fill: parent
        source: root.source
        sourceSize: Qt.size(Math.max(root.width, 1) * 2, Math.max(root.height, 1) * 2)
        fillMode: Image.PreserveAspectFit
        smooth: true
        visible: false
    }
    MultiEffect {
        anchors.fill: img
        source: img
        colorization: 1.0
        colorizationColor: root.tint
        brightness: root.boost
    }
}
