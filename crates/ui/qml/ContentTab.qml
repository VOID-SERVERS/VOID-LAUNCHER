import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Вкладка «Контент»: моды, ресурспаки и шейдеры сборки и свои, с переключателями.
Item {
    id: root
    property var build: null
    property bool locked: false
    property string kind: "mod"
    property var items: []
    signal install(string kind)
    signal showPlan()
    signal viewProject(string kind, string id)
    signal kindPicked(string kind)
    // диалог открываем только когда есть что подтверждать
    property bool checking: false
    Connections {
        target: Content
        function onPlanChanged() { if (root.checking && Content.plan.length > 2) { root.checking = false; root.showPlan() } }
        // список заменяется целиком после каждого переключателя: прокрутка не должна уезжать наверх
        function onItemsChanged() {
            var at = list.contentY - list.originY
            root.items = root.parse(Content.items)
            list.forceLayout()
            list.contentY = list.originY + Math.max(0, Math.min(at, list.contentHeight - list.height))
        }
    }

    function parse(s) { try { return s ? JSON.parse(s) : [] } catch (e) { return [] } }
    readonly property var shown: items.filter(function (i) { return i.kind === root.kind })
    readonly property bool hasOwn: items.some(function (i) { return i.removable })
    function choices(list) {
        return list.map(function (v) { return { label: v.version + (v.date ? "  ·  " + v.date.slice(0, 10) : ""), path: v.path } })
    }
    function allows(k) {
        var r = build && build.rules ? build.rules : {}
        return !(k === "mod" ? r.noUserMods : k === "resourcepack" ? r.noUserResourcepacks : r.noUserShaders)
    }
    readonly property bool unknownAllowed: !!(build && build.rules && build.rules.allowUnknownMods) && allows("mod")
    readonly property bool anyAllowed: allows("mod") || allows("resourcepack") || allows("shader")
    function count(k) { return items.filter(function (i) { return i.kind === k }).length }

    Component.onCompleted: { items = parse(Content.items); Content.reload(JSON.stringify(build)) }
    onBuildChanged: Content.reload(JSON.stringify(build))

    Row {
        id: kinds
        spacing: 8
        Repeater {
            model: [{ k: "mod", n: qsTr("Моды") }, { k: "resourcepack", n: qsTr("Ресурспаки") }, { k: "shader", n: qsTr("Шейдеры") }]
            delegate: Rectangle {
                required property var modelData
                readonly property bool on: root.kind === modelData.k
                // запрещённый тип без файлов сборки показывать незачем
                visible: root.allows(modelData.k) || root.count(modelData.k) > 0
                width: label.implicitWidth + 28
                height: 30
                radius: 15
                color: on ? Ui.sel : "transparent"
                border.color: on ? Ui.accent : Ui.line
                Behavior on color { ColorAnimation { duration: 140 } }
                Text { id: label; anchors.centerIn: parent; text: modelData.n + "  " + root.count(modelData.k); color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: { root.kind = modelData.k; root.kindPicked(modelData.k); list.positionViewAtBeginning() } }
            }
        }
    }

    Row {
        id: bar
        anchors.top: kinds.bottom
        anchors.topMargin: 12
        spacing: 12
        AppButton { visible: root.anyAllowed; text: qsTr("Установить контент"); primary: true; enabled: !root.locked; onClicked: root.install(root.kind) }
        AppButton {
            visible: root.anyAllowed
            text: qsTr("Проверить обновления")
            icon: "refresh"
            enabled: !root.locked && !Content.resolving && root.hasOwn
            onClicked: { root.checking = true; Content.checkUpdates(JSON.stringify(root.build)) }
        }
        Text {
            visible: text.length > 0
            anchors.verticalCenter: parent.verticalCenter
            text: Content.error.length > 0 ? Content.error
                : root.locked ? qsTr("Пока игра запущена, контент менять нельзя")
                : (Content.notice.length > 0 ? qsTr("Обновлений нет") : "")
            color: Ui.muted
            font.pixelSize: 12
        }
    }

    ListView {
        id: list
        anchors.top: bar.bottom
        anchors.topMargin: 12
        anchors.bottom: parent.bottom
        width: parent.width
        clip: true
        spacing: 6
        model: root.shown
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {
            contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.muted; opacity: 0.4 }
            background: Item {}
        }
        delegate: Item {
            id: row
            required property var modelData
            required property int index
            // свои идут первыми, дальше то, что пришло со сборкой
            readonly property bool first: index === 0 || !root.shown[index - 1] || root.shown[index - 1].pack !== modelData.pack
            width: list.width - 12
            height: (first ? 28 : 0) + 50
            Text {
                visible: row.first
                y: 6
                text: row.modelData.pack ? qsTr("Из сборки") : qsTr("Ваши")
                color: Ui.muted
                font.pixelSize: 12
                font.bold: true
            }
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 50
                radius: 10
                color: Ui.panel
                border.color: Ui.line
                // своё из Modrinth открывается на странице проекта
                MouseArea {
                    anchors.fill: parent
                    enabled: row.modelData.project_id.length > 0
                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: root.viewProject(row.modelData.kind, row.modelData.project_id)
                }
                Column {
                    x: 14
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 220 - (picker.visible ? picker.width + 12 : 0)
                    Text { width: parent.width; elide: Text.ElideRight; text: row.modelData.title; textFormat: Text.PlainText; color: row.modelData.enabled ? Ui.text : Ui.muted; font.pixelSize: 14; font.bold: true }
                    Text {
                        width: parent.width
                        elide: Text.ElideMiddle
                        textFormat: Text.PlainText
                        text: (row.modelData.version || row.modelData.path.split("/").pop()) + (row.modelData.enabled ? "" : "  ·  " + qsTr("выключен"))
                            + (!row.modelData.unknown ? "" : "  ·  " + (root.unknownAllowed ? qsTr("не с Modrinth") : qsTr("не с Modrinth, в этой сборке запрещён")))
                        color: Ui.muted
                        font.pixelSize: 11
                    }
                }
                VersionBox {
                    id: picker
                    visible: row.modelData.versions.length > 1 && !row.modelData.locked
                    anchors.right: toggle.left
                    anchors.rightMargin: 12
                    anchors.verticalCenter: parent.verticalCenter
                    width: 170
                    enabled: !root.locked
                    model: root.choices(row.modelData.versions)
                    currentIndex: row.modelData.versions.findIndex(function (v) { return v.path === row.modelData.path })
                    onActivated: function (index) { Content.setFileEnabled(JSON.stringify(root.build), row.modelData.versions[index].path, true) }
                }
                Icon {
                    visible: row.modelData.locked
                    anchors.right: toggle.left
                    anchors.rightMargin: 12
                    anchors.verticalCenter: parent.verticalCenter
                    width: 15
                    height: 15
                    source: "qrc:/qt/qml/org/voidservers/launcher/assets/icons/lock.svg"
                    tint: Ui.muted
                }
                Toggle {
                    id: toggle
                    anchors.right: parent.right
                    anchors.rightMargin: removeBtn.visible ? removeBtn.width + 24 : 14
                    anchors.verticalCenter: parent.verticalCenter
                    enabled: !root.locked && !row.modelData.locked && (!row.modelData.unknown || root.unknownAllowed)
                    opacity: row.modelData.locked ? 0.4 : 1
                    checked: row.modelData.enabled
                    onToggled: function (on) { Content.setFileEnabled(JSON.stringify(root.build), row.modelData.path, on) }
                }
                AppButton {
                    id: removeBtn
                    visible: row.modelData.removable
                    anchors.right: parent.right
                    anchors.rightMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    height: 32
                    danger: true
                    icon: "trash"
                    enabled: !root.locked
                    text: qsTr("Удалить")
                    onClicked: Content.remove(JSON.stringify(root.build), row.modelData.path)
                }
            }
        }
        Text {
            anchors.centerIn: parent
            visible: root.shown.length === 0
            text: qsTr("Здесь пока пусто")
            color: Ui.muted
            font.pixelSize: 13
        }
    }
}
