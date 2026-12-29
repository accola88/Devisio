import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// Something the user looks up, with its price once that is known. A click opens the price check for it.
Rectangle {
    id: row
    required property var thing
    readonly property real u: Window.window?.u ?? 1
    /// The known prices, by their id.
    readonly property var quote: Window.window?.quotes[thing.id] ?? null
    signal opened()
    signal asked()

    Layout.fillWidth: true
    implicitHeight: 28 * u
    color: hover.hovered || activeFocus ? Theme.pointed : "transparent"
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: thing.name
    Keys.onReturnPressed: opened()
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: row.opened() }

    RowLayout {
        anchors { fill: parent; leftMargin: 8 * row.u; rightMargin: 8 * row.u }
        spacing: 8 * row.u
        Caption {
            text: row.thing.name + (row.thing.subject.level ? "  (" + row.thing.subject.level + ")" : "")
            color: Theme.rarity(({ unique: "Unique", gem: "", goods: "Rare" })[row.thing.kind] ?? "Normal")
            Layout.maximumWidth: row.width * 0.55
        }
        Caption { Layout.fillWidth: true; text: row.thing.base; size: 13; color: Theme.dim }
        Caption {
            visible: row.quote !== null
            text: Texts.quote(row.quote)
            color: row.quote?.price ? Theme.bright : Theme.dim
            font.bold: !!row.quote?.price
            size: row.quote?.price ? 15 : 13
        }
        ActionButton { visible: row.quote === null; quiet: true; text: Texts.t("get_price"); onClicked: row.asked() }
    }
}
