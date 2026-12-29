import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

Slider {
    id: slider
    readonly property real u: Window.window?.u ?? 1

    implicitWidth: 200 * u
    implicitHeight: 24 * u
    padding: 0
    snapMode: Slider.SnapAlways
    background: Rectangle {
        y: (slider.height - height) / 2
        width: slider.width
        height: 4 * slider.u
        color: Theme.sunken
        border { color: Theme.edge; width: 1 }
        Rectangle { width: slider.visualPosition * parent.width; height: parent.height; color: Theme.gold }
    }
    handle: Rectangle {
        x: slider.visualPosition * (slider.width - width)
        y: (slider.height - height) / 2
        width: 12 * slider.u
        height: width
        rotation: 45
        color: slider.pressed ? Theme.bright : Theme.raised
        border { color: Theme.bright; width: 1 }
    }
}
