import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// What the wealth is made of: one bar with a part for each group, and their names below.
ColumnLayout {
    id: bar
    /// Pairs of a group and its worth in Exalted Orbs.
    required property var groups
    required property var divine
    readonly property real u: Window.window?.u ?? 1
    readonly property real total: Math.max(1e-9, groups.reduce((sum, g) => sum + g[1], 0))
    readonly property var shades: ({
        currency: "#b0954f", essence: "#8d6fa8", rune: "#5f93a8", omen: "#a0604c",
        gem: "#5f9c8a", fragment: "#8a8f5a", items: "#c9b98a", tabs: "#6f7b96"
    })
    visible: groups.length > 0
    spacing: 5 * u

    Row {
        id: parts
        Layout.fillWidth: true
        spacing: 1
        Repeater {
            model: bar.groups
            Rectangle {
                required property var modelData
                width: Math.max(1, (parts.width - bar.groups.length + 1) * modelData[1] / bar.total)
                height: 12 * bar.u
                color: bar.shades[modelData[0]]
            }
        }
    }
    Flow {
        Layout.fillWidth: true
        spacing: 12 * bar.u
        Repeater {
            model: bar.groups
            Row {
                id: entry
                required property var modelData
                spacing: 5 * bar.u
                HoverHandler { id: over }
                Hint { visible: over.hovered; text: Texts.number(100 * entry.modelData[1] / bar.total) + " %" + (["items", "tabs"].includes(entry.modelData[0]) ? "  ·  " + Texts.t("wg_" + entry.modelData[0] + "_hint") : "") }
                Rectangle { width: 8 * bar.u; height: width; rotation: 45; color: bar.shades[entry.modelData[0]]; anchors.verticalCenter: parent.verticalCenter }
                Caption { text: Texts.t("wg_" + entry.modelData[0]); size: 13; color: Theme.dim }
                Caption { text: Texts.price(Texts.inDivines(entry.modelData[1], bar.divine)); size: 13; font.bold: true }
            }
        }
    }
}
