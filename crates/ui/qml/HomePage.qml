import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Главная: последняя сборка с кнопкой «Играть» и новости проекта.
Item {
    id: root
    property var builds: []
    property var news: []
    property string lang: "ru"
    signal openBuild(string slug)
    signal playBuild(var build)

    // Последняя запущенная, иначе основная, иначе первая в списке
    readonly property var current: {
        for (var k = 0; k < builds.length; k++)
            if (builds[k].slug === Ui.lastBuild) return builds[k]
        for (var i = 0; i < builds.length; i++)
            if (builds[i].main) return builds[i]
        return builds.length > 0 ? builds[0] : null
    }

    function pick(obj) { return (obj && (obj[lang] || obj.ru)) || "" }
    function dateText(iso) {
        var d = new Date(iso)
        return isNaN(d.getTime()) ? "" : d.toLocaleDateString(Qt.locale(), Locale.ShortFormat)
    }

    Flickable {
        id: flick
        anchors.fill: parent
        contentWidth: width
        contentHeight: col.height + 56
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {
            id: bar
            policy: flick.contentHeight > flick.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            contentItem: Rectangle {
                implicitWidth: 6
                radius: 3
                color: Ui.muted
                opacity: bar.pressed ? 0.7 : (bar.hovered ? 0.5 : 0.3)
            }
            background: Item {}
        }

        Column {
            id: col
            x: 28
            y: 28
            width: flick.width - 56
            spacing: 22

            Text { text: qsTr("Главная"); color: Ui.text; font.pixelSize: 22; font.bold: true }

            // Карточка последней сборки
            Rectangle {
                id: hero
                visible: root.current !== null
                width: parent.width
                height: 170
                radius: 14
                color: Ui.panel
                border.color: Ui.line
                clip: true
                opacity: 0
                Component.onCompleted: opacity = 1
                Behavior on opacity { NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }

                Rectangle {
                    anchors.fill: parent
                    radius: parent.radius
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: Qt.rgba(Ui.accent.r, Ui.accent.g, Ui.accent.b, 0.28) }
                        GradientStop { position: 1; color: "transparent" }
                    }
                }
                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 26
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 6
                    Text { text: root.current && root.current.slug === Ui.lastBuild ? qsTr("Последняя сборка") : qsTr("Сборка"); color: Ui.muted; font.pixelSize: 12 }
                    Text { text: root.current ? root.current.title : ""; color: Ui.text; font.pixelSize: 26; font.bold: true }
                    Text {
                        width: hero.width - 260
                        text: root.current ? (root.pick(root.current.description) || root.current.subtitle) : ""
                        color: Ui.muted
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }
                }
                Rectangle {
                    id: playBtn
                    anchors.right: parent.right
                    anchors.rightMargin: 26
                    anchors.verticalCenter: parent.verticalCenter
                    width: 150
                    height: 46
                    radius: 8
                    scale: playArea.pressed ? 0.97 : 1
                    Behavior on scale { NumberAnimation { duration: 100 } }
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: playArea.containsMouse ? Ui.accentLight : Ui.accent }
                        GradientStop { position: 1; color: Ui.accent2 }
                    }
                    Text { anchors.centerIn: parent; text: qsTr("Играть"); color: (Qt.color(Ui.accent).hslLightness > 0.62 ? "#1b1c1e" : "white"); font.pixelSize: 15; font.bold: true }
                    MouseArea {
                        id: playArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.playBuild(root.current)
                    }
                }
            }

            // Быстрые ссылки
            Row {
                spacing: 10
                visible: Launcher.siteUrl.length > 0
                AppButton { text: qsTr("Сайт и личный кабинет"); onClicked: Qt.openUrlExternally(Launcher.siteUrl + "/") }
                AppButton { visible: Launcher.discordUrl.length > 0; text: "Discord"; onClicked: Qt.openUrlExternally(Launcher.discordUrl) }
                AppButton { text: qsTr("Конфиденциальность"); onClicked: Qt.openUrlExternally(Launcher.siteUrl + "/privacy") }
            }

            // Пока список сборок не получен
            Text {
                visible: root.current === null
                text: Launcher.refreshing ? qsTr("Загружаем сборки…") : qsTr("Сборок пока нет. Нажмите кнопку обновления рядом с заголовком «Сборки»")
                color: Ui.muted
                font.pixelSize: 13
            }

            Text { text: qsTr("Новости"); color: Ui.text; font.pixelSize: 16; font.bold: true }

            Text {
                visible: root.news.length === 0
                text: qsTr("Новостей пока нет")
                color: Ui.muted
                font.pixelSize: 13
            }

            Repeater {
                model: root.news
                delegate: Rectangle {
                    required property var modelData
                    id: card
                    required property int index
                    width: col.width
                    height: newsCol.height + 32
                    radius: 12
                    color: newsArea.containsMouse && modelData.linkUrl ? Ui.panel2 : Ui.panel
                    border.color: Ui.line
                    Behavior on color { ColorAnimation { duration: 150 } }
                    opacity: 0
                    Component.onCompleted: fade.start()
                    SequentialAnimation {
                        id: fade
                        PauseAnimation { duration: 80 * index }
                        NumberAnimation { target: card; property: "opacity"; to: 1; duration: 300; easing.type: Easing.OutCubic }
                    }
                    Column {
                        id: newsCol
                        x: 18
                        y: 16
                        width: parent.width - 36
                        spacing: 5
                        Image {
                            width: parent.width
                            height: visible ? 140 : 0
                            visible: status === Image.Ready
                            source: (modelData.imageUrl || "").indexOf("https://") === 0 ? modelData.imageUrl : ""
                            fillMode: Image.PreserveAspectCrop
                            clip: true
                            asynchronous: true
                        }
                        Row {
                            spacing: 10
                            Text { text: root.pick(modelData.title); color: Ui.text; font.pixelSize: 15; font.bold: true }
                            Text { text: root.dateText(modelData.publishedAt); color: Ui.muted; font.pixelSize: 12; anchors.baseline: parent.children[0].baseline }
                        }
                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: root.pick(modelData.body)
                            color: Ui.muted
                            font.pixelSize: 13
                            wrapMode: Text.WordWrap
                        }
                    }
                    MouseArea {
                        id: newsArea
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: !!modelData.linkUrl
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: Qt.openUrlExternally(modelData.linkUrl)
                    }
                }
            }
        }
    }
}
