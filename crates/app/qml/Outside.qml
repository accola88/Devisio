import QtQuick
import QtQuick.Window

/// The fields of a line of the item card. They stand right of the price window, beside their line, and take no room in it.
/// Belongs at the end of a row.
Item {
    default property alias fields: row.data
    readonly property real u: Window.window?.u ?? 1
    implicitWidth: 0
    implicitHeight: Window.window?.showsLimits === false ? 0 : 24 * u
    // The fields let the game shine through a bit
    Repeater {
        model: row.visible ? row.visibleChildren : []
        Rectangle { required property var modelData; x: row.x + modelData.x; y: row.y + modelData.y; width: modelData.width; height: modelData.height; color: Theme.ground }
    }
    Row {
        id: row
        visible: Window.window?.showsLimits ?? true
        x: Window.window?.toOutside ?? 0
        anchors.verticalCenter: parent.verticalCenter
        spacing: 4 * parent.u
    }
}
