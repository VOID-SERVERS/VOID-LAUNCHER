import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Вкладка «Контент»: установленное игроком и кнопка установки нового.
Item {
    id: root
    property var build: null
    property bool locked: false
    signal install()
    signal showPlan()
    // диалог открываем только когда есть что подтверждать
    property bool checking: false
    Connections {
        target: Content
        function onPlanChanged() { if (root.checking && Content.plan.length > 2) { root.checking = false; root.showPlan() } }
    }

    readonly property var items: { try { return Content.installed ? JSON.parse(Content.installed) : [] } catch (e) { return [] } }
    function kindName(k) { return k === "mod" ? qsTr("Мод") : (k === "resourcepack" ? qsTr("Ресурспак") : qsTr("Шейдер")) }

    Component.onCompleted: Content.reload(JSON.stringify(build))

    Row {
        id: bar
        spacing: 12
        AppButton { text: qsTr("Установить контент"); primary: true; enabled: !root.locked; onClicked: root.install() }
        AppButton {
            text: qsTr("Проверить обновления")
            enabled: !root.locked && !Content.resolving && root.items.length > 0
            onClicked: { root.checking = true; Content.checkUpdates(JSON.stringify(root.build)) }
        }
        Text {
            visible: Content.notice.length > 0 || (root.checking && Content.error.length > 0)
            anchors.verticalCenter: parent.verticalCenter
            text: Content.error.length > 0 ? Content.error : qsTr("Обновлений нет")
            color: Ui.muted
            font.pixelSize: 12
        }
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
                Text { text: root.kindName(modelData.kind) + "  ·  " + modelData.version + (modelData.disabled ? "  ·  " + qsTr("выключен") : ""); color: Ui.muted; font.pixelSize: 11 }
            }
            Toggle {
                anchors.right: removeBtn.left
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                enabled: !root.locked
                checked: !modelData.disabled
                onToggled: function (on) { Content.setEnabled(JSON.stringify(root.build), modelData.project_id, on) }
            }
            AppButton {
                id: removeBtn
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
