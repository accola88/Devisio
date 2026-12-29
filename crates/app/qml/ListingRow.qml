import QtQuick
import QtQuick.Layouts
import QtQuick.Window

Rectangle {
    id: row
    required property var listing
    required property int index
    property bool open: false
    readonly property real u: Window.window?.u ?? 1

    implicitHeight: column.implicitHeight + 6 * u
    color: hover.hovered ? Theme.pointed : index % 2 ? Theme.stripe : "transparent"
    HoverHandler { id: hover }
    TapHandler { onTapped: row.open = !row.open && row.listing.mods.length > 0 }

    ColumnLayout {
        id: column
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 6 * row.u }
        spacing: 1 * row.u
        RowLayout {
            spacing: 8 * row.u
            RowLayout {
                Layout.preferredWidth: 80 * row.u
                Layout.maximumWidth: 80 * row.u
                spacing: 5 * row.u
                Coin { kind: row.listing.currency }
                Caption {
                    Layout.fillWidth: true
                    text: Texts.number(row.listing.amount) + " " + Texts.currency(row.listing.currency)
                    color: Theme.bright
                }
            }
            Caption {
                Layout.preferredWidth: 72 * row.u
                text: row.listing.price && row.listing.currency !== "exalted" ? "≈ " + Texts.number(row.listing.price.exalted) + " ex" : ""
                color: Theme.dim
                size: 13
            }
            Caption {
                Layout.preferredWidth: (row.listing.stock !== null ? 78 : 44) * row.u
                text: row.listing.stock !== null ? Texts.t("stock", row.listing.stock) : row.listing.item_level !== null ? row.listing.item_level : ""
                color: row.listing.corrupted ? Theme.bad : Theme.dim
                size: 13
            }
            Caption {
                Layout.fillWidth: true
                text: row.listing.seller
                color: row.listing.mine ? Theme.gold : row.listing.online || row.listing.instant ? Theme.text : Theme.dim
                size: 14
            }
            Caption {
                Layout.preferredWidth: 52 * row.u
                horizontalAlignment: Text.AlignRight
                text: Texts.age(row.listing.age)
                color: Theme.dim
                size: 13
            }
        }
        Repeater {
            model: row.open ? row.listing.mods : []
            Caption {
                required property string modelData
                Layout.fillWidth: true
                text: modelData
                color: Theme.stat
                size: 13
            }
        }
    }
}
