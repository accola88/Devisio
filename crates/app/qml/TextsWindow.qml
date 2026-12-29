import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// The user's texts over the game. A click types one into the chat or the search field.
Window {
    id: win

    required property var config
    required property var scaleFor
    required property var gameArea
    signal chosen(int index)
    signal edited()

    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property real u: scaleFor(monitor || Screen.name, Screen.height)

    width: Math.round(360 * u)
    height: Math.min(Math.ceil(content.implicitHeight + 32 * u), Math.round(area.height * 0.8))
    color: "transparent"
    opacity: config.opacity
    title: "Devisio"
    flags: Qt.FramelessWindowHint

    LS.Window.scope: "devisio-texts"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft
    LS.Window.margins.left: Math.round(area.x + (area.width - width) / 2)
    LS.Window.margins.top: Math.round(area.y + area.height * 0.1)

    function toggle() {
        if (visible)
            return hide();
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, 0);
        Desktop.show(win, monitor, "left", Math.round(area.x + (area.width - width) / 2), Math.round(area.y + area.height * 0.1));
    }

    Frame {
        anchors.fill: parent
        ColumnLayout {
            id: content
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 * win.u }
            spacing: 4 * win.u
            RowLayout {
                Caption { Layout.fillWidth: true; text: Texts.t("m_texts"); font.family: Theme.title; size: 18; color: Theme.bright }
                ActionButton { quiet: true; text: "✎"; Accessible.name: Texts.t("edit"); onClicked: { win.hide(); win.edited(); } }
                ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("close"); onClicked: win.hide() }
            }
            Caption { Layout.fillWidth: true; text: Texts.t(win.config.texts.length ? "texts_choose" : "texts_empty"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
            Repeater {
                model: win.config.texts.slice(0, 20)
                Rectangle {
                    id: row
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    implicitHeight: 30 * win.u
                    color: hover.hovered ? Theme.chosen : "transparent"
                    border { width: 1; color: hover.hovered ? Theme.gold : "transparent" }
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: { win.hide(); win.chosen(row.index); } }
                    RowLayout {
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 8 * win.u }
                        Caption { Layout.fillWidth: true; text: row.modelData.name || row.modelData.text }
                        Caption { text: row.modelData.key || Texts.t("kind_" + row.modelData.kind); size: 12.5; color: Theme.dim }
                    }
                }
            }
        }
    }
}
