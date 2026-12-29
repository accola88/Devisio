import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// A passive for an amulet, with its three liquids in the order they need. A click opens the page about it.
Rectangle {
    id: row
    required property var thing
    readonly property real u: Window.window?.u ?? 1

    implicitHeight: content.implicitHeight + 8 * u
    color: hover.hovered || activeFocus ? Theme.pointed : "transparent"
    activeFocusOnTab: true
    Accessible.role: Accessible.Link
    Accessible.name: thing.name
    function open() { Qt.openUrlExternally(thing.url); }
    Keys.onReturnPressed: open()
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: row.open() }
    Hint { visible: hover.hovered; text: Texts.t("anoint_hint") }

    ColumnLayout {
        id: content
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 8 * row.u; rightMargin: 8 * row.u }
        spacing: 0
        RowLayout {
            spacing: 8 * row.u
            Caption { text: row.thing.name; color: Theme.gold; Layout.maximumWidth: row.width * 0.6 }
            Caption { Layout.fillWidth: true; text: Texts.t("anoint"); size: 13; color: Theme.dim }
            Caption { visible: !!row.thing.sum; text: row.thing.sum ? Texts.price(row.thing.sum) : ""; color: Theme.bright; font.bold: true; size: 15 }
        }
        Caption {
            Layout.fillWidth: true
            text: row.thing.liquids.map((l, i) => (i + 1) + ". " + l.name).join("   ")
            size: 13
            color: Theme.dim
            wrapMode: Text.Wrap
        }
    }
}
