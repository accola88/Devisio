import QtQuick
import QtQuick.Layouts

/// The items the user wears and what they give together. The price check compares others with them.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var gear: host.journal.gear
    readonly property var settings: host.config.gear
    readonly property var sums: host.gear
    spacing: 7 * u

    function change(field: string, value: var) {
        host.changed("gear", Object.assign({}, settings, { [field]: value }));
    }

    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.dim; size: 14; text: Texts.t("gear_explained") }
    RowLayout {
        spacing: 6 * tab.u
        TextLine { id: code; Layout.fillWidth: true; placeholderText: Texts.t("build_code") }
        ActionButton { text: Texts.t("import"); enabled: code.text.trim() !== ""; onClicked: { tab.host.request({ kind: "import_build", code: code.text }); code.clear(); } }
    }
    Caption {
        Layout.fillWidth: true
        visible: tab.gear.build !== null
        text: tab.gear.build ? tab.gear.build[0] + " " + Texts.t("level_n", tab.gear.build[1]) + (tab.gear.unread.length ? "  ·  " + Texts.t("unknown", tab.gear.unread.join(", ")) : "") : ""
        color: tab.gear.unread.length ? Theme.warn : Theme.text
        wrapMode: Text.Wrap
    }
    // Not a Grid: its cells would set the width it gives them, and the layout would never come to rest
    GridLayout {
        visible: tab.gear.worn.length > 0
        Layout.fillWidth: true
        columns: 6
        columnSpacing: 4 * tab.u
        rowSpacing: 4 * tab.u
        uniformCellWidths: true
        Repeater {
            model: tab.gear.worn.length ? tab.sums?.totals ?? [] : []
            Rectangle {
                id: cell
                required property var modelData
                readonly property real missing: modelData.cap !== null ? modelData.cap - modelData.value : modelData.needs !== null ? modelData.needs - modelData.value : 0
                Layout.fillWidth: true
                implicitHeight: 54 * tab.u
                color: Theme.sunken
                border { width: 1; color: cell.shade === Theme.text ? Theme.edge : cell.shade }
                readonly property color shade: ({ good: Theme.text, low: Theme.warn, bad: Theme.bad })[modelData.state]
                Column {
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 3 * tab.u }
                    Caption { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: Texts.t("g_" + cell.modelData.kind); size: 12; color: Theme.dim }
                    Caption { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: Texts.total(cell.modelData.kind, cell.modelData.value); size: 16; color: cell.shade }
                    Caption {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        size: 11
                        color: Theme.dim
                        text: {
                            const m = cell.modelData;
                            if (m.cap !== null)
                                return cell.missing > 0 ? Texts.t("g_missing", Math.ceil(cell.missing)) : cell.missing < 0 ? Texts.t("g_above", Math.floor(-cell.missing)) : "";
                            return m.needs !== null ? Texts.t("g_needs", Math.round(m.needs)) : "";
                        }
                    }
                }
            }
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: text !== ""
        size: 13
        color: tab.sums?.is_old ? Theme.warn : Theme.dim
        wrapMode: Text.Wrap
        text: {
            const s = tab.sums;
            if (!s || !tab.gear.worn.length)
                return "";
            if (s.is_partial)
                return Texts.t("g_partial");
            const parts = [];
            if (s.dps !== null)
                parts.push(Texts.t("g_dps", Texts.amount(s.dps)));
            if (s.ehp !== null)
                parts.push(Texts.t("g_ehp", Texts.amount(s.ehp)));
            return (parts.length ? Texts.t("g_of_build", parts.join(", ")) : "") + (s.is_old && parts.length ? " " + Texts.t("g_old") : "");
        }
    }
    RowLayout {
        spacing: 8 * tab.u
        Caption { text: Texts.t("budget"); size: 14; color: Theme.dim }
        NumberInput { least: 0; implicitWidth: 52 * tab.u; implicitHeight: 27 * tab.u; placeholderText: "∞"; value: tab.settings.budget; onEdited: number => tab.change("budget", number || null) }
        Choice {
            implicitWidth: 64 * tab.u
            model: ["divine", "exalted"].map(v => ({ value: v, text: Texts.currency(v) }))
            value: tab.settings.budget_currency
            onEdited: value => tab.change("budget_currency", value)
        }
        Item { Layout.fillWidth: true }
        Caption { visible: penalty.visible; text: Texts.t("penalty"); size: 14; color: Theme.dim }
        Choice {
            id: penalty
            visible: tab.sums?.is_partial ?? true
            // As much as the text needs, and less where the row has no room
            Layout.fillWidth: true
            Layout.maximumWidth: 212 * tab.u
            Layout.minimumWidth: 100 * tab.u
            implicitWidth: 212 * tab.u
            model: [[-60, Texts.t("after_campaign")]].concat([6, 5, 4, 3, 2, 1].map(act => [act * -10 + 10, Texts.t("act_n", act)])).map(([value, text]) => ({ value: value, text: value + " %  " + text }))
            value: tab.settings.penalty
            onEdited: value => tab.change("penalty", value)
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("gear_empty")
        model: tab.gear.worn
        delegate: RowLayout {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width - 8 * tab.u
            height: 36 * tab.u
            spacing: 10 * tab.u
            Caption { Layout.fillWidth: true; Layout.leftMargin: 8 * tab.u; text: row.modelData.name; color: Theme.bright }
            Caption { text: row.modelData.category; color: Theme.dim; size: 13 }
            ActionButton { text: Texts.t("find_upgrade"); onClicked: tab.host.request({ kind: "find_upgrade", index: row.index }) }
            ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.request({ kind: "unequip", index: row.index }) }
        }
    }
}
