import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Вкладка «Контент»: установленное игроком и кнопка установки нового.
Item {
    id: root
    property var build: null
    property bool locked: false
    signal install()

    readonly property var items: { try { return Content.installed ? JSON.parse(Content.installed) : [] } catch (e) { return [] } }
    function kindName(k) { return k === "mod" ? qsTr("Мод") : (k === "resourcepack" ? qsTr("Ресурспак") : qsTr("Шейдер")) }

    Component.onCompleted: Content.reload(JSON.stringify(build))

    Row {
        id: bar
        spacing: 12
        AppButton { text: qsTr("Установить контент"); primary: true; enabled: !root.locked; onClicked: root.install() }
        Text {
            visible: root.locked
            anchors.verticalCenter: parent.verticalCenter
            text: qsTr("Пока игра запущена, контент менять нельзя")
            color: Ui.muted
            font.pixelSize: 12
        }
    }

    ListView {
        id: list
        anchors.top: bar.bottom
        anchors.topMargin: 14
        anchors.bottom: parent.bottom
        width: parent.width
        clip: true
        spacing: 6
        model: root.items
        boundsBehavior: Flickable.StopAtBounds
        delegate: Rectangle {
            required property var modelData
            width: list.width
            height: 50
            radius: 10
            color: Ui.panel
            border.color: Ui.line
            Column {
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                Text { text: modelData.title; color: Ui.text; font.pixelSize: 14; font.bold: true }
                Text { text: root.kindName(modelData.kind) + "  ·  " + modelData.version; color: Ui.muted; font.pixelSize: 11 }
            }
            AppButton {
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                height: 32
                danger: true
                enabled: !root.locked
                text: qsTr("Удалить")
                onClicked: Content.remove(JSON.stringify(root.build), modelData.project_id)
            }
        }
        Text {
            anchors.centerIn: parent
            visible: root.items.length === 0
            text: qsTr("Своего контента пока нет")
            color: Ui.muted
            font.pixelSize: 13
        }
    }
}
