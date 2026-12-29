import QtQuick
import QtQuick.Layouts
import QtQuick.Window

ColumnLayout {
    id: tag
    property string text
    property var price
    property bool main: false
    readonly property real u: Window.window?.u ?? 1

    spacing: 0
    Layout.fillWidth: true
    Layout.preferredWidth: 1
    Caption {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        text: tag.text
        size: 13
        color: Theme.dim
    }
    RowLayout {
        Layout.alignment: Qt.AlignHCenter
        spacing: 5 * tag.u
        Caption {
            text: (tag.main && tag.price ? "≈ " : "") + Texts.price(tag.price)
            size: tag.main ? 26 : 16
            font.bold: true
            color: tag.main ? Theme.bright : Theme.text
        }
        Coin { visible: !!tag.price; kind: tag.price ? Texts.coins(tag.price)[1] : ""; size: tag.main ? 17 : 11 }
    }
}
