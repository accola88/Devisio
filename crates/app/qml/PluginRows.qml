import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// Lines from a plugin.
ColumnLayout {
    id: list
    property var rows: []
    readonly property real u: Window.window?.u ?? 1
    Layout.fillWidth: true
    spacing: 2 * u
    Repeater {
        model: list.rows
        RowLayout {
            id: row
            required property var modelData
            readonly property color shade: ({ good: Theme.good, warn: Theme.warn, bad: Theme.bad, bright: Theme.bright, dim: Theme.dim })[modelData.color] ?? Theme.text
            spacing: 10 * list.u
            Caption { Layout.fillWidth: true; text: row.modelData.left; size: 14; wrapMode: Text.Wrap; color: row.modelData.right ? Theme.text : row.shade }
            Caption { visible: text !== ""; text: row.modelData.right; size: 14; color: row.shade }
        }
    }
}
