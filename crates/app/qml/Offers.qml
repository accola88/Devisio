import QtQuick
import QtQuick.Layouts

/// The offers of the last search as a table. Belongs to the price window `win`.
ColumnLayout {
    required property var win
    spacing: 7 * win.u

    RowLayout {
        visible: win.item !== null && !win.item.is_goods
        spacing: 8 * win.u
        Repeater {
            model: [["listed", ["", "1day", "3days", "1week", "2weeks", "1month", "2months"]], ["paid_with", ["", "exalted", "chaos", "divine", "exalted_divine"]]]
            Choice {
                required property var modelData
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                // Next to a highest price the currency would change what that price means
                enabled: modelData[0] === "listed" || !win.hasLimit
                opacity: enabled ? 1 : 0.4
                model: modelData[1].map(value => ({ value: value, text: Texts.t(modelData[0] + "_" + (value || "any")) }))
                value: win.options[modelData[0]] ?? ""
                onEdited: value => win.setOption(modelData[0], value)
            }
        }
    }
    RowLayout {
        visible: (win.results?.listings.length ?? 0) > 0
        Layout.leftMargin: 6 * win.u
        Layout.rightMargin: 6 * win.u
        spacing: 8 * win.u
        component Head: Caption { size: 12.5; color: Theme.gold }
        Head { Layout.preferredWidth: 160 * win.u; text: Texts.t("l_price") + "  ↑" }
        Head { Layout.preferredWidth: (win.results?.is_goods ? 78 : 44) * win.u; text: win.results?.is_goods ? "" : "iLvl" }
        Head { Layout.fillWidth: true; text: Texts.t("l_seller") }
        Head { Layout.preferredWidth: 52 * win.u; horizontalAlignment: Text.AlignRight; text: Texts.t("l_age") }
    }
    ColumnLayout {
        spacing: 0
        visible: win.results !== null
        Repeater {
            model: win.results?.listings.slice(0, 10) ?? []
            ListingRow {
                required property var modelData
                listing: modelData
                Layout.fillWidth: true
            }
        }
    }
    RowLayout {
        visible: win.results !== null
        Caption {
            Layout.fillWidth: true
            text: win.results ? Texts.t("found", win.results.total >= 10000 ? "10 000+" : win.results.total) : ""
            color: Theme.dim
            size: 13
        }
        ActionButton { quiet: true; text: Texts.t("browser"); onClicked: Qt.openUrlExternally(win.results.url) }
    }
}
