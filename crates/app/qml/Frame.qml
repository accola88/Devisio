import QtQuick
import QtQuick.Window

/// The background of a window, with the edge of the theme: a double gold one with a stud in each corner, bronze fittings on
/// worn stone, or just a thin line.
Rectangle {
    id: frame
    readonly property real u: Window.window?.u ?? 1

    border { color: Theme.isEpic ? "#0a0806" : Theme.isMuted ? Theme.edge : Theme.gold; width: Math.max(1, Math.round((Theme.isMuted ? 1 : 1.5) * u)) }
    gradient: Gradient {
        GradientStop { position: 0; color: Theme.top }
        GradientStop { position: 0.25; color: Qt.tint(Theme.ground, Qt.alpha(Theme.top, 0.35)) }
        GradientStop { position: 1; color: Theme.ground }
    }

    Loader {
        anchors { fill: parent; margins: frame.border.width }
        active: Theme.isEpic
        sourceComponent: Image { source: "qrc:/qt/qml/Devisio/images/stone.png"; fillMode: Image.Tile }
    }
    Rectangle {
        visible: !Theme.isMuted
        anchors { fill: parent; margins: (Theme.isEpic ? 2 : 4) * frame.u }
        color: "transparent"
        border { color: Theme.isEpic ? "#7a6540" : Theme.edge; width: 1 }
    }
    Repeater {
        model: Theme.isMuted ? 0 : 4
        Item {
            id: corner
            required property int index
            readonly property bool isRight: index % 2
            readonly property bool isLow: index > 1
            // Over the title bar of a window
            z: 1
            x: isRight ? frame.width : 0
            y: isLow ? frame.height : 0
            Rectangle {
                visible: !Theme.isEpic
                width: 7 * frame.u
                height: width
                rotation: 45
                color: Theme.ground
                border { color: Theme.bright; width: 1 }
                x: (corner.isRight ? -4 : 4) * frame.u - width / 2
                y: (corner.isLow ? -4 : 4) * frame.u - height / 2
            }
            Image {
                visible: Theme.isEpic
                source: Theme.isEpic ? "qrc:/qt/qml/Devisio/images/corner.png" : ""
                width: Math.round(30 * frame.u)
                height: width
                mipmap: true
                mirror: corner.isRight
                mirrorVertically: corner.isLow
                x: corner.isRight ? -width : 0
                y: corner.isLow ? -height : 0
            }
        }
    }
}
