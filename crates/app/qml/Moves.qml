import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// What a boss does, and beside it what to do then.
ColumnLayout {
    id: moves
    /// Pairs of texts.
    required property var pairs
    property real size: 14.5
    readonly property real u: Window.window?.u ?? 1
    spacing: 5 * u

    Repeater {
        model: moves.pairs
        RowLayout {
            required property var modelData
            Layout.fillWidth: true
            spacing: 10 * moves.u
            Caption {
                Layout.alignment: Qt.AlignTop
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                text: parent.modelData[0]
                size: moves.size
                color: Theme.dim
                wrapMode: Text.Wrap
            }
            Caption {
                Layout.alignment: Qt.AlignTop
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                text: parent.modelData[1]
                size: moves.size
                color: Theme.bright
                wrapMode: Text.Wrap
            }
        }
    }
}
