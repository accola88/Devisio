import QtQuick
import QtQuick.Layouts

/// The items in the user's public stash tabs with their prices.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var stash: host.stash
    readonly property var settings: host.config.stash
    readonly property var names: [...new Set((stash?.items ?? []).map(i => i.tab))].sort((a, b) => a.localeCompare(b))
    property string shown: ""
    /// Only what is worth selling and has no fitting price yet.
    property bool onlySales: false
    readonly property var toSell: (stash?.items ?? []).filter(isToSell)
    readonly property var rows: (stash?.items ?? []).map((item, index) => Object.assign({ index: index }, item))
        .filter(i => (shown === "" || i.tab === shown) && (!onlySales || isToSell(i)))
        .sort((a, b) => (b.price?.exalted ?? -1) - (a.price?.exalted ?? -1))
    spacing: 8 * u

    /// Uncertain prices are no advice.
    function isToSell(item: var): bool {
        return item.state === "priced" && item.reliability !== "low" && item.price.exalted >= settings.least && (!item.asked || Texts.offer(item) !== 0);
    }

    function change(field: string, value: var) {
        host.changed("stash", Object.assign({}, settings, { [field]: value }));
    }

    Caption {
        Layout.fillWidth: true
        visible: !tab.stash?.ready || tab.names.length === 0
        text: Texts.t("stash_explained", tab.settings.key)
        color: Theme.dim
        wrapMode: Text.Wrap
    }
    RowLayout {
        spacing: 6 * tab.u
        Caption { text: Texts.t("s_account"); color: Theme.dim }
        TextLine {
            id: account
            Layout.fillWidth: true
            placeholderText: "Name#1234"
            text: tab.settings.account
            Accessible.name: Texts.t("s_account")
            onAccepted: apply.clicked()
        }
        ActionButton {
            id: apply
            readonly property bool isNew: account.text.trim() !== tab.settings.account
            text: isNew || tab.settings.account === "" ? Texts.t("set") : Texts.t("stash_read")
            // An empty name switches it off again
            enabled: isNew ? account.text.trim() === "" || /^.+#\d+$/.test(account.text.trim()) : tab.settings.account !== "" && !tab.stash?.reading
            onClicked: if (isNew) tab.change("account", account.text.trim()); else tab.host.request({ kind: "read_stash" })
        }
    }
    RowLayout {
        visible: tab.names.length > 0
        Figure { text: Texts.t("stash_sum"); value: Texts.price(Texts.inDivines(tab.rows.reduce((sum, i) => sum + (i.price?.exalted ?? 0), 0), tab.host.market.divine)); shade: Theme.bright }
        Figure { text: Texts.t("stash_done"); value: tab.rows.filter(i => i.state !== "waiting" && i.state !== "pricing").length + " / " + tab.rows.length }
        Choice {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            model: [{ value: "", text: Texts.t("all_tabs") }].concat(tab.names.map(n => ({ value: n, text: n })))
            value: tab.shown
            onEdited: value => tab.shown = value
        }
    }
    Tick {
        visible: tab.names.length > 0
        text: Texts.t("sell_only", tab.toSell.length)
        checked: tab.onlySales
        onToggled: tab.onlySales = checked
    }
    Caption { Layout.fillWidth: true; visible: tab.onlySales; text: Texts.t("sell_about"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
    Caption {
        Layout.fillWidth: true
        visible: text !== ""
        wrapMode: Text.Wrap
        size: 14
        color: tab.stash?.problem ? Theme.warn : Theme.dim
        text: {
            const s = tab.stash;
            if (!s?.ready)
                return "";
            if (s.problem)
                return Texts.t(s.problem, s.detail);
            if (s.reading)
                return Texts.t("stash_reading");
            const missing = s.total > s.items.length ? " " + Texts.t("stash_missing", [s.items.length, s.total]) : "";
            return s.read_at ? Texts.t("as_of", Texts.moment(s.read_at)) + "." + missing : "";
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: tab.stash?.ready && tab.stash.read_at && !tab.stash.reading ? Texts.t(tab.onlySales && tab.names.length ? "sell_empty" : "stash_empty") : ""
        model: tab.rows
        delegate: Rectangle {
            id: row
            required property var modelData
            readonly property int offer: Texts.offer(modelData)
            width: ListView.view.width - 8 * tab.u
            height: 30 * tab.u
            color: over.hovered ? Theme.pointed : "transparent"
            HoverHandler { id: over; cursorShape: row.modelData.state === "unreadable" ? Qt.ArrowCursor : Qt.PointingHandCursor }
            TapHandler { onTapped: tab.host.request({ kind: "check_stash", index: row.modelData.index }) }
            RowLayout {
                anchors { fill: parent; leftMargin: 8 * tab.u; rightMargin: 8 * tab.u }
                spacing: 10 * tab.u
                Caption { Layout.fillWidth: true; text: (row.modelData.count > 1 ? row.modelData.count + "×  " : "") + row.modelData.name; color: Theme.rarity(row.modelData.rarity) }
                Caption {
                    visible: row.modelData.asked !== null
                    text: row.modelData.asked ? Texts.t(row.offer > 0 ? "asked_low" : row.offer < 0 ? "asked_high" : "asked", Texts.price(row.modelData.asked)) : ""
                    size: 14
                    color: row.offer > 0 ? Theme.good : row.offer < 0 ? Theme.bad : Theme.dim
                }
                Caption {
                    // Goods have one price
                    visible: tab.onlySales && Boolean(row.modelData.quick) && row.modelData.quick.exalted < (row.modelData.high?.exalted ?? 0)
                    text: visible ? Texts.t("sell_range", [Texts.price(row.modelData.quick), Texts.price(row.modelData.high)]) : ""
                    size: 14
                    color: Theme.dim
                }
                Caption {
                    text: row.modelData.state === "priced" ? Texts.price(row.modelData.price) : Texts.t("st_" + row.modelData.state)
                    color: row.modelData.state !== "priced" ? Theme.dim : row.modelData.price.exalted < tab.settings.least ? Theme.dim : row.modelData.reliability === "low" ? Theme.text : Theme.bright
                }
            }
        }
    }
}
