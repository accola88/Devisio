import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

CheckBox {
    id: tick
    readonly property real u: Window.window?.u ?? 1

    padding: 0
    implicitWidth: indicator.width + (text ? spacing + contentItem.implicitWidth - contentItem.leftPadding : 0)
    implicitHeight: Math.max(indicator.height, contentItem.implicitHeight)
    spacing: 8 * u
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    indicator: Rectangle {
        y: (tick.height - height) / 2
        width: 15 * tick.u
        height: width
        color: Theme.sunken
        border { color: tick.hovered || tick.visualFocus ? Theme.bright : Theme.gold; width: 1 }
        Rectangle {
            anchors { fill: parent; margins: 3.5 * tick.u }
            color: Theme.bright
            visible: tick.checked
        }
    }
    contentItem: Caption {
        leftPadding: tick.text ? tick.indicator.width + tick.spacing : 0
        text: tick.text
        verticalAlignment: Text.AlignVCenter
    }
}
