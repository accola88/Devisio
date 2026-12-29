import QtQuick
import QtQuick.Layouts
import QtQuick.Window

RowLayout {
    property alias text: label.text
    readonly property real u: Window.window?.u ?? 1

    Layout.fillWidth: true
    spacing: 12 * u
    Caption { id: label; Layout.fillWidth: true }
}
