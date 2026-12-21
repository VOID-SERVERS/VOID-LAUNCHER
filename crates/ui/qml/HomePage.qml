import QtQuick
import org.voidservers.launcher

// Главная. Содержимое (последняя сборка, новости, ссылки) появится вместе с привязкой и менеджером сборок.
Item {
    Column {
        anchors.centerIn: parent
        spacing: 8
        Text { text: "Главная"; color: Ui.text; font.pixelSize: 22; font.bold: true; anchors.horizontalCenter: parent.horizontalCenter }
        Text { text: "Новости и последняя сборка появятся на следующем этапе"; color: Ui.muted; font.pixelSize: 13; anchors.horizontalCenter: parent.horizontalCenter }
    }
}
