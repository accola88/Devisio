import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// An item whose price was checked before. A click opens it again.
Rectangle {
    id: row
    required property var item
    signal opened()
    readonly property real u: Window.window?.u ?? 1

    implicitHeight: 30 * u
    height: implicitHeight
    color: hover.hovered ? Theme.chosen : "transparent"
    Accessible.role: Accessible.Button
    Accessible.name: row.item.name
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: row.opened() }
    RowLayout {
        anchors { fill: parent; leftMargin: 8 * row.u; rightMargin: 8 * row.u }
        spacing: 10 * row.u
        Caption { text: row.item.name; color: Theme.rarity(row.item.rarity); Layout.maximumWidth: row.width * 0.45 }
        Caption { Layout.fillWidth: true; text: row.item.base === row.item.name ? "" : row.item.base; size: 13; color: Theme.dim }
        Money { visible: row.item.price !== null; price: row.item.price; sign: row.item.is_rough ? "≈" : ""; color: Theme.bright }
        Caption { Layout.preferredWidth: 62 * row.u; horizontalAlignment: Text.AlignRight; text: Texts.age(Date.now() / 1000 - row.item.time); size: 13; color: Theme.dim }
    }
}
