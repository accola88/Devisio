import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// The experience in this area, the stopwatch and the next steps of the guide at the upper edge of the game. The cursor
/// goes through it.
Window {
    id: win

    required property var settings
    required property var scaleFor
    required property var gameArea
    required property var stopwatch
    /// Where the player is, or null.
    required property var place
    /// The steps of the guide to do now.
    property var steps: []
    /// What the boss of this arena does and what to do then, as pairs.
    property var moves: []
    required property bool on
    /// The experience and the stopwatch belong to a module of their own.
    property bool withValues: true

    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property real u: scaleFor(monitor || Screen.name, Screen.height)
    readonly property bool hasTime: withValues && settings.stopwatch && (stopwatch.running || stopwatch.seconds > 0)
    readonly property bool hasPlace: withValues && settings.experience && place !== null
    readonly property bool wanted: on && (hasTime || hasPlace || steps.length > 0 || moves.length > 0)
    readonly property int inset: Math.round(settings.side === "left" ? area.x + area.width * 0.2 : settings.side === "right" ? area.x + area.width * 0.8 - width : area.x + (area.width - width) / 2)

    width: Math.ceil(content.implicitWidth + 20 * u)
    height: Math.ceil(content.implicitHeight + 4 * u)
    color: "transparent"
    title: "Devisio"
    flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput

    LS.Window.scope: "devisio-hud"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft
    LS.Window.margins.left: inset
    LS.Window.margins.top: Math.round(area.y)

    onWantedChanged: if (wanted) show_(); else hide()
    Component.onCompleted: if (wanted) show_()
    // Elsewhere than with the layer shell the window does not follow its width by itself
    onInsetChanged: if (visible) x = Screen.virtualX + inset

    function show_() {
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, 0);
        Desktop.show(win, monitor, "left", inset, Math.round(area.y));
    }

    Connections {
        target: Desktop
        function onGameChanged() { if (win.wanted) win.show_(); }
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.shade
        border { width: 1; color: Theme.edge }
        ColumnLayout {
            id: content
            anchors.centerIn: parent
            spacing: 1 * win.u
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                visible: win.hasPlace || win.hasTime
                spacing: 14 * win.u
                Caption {
                    visible: win.hasPlace
                    text: Texts.t("hud_experience", win.hasPlace ? [Texts.estimate(win.place.experience, win.place.level), win.place.highest] : [])
                    size: 14
                    color: !win.hasPlace || win.place.experience >= 99.5 ? Theme.good : win.place.experience >= 80 ? Theme.warn : Theme.bad
                }
                Caption {
                    visible: win.hasTime
                    text: (win.stopwatch.running ? "" : "❚❚ ") + Texts.clock(win.stopwatch.seconds)
                    size: 14
                    color: win.stopwatch.running ? Theme.bright : Theme.dim
                }
            }
            Moves {
                visible: win.moves.length > 0
                Layout.preferredWidth: 430 * win.u
                pairs: win.moves
                size: 14
                spacing: 5 * win.u
            }
            Repeater {
                model: win.moves.length > 0 ? [] : win.steps.slice(0, 3)
                Caption {
                    required property var modelData
                    // So wide that a step takes two lines at most
                    Layout.maximumWidth: 460 * win.u
                    text: (modelData.reward ? "◆ " + modelData.reward + ": " : "▸ ") + modelData.text
                    size: 14
                    wrapMode: Text.Wrap
                    color: modelData.optional ? Theme.dim : Theme.text
                }
            }
        }
    }
}
