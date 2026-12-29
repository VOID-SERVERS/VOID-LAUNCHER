import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Отчёт об ошибке: текст игрока, к нему лаунчер прикладывает хвост журнала.
Item {
    id: root
    anchors.fill: parent
    visible: opacity > 0
    opacity: 0
    Behavior on opacity { NumberAnimation { duration: 180 } }
    function openIt() { Game.reportState = ""; area.text = ""; opacity = 1 }
    function closeIt() { opacity = 0 }

    Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.55 }
    MouseArea { anchors.fill: parent; hoverEnabled: true; onClicked: root.closeIt(); onWheel: function (w) { w.accepted = true } }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(520, parent.width - 48)
        height: col.implicitHeight + 44
        radius: 14
        color: Ui.panel
        border.color: Ui.line
        MouseArea { anchors.fill: parent }
        Column {
            id: col
            x: 22
            y: 22
            width: parent.width - 44
            spacing: 12
            Text { text: qsTr("Отправить отчёт"); color: Ui.text; font.pixelSize: 18; font.bold: true }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                color: Ui.muted
                font.pixelSize: 12
                text: qsTr("Опишите, что случилось. Вместе с текстом уйдут последние строки журнала.")
            }
            Rectangle {
                width: parent.width
                height: 130
                radius: 10
                color: Ui.panel2
                border.color: area.activeFocus ? Ui.accent : Ui.line
                ScrollView {
                    anchors.fill: parent
                    TextArea { id: area; wrapMode: TextArea.Wrap; color: Ui.text; font.pixelSize: 13; background: null }
                }
            }
            Text { visible: Game.reportState.length > 0; width: parent.width; wrapMode: Text.WordWrap; text: qsTr(Game.reportState); color: Ui.text; font.pixelSize: 12 }
            Row {
                anchors.right: parent.right
                spacing: 10
                AppButton { text: qsTr("Закрыть"); onClicked: root.closeIt() }
                AppButton { text: qsTr("Отправить"); primary: true; enabled: area.text.trim().length > 0; onClicked: Game.sendReport(area.text) }
            }
        }
    }
}
