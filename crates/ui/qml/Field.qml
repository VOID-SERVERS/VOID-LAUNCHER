import QtQuick
import QtQuick.Controls
import org.voidservers.launcher

// Поле ввода в стиле лаунчера.
TextField {
    id: root
    color: Ui.text
    placeholderTextColor: Ui.muted
    font.pixelSize: 13
    background: Rectangle { radius: 10; color: Ui.panel2; border.color: root.activeFocus ? Ui.accent : Ui.line }
}
