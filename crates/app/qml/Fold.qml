import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// A part of a window that opens with a click on its title.
ColumnLayout {
    id: fold
    property string text
    /// Shown beside the title, so that the part is useful while it is closed.
    property string summary
    property color summaryColor: Theme.dim
    property bool open: false
    /// Without the title and always open, where a tab already names it.
    property bool bare: false
    default property alias content: inner.data
    readonly property real u: Window.window?.u ?? 1

    Layout.fillWidth: true
    spacing: 4 * u
    Item {
        visible: !fold.bare
        Layout.fillWidth: true
        implicitHeight: head.implicitHeight + 4 * fold.u
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: fold.text
        Keys.onSpacePressed: fold.open = !fold.open
        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: fold.open = !fold.open }
        RowLayout {
            id: head
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
            spacing: 8 * fold.u
            Caption { text: fold.open ? "▾" : "▸"; color: Theme.gold }
            Caption {
                text: fold.text
                font.family: Theme.title
                size: 14
                color: hover.hovered || parent.parent.activeFocus ? Theme.bright : Theme.text
            }
            Caption {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignRight
                text: fold.summary
                color: fold.summaryColor
                size: 14
            }
        }
    }
    ColumnLayout {
        id: inner
        visible: fold.open || fold.bare
        Layout.fillWidth: true
        Layout.bottomMargin: 4 * fold.u
        spacing: 3 * fold.u
    }
}
