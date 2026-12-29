import QtQuick
import org.voidservers.launcher
import QtQuick.Controls

// Настройки. Внешний вид настраивается только так: тема и акцентный цвет.
Flickable {
    id: root
    contentHeight: col.height + 48
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {
        policy: root.contentHeight > root.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Ui.accent; opacity: 0.55 }
        background: Item {}
    }

    property var builds: []

    component Card: Rectangle {
        property string title: ""
        default property alias content: inner.data
        width: parent.width
        height: inner.height + 28
        radius: 12
        color: Ui.panel
        border.color: Ui.line
        Column {
            id: inner
            x: 16
            y: 14
            width: parent.width - 32
            spacing: 10
            Text { text: title; color: Ui.text; font.pixelSize: 15; font.bold: true }
        }
    }

    ReportDialog { id: report; parent: root; z: 5 }

    // Подтверждение удаления общих данных
    Item {
        id: sharedDialog
        parent: root
        anchors.fill: parent
        z: 5
        visible: opacity > 0
        opacity: 0
        Behavior on opacity { NumberAnimation { duration: 180 } }
        Rectangle { anchors.fill: parent; color: "#000000"; opacity: 0.55 }
        MouseArea { anchors.fill: parent; hoverEnabled: true; onClicked: sharedDialog.opacity = 0; onWheel: function (w) { w.accepted = true } }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 48)
            height: sharedCol.implicitHeight + 44
            radius: 14
            color: Ui.panel
            border.color: Ui.line
            MouseArea { anchors.fill: parent }
            Column {
                id: sharedCol
                x: 22
                y: 22
                width: parent.width - 44
                spacing: 12
                Text { text: qsTr("Удалить общие данные?"); color: Ui.text; font.pixelSize: 18; font.bold: true }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    color: Ui.muted
                    font.pixelSize: 12
                    text: qsTr("Будут удалены файлы Minecraft и Java, скачанные лаунчером. Сборки, миры и настройки останутся. При следующем запуске всё скачается заново.")
                }
                Row {
                    anchors.right: parent.right
                    spacing: 10
                    AppButton { text: qsTr("Отмена"); onClicked: sharedDialog.opacity = 0 }
                    AppButton { text: qsTr("Удалить"); danger: true; onClicked: { sharedDialog.opacity = 0; Game.clearShared() } }
                }
            }
        }
    }
    readonly property var hiddenBuilds: {
        var h = []
        try { h = JSON.parse(Ui.hiddenJson) } catch (e) {}
        return builds.filter(function (b) { return h.indexOf(b.slug) >= 0 })
    }

    readonly property var swatches: ["#e6e6e6", "#63a1ff", "#59d499", "#f2b45a", "#ff6363", "#a78bfa"]

    Column {
        id: col
        x: 24
        y: 22
        width: root.width - 48
        spacing: 14

        Text { text: qsTr("Настройки"); color: Ui.text; font.pixelSize: 22; font.bold: true }
        Text { text: qsTr("Общие для всех сборок"); color: Ui.muted; font.pixelSize: 13 }

        Rectangle {
            width: parent.width
            height: card.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line

            Column {
                id: card
                x: 16
                y: 14
                width: parent.width - 32
                spacing: 12

                Text { text: qsTr("Оформление"); color: Ui.text; font.pixelSize: 15; font.bold: true }

                Text { text: qsTr("Тема"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ name: qsTr("Тёмная"), dark: true }, { name: qsTr("Светлая"), dark: false }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.dark === modelData.dark
                            width: 96
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { anchors.centerIn: parent; text: modelData.name; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: Ui.applyDark(modelData.dark)
                            }
                        }
                    }
                }

                Text { text: qsTr("Акцентный цвет"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 10
                    Repeater {
                        model: root.swatches
                        delegate: Rectangle {
                            required property string modelData
                            width: 28
                            height: 28
                            radius: 14
                            color: modelData
                            border.width: 2
                            border.color: Ui.accent.toString().toLowerCase() === modelData ? Ui.text : "transparent"
                            scale: swArea.containsMouse ? 1.1 : 1
                            Behavior on scale { NumberAnimation { duration: 120 } }
                            MouseArea {
                                id: swArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: { hex.text = modelData; Ui.applyAccent(modelData) }
                            }
                        }
                    }
                }

                Row {
                    spacing: 10
                    Text { text: qsTr("Свой цвет"); color: Ui.muted; font.pixelSize: 12; anchors.verticalCenter: parent.verticalCenter }
                    Rectangle {
                        width: 110
                        height: 30
                        radius: 8
                        color: Ui.panel2
                        border.color: hex.activeFocus ? Ui.accent : Ui.line
                        TextInput {
                            id: hex
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            verticalAlignment: TextInput.AlignVCenter
                            color: Ui.text
                            font.pixelSize: 13
                            maximumLength: 7
                            selectByMouse: true
                            text: Ui.accent
                            onAccepted: Ui.applyAccent(text)
                            onEditingFinished: Ui.applyAccent(text)
                        }
                    }
                    Rectangle {
                        width: 30
                        height: 30
                        radius: 8
                        color: Ui.accent
                        border.color: Ui.line
                    }
                }

                Text {
                    text: qsTr("Это единственные настройки внешнего вида.")
                    color: Ui.muted
                    font.pixelSize: 12
                }
            }
        }

        // Игра: общие настройки для всех сборок без персональных
        Card {
            id: gameCard
            title: qsTr("Игра")
            property var g: JSON.parse(Ui.gameJson)
            property bool full: g.fullscreen === true
            function save() {
                Ui.applyGame(JSON.stringify({ memoryMb: parseInt(mem.text) || 0, jvmArgs: jvm.text,
                    width: parseInt(winW.text) || 0, height: parseInt(winH.text) || 0, fullscreen: full }))
            }
            Text { text: qsTr("Память Java, МБ (пусто — автоматически)"); color: Ui.muted; font.pixelSize: 12 }
            Field { id: mem; width: 220; text: gameCard.g.memoryMb > 0 ? gameCard.g.memoryMb : ""; placeholderText: "4096"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: gameCard.save() }
            Text { text: qsTr("Дополнительные аргументы JVM"); color: Ui.muted; font.pixelSize: 12 }
            Field { id: jvm; width: parent.width; text: gameCard.g.jvmArgs || ""; onTextEdited: gameCard.save() }
            Text { text: qsTr("Разрешение окна игры (пусто — как решит игра)"); color: Ui.muted; font.pixelSize: 12 }
            Row {
                spacing: 8
                Field { id: winW; width: 100; text: gameCard.g.width > 0 ? gameCard.g.width : ""; placeholderText: "1280"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: gameCard.save() }
                Text { text: "×"; color: Ui.muted; anchors.verticalCenter: parent.verticalCenter }
                Field { id: winH; width: 100; text: gameCard.g.height > 0 ? gameCard.g.height : ""; placeholderText: "720"; validator: RegularExpressionValidator { regularExpression: /\d{0,5}/ } onTextEdited: gameCard.save() }
            }
            Toggle { text: qsTr("Полный экран"); checked: gameCard.full; onToggled: function (on) { gameCard.full = on; gameCard.save() } }
        }

        Card {
            id: account
            title: qsTr("Аккаунт и устройство")
            readonly property bool steamFits: /^[A-Za-z0-9_]{3,16}$/.test(Ui.steamName) && !Ui.nickRude(Ui.steamName)
            readonly property bool rude: nickField.text.length > 0 && Ui.nickRude(nickField.text)
            Text { text: qsTr("Ник в игре"); color: Ui.muted; font.pixelSize: 12 }
            // Ui.nick читается один раз: запись во время набора стирала бы недописанное
            Field { id: nickField; width: 220; maximumLength: 16; placeholderText: account.steamFits ? Ui.steamName : "Nickname"; validator: RegularExpressionValidator { regularExpression: /[A-Za-z0-9_]{0,16}/ } onTextEdited: Ui.applyNick(text); Component.onCompleted: text = Ui.nick }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 12
                color: !account.rude && nickField.text.length >= 3 || (nickField.text.length === 0 && account.steamFits) ? Ui.muted : "#ef5b6b"
                text: account.rude ? qsTr("Такой ник на проекте запрещён.")
                    : nickField.text.length >= 3 ? qsTr("В игре будет этот ник.")
                    : nickField.text.length > 0 ? qsTr("Нужно не меньше 3 символов.")
                    : account.steamFits ? qsTr("Пусто — берётся ник из Steam.")
                    : qsTr("Ник из Steam не подходит: укажите свой. 3–16 латинских букв, цифр или «_».")
            }
            Text { text: qsTr("Устройство: %1").arg(Launcher.deviceName()); color: Ui.text; font.pixelSize: 13 }
            Text { text: Launcher.steamId.length > 0 ? qsTr("Привязано к SteamID %1").arg(Launcher.steamId) : qsTr("проверяем привязку…"); color: Ui.muted; font.pixelSize: 13 }
            AppButton { text: qsTr("Отвязать устройство"); danger: true; enabled: Game.phase === "idle" || Game.phase === "error" || Game.phase === ""; onClicked: Launcher.unlink() }
        }

        Card {
            id: storage
            title: qsTr("Общие данные")
            property int size: Game.sharedSize()
            readonly property bool idle: Game.phase === "idle" || Game.phase === "error" || Game.phase === ""
            Connections { target: Game; function onPhaseChanged() { if (storage.idle) storage.size = Game.sharedSize() } }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                color: Ui.muted
                font.pixelSize: 12
                text: qsTr("Файлы Minecraft и Java, общие для всех сборок. Сейчас занимают %1 МБ.").arg(storage.size)
            }
            AppButton { text: qsTr("Удалить общие данные"); danger: true; enabled: storage.idle && storage.size > 0; onClicked: sharedDialog.opacity = 1 }
            Text { visible: Game.activeSlug === "" && Game.message.length > 0; width: parent.width; wrapMode: Text.WordWrap; text: qsTr(Game.message); color: Ui.text; font.pixelSize: 12 }
        }

        Card {
            title: qsTr("Обновления")
            Toggle { text: qsTr("Уведомления Windows"); checked: Ui.notifications; onToggled: function (on) { Ui.applyNotifications(on) } }
            Toggle { text: qsTr("Звуки"); checked: Ui.sounds; onToggled: function (on) { Ui.applySounds(on); if (on) Ui.playSound("done") } }
        }

        Card {
            id: privacy
            title: qsTr("Приватность")
            Toggle { text: qsTr("Статус в Discord"); checked: Ui.discord; onToggled: function (on) { Ui.applyDiscord(on) } }
            Text { width: parent.width; wrapMode: Text.WordWrap; color: Ui.muted; font.pixelSize: 12; text: qsTr("Друзья в Discord видят, что открыт лаунчер, какая сборка запущена и сколько идёт игра.") }
            property var sent: []
            property bool open: false
            function kindName(k) { return ({ link: qsTr("привязка устройства"), launch: qsTr("запуск игры"), guard_stop: qsTr("остановка защитой"), report: qsTr("отчёт") })[k] || k }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                color: Ui.muted
                font.pixelSize: 12
                text: qsTr("При привязке уходит имя устройства, при запуске — название сборки. Клиентский мод при входе на сервер отправляет отпечаток железа и список хэшей модов, а Steam подтверждает ваш SteamID.")
            }
            AppButton { text: privacy.open ? qsTr("Скрыть отправленное") : qsTr("Что отправлено с этого компьютера"); onClicked: { privacy.sent = JSON.parse(Launcher.sentData()); privacy.open = !privacy.open } }
            Text { visible: privacy.open && privacy.sent.length === 0; text: qsTr("Пока ничего"); color: Ui.muted; font.pixelSize: 12 }
            Repeater {
                model: privacy.open ? privacy.sent.slice(0, 50) : []
                delegate: Text {
                    required property var modelData
                    width: parent.width
                    elide: Text.ElideRight
                    color: Ui.text
                    font.pixelSize: 12
                    text: new Date(modelData.at * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) + "  ·  " + privacy.kindName(modelData.kind) + "  ·  " + modelData.detail
                }
            }
        }

        // Скрытые сборки: вернуть в список
        Rectangle {
            visible: root.hiddenBuilds.length > 0
            width: parent.width
            height: hid.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line
            Column {
                id: hid
                x: 18
                y: 14
                width: parent.width - 36
                spacing: 10
                Text { text: qsTr("Скрытые сборки"); color: Ui.text; font.pixelSize: 15; font.bold: true }
                Repeater {
                    model: root.hiddenBuilds
                    delegate: Row {
                        required property var modelData
                        spacing: 12
                        Text { width: hid.width - 120; anchors.verticalCenter: parent.verticalCenter; text: modelData.title; color: Ui.text; font.pixelSize: 13; elide: Text.ElideRight }
                        AppButton { text: qsTr("Показать"); onClicked: Ui.toggleHidden(modelData.slug) }
                    }
                }
            }
        }

        // Поведение: после запуска, язык, поиск контента
        Rectangle {
            width: parent.width
            height: beh.height + 28
            radius: 12
            color: Ui.panel
            border.color: Ui.line

            Column {
                id: beh
                x: 16
                y: 14
                width: parent.width - 32
                spacing: 12

                Text { text: qsTr("Поведение"); color: Ui.text; font.pixelSize: 15; font.bold: true }

                Text { text: qsTr("После запуска игры"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ k: "stay", n: qsTr("Остаться открытым") }, { k: "window", n: qsTr("Только окно журнала") }, { k: "tray", n: qsTr("Свернуть в трей") }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.afterLaunch === modelData.k
                            width: label.implicitWidth + 28
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { id: label; anchors.centerIn: parent; text: modelData.n; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Ui.applyPrefs(Ui.hideIncompatible, modelData.k, Ui.lang) }
                        }
                    }
                }

                Text { text: qsTr("Язык"); color: Ui.muted; font.pixelSize: 12 }
                Row {
                    spacing: 8
                    Repeater {
                        model: [{ k: "auto", n: qsTr("Как в системе") }, { k: "ru", n: "Русский" }, { k: "en", n: "English" }]
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool on: Ui.lang === modelData.k
                            width: lbl.implicitWidth + 28
                            height: 32
                            radius: 16
                            color: on ? Ui.sel : "transparent"
                            border.color: on ? Ui.accent : Ui.line
                            Behavior on color { ColorAnimation { duration: 150 } }
                            Text { id: lbl; anchors.centerIn: parent; text: modelData.n; color: parent.on ? Ui.text : Ui.muted; font.pixelSize: 13 }
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Ui.applyPrefs(Ui.hideIncompatible, Ui.afterLaunch, modelData.k) }
                        }
                    }
                }
            }
        }
        Card {
            title: qsTr("О программе")
            Text { text: "Void Launcher " + Ui.version; color: Ui.text; font.pixelSize: 13 }
            Text { visible: Launcher.siteUrl.length > 0; text: Launcher.siteUrl; color: Ui.muted; font.pixelSize: 12 }
            AppButton { text: qsTr("Отправить отчёт"); onClicked: report.openIt() }
        }
    }
}
