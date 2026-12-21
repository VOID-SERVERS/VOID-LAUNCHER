import QtQuick
import org.voidservers.launcher

// Своя шапка окна: логотип, название, перетаскивание, свернуть/развернуть/закрыть.
Rectangle {
    id: root
    required property Window win
    height: 34
    color: Qt.darker(Ui.bg, Ui.dark ? 1.35 : 1.04)

    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: 1
        color: Ui.line
    }

    DragHandler {
        target: null
        onActiveChanged: if (active) root.win.startSystemMove()
    }
    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: root.toggleMax()
    }

    function toggleMax() {
        root.win.visibility = root.win.visibility === Window.Maximized ? Window.Windowed : Window.Maximized
    }

    Row {
        anchors.left: parent.left
        anchors.leftMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        spacing: 8
        Icon {
            width: 16
            height: 16
            source: "qrc:/qt/qml/org/voidservers/launcher/assets/void-logo.svg"
            tint: Ui.text
            boost: Ui.dark ? 1.0 : 0
        }
        Text {
            text: "Void Launcher"
            color: Ui.muted
            font.pixelSize: 12
            anchors.verticalCenter: parent.verticalCenter
        }
    }

    Row {
        anchors.right: parent.right
        height: parent.height
        Repeater {
            model: [
                { kind: "min" },
                { kind: "max" },
                { kind: "close" }
            ]
            delegate: Rectangle {
                required property var modelData
                width: 46
                height: root.height - 1
                color: btn.containsMouse ? (modelData.kind === "close" ? "#e5484d" : Ui.panel2) : "transparent"
                Canvas {
                    id: cv
                    anchors.centerIn: parent
                    width: 12
                    height: 12
                    property color stroke: (btn.containsMouse && modelData.kind === "close") ? "white" : Ui.muted
                    onStrokeChanged: requestPaint()
                    onPaint: {
                        var c = getContext("2d")
                        c.reset()
                        c.strokeStyle = stroke
                        c.lineWidth = 1.2
                        c.beginPath()
                        if (modelData.kind === "min") {
                            c.moveTo(1, 6.5); c.lineTo(11, 6.5)
                        } else if (modelData.kind === "max") {
                            if (root.win.visibility === Window.Maximized) {
                                c.rect(1.5, 3.5, 7, 7); c.moveTo(3.5, 3.5); c.lineTo(3.5, 1.5); c.lineTo(10.5, 1.5); c.lineTo(10.5, 8.5); c.lineTo(8.5, 8.5)
                            } else {
                                c.rect(1.5, 1.5, 9, 9)
                            }
                        } else {
                            c.moveTo(1.5, 1.5); c.lineTo(10.5, 10.5); c.moveTo(10.5, 1.5); c.lineTo(1.5, 10.5)
                        }
                        c.stroke()
                    }
                    Connections {
                        target: root.win
                        function onVisibilityChanged() { cv.requestPaint() }
                    }
                }
                MouseArea {
                    id: btn
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: {
                        if (modelData.kind === "min") root.win.showMinimized()
                        else if (modelData.kind === "max") root.toggleMax()
                        else root.win.close()
                    }
                }
            }
        }
    }
}
