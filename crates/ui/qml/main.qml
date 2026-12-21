import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

ApplicationWindow {
    id: win
    width: 1040
    height: 660
    minimumWidth: 900
    minimumHeight: 580
    visible: true
    title: "Void Launcher"
    color: "#0e0f14"

    Backend { id: backend }

    Column {
        anchors.centerIn: parent
        spacing: 8
        Text { text: "Void Launcher " + backend.version; color: "#e8eaf3"; font.pixelSize: 22; anchors.horizontalCenter: parent.horizontalCenter }
        Text { text: backend.steamId ? "Steam: " + backend.steamId : "Steam не найден"; color: "#8b90a8"; anchors.horizontalCenter: parent.horizontalCenter }
    }
}
