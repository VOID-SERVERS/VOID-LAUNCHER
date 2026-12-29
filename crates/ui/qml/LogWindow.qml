import QtQuick
import QtQuick.Controls
import QtQuick.Window
import org.voidservers.launcher

// Небольшое окно журнала игры: показывается вместо главного окна после запуска (режим по умолчанию).
Window {
    id: root
    // без этого окно принадлежит главному, а пока то скрыто, Windows не показывает журнал в панели задач
    transientParent: null
    width: 720
    height: 460
    minimumWidth: 480
    minimumHeight: 300
    title: qsTr("Журнал игры — Void Launcher")
    color: Ui.bg
    signal openLauncher()

    Rectangle {
        id: bar
        x: 14
        y: 14
        width: parent.width - 28
        height: 42
        color: "transparent"
        Row {
            spacing: 10
            anchors.verticalCenter: parent.verticalCenter
            Rectangle {
                width: 10
                height: 10
                radius: 5
                anchors.verticalCenter: parent.verticalCenter
                color: Game.phase === "running" ? "#3ecf8e" : Ui.muted
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: Game.phase === "running" ? qsTr("Игра запущена") : qsTr("Игра закрыта")
                color: Ui.text
                font.pixelSize: 15
                font.bold: true
            }
        }
        Row {
            anchors.right: parent.right
            spacing: 8
            AppButton { text: qsTr("Открыть лаунчер"); onClicked: root.openLauncher() }
            AppButton { text: qsTr("Остановить игру"); danger: true; visible: Game.phase === "running"; onClicked: Game.stop() }
        }
    }

    Rectangle {
        anchors.top: bar.bottom
        anchors.topMargin: 6
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 14
        x: 14
        width: parent.width - 28
        radius: 10
        color: Ui.panel
        border.color: Ui.line
        Flickable {
            id: lf
            anchors.fill: parent
            anchors.margins: 10
            contentHeight: view.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {
                policy: lf.contentHeight > lf.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
                background: Item {}
            }
            TextEdit {
                id: view
                width: lf.width - 12
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.Wrap
                color: Ui.text
                font.family: "Consolas"
                font.pixelSize: 12
                text: Game.log.length > 0 ? Game.log : qsTr("Журнал пуст")
                onTextChanged: if (lf.contentHeight > lf.height) lf.contentY = lf.contentHeight - lf.height
            }
        }
    }
}
