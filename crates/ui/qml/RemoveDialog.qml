import QtQuick
import org.voidservers.launcher

// Удаление сборки: всегда с подтверждением; своё (миры, скриншоты, настройки) остаётся, если не отметить.
Item {
    id: root
    property var build: null
    property bool personal: false
    anchors.fill: parent
    visible: opacity > 0
    opacity: 0
    Behavior on opacity { NumberAnimation { duration: 180 } }
    function openIt() { personal = false; opacity = 1 }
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
            Text { width: parent.width; wrapMode: Text.WordWrap; text: qsTr("Удалить сборку «%1»?").arg(root.build ? root.build.title : ""); color: Ui.text; font.pixelSize: 18; font.bold: true }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                color: Ui.muted
                font.pixelSize: 12
                text: qsTr("Будут удалены моды, настройки модов и журналы этой сборки. Установить её можно снова.")
            }
            Toggle { text: qsTr("Удалить также миры, скриншоты, пакеты и настройки игры"); checked: root.personal; onToggled: function (on) { root.personal = on } }
            Row {
                anchors.right: parent.right
                spacing: 10
                AppButton { text: qsTr("Отмена"); onClicked: root.closeIt() }
                AppButton { text: qsTr("Удалить"); danger: true; onClicked: { root.closeIt(); Game.remove(JSON.stringify(root.build), root.personal) } }
            }
        }
    }
}
