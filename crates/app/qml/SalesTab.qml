import QtQuick
import QtQuick.Layouts

/// What the user sold and bought, and for how much.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    /// Prices of another league say nothing here.
    readonly property var sales: host.journal.sales.map(([index, sale]) => Object.assign({ index: index }, sale)).filter(s => s.league === host.market.league || !host.market.league)
    /// The entry that shows the modifiers of its item.
    property string open
    spacing: 8 * u

    /// The sum since a time in seconds, as far as the rates were known.
    function sum(since: real, isPurchase: bool): string {
        const all = sales.filter(s => s.is_purchase === isPurchase && s.time >= since);
        const today = host.market.divine;
        // Orbs lose worth over time, so what a sale was worth then counts in Divine Orbs
        const worth = s => (s.exalted ?? 0) / (s.divine && today ? s.divine / today : 1);
        return all.length ? Texts.price(Texts.inDivines(all.reduce((sum, s) => sum + worth(s), 0), today)) : "–";
    }

    function dayStart(): real {
        return new Date().setHours(0, 0, 0, 0) / 1000;
    }

    Caption {
        Layout.fillWidth: true
        text: Texts.t(tab.host.config.stash.account ? "sales_explained" : "sales_no_account")
        color: Theme.dim
        size: 13
        wrapMode: Text.Wrap
    }
    RowLayout {
        visible: tab.sales.length > 0
        Figure { text: Texts.t("sales_today"); value: tab.sum(tab.dayStart(), false); shade: Theme.bright }
        Figure { text: Texts.t("sales_week"); value: tab.sum(tab.dayStart() - 6 * 86400, false); shade: Theme.bright }
        Figure { text: Texts.t("sales_all"); value: tab.sum(0, false) }
        Figure { visible: tab.sales.some(s => s.is_purchase); text: Texts.t("sales_spent"); value: tab.sum(0, true) }
    }
    RowLayout {
        spacing: 6 * tab.u
        Choice {
            id: kind
            implicitWidth: 104 * tab.u
            model: [{ value: false, text: Texts.t("sold") }, { value: true, text: Texts.t("bought") }]
            value: false
            onEdited: value => kind.value = value
        }
        TextLine { id: name; Layout.fillWidth: true; placeholderText: Texts.t("sale_name"); maximumLength: 100; onAccepted: add.clicked() }
        NumberInput { id: amount; least: 0; implicitWidth: 70 * tab.u; implicitHeight: 27 * tab.u; placeholderText: Texts.t("get_price"); onEdited: number => amount.value = number }
        Choice {
            id: currency
            implicitWidth: 80 * tab.u
            model: ["exalted", "divine", "chaos"].map(id => ({ value: id, text: Texts.currency(id) }))
            value: "divine"
            onEdited: value => currency.value = value
        }
        ActionButton {
            id: add
            text: Texts.t("add")
            enabled: name.text.trim() !== "" && amount.value > 0
            onClicked: {
                if (!enabled)
                    return;
                tab.host.request({ kind: "add_sale", name: name.text, amount: amount.value, currency: currency.value, is_purchase: kind.value });
                name.clear();
                amount.value = null;
                amount.show();
            }
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("sales_empty")
        model: tab.sales
        delegate: Rectangle {
            id: row
            required property var modelData
            /// Devisio looks now and then, so the time of a sale is known only roughly.
            readonly property bool isRough: modelData.after > 0 && modelData.time - modelData.after > 1800
            readonly property bool isOpen: tab.open === key
            readonly property string key: modelData.time + modelData.id + modelData.name
            /// The modifiers of the item, without what the game writes above them.
            readonly property var lines: modelData.text.split("--------").slice(1).join("\n").split("\n").map(l => l.trim()).filter(l => l && !/^\{/.test(l))
            width: ListView.view.width - 8 * tab.u
            height: content.implicitHeight + 8 * tab.u
            color: hover.hovered && modelData.text ? Theme.pointed : "transparent"
            HoverHandler { id: hover; cursorShape: row.modelData.text ? Qt.PointingHandCursor : Qt.ArrowCursor }
            TapHandler { enabled: row.modelData.text !== ""; onTapped: tab.open = row.isOpen ? "" : row.key }
            RowLayout {
                id: content
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 8 * tab.u }
                spacing: 10 * tab.u
                ColumnLayout {
                    spacing: 0
                    Caption {
                        Layout.fillWidth: true
                        text: (row.modelData.count > 1 ? Texts.amount(row.modelData.count) + "×  " : "") + row.modelData.name
                        color: Theme.rarity(row.modelData.rarity)
                    }
                    Caption {
                        Layout.fillWidth: true
                        text: Texts.t(row.modelData.is_purchase ? "bought" : row.modelData.id ? "sold_likely" : "sold") + "  ·  " + (row.isRough ? Texts.t("sale_between", [Texts.moment(row.modelData.after), Texts.moment(row.modelData.time)]) : Texts.moment(row.modelData.time))
                        size: 13
                        color: Theme.dim
                    }
                    Caption { Layout.fillWidth: true; visible: row.isOpen; text: row.isOpen ? row.lines.join("\n") : ""; size: 14; color: Theme.stat; wrapMode: Text.Wrap }
                }
                Caption {
                    Layout.alignment: Qt.AlignTop
                    text: (row.modelData.is_purchase ? "− " : "") + Texts.number(row.modelData.price.amount) + " " + Texts.currency(row.modelData.price.currency)
                    color: row.modelData.is_purchase ? Theme.warn : Theme.bright
                    font.bold: true
                }
                ActionButton { Layout.alignment: Qt.AlignTop; quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.request({ kind: "remove_sale", index: row.modelData.index }) }
            }
        }
    }
}
