import QtQuick
import QtQuick.Layouts

/// What the item is worth, how sure that is, and where it is going. Belongs to the price window `win`.
Rectangle {
    required property var win
    visible: win.item !== null || win.problem !== ""
    Layout.fillWidth: true
    implicitHeight: priced.implicitHeight + 16 * win.u
    color: Qt.alpha(Theme.raised, 0.8)
    border { width: 1; color: win.results?.reliability === "high" ? Qt.alpha(Theme.good, 0.6) : Theme.edge }
    ColumnLayout {
        id: priced
        // What the user changed since then makes the price an old one
        opacity: win.changed || win.isOutdated ? 0.4 : 1
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 * win.u }
        spacing: 5 * win.u
        Caption {
            Layout.fillWidth: true
            visible: text !== ""
            text: win.searching ? Texts.t(win.advising ? "advising" : "searching") : win.problem
            color: win.searching ? Theme.dim : Theme.warn
            wrapMode: Text.Wrap
            maximumLineCount: 5
            horizontalAlignment: Text.AlignHCenter
        }
        ColumnLayout {
            id: paid
            readonly property var traded: win.insight?.traded ?? null
            visible: win.isPaid
            RowLayout {
                PriceTag { text: Texts.t("low_day"); price: paid.traded?.low }
                PriceTag { text: Texts.t("traded"); price: paid.traded?.price; main: true }
                PriceTag { text: Texts.t("high_day"); price: paid.traded?.high }
            }
            Money {
                Layout.alignment: Qt.AlignHCenter
                visible: !!paid.traded?.stack
                sign: Texts.t("stack") + ":"
                price: paid.traded?.stack ?? null
            }
            Caption {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                size: 13.5
                color: paid.traded?.reliability === "low" ? Theme.warn : Theme.dim
                text: paid.traded ? [Texts.t("per_hour", Texts.amount(paid.traded.per_hour)), Texts.t("as_of", Texts.traded(paid.traded.time)), Texts.t("source")].join("  ·  ") : ""
            }
            ActionButton {
                Layout.alignment: Qt.AlignHCenter
                visible: win.results === null && !win.searching && win.problem === ""
                text: Texts.t("show_offers")
                onClicked: win.search()
            }
        }
        RowLayout {
            // For goods, what players paid stands above
            visible: win.results !== null && win.results.fair !== null && !paid.visible
            PriceTag { text: Texts.t("quick"); price: win.results?.quick }
            PriceTag { text: Texts.t("estimated"); price: win.results?.fair; main: true }
            PriceTag { text: Texts.t("high"); price: win.results?.high }
        }
        Money {
            Layout.alignment: Qt.AlignHCenter
            visible: !!win.results?.stack && !paid.visible
            sign: Texts.t("stack") + ":"
            price: win.results?.stack ?? null
        }
        Caption {
            Layout.fillWidth: true
            visible: win.results !== null
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            size: 13.5
            color: { const r = win.results?.limit ? "medium" : win.results?.reliability; return r === "high" ? Theme.good : r === "medium" ? Theme.dim : Theme.warn; }
            text: {
                const r = win.results;
                if (!r)
                    return "";
                if (r.listings.length === 0)
                    return r.limit ? Texts.t("none_in_budget", Texts.price(r.limit)) : Texts.t("none_found");
                if (r.limit)
                    return Texts.t("in_budget", Texts.price(r.limit));
                if (r.fair === null && r.unpriced > 0)
                    return Texts.t("no_rate", r.unpriced);
                const parts = [Texts.t("rely_" + r.reliability)];
                if (r.sellers > 0)
                    parts.push(Texts.t("based_on", r.sellers));
                if (r.left_out > 0)
                    parts.push(Texts.t("left_out", r.left_out));
                return parts.join("  ·  ");
            }
        }
        Caption {
            // The offers lie closer together than what buyers paid
            Layout.fillWidth: true
            visible: text !== "" && !paid.visible
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            size: 13.5
            text: win.results?.sold_for ? Texts.range(win.results) : win.results?.is_least ? Texts.t("is_least") : ""
        }
        Caption {
            Layout.fillWidth: true
            visible: win.results?.similar ?? false
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            size: 13.5
            text: Texts.t("similar")
        }
        Caption {
            Layout.fillWidth: true
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            size: 13.5
            text: win.results?.without.length ? Texts.t("without", win.results.without.join(", ")) : ""
        }
        RowLayout {
            visible: win.trend !== null
            Caption { text: Texts.change(win.trend?.change ?? 0) + "  " + Texts.t("since", Texts.age((win.trend?.hours ?? 0) * 3600)); color: Theme.trend(win.trend?.change ?? 0); size: 14 }
            Trace { Layout.fillWidth: true; points: win.trend?.points ?? [] }
        }
    }
}
