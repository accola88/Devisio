import QtQuick
import QtQuick.Window

/// A word to choose, underlined while it is chosen.
Item {
    id: choose
    property string text
    property bool current
    property real size: 14
    signal chosen()
    readonly property real u: Window.window?.u ?? 1

    implicitWidth: word.implicitWidth
    implicitHeight: word.implicitHeight + 3 * u
    Accessible.role: Accessible.RadioButton
    Accessible.name: text
    Accessible.checked: current
    activeFocusOnTab: true
    Keys.onSpacePressed: chosen()
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: choose.chosen() }
    Caption { id: word; text: choose.text; size: choose.size; color: choose.current || hover.hovered || choose.activeFocus ? Theme.bright : Theme.dim }
    Rectangle { visible: choose.current; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Theme.gold }
}
