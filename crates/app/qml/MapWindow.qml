import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// How dangerous a waystone is, beside it in the game. A click on a line changes what the user thinks of it.
Window {
    id: win

    required property var config
    required property var scaleFor
    required property var gameArea
    signal changed(string name, var value)
    signal priced()

    /// `name`, `tier`, `props`, `unknown`, `danger` and `cursor`, or null.
    property var map: null
    /// The lines as they first stood: a click must not move another line under the mouse.
    property var order: []
    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property real u: scaleFor(monitor || Screen.name, Screen.height)
    readonly property int left: {
        // The stash on the left and the inventory on the right are each this wide in the game
        const panel = Math.max(0, Math.min(0.616 * area.height, area.width - width));
        return Math.round(!map || map.cursor.x > 0.5 ? area.x + area.width - panel - width : area.x + panel);
    }
    readonly property int top: Math.round(area.y + area.height * 0.06)

    width: Math.round(400 * u)
    height: Math.min(Math.ceil(content.implicitHeight + 32 * u), Math.round(area.height * 0.88))
    color: "transparent"
    opacity: config.opacity
    title: "Devisio"
    flags: Qt.FramelessWindowHint

    LS.Window.scope: "devisio-map"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft
    LS.Window.margins.left: left
    LS.Window.margins.top: top

    function present(event: var) {
        const threats = event.danger.threats;
        if (event.is_new)
            order = threats.map(t => t.refs);
        else
            threats.sort((a, b) => order.indexOf(a.refs) - order.indexOf(b.refs));
        map = event;
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, event.cursor.aspect);
        Desktop.show(win, monitor, "left", left, top);
    }

    readonly property string profile: Theme.profiles[config.map_profile] ?? Theme.profiles[0]

    /// The next opinion after a click: careful, avoid, good, fine, and then the usual one again.
    function turn(refs: string) {
        const order = ["careful", "avoid", "good", "fine"], ratings = Object.assign({}, config[profile]);
        const next = order[order.indexOf(ratings[refs]) + 1];
        delete ratings[refs];
        changed(profile, next ? Object.assign(ratings, { [refs]: next }) : ratings);
    }

    Frame {
        anchors.fill: parent
        ColumnLayout {
            id: content
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 * win.u }
            spacing: 4 * win.u
            RowLayout {
                spacing: 4 * win.u
                Caption { Layout.fillWidth: true; text: win.map?.name ?? ""; font.family: Theme.title; size: 17; color: Theme.bright }
                Caption { visible: (win.map?.tier ?? null) !== null; text: Texts.t("tier") + " " + (win.map?.tier ?? ""); size: 14; color: Theme.dim }
                ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("close"); onClicked: win.hide() }
            }
            RowLayout {
                Caption { Layout.fillWidth: true; text: Texts.t(win.map?.danger.rating ?? "fine"); size: 22; font.bold: true; color: win.map?.danger.rating === "fine" ? Theme.good : Theme.rating(win.map?.danger.rating ?? "fine") }
                Caption { text: (win.map?.danger.score ?? 0) + " / 100"; size: 15; color: Theme.dim }
                Profiles { Layout.leftMargin: 8 * win.u; u: win.u; value: win.config.map_profile; onEdited: value => win.changed("map_profile", value) }
            }
            Caption { Layout.fillWidth: true; visible: text !== ""; text: win.map?.props.join("  ·  ") ?? ""; size: 13.5; color: Theme.dim; wrapMode: Text.Wrap }
            Rule { Layout.fillWidth: true }
            Repeater {
                model: win.map?.danger.threats ?? []
                Rectangle {
                    id: row
                    required property var modelData
                    readonly property bool isOwn: modelData.refs in win.config[win.profile]
                    Layout.fillWidth: true
                    implicitHeight: line.implicitHeight + 7 * win.u
                    color: hover.hovered ? Theme.pointed : "transparent"
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: win.turn(row.modelData.refs) }
                    Rectangle { width: 3 * win.u; height: parent.height - 4 * win.u; y: 2 * win.u; color: Theme.rating(row.modelData.rating) }
                    Rectangle { visible: row.modelData.rating === "good"; anchors.fill: parent; color: Qt.alpha(Theme.good, 0.12) }
                    RowLayout {
                        id: line
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 11 * win.u; rightMargin: 4 * win.u }
                        spacing: 8 * win.u
                        Caption { Layout.fillWidth: true; text: row.modelData.text; size: 14.5; wrapMode: Text.Wrap; color: row.modelData.rating === "fine" ? Theme.text : Theme.rating(row.modelData.rating) }
                        Caption { visible: hover.hovered || row.isOwn; text: Texts.t(row.modelData.rating) + (row.isOwn ? " ✎" : ""); size: 12.5; color: Theme.dim }
                    }
                }
            }
            Repeater {
                model: win.map?.unknown ?? []
                Caption { required property string modelData; Layout.fillWidth: true; text: "? " + modelData; size: 14; color: Theme.warn; wrapMode: Text.Wrap }
            }
            RowLayout {
                Caption { Layout.fillWidth: true; text: Texts.t("map_turn"); size: 12.5; color: Theme.dim; wrapMode: Text.Wrap }
                ActionButton { quiet: true; text: Texts.t("get_price"); onClicked: { win.hide(); win.priced(); } }
            }
        }
    }
}
