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

    readonly property var statusMap: { try { return Game.statuses ? JSON.parse(Game.statuses) : {} } catch (e) { return {} } }
    function installed(b) { return !!b && (statusMap[b.slug] === "ready" || statusMap[b.slug] === "update") }
    // Последняя запущенная, иначе основная, иначе первая; установленные впереди: кнопка быстрого запуска ведёт в них
    readonly property var current: {
        var ready = builds.filter(installed)
        var list = ready.length > 0 ? ready : builds
        for (var k = 0; k < list.length; k++)
            if (list[k].slug === Ui.lastBuild) return list[k]
        for (var i = 0; i < list.length; i++)
            if (list[i].main) return list[i]
        return list.length > 0 ? list[0] : null
    }

    property var extras: { try { return Game.extras ? JSON.parse(Game.extras) : {} } catch (e) { return {} } }
    readonly property var currentExtras: (current && extras[current.slug]) || null
    readonly property string changes: (currentExtras && currentExtras.changes) || ""
    // Без списка изменений сборки в «Что нового» показывается свежая новость, и ниже она не повторяется
    readonly property var latestNews: changes.length === 0 && news.length > 0 ? news[0] : null
    readonly property var otherNews: latestNews ? news.slice(1) : news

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

            // Режим обслуживания: вход на серверы закрыт всем, кроме администраторов
            Rectangle {
                visible: Launcher.maintenance.length > 0
                width: parent.width
                height: notice.height + 24
                radius: 12
                color: Ui.panel
                border.color: Ui.accent
                Text {
                    id: notice
                    x: 16
                    y: 12
                    width: parent.width - 32
                    text: qsTr("Технические работы: ") + Launcher.maintenance
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: Ui.text
                    font.pixelSize: 13
                }
            }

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

                RoundedImage {
                    anchors.fill: parent
                    anchors.margins: 1
                    radius: 13
                    source: (root.currentExtras && root.currentExtras.banner) || ""
                }
                // затемнение, чтобы текст читался поверх баннера
                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 1
                    radius: 13
                    visible: !!(root.currentExtras && root.currentExtras.banner)
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: Qt.rgba(Ui.panel.r, Ui.panel.g, Ui.panel.b, 0.92) }
                        GradientStop { position: 1; color: Qt.rgba(Ui.panel.r, Ui.panel.g, Ui.panel.b, 0.45) }
                    }
                }
                Rectangle {
                    anchors.fill: parent
                    radius: parent.radius
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: Qt.rgba(Ui.accent.r, Ui.accent.g, Ui.accent.b, 0.28) }
                        GradientStop { position: 1; color: "transparent" }
                    }
                }
                Image {
                    id: heroArt
                    anchors.left: parent.left
                    anchors.leftMargin: 20
                    anchors.verticalCenter: parent.verticalCenter
                    width: status === Image.Ready ? 130 : 0
                    height: 130
                    source: (root.currentExtras && root.currentExtras.cover) || ""
                    fillMode: Image.PreserveAspectCrop
                    clip: true
                    asynchronous: true
                    sourceSize: Qt.size(260, 260)
                }
                Column {
                    anchors.left: heroArt.right
                    anchors.leftMargin: heroArt.width > 0 ? 20 : 6
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 6
                    Text { text: root.current && root.current.slug === Ui.lastBuild ? qsTr("Последняя сборка") : qsTr("Сборка"); color: Ui.muted; font.pixelSize: 12 }
                    Text { text: root.current ? root.current.title : ""; color: Ui.text; font.pixelSize: 26; font.bold: true }
                    Text {
                        width: hero.width - 260 - heroArt.width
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
                    visible: root.installed(root.current)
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

            Row {
                id: summary
                width: parent.width
                spacing: 12
                readonly property real half: (width - spacing) / 2
                readonly property real cardHeight: Math.max(newCol.height, stateCol.height) + 32

                Rectangle {
                    width: summary.half
                    height: summary.cardHeight
                    radius: 12
                    color: Ui.panel
                    border.color: Ui.line
                    Column {
                        id: newCol
                        x: 18
                        y: 16
                        width: parent.width - 36
                        spacing: 6
                        Text { text: qsTr("Что нового"); color: Ui.text; font.pixelSize: 15; font.bold: true }
                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: root.latestNews ? root.pick(root.latestNews.title) : ""
                            textFormat: Text.PlainText
                            color: Ui.text
                            font.pixelSize: 13
                            wrapMode: Text.WordWrap
                        }
                        Text {
                            width: parent.width
                            text: root.changes || (root.latestNews ? root.pick(root.latestNews.body) : qsTr("Пока ничего нового"))
                            textFormat: Text.PlainText
                            color: Ui.muted
                            font.pixelSize: 13
                            wrapMode: Text.WordWrap
                            maximumLineCount: 8
                            elide: Text.ElideRight
                        }
                    }
                    MouseArea {
                        anchors.fill: parent
                        enabled: !!(root.latestNews && root.latestNews.linkUrl)
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: Qt.openUrlExternally(root.latestNews.linkUrl)
                    }
                }

                Rectangle {
                    width: summary.half
                    height: summary.cardHeight
                    radius: 12
                    color: Ui.panel
                    border.color: Ui.line
                    Column {
                        id: stateCol
                        x: 18
                        y: 16
                        width: parent.width - 36
                        spacing: 6
                        Text { text: qsTr("Состояние"); color: Ui.text; font.pixelSize: 15; font.bold: true }
                        component State: Row {
                            property alias text: label.text
                            property color dot: Ui.muted
                            spacing: 8
                            Rectangle { width: 8; height: 8; radius: 4; color: parent.dot; anchors.verticalCenter: parent.verticalCenter }
                            Text { id: label; color: Ui.muted; font.pixelSize: 13 }
                        }
                        State {
                            dot: Launcher.online ? "#59d499" : "#ef5b6b"
                            text: Launcher.online ? qsTr("Сайт доступен") : qsTr("Нет связи с сайтом")
                        }
                        State {
                            readonly property bool same: Launcher.steamId === Ui.steamId
                            visible: Launcher.steamId.length > 0
                            dot: same ? "#59d499" : "#ef5b6b"
                            text: same ? qsTr("Аккаунт Steam совпадает") : qsTr("Аккаунт Steam не совпадает с привязкой")
                        }
                        State {
                            dot: Launcher.updateVersion.length > 0 ? "#f5b042" : "#59d499"
                            text: qsTr("Лаунчер %1").arg(Ui.version) + (Launcher.updateVersion.length > 0 ? " → " + Launcher.updateVersion : "")
                        }
                    }
                }
            }

            Text { text: qsTr("Новости"); color: Ui.text; font.pixelSize: 16; font.bold: true }

            Text {
                visible: root.news.length === 0
                text: qsTr("Новостей пока нет")
                color: Ui.muted
                font.pixelSize: 13
            }

            Repeater {
                model: root.otherNews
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
