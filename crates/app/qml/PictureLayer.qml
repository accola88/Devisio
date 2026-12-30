import QtQuick
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// One picture of the user over the game, such as a cheat sheet. The cursor goes through it.
Window {
    id: win

    required property var settings
    required property var gameArea
    /// The address of the picture, or empty for none.
    property string source

    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property bool wanted: source !== "" && image.status === Image.Ready
    readonly property real room: monitorInfo?.width ?? Screen.width
    readonly property var monitorInfo: Qt.application.screens.find(s => Desktop.nameOf(s.name, s.virtualX, s.virtualY) === monitor) ?? null
    readonly property real most: area.height * settings.size / 100
    /// Never larger than the picture itself, which would only blur it.
    readonly property real scale: Math.min(1, most / image.implicitHeight, area.width * 0.6 / image.implicitWidth)
    readonly property bool isRight: settings.side === "right"
    readonly property int inset: Math.round(isRight ? room - area.x - area.width : settings.side === "center" ? area.x + (area.width - width) / 2 : area.x)
    readonly property int top: Math.round(area.y)

    width: Math.max(1, Math.round(image.implicitWidth * scale))
    height: Math.max(1, Math.round(image.implicitHeight * scale))
    opacity: settings.opacity
    color: "transparent"
    title: "Devisio"
    flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput

    LS.Window.scope: "devisio-picture"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | (isRight ? LS.Window.AnchorRight : LS.Window.AnchorLeft)
    LS.Window.margins.left: isRight ? 0 : inset
    LS.Window.margins.right: isRight ? inset : 0
    LS.Window.margins.top: top

    onWantedChanged: if (wanted) place(); else hide()
    onSettingsChanged: if (wanted) Qt.callLater(place)

    function place() {
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, 0);
        Desktop.show(win, monitor, isRight ? "right" : "left", inset, top);
    }

    Image {
        id: image
        width: win.width
        height: win.height
        source: win.source
        asynchronous: true
        cache: false
        mipmap: true
        // A huge picture would only cost memory
        sourceSize.height: 2160
        fillMode: Image.PreserveAspectFit
    }
}
