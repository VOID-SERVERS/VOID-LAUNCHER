import QtQuick

// Строка, которая не помещается по ширине, прокручивается туда и обратно с паузами по краям.
Item {
    id: root
    property alias text: label.text
    property alias color: label.color
    property alias font: label.font
    readonly property real overflow: Math.max(0, Math.ceil(label.implicitWidth - width))
    implicitHeight: label.implicitHeight
    clip: true
    // при смене ширины или текста прокрутка начинается заново
    onOverflowChanged: { run.stop(); label.x = 0; if (overflow > 0 && visible) run.start() }
    onVisibleChanged: { run.stop(); label.x = 0; if (overflow > 0 && visible) run.start() }
    Text { id: label; textFormat: Text.PlainText }
    SequentialAnimation {
        id: run
        loops: Animation.Infinite
        PauseAnimation { duration: 1500 }
        NumberAnimation { target: label; property: "x"; to: -root.overflow; duration: root.overflow * 30 }
        PauseAnimation { duration: 1500 }
        NumberAnimation { target: label; property: "x"; to: 0; duration: root.overflow * 30 }
    }
}
