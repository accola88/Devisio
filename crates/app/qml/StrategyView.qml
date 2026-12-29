import QtQuick
import QtQuick.Layouts

/// What each way to play gave per map and hour, the best first.
ColumnLayout {
    id: view
    required property var host
    readonly property real u: host.u
    readonly property var all: host.journal.strategies
    readonly property real best: Math.max(1, ...all.filter(s => s.runs >= 10).map(s => s.per_hour ?? 0))
    function worth(value: var): string { return value === null ? "–" : Texts.price(Texts.inDivines(value, host.market.divine)); }
    spacing: 6 * u

    component Cell: Caption { Layout.preferredWidth: 82 * view.u; horizontalAlignment: Text.AlignRight; size: 14 }

    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.dim; size: 14; text: Texts.t("strategies_explained") }
    RowLayout {
        visible: view.all.length > 0
        Layout.rightMargin: 8 * view.u
        spacing: 8 * view.u
        Item { Layout.fillWidth: true }
        Cell { text: Texts.t("profit_hour"); color: Theme.dim; size: 13 }
        Cell { text: Texts.t("per_map"); color: Theme.dim; size: 13 }
        Cell { text: Texts.t("sales_spent"); color: Theme.dim; size: 13 }
        Cell { text: Texts.t("map_time"); color: Theme.dim; size: 13 }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("strategies_empty")
        model: view.all
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            readonly property bool isSure: modelData.runs >= 10
            width: ListView.view.width - 8 * view.u
            height: 44 * view.u
            color: index % 2 ? Theme.stripe : "transparent"
            Rectangle {
                anchors { left: parent.left; bottom: parent.bottom }
                height: 2 * view.u
                width: parent.width * Math.max(0, Math.min(1, (row.modelData.per_hour ?? 0) / view.best))
                color: Theme.gold
                opacity: row.isSure ? 1 : 0.35
            }
            RowLayout {
                anchors { fill: parent; leftMargin: 8 * view.u }
                spacing: 8 * view.u
                ColumnLayout {
                    spacing: 0
                    Caption { Layout.fillWidth: true; text: row.modelData.name; color: row.modelData.name === view.host.journal.strategy ? Theme.bright : Theme.text }
                    Caption { Layout.fillWidth: true; text: Texts.t("past_counts", [row.modelData.runs, row.modelData.deaths]); size: 13; color: Theme.dim }
                }
                Cell { text: (row.isSure || row.modelData.per_hour === null ? "" : "≈ ") + view.worth(row.modelData.per_hour); color: row.isSure ? Theme.bright : Theme.dim }
                Cell { text: view.worth(row.modelData.per_map); color: row.isSure ? Theme.text : Theme.dim }
                Cell { text: view.worth(row.modelData.spent); color: Theme.dim }
                Cell { text: row.modelData.runs ? Texts.clock(row.modelData.seconds / row.modelData.runs) : "–"; color: Theme.dim }
            }
        }
    }
}
