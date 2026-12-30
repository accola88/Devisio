import QtQuick
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// Draws prices on the items in the game. The cursor goes through it.
Window {
    id: win

    required property var config
    required property var scaleFor
    /// The part of a monitor with the picture of the game, for its width divided by its height.
    required property var gameArea
    /// The side of a cell in a normal tab, as a part of the height of the game.
    required property real cellShare
    /// The prices lie at the top right of the items, and not at the bottom.
    readonly property bool atCorner: config.stash.spot === "corner"
    /// The items of the user's tabs with their prices.
    property var stash: null
    /// Which tab is open and where, or why there is none.
    property var marks: null
    /// The items of a Ritual or the rewards of an Expedition with their places, or null.
    property var spots: null
    property var quotes: ({})
    /// Known prices of the items in the picture that the user asked for with the hotkey.
    property var known: []
    /// How dangerous the checked waystones are.
    property var dangers: []
    property string note
    /// The user is in another window of Devisio on the monitor of the game, which the marks would cover.
    property bool covered: false
    /// Where the price window is on the monitor. The price of an item must not lie on it.
    property rect cover: Qt.rect(0, 0, 0, 0)

    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property real u: scaleFor(monitor || Screen.name, Screen.height)
    readonly property bool hasGrid: !!marks?.grid
    readonly property real cell: hasGrid ? marks.grid.cell * area.height : 0
    readonly property var items: hasGrid && stash ? stash.items.filter(i => i.tab === marks.tab) : []
    readonly property bool wanted: !covered && (hasGrid || spots !== null || note !== "" || known.length > 0 || dangers.length > 0)
    property real aspect: 0

    /// The part of the game that the window covers: all of it, or on Windows only the items when nothing else is there.
    readonly property rect bounds: {
        const tags = known.concat(dangers).map(areaOf);
        if (!Desktop.fitsWindows || hasGrid || spots !== null || note !== "" || tags.length === 0)
            return Qt.rect(0, 0, Math.round(area.width), Math.round(area.height));
        const left = Math.floor(Math.min(...tags.map(t => t.x)) * area.width), top = Math.floor(Math.min(...tags.map(t => t.y)) * area.height);
        return Qt.rect(left, top, Math.ceil(Math.max(...tags.map(t => t.x + t.w)) * area.width) - left, Math.ceil(Math.max(...tags.map(t => t.y + t.h)) * area.height) - top);
    }
    onBoundsChanged: Qt.callLater(fit)
    function fit() { if (visible && Desktop.fitsWindows) Desktop.place(win, monitor, Qt.rect(area.x + bounds.x, area.y + bounds.y, bounds.width, bounds.height)); }

    width: bounds.width
    height: bounds.height
    color: "transparent"
    title: "Devisio"
    flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput

    LS.Window.scope: "devisio-marks"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft
    LS.Window.margins.left: Math.round(area.x)
    LS.Window.margins.top: Math.round(area.y)

    onWantedChanged: if (wanted) place(); else hide()

    function place() {
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, aspect);
        Desktop.show(win, monitor, "left", Math.round(area.x) + bounds.x, Math.round(area.y) + bounds.y);
    }

    function mark(event: var) {
        if (event.aspect > 0)
            aspect = event.aspect;
        marks = event;
        say(event.note ? Texts.t(event.note, config.stash.key) : "");
        if (wanted)
            place();
    }

    function markSpots(event: var) {
        if (event.aspect > 0)
            aspect = event.aspect;
        spots = event.mode ? event : null;
        say(event.note ? Texts.t(event.note, event.note === "ritual_ask" ? config.price_check_key : event.detail) : "");
        if (wanted)
            place();
    }

    /// Shows a line that goes away by itself.
    function say(text: string) {
        note = text;
        if (note)
            forget.restart();
    }

    /// Shows a line that has nothing to do with the stash.
    function tell(text: string) {
        say(text);
        if (wanted)
            place();
    }

    /// The user went on playing. A click on an item, at a place in the picture, leaves the others where they are, and one in
    /// the inventory leaves all. After anything else, such as a click on another tab, no price may lie on what comes next.
    function touched(at: var, stays: bool) {
        note = "";
        if (stays)
            return;
        const isAway = t => !at || holds(areaOf(t), at);
        known = known.filter(t => !isAway(t));
    }

    function holds(area: var, at: var): bool {
        const [x, y] = at;
        return x >= area.x && x < area.x + area.w && y >= area.y && y < area.y + area.h;
    }

    /// The item, or one cell around the place of the cursor where the picture did not show it.
    function areaOf(tag: var): var {
        const high = cellShare, wide = cellShare / tag.aspect;
        return tag.area ?? { x: tag.x - wide / 2, y: tag.y - high / 2, w: wide, h: high };
    }

    function standsOut(price: var): bool {
        return config.stash.stand_out !== null && (price?.divine ?? 0) >= config.stash.stand_out;
    }

    /// Shows the prices of the items in the last picture.
    function show(event: var) {
        const found = event.tags;
        if (found.length > 0) {
            aspect = found[0].aspect;
            // First the size: a text that starts in a window without one stays empty
            if (!covered)
                place();
        }
        known = found;
    }

    function showDangers(marks: var) {
        if (marks.length > 0) {
            aspect = marks[0].aspect;
            if (!covered)
                place();
        }
        dangers = marks;
    }

    function clear() {
        dangers = [];
        marks = null;
        spots = null;
        known = [];
        note = "";
    }

    Timer { id: forget; interval: 6000; onTriggered: win.note = "" }

    /// The price at the lower edge of an item, over its whole width, or in its upper right corner.
    component Strip: Rectangle {
        property string words
        property bool standsOut: false
        property color ink: Theme.bright
        property real most: 17 * win.u
        anchors.right: parent.right
        y: win.atCorner ? 0 : parent.height - height
        width: win.atCorner ? Math.min(parent.width, label.contentWidth + 6 * win.u) : parent.width
        height: Math.min(parent.height * 0.45, label.contentHeight + 1)
        color: standsOut ? Qt.alpha(Theme.bright, 0.94) : Theme.shade
        Caption {
            id: label
            anchors.fill: parent
            text: parent.words
            color: parent.standsOut ? Theme.ground : parent.ink
            font.bold: true
            // Four characters fit into one cell
            font.pixelSize: Math.max(7, Math.min(win.config.stash.size * parent.most, parent.parent.width / Math.max(1, text.length) * 1.75))
            elide: Text.ElideNone
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
    }

    /// The picture of the game, of which the window may show a part.
    Item {
        id: stage
        x: -win.bounds.x
        y: -win.bounds.y
        width: win.area.width
        height: win.area.height

        Item {
            visible: win.hasGrid
            x: win.hasGrid ? win.marks.grid.left * win.area.height : 0
            y: win.hasGrid ? win.marks.grid.top * win.area.height : 0
            width: win.hasGrid ? win.marks.side * win.cell : 0
            height: width

            Repeater {
                model: win.items
                Rectangle {
                    id: mark
                    required property var modelData
                    readonly property bool isPriced: modelData.state === "priced"
                    readonly property bool isTrash: isPriced && modelData.price.exalted < win.config.stash.least
                    readonly property bool isWorth: isPriced && !isTrash
                    visible: modelData.state !== "waiting"
                    x: modelData.x * win.cell
                    y: modelData.y * win.cell
                    width: modelData.w * win.cell
                    height: modelData.h * win.cell
                    color: isTrash ? "#90200c08" : "transparent"
                    Caption {
                        visible: mark.modelData.state === "none" || mark.modelData.state === "unreadable"
                        anchors { right: parent.right; bottom: parent.bottom; margins: 2 * win.u }
                        text: "?"
                        font.pixelSize: Math.max(7, Math.min(win.cell * 0.36, 17 * win.u))
                        color: Theme.text
                    }
                    Strip {
                        readonly property int hint: Texts.offer(mark.modelData)
                        visible: mark.isWorth
                        standsOut: win.standsOut(mark.modelData.price)
                        words: mark.isWorth ? (hint > 0 ? "▲" : hint < 0 ? "▼" : "") + Texts.brief(mark.modelData.price) : ""
                        ink: hint > 0 ? Theme.good : hint < 0 ? Theme.bad : mark.modelData.reliability === "low" ? Theme.text : Theme.bright
                        most: Math.min(win.cell * 0.36, 17 * win.u)
                    }
                }
            }
            Rectangle {
                anchors { top: parent.bottom; left: parent.left; right: parent.right; topMargin: 4 * win.u; leftMargin: 26 * win.u }
                height: summary.implicitHeight + 6 * win.u
                color: Theme.shade
                border { width: 1; color: Theme.edge }
                Rectangle {
                    height: parent.height - 2
                    x: 1; y: 1
                    width: win.items.length ? (parent.width - 2) * win.items.filter(i => i.state !== "waiting" && i.state !== "pricing").length / win.items.length : 0
                    color: Theme.chosen
                }
                Caption {
                    id: summary
                    anchors { left: parent.left; right: parent.right; margins: 8 * win.u; verticalCenter: parent.verticalCenter }
                    readonly property real sum: win.items.reduce((sum, i) => sum + (i.price?.exalted ?? 0), 0)
                    text: win.note || Texts.t("stash_line", [win.marks?.tab ?? "", win.items.filter(i => i.state !== "waiting" && i.state !== "pricing").length, win.items.length, Texts.price(Texts.inDivines(sum, win.stash?.divine))])
                    size: 14
                    color: win.note ? Theme.warn : Theme.text
                }
            }
        }

        Loader {
            anchors.fill: parent
            active: win.spots !== null
            sourceComponent: SpotMarks { found: win.spots; quotes: win.quotes; u: win.u; atCorner: win.atCorner }
        }

        Repeater {
            model: win.known.filter(t => t.price.exalted >= win.config.stash.from)
            Item {
                id: tag
                required property var modelData
                readonly property var area: win.areaOf(modelData)
                readonly property bool standsOut: win.standsOut(modelData.price) && !modelData.is_old && !modelData.is_rough
                readonly property rect cover: Qt.rect(win.cover.x - win.area.x, win.cover.y - win.area.y, win.cover.width, win.cover.height)
                visible: x + width <= cover.x || x >= cover.x + cover.width || y + height <= cover.y || y >= cover.y + cover.height
                x: Math.round(area.x * win.area.width)
                y: Math.round(area.y * win.area.height)
                width: Math.round((area.x + area.w) * win.area.width) - x
                height: Math.round((area.y + area.h) * win.area.height) - y
                Strip {
                    standsOut: tag.standsOut
                    words: tag.area.w * win.area.width > 80 * win.u ? Texts.price(tag.modelData.price) : Texts.brief(tag.modelData.price)
                    ink: tag.modelData.is_old ? Theme.dim : tag.modelData.is_rough ? Theme.text : Theme.bright
                }
            }
        }

        Repeater {
            model: win.dangers
            Rectangle {
                id: danger
                required property var modelData
                readonly property color shade: ({ fine: Theme.good, careful: Theme.warn, avoid: Theme.bad })[modelData.rating]
                x: Math.round(modelData.area.x * win.area.width)
                y: Math.round(modelData.area.y * win.area.height)
                width: Math.round(modelData.area.w * win.area.width)
                height: Math.round(modelData.area.h * win.area.height)
                color: "transparent"
                border { width: Math.max(2, Math.round(2.5 * win.u)); color: shade }
                // The colour alone would not tell everyone apart. The tier stands at the lower right
                Rectangle {
                    width: Math.round(Math.min(parent.width * 0.4, 20 * win.u))
                    height: width
                    color: danger.shade
                    Text {
                        anchors.centerIn: parent
                        text: ({ fine: "✓", careful: "!", avoid: "✕" })[danger.modelData.rating]
                        textFormat: Text.PlainText
                        color: Theme.ground
                        font { bold: true; pixelSize: Math.max(7, parent.height * 0.8) }
                    }
                }
            }
        }

        // Without a tab there is no line below it that could say why
        Rectangle {
            // In the larger part beside the price window
            readonly property real before: win.cover.width > 0 ? win.cover.x - win.area.x : 0
            readonly property real after: win.cover.width > 0 ? before + win.cover.width : 0
            readonly property bool isBefore: before > win.area.width - after
            readonly property real room: isBefore ? before : win.area.width - after
            visible: win.note !== "" && !win.hasGrid
            x: (isBefore ? 0 : after) + (room - width) / 2
            y: parent.height * 0.12
            width: Math.min(room * 0.9, hint.implicitWidth + 32 * win.u)
            height: hint.implicitHeight + 16 * win.u
            color: Theme.ground
            border { width: 1; color: Theme.gold }
            Caption { id: hint; anchors { fill: parent; margins: 8 * win.u } text: win.note; wrapMode: Text.Wrap; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
    }
}
