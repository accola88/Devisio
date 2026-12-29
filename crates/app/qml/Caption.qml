import QtQuick
import QtQuick.Window

Text {
    /// The size of the interface on the monitor of this window.
    readonly property real u: Window.window?.u ?? 1
    property real size: 15

    color: Theme.text
    font.family: Theme.body
    font.features: ({ lnum: 1 })
    font.pixelSize: size * u * Theme.textSize
    elide: Text.ElideRight
    textFormat: Text.PlainText
}
