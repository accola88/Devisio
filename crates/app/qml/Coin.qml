import QtQuick
import QtQuick.Window

/// A small coin in the colour of the currency, so that a list tells them apart at a glance.
Rectangle {
    id: coin
    /// As the texts write it, such as `div`, `c` or `ex`.
    property string kind
    readonly property color shade: ({ div: "#e6c878", divine: "#e6c878", c: "#c98a4b", chaos: "#c98a4b", ex: "#8db4d6", exalted: "#8db4d6" })[kind] ?? Theme.dim
    property real size: 12

    implicitWidth: size * (Window.window?.u ?? 1)
    implicitHeight: implicitWidth
    radius: width / 2
    color: Qt.darker(shade, 2.4)
    border { width: Math.max(1, width * 0.12); color: shade }
    Rectangle { anchors.centerIn: parent; width: parent.width * 0.36; height: width; rotation: 45; color: coin.shade }
}
