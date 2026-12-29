import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

Button {
    id: button
    readonly property real u: Window.window?.u ?? 1
    /// Without a frame, for the less important ones.
    property bool quiet: false
    /// Shown while the cursor rests on it.
    property string hint

    leftPadding: (quiet ? 6 : 16) * u
    rightPadding: leftPadding
    topPadding: (quiet ? 2 : 6) * u
    bottomPadding: topPadding
    opacity: enabled ? 1 : 0.45
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    Hint { visible: button.hovered && button.hint !== ""; text: button.hint }

    contentItem: Text {
        text: button.text
        textFormat: Text.PlainText
        color: button.hovered || button.visualFocus ? Theme.bright : button.quiet ? Theme.dim : Theme.text
        font { family: button.quiet ? Theme.body : Theme.title; pixelSize: (button.quiet ? 14 : 13) * button.u * Theme.textSize }
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
    background: Rectangle {
        visible: !button.quiet
        color: button.down ? Theme.sunken : button.hovered ? Theme.chosen : Theme.raised
        border { color: button.hovered || button.visualFocus ? Theme.bright : Theme.gold; width: 1 }
    }
}
