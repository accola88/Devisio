import QtQuick
import QtQuick.Layouts

/// What goods cost on the currency exchange, and what is rising or falling.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var market: host.market
    property string order: "per_hour"
    property string selected
    /// How many days the line of the open row shows.
    property int days: 7
    readonly property var goods: {
        const wanted = search.text.trim().toLowerCase();
        const found = market.goods.filter(g => wanted === "" || g.name.toLowerCase().includes(wanted) || g.id.toLowerCase().includes(wanted));
        const keys = { price: g => -g.price.exalted, per_hour: g => -g.per_hour * g.price.exalted, rise: g => -(g.change ?? -1e9), fall: g => g.change ?? 1e9, name: null };
        const key = keys[order];
        return found.sort((a, b) => key ? key(a) - key(b) : a.name.localeCompare(b.name));
    }
    spacing: 6 * u

    RowLayout {
        spacing: 8 * tab.u
        TextLine { id: search; Layout.fillWidth: true; placeholderText: Texts.t("search_goods") }
        Choice {
            implicitWidth: 170 * tab.u
            model: ["per_hour", "price", "rise", "fall", "name"].map(v => ({ value: v, text: Texts.t("by_" + v) }))
            value: tab.order
            onEdited: value => tab.order = value
        }
    }
    Caption {
        Layout.fillWidth: true
        size: 13
        color: Theme.dim
        wrapMode: Text.Wrap
        text: {
            const m = tab.market;
            if (!m.time)
                return Texts.t(m.loading ? "market_loading" : "market_empty");
            return [m.league, "1 div = " + Texts.number(m.divine ?? 0) + " ex", Texts.t("as_of", Texts.traded(m.time)), Texts.t("source")].join("  ·  ");
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: tab.market.time ? Texts.t("nothing_found") : ""
        model: tab.goods
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            readonly property bool open: tab.selected === modelData.id
            width: ListView.view.width - 8 * tab.u
            height: column.implicitHeight + 8 * tab.u
            color: hover.hovered || open ? Theme.pointed : index % 2 ? Theme.stripe : "transparent"
            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
            TapHandler {
                onTapped: {
                    tab.selected = row.open ? "" : row.modelData.id;
                    if (tab.selected)
                        tab.host.request({ kind: "price_history", name: tab.selected });
                }
            }
            ColumnLayout {
                id: column
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 8 * tab.u }
                RowLayout {
                    spacing: 10 * tab.u
                    Caption { Layout.fillWidth: true; text: row.modelData.name }
                    Caption {
                        visible: row.modelData.change !== null
                        text: Texts.change(row.modelData.change)
                        color: Theme.trend(row.modelData.change)
                        size: 14
                    }
                    Caption { Layout.preferredWidth: 90 * tab.u; horizontalAlignment: Text.AlignRight; text: (row.modelData.is_rough ? "≈ " : "") + Texts.price(row.modelData.price); color: row.modelData.is_rough ? Theme.dim : Theme.bright }
                    Caption { Layout.preferredWidth: 96 * tab.u; horizontalAlignment: Text.AlignRight; text: Texts.t("per_hour", Texts.amount(row.modelData.per_hour)); color: Theme.dim; size: 13 }
                }
                ColumnLayout {
                    id: past
                    visible: row.open
                    spacing: 4 * tab.u
                    readonly property var all: row.open && tab.host.history?.name === row.modelData.id ? tab.host.history.points : []
                    readonly property var points: all.filter(p => p[0] >= tab.market.time - tab.days * 86400)
                    readonly property var prices: points.map(p => p[1])
                    function worth(value: real): string { return Texts.price(row.modelData.id === "Divine Orb" ? { exalted: value, divine: null } : Texts.inDivines(value, tab.market.divine)); }
                    RowLayout {
                        spacing: 6 * tab.u
                        Repeater {
                            model: [1, 7, 30]
                            ActionButton {
                                required property int modelData
                                quiet: true
                                text: (tab.days === modelData ? "● " : "○ ") + Texts.t("days_" + modelData)
                                onClicked: tab.days = modelData
                            }
                        }
                        Item { Layout.fillWidth: true }
                        Caption {
                            visible: past.points.length > 1
                            text: visible ? [Texts.t("lowest", past.worth(Math.min(...past.prices))), Texts.t("highest", past.worth(Math.max(...past.prices))), Texts.change((past.prices[past.prices.length - 1] / past.prices[0] - 1) * 100)].join("  ·  ") : ""
                            size: 13
                            color: Theme.dim
                        }
                    }
                    Trace { Layout.fillWidth: true; implicitHeight: 90 * tab.u; points: past.points }
                    RowLayout {
                        id: alarm
                        readonly property var own: tab.host.config.alarms.filter(a => a.name === row.modelData.id && (!a.league || a.league === tab.market.league))
                        readonly property bool inDivines: row.modelData.price.divine !== null
                        readonly property real now: inDivines ? row.modelData.price.divine : row.modelData.price.exalted
                        spacing: 6 * tab.u
                        Caption { text: Texts.t("alarm_at"); size: 14; color: Theme.dim }
                        NumberInput { id: wanted; unit: alarm.inDivines ? "div" : "ex"; least: 0; implicitWidth: 96 * tab.u; Accessible.name: Texts.t("alarm_at"); onEdited: number => wanted.value = number }
                        ActionButton {
                            text: Texts.t("set")
                            enabled: wanted.value > 0 && wanted.value !== alarm.now
                            onClicked: {
                                const price = wanted.value * (alarm.inDivines ? tab.market.divine : 1);
                                tab.host.changed("alarms", tab.host.config.alarms.concat([{ name: row.modelData.id, above: wanted.value > alarm.now, exalted: price, league: tab.market.league }]));
                                wanted.value = null;
                                wanted.show();
                            }
                        }
                        Repeater {
                            model: alarm.own
                            ActionButton {
                                required property var modelData
                                quiet: true
                                text: (modelData.above ? "≥ " : "≤ ") + past.worth(modelData.exalted) + "  ✕"
                                Accessible.name: Texts.t("remove") + " " + text
                                onClicked: tab.host.changed("alarms", tab.host.config.alarms.filter(a => a !== modelData))
                            }
                        }
                        Item { Layout.fillWidth: true }
                    }
                    Caption {
                        // After the first start the older hours are still on their way
                        readonly property real since: past.all.length ? (tab.market.time - past.all[0][0]) / 86400 : 0
                        Layout.fillWidth: true
                        visible: past.all.length > 0 && since < tab.days * 0.9
                        text: Texts.t(tab.market.loading ? "history_loading" : "history_short", Texts.age(since * 86400))
                        size: 13
                        color: Theme.dim
                    }
                }
            }
        }
    }
}
