import QtQuick
import QtQuick.Layouts

/// The loot of all maps so far: a row for each area, a column for each level, brighter where an hour gave more.
ColumnLayout {
    id: view
    required property var host
    readonly property real u: host.u
    readonly property var yields: host.journal.yields
    /// With more columns the numbers would not fit, and the highest levels matter most.
    readonly property var levels: [...new Set(yields.map(y => y.level))].sort((a, b) => b - a).slice(0, 8).reverse()
    readonly property var names: [...new Set(yields.filter(y => levels.includes(y.level)).map(y => y.name))]
    readonly property var cells: new Map(yields.map(y => [y.name + "\n" + y.level, y]))
    readonly property real best: Math.max(1, ...yields.filter(y => y.runs >= 3).map(y => y.per_hour))
    readonly property real column: Math.min(84 * u, (width - 160 * u) / Math.max(1, levels.length))
    spacing: 6 * u

    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.dim; size: 14; text: Texts.t("yield_explained") }
    Row {
        visible: view.names.length > 0
        Item { width: view.width - 8 * view.u - view.levels.length * view.column; height: 1 }
        Repeater {
            model: view.levels
            Caption { required property int modelData; width: view.column; horizontalAlignment: Text.AlignHCenter; text: Texts.t("level_n", modelData); size: 13; color: Theme.dim }
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("yield_empty")
        model: view.names
        delegate: Row {
            id: row
            required property string modelData
            width: ListView.view.width - 8 * view.u
            height: 34 * view.u
            Caption {
                width: row.width - view.levels.length * view.column
                height: parent.height
                verticalAlignment: Text.AlignVCenter
                text: row.modelData
                size: 14
            }
            Repeater {
                model: view.levels
                Item {
                    id: cell
                    required property int modelData
                    readonly property var found: view.cells.get(row.modelData + "\n" + modelData) ?? null
                    readonly property bool isSure: (found?.runs ?? 0) >= 3
                    readonly property real share: found ? Math.max(0, Math.min(1, found.per_hour / view.best)) : 0
                    width: view.column
                    height: row.height
                    Rectangle {
                        anchors { fill: parent; margins: 1 }
                        visible: cell.found !== null
                        color: Qt.rgba(0.11 + 0.55 * cell.share, 0.08 + 0.36 * cell.share, 0.05 + 0.1 * cell.share, cell.isSure ? 1 : 0.35)
                    }
                    Caption {
                        anchors { fill: parent; bottomMargin: 11 * view.u }
                        text: cell.found ? Texts.brief(Texts.inDivines(cell.found.per_hour, view.host.market.divine)) : ""
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        size: 14
                        color: cell.isSure ? "white" : Theme.dim
                    }
                    Caption {
                        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; bottomMargin: 2 * view.u }
                        text: cell.found ? cell.found.runs + "×" : ""
                        horizontalAlignment: Text.AlignHCenter
                        size: 11
                        color: cell.isSure ? Theme.text : Theme.dim
                    }
                }
            }
        }
    }
}
