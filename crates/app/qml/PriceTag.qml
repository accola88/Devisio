import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window

ColumnLayout {
    id: tag
    property string text
    property var price
    property bool main: false
    readonly property real u: Window.window?.u ?? 1

    /// The worth in other currencies, which a click on the main price shows.
    readonly property var others: main ? Texts.otherwise(price) : []

    spacing: (main ? 7 : 4) * u
    Layout.fillWidth: true
    Layout.preferredWidth: 1
    Layout.alignment: Qt.AlignTop
    Caption {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        text: tag.text
        size: 13
        color: Theme.dim
    }
    Money {
        id: money
        Layout.alignment: Qt.AlignHCenter
        price: tag.price ?? null
        sign: tag.main && tag.price ? "≈" : ""
        size: tag.main ? 25 : 16
        bold: true
        color: tag.main ? Theme.bright : Theme.text
        HoverHandler { id: over; enabled: tag.others.length > 0; cursorShape: Qt.PointingHandCursor }
        TapHandler { enabled: tag.others.length > 0; onTapped: table.visible ? table.close() : table.open() }
        Caption { visible: tag.others.length > 0; anchors.verticalCenter: parent.verticalCenter; text: "▾"; size: 14; color: over.hovered || table.visible ? Theme.bright : Theme.gold }

        Popup {
            id: table
            // It can reach out of the frame
            onVisibleChanged: if (tag.Window.window?.isUnfolded !== undefined) tag.Window.window.isUnfolded = visible
            popupType: Popup.Item
            x: (money.width - width) / 2
            y: money.height + 5 * tag.u
            padding: 9 * tag.u
            // The price itself closes it too
            closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
            background: Rectangle { color: Theme.raised; border { color: Theme.gold; width: 1 } }
            contentItem: GridLayout {
                columns: 3
                columnSpacing: 12 * tag.u
                rowSpacing: 5 * tag.u
                Repeater {
                    model: tag.others.reduce((all, other) => all.concat([{ price: tag.price }, null, other]), [])
                    Loader {
                        required property var modelData
                        sourceComponent: modelData ? sum : sign
                        Component { id: sign; Caption { text: "="; size: 16; color: Theme.dim } }
                        Component { id: sum; Money { price: modelData.price ?? null; amount: price ? Texts.coins(price)[0] : modelData.amount; kind: price ? Texts.coins(price)[1] : modelData.kind; size: 16; color: price ? Theme.dim : Theme.bright } }
                    }
                }
            }
        }
    }
    onPriceChanged: table.close()
}
