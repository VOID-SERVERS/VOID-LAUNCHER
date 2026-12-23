import QtQuick
import QtQuick.Effects

// Картинка, обрезанная по скруглённым углам: `clip` у Rectangle углы не скругляет.
Item {
    id: root
    property alias source: picture.source
    property alias status: picture.status
    property alias sourceSize: picture.sourceSize
    property real radius: 8

    Image { id: picture; anchors.fill: parent; fillMode: Image.PreserveAspectCrop; asynchronous: true; visible: false }
    Item {
        id: mask
        anchors.fill: parent
        layer.enabled: true
        visible: false
        Rectangle { anchors.fill: parent; radius: root.radius }
    }
    MultiEffect {
        anchors.fill: parent
        source: picture
        visible: picture.status === Image.Ready
        maskEnabled: true
        maskSource: mask
        maskThresholdMin: 0.5
        maskSpreadAtMin: 1.0
    }
}
