import QtQuick
import QtQuick.Layouts

/// What the user owns in this league, how that changes, and what it is made of.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var wealth: host.journal.wealth
    readonly property var divine: host.market.divine
    readonly property string key: host.config.price_check_key
    readonly property var goods: host.market.goods.reduce((all, g) => Object.assign(all, { [g.id]: g }), {})
    /// `currency`, `items`, or `session`, `day` and `week` for what changed since then.
    property string part: "currency"
    readonly property var change: ({ session: wealth.session, day: wealth.day, week: wealth.week })[part] ?? null
    // It can go away, for example with a new league
    onChangeChanged: if (!change && !["currency", "items"].includes(part)) part = "currency"
    /// How many days the chart shows, or 0 for all of them.
    property int days: 7
    readonly property var points: {
        const from = days ? Date.now() / 1000 - days * 86400 : 0;
        return wealth.history.filter(p => p[0] >= from);
    }
    function name(id: string): string { return id === "Exalted Orb" ? Texts.t("exalted_orb") : goods[id]?.name ?? id; }
    function worth(value: var): string { return value === null ? "–" : Texts.price(Texts.inDivines(value, divine)); }
    function signed(value: real): string { return (value > 0 ? "+" : "") + worth(value); }
    spacing: 8 * u

    component Change: ColumnLayout {
        id: change
        property string text
        property string name
        readonly property var amount: tab.wealth[name]
        spacing: 0
        Layout.fillWidth: false
        Layout.preferredWidth: 84 * tab.u
        HoverHandler { id: over; cursorShape: change.amount ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { enabled: change.amount !== null; onTapped: tab.part = tab.part === change.name ? "currency" : change.name }
        Hint {
            visible: over.hovered
            text: change.amount ? Texts.t("wealth_change_hint", [Texts.moment(change.amount.since), tab.signed(change.amount.market)]) : Texts.t("wealth_change_none")
        }
        Caption {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignRight
            size: 16
            font.bold: true
            text: change.amount ? tab.signed(change.amount.value) : "–"
            color: !change.amount || Math.abs(change.amount.value) < 0.005 ? Theme.dim : change.amount.value > 0 ? Theme.good : Theme.bad
        }
        Caption { Layout.fillWidth: true; horizontalAlignment: Text.AlignRight; text: change.text; size: 13; color: tab.part === change.name || change.amount && over.hovered ? Theme.bright : Theme.dim }
    }
    /// A word to choose, underlined while it is chosen.
    component Choose: Item {
        id: choose
        property string text
        property bool current
        signal chosen()
        implicitWidth: word.implicitWidth
        implicitHeight: word.implicitHeight + 3 * tab.u
        Accessible.role: Accessible.RadioButton
        Accessible.name: text
        Accessible.checked: current
        activeFocusOnTab: true
        Keys.onSpacePressed: chosen()
        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: choose.chosen() }
        Caption { id: word; text: choose.text; size: 14; color: choose.current || hover.hovered || choose.activeFocus ? Theme.bright : Theme.dim }
        Rectangle { visible: choose.current; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Theme.gold }
    }

    RowLayout {
        spacing: 10 * tab.u
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            Caption { text: tab.worth(tab.wealth.total); size: 28; font.bold: true; color: Theme.bright }
            Caption { Layout.fillWidth: true; text: Texts.t("wealth_total") + "  ·  " + tab.wealth.league; size: 13; color: Theme.dim }
        }
        Change { visible: !tab.host.config.off.includes("session") && tab.host.journal.session.started > 0; text: Texts.t("m_session"); name: "session" }
        Change { text: Texts.t("days_1"); name: "day" }
        Change { text: Texts.t("days_7"); name: "week" }
    }
    RowLayout {
        visible: tab.wealth.history.length > 2
        spacing: 14 * tab.u
        Item { Layout.fillWidth: true }
        Repeater {
            model: [[1, "days_1"], [7, "days_7"], [30, "days_30"], [0, "days_all"]]
            Choose {
                required property var modelData
                text: Texts.t(modelData[1])
                current: tab.days === modelData[0]
                onChosen: tab.days = modelData[0]
            }
        }
    }
    WealthChart { visible: tab.wealth.history.length > 2; Layout.fillWidth: true; Layout.preferredHeight: 120 * tab.u; points: tab.points; divine: tab.divine }
    ShareBar { Layout.fillWidth: true; groups: tab.wealth.groups; divine: tab.divine }

    RowLayout {
        Layout.topMargin: 4 * tab.u
        spacing: 16 * tab.u
        Choose { text: Texts.t("wg_currency") + "  " + tab.wealth.held.length; current: tab.part === "currency"; onChosen: tab.part = "currency" }
        Choose { text: Texts.t("wg_items") + "  " + tab.wealth.checked.length; current: tab.part === "items"; onChosen: tab.part = "items" }
        Choose { visible: tab.change !== null; text: tab.change ? Texts.t("wealth_since", Texts.moment(tab.change.since)) : ""; current: true }
        Item { Layout.fillWidth: true }
        Tick {
            visible: tab.part === "currency"
            text: Texts.t("wealth_count", tab.key)
            checked: tab.host.config.count_currency
            onToggled: tab.host.changed("count_currency", checked)
            Hint { visible: parent.hovered; text: Texts.t("wealth_count_hint", tab.key) }
        }
    }
    Caption {
        Layout.fillWidth: true
        visible: tab.part === "currency" && tab.wealth.held.length > 0
        text: Texts.t("wealth_tab", tab.host.config.stash.key)
        size: 13
        color: Theme.dim
        wrapMode: Text.Wrap
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: tab.change !== null
        hint: Texts.t("wealth_same")
        model: tab.change?.parts ?? []
        delegate: Rectangle {
            id: moved
            required property var modelData
            required property int index
            width: ListView.view.width - 8 * tab.u
            height: 28 * tab.u
            color: index % 2 ? Theme.stripe : "transparent"
            RowLayout {
                anchors { fill: parent; leftMargin: 8 * tab.u; rightMargin: 8 * tab.u }
                spacing: 10 * tab.u
                Caption { Layout.fillWidth: true; text: tab.name(moved.modelData.name) }
                Caption { text: Texts.amount(moved.modelData.before) + " → " + Texts.amount(moved.modelData.after); size: 14; color: Theme.dim }
                Caption { Layout.preferredWidth: 84 * tab.u; horizontalAlignment: Text.AlignRight; text: tab.signed(moved.modelData.value); color: moved.modelData.value > 0 ? Theme.good : Theme.bad }
            }
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: tab.change === null
        hint: tab.part === "currency" ? Texts.t("wealth_tab", tab.host.config.stash.key) : Texts.t("wealth_items_empty", tab.key)
        model: tab.part === "currency" ? tab.wealth.held : tab.wealth.checked
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            readonly property bool isItem: modelData.id !== undefined
            readonly property var rise: isItem ? null : tab.goods[modelData.name]?.change ?? null
            width: ListView.view.width - 8 * tab.u
            height: 28 * tab.u
            color: hover.hovered ? Theme.pointed : index % 2 ? Theme.stripe : "transparent"
            HoverHandler { id: hover }
            Hint {
                visible: hover.hovered && !gone.hovered
                text: row.isItem ? Texts.t("wealth_checked", Texts.moment(row.modelData.time)) : Texts.t("wealth_stacks", [row.modelData.stacks, Texts.moment(row.modelData.time)])
            }
            RowLayout {
                anchors { fill: parent; leftMargin: 8 * tab.u }
                spacing: 10 * tab.u
                Caption { visible: !row.isItem; Layout.preferredWidth: 58 * tab.u; horizontalAlignment: Text.AlignRight; text: row.isItem ? "" : Texts.amount(row.modelData.count) + "×"; color: Theme.dim }
                Caption { Layout.fillWidth: true; text: row.isItem ? row.modelData.name : tab.name(row.modelData.name) }
                Caption { visible: !row.isItem && row.modelData.price !== null; size: 13; color: Theme.dim; text: row.isItem || row.modelData.price === null ? "" : Texts.price(row.modelData.name === "Divine Orb" ? { exalted: row.modelData.price, divine: null } : Texts.inDivines(row.modelData.price, tab.divine)) }
                Caption { visible: !row.isItem; Layout.preferredWidth: 54 * tab.u; horizontalAlignment: Text.AlignRight; size: 13; text: row.rise === null ? "" : Texts.change(row.rise); color: Theme.trend(row.rise ?? 0) }
                Caption {
                    Layout.preferredWidth: 84 * tab.u
                    horizontalAlignment: Text.AlignRight
                    color: Theme.bright
                    text: row.isItem ? (row.modelData.is_rough ? "≈ " : "") + Texts.price(row.modelData.price) : row.modelData.value === null ? Texts.t("no_price") : tab.worth(row.modelData.value)
                }
                ActionButton {
                    id: gone
                    quiet: true
                    text: "✕"
                    hint: Texts.t("wealth_gone")
                    Accessible.name: Texts.t("remove")
                    onClicked: tab.host.request(row.isItem ? { kind: "forget_item", id: row.modelData.id } : { kind: "hold", counts: { [row.modelData.name]: 0 } })
                }
            }
        }
    }
    RowLayout {
        visible: tab.part === "currency"
        spacing: 6 * tab.u
        Choice {
            id: kind
            Layout.fillWidth: true
            model: [{ value: "Exalted Orb", text: tab.name("Exalted Orb") }].concat(tab.host.market.goods.map(g => ({ value: g.id, text: g.name })).sort((a, b) => a.text.localeCompare(b.text)))
            value: "Divine Orb"
            onEdited: value => kind.value = value
        }
        NumberInput { id: count; least: 0; implicitWidth: 84 * tab.u; implicitHeight: 27 * tab.u; placeholderText: Texts.t("count"); onEdited: number => count.value = number }
        ActionButton {
            text: Texts.t("set")
            enabled: count.value !== null
            onClicked: { tab.host.request({ kind: "hold", counts: { [kind.value]: Math.round(count.value) } }); count.value = null; count.show(); }
        }
    }
}
