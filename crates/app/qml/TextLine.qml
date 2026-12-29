import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

TextField {
    id: field
    readonly property real u: Window.window?.u ?? 1

    implicitHeight: 27 * u
    leftPadding: 8 * u
    rightPadding: 8 * u
    topPadding: 0
    bottomPadding: 0
    verticalAlignment: Text.AlignVCenter
    color: Theme.bright
    placeholderTextColor: Theme.dim
    selectionColor: Theme.gold
    selectByMouse: true
    font { family: Theme.body; pixelSize: 15 * u * Theme.textSize }
    background: Rectangle {
        color: Theme.sunken
        border { color: field.activeFocus ? Theme.bright : Theme.edge; width: 1 }
    }
}
