import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// Where the time of a session went: one bar with a part for each kind of place, and the names below.
ColumnLayout {
    id: bar
    /// The seconds by kind, and the kind where the time runs now.
    required property var times
    property string running
    readonly property real u: Window.window?.u ?? 1
    readonly property var kinds: [
        { key: "world", shade: "#9c8a5c" },
        { key: "town", shade: "#a0604c" },
        { key: "trial", shade: "#6d9a74" },
        { key: "hideout", shade: "#64859f" }
    ]
    readonly property real total: Math.max(1, kinds.reduce((sum, k) => sum + times[k.key], 0))
    spacing: 5 * u

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 16 * bar.u
        color: Theme.sunken
        Row {
            anchors.fill: parent
            Repeater {
                model: bar.kinds
                Rectangle {
                    required property var modelData
                    width: parent.width * bar.times[modelData.key] / bar.total
                    height: parent.height
                    color: modelData.shade
                }
            }
        }
    }
    Flow {
        Layout.fillWidth: true
        spacing: 14 * bar.u
        Repeater {
            model: bar.kinds
            Row {
                id: entry
                required property var modelData
                spacing: 5 * bar.u
                Rectangle { width: 8 * bar.u; height: width; rotation: 45; color: entry.modelData.shade; anchors.verticalCenter: parent.verticalCenter }
                Caption { text: Texts.t("time_" + entry.modelData.key); size: 13; color: bar.running === entry.modelData.key ? Theme.text : Theme.dim }
                Caption { text: Texts.clock(bar.times[entry.modelData.key]); size: 13; font.bold: true; color: bar.running === entry.modelData.key ? Theme.bright : Theme.text }
            }
        }
    }
}
