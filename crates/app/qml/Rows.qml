import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

/// A list that scrolls, with a hint while it is empty.
ListView {
    id: list
    property string hint
    readonly property real u: Window.window?.u ?? 1
    /// Where the user scrolled to. New content, which can come at any time, must not jump back to the top.
    property real place: 0
    onMovementEnded: place = contentY
    onContentYChanged: if (moving || bar.pressed) place = contentY
    onModelChanged: if (place > 0) Qt.callLater(() => contentY = Math.max(0, Math.min(place, contentHeight - height)))

    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {
        id: bar
        policy: list.contentHeight > list.height + 1 ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
        contentItem: Rectangle { implicitWidth: 3 * list.u; color: Theme.gold }
    }
    Caption {
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 * list.u }
        visible: list.count === 0
        text: list.hint
        color: Theme.dim
        wrapMode: Text.Wrap
        horizontalAlignment: Text.AlignHCenter
    }
}
