import QtQuick
import Devisio.Native

/// Tells how far the user pulled something with the mouse.
DragHandler {
    id: mover
    /// Where the mouse took it on the desktop.
    property point taken
    signal took
    signal pulled(real x, real y)
    signal dropped

    target: null

    function follow() {
        const at = Desktop.cursor();
        pulled(at.x - taken.x, at.y - taken.y);
    }

    onActiveChanged: {
        if (active) {
            const window = parent.Window.window, at = centroid.scenePressPosition;
            taken = Qt.point(window.x + at.x, window.y + at.y);
            took();
            return;
        }
        if (Desktop.fitsWindows)
            follow();
        dropped();
    }
    onActiveTranslationChanged: if (active && !Desktop.fitsWindows) pulled(activeTranslation.x, activeTranslation.y)

    /// A window that moves along keeps the mouse at the same place in it, so Qt tells nothing about most ways of the mouse.
    readonly property Timer watch: Timer {
        interval: 10
        repeat: true
        running: mover.active && Desktop.fitsWindows
        onTriggered: mover.follow()
    }
}
