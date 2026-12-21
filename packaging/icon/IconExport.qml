import QtQuick
import QtQuick.Window
import QtQuick.Effects

// Рисует значок приложения: белый логотип на чёрном скруглённом квадрате. Запуск: qml IconExport.qml -- <svg> <out.png>
Window {
    id: win
    width: 512
    height: 512
    visible: true
    color: "transparent"

    Rectangle {
        id: box
        anchors.fill: parent
        radius: 112
        color: "#000000"

        Image {
            id: logo
            anchors.centerIn: parent
            width: parent.width * 0.66
            height: width
            source: "file:///" + Qt.application.arguments[Qt.application.arguments.length - 2]
            sourceSize.width: 1024
            sourceSize.height: 1024
            visible: false
            smooth: true
        }
        MultiEffect {
            anchors.fill: logo
            source: logo
            colorization: 1.0
            colorizationColor: "white"
            brightness: 1.0
        }
    }

    Timer {
        interval: 1500
        running: true
        onTriggered: box.grabToImage(function (r) {
            r.saveToFile(Qt.application.arguments[Qt.application.arguments.length - 1])
            Qt.quit()
        })
    }
}
