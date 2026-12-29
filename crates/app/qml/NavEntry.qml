import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// One part of a window in the list on its left.
Rectangle {
    id: entry
    required property string text
    required property bool current
    property string face: Theme.title
    signal chosen()
    readonly property real u: Window.window?.u ?? 1

    Layout.fillWidth: true
    implicitHeight: 32 * u
    color: current ? Theme.chosen : hover.hovered || activeFocus ? Theme.pointed : "transparent"
    activeFocusOnTab: true
    Accessible.role: Accessible.PageTab
    Accessible.name: text
    Keys.onSpacePressed: chosen()
    Keys.onReturnPressed: chosen()
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: entry.chosen() }
    Rectangle { visible: entry.current; width: 2 * entry.u; height: parent.height; color: Theme.bright }
    Caption {
        anchors { left: parent.left; right: parent.right; leftMargin: 12 * entry.u; verticalCenter: parent.verticalCenter }
        text: entry.text
        font.family: entry.face
        size: 14
        fontSizeMode: Text.HorizontalFit
        minimumPixelSize: 9
        color: entry.current ? Theme.bright : Theme.text
    }
}
