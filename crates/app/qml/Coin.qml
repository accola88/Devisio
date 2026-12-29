import QtQuick
import QtQuick.Window

/// The picture of a currency as the game shows it, and a small coin in its colour as long as that is not loaded.
Item {
    id: coin
    /// As the texts or the trade site write it, such as `div`, `c` or `exalted`.
    property string kind
    readonly property string picture: Texts.icon(kind)
    readonly property bool isDrawn: image.status !== Image.Ready
    property real size: 16

    implicitWidth: size * (Window.window?.u ?? 1)
    implicitHeight: implicitWidth
    Image {
        id: image
        anchors.fill: parent
        source: coin.picture
        sourceSize { width: 78; height: 78 }
        fillMode: Image.PreserveAspectFit
        mipmap: true
        asynchronous: true
    }
    Rectangle {
        readonly property color shade: ({ divine: "#e6c878", chaos: "#c98a4b", exalted: "#8db4d6" })[Texts.kind(coin.kind)] ?? Theme.dim
        anchors.centerIn: parent
        visible: coin.isDrawn
        width: parent.width * 0.7
        height: width
        radius: width / 2
        color: Qt.darker(shade, 2.4)
        border { width: Math.max(1, width * 0.12); color: shade }
        Rectangle { anchors.centerIn: parent; width: parent.width * 0.36; height: width; rotation: 45; color: parent.shade }
    }
}
