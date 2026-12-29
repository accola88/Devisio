import QtQuick
import QtQuick.Window

/// A line that fades out at both ends, as between the parts of an item in the game.
Rectangle {
    implicitHeight: Math.max(1, Math.round(Window.window?.u ?? 1))
    gradient: Gradient {
        orientation: Gradient.Horizontal
        GradientStop { position: 0; color: "transparent" }
        GradientStop { position: 0.5; color: Theme.gold }
        GradientStop { position: 1; color: "transparent" }
    }
}
