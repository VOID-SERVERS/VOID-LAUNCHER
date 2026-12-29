import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Выпадающий список версий: [{ label, ... }], новые сверху.
ComboBox {
    id: box
    textRole: "label"
    implicitHeight: 32
    font.pixelSize: 12

    background: Rectangle {
        radius: 8
        color: box.hovered ? Ui.sel : "transparent"
        border.color: Ui.line
    }
    contentItem: Text {
        leftPadding: 10
        rightPadding: 24
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        textFormat: Text.PlainText
        text: box.displayText
        color: Ui.text
        font: box.font
    }
    indicator: Text {
        x: box.width - width - 9
        anchors.verticalCenter: parent.verticalCenter
        text: "▾"
        color: Ui.muted
        font.pixelSize: 11
    }
    delegate: ItemDelegate {
        id: option
        required property var modelData
        required property int index
        width: ListView.view.width
        height: 30
        highlighted: box.highlightedIndex === index
        background: Rectangle { color: option.highlighted ? Ui.sel : "transparent"; radius: 6 }
        contentItem: Text {
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: option.modelData.label
            color: Ui.text
            font.pixelSize: 12
        }
    }
    popup: Popup {
        y: box.height + 4
        x: box.width - width
        width: Math.max(box.width, 240)
        implicitHeight: Math.min(contentItem.implicitHeight + 8, 300)
        padding: 4
        background: Rectangle { radius: 10; color: Ui.panel; border.color: Ui.line }
        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: box.popup.visible ? box.delegateModel : null
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
        }
    }
}
