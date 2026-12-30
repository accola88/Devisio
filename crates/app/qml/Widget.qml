import QtQuick
import QtQuick.Window
import Devisio.Native

/// The frame of a widget: it moves by its title, changes its size at the corners, and snaps to the edges of the game.
Rectangle {
    id: widget
    readonly property real u: Window.window?.u ?? 1
    /// `shown`, `hidden`, `key`, `x`, `y`, `width`, `height`, `opacity` and `locked`.
    required property var settings
    /// The game on the monitor.
    required property rect area
    property string title
    /// The user can move it now.
    property bool movable: true
    property bool canLock: true
    /// The user writes in it.
    property bool typing: false
    property size least: Qt.size(120, 50)
    readonly property bool isPointed: over.hovered
    default property alias content: body.data
    signal edited(var changes)

    /// Where it is while the user drags it, since only the end of that is stored.
    property bool isHeld: false
    property rect held
    readonly property rect stored: {
        const width = Math.min(area.width, Math.max(least.width, settings.width) * u), height = Math.min(area.height, Math.max(least.height, settings.height) * u);
        const share = value => Math.max(0, Math.min(1, value));
        return Qt.rect(Math.round(area.x + share(settings.x) * (area.width - width)), Math.round(area.y + share(settings.y) * (area.height - height)), Math.round(width), Math.round(height));
    }
    readonly property rect place: isHeld ? held : stored

    x: place.x
    y: place.y
    width: place.width
    height: place.height
    opacity: isHeld || typing ? 1 : settings.opacity
    color: Theme.shade
    border { width: 1; color: typing ? Theme.bright : isHeld || movable && over.hovered ? Theme.gold : Theme.edge }
    HoverHandler { id: over }

    /// The distance to an edge below which the widget goes to it.
    readonly property real near: 12 * u
    function snap(value: real, low: real, high: real): real {
        return value < low + near ? low : value > high - near ? high : value;
    }

    /// Moves what was at `from`.
    function drag(from: rect, x: real, y: real) {
        held = Qt.rect(Math.round(snap(from.x + x, area.x, area.x + area.width - from.width)), Math.round(snap(from.y + y, area.y, area.y + area.height - from.height)), from.width, from.height);
    }

    /// Pulls a corner of what was at `from`. The one across from it stays.
    function pull(from: rect, x: real, y: real, isRight: bool, isLow: bool) {
        const side = (start, size, by, isFar, low, high, least) => {
            const end = start + size;
            return isFar ? [start, Math.max(least, snap(end + by, low, high) - start)] : (p => [p, end - p])(Math.min(end - least, snap(start + by, low, high)));
        };
        const wide = side(from.x, from.width, x, isRight, area.x, area.x + area.width, least.width * u);
        const high = side(from.y, from.height, y, isLow, area.y, area.y + area.height, least.height * u);
        held = Qt.rect(Math.round(wide[0]), Math.round(high[0]), Math.round(wide[1]), Math.round(high[1]));
    }

    function drop() {
        const share = (at, size, start, room) => room > size ? Math.max(0, Math.min(1, (at - start) / (room - size))) : 0;
        edited({ x: share(held.x, held.width, area.x, area.width), y: share(held.y, held.height, area.y, area.height), width: held.width / u, height: held.height / u });
        isHeld = false;
    }

    component Grip: DragHandler {
        property rect from
        /// Where the mouse took it, for windows that change their place meanwhile.
        property point taken
        signal moved(rect from, real x, real y)
        target: null
        dragThreshold: 2
        onActiveChanged: {
            if (active) {
                taken = Desktop.cursor();
                widget.held = from = widget.stored;
                widget.isHeld = true;
            } else if (widget.isHeld) {
                widget.drop();
            }
        }
        onActiveTranslationChanged: {
            if (!active)
                return;
            const at = Desktop.cursor(), way = Desktop.fitsWindows ? Qt.point(at.x - taken.x, at.y - taken.y) : activeTranslation;
            moved(from, way.x, way.y);
        }
    }

    Item {
        id: header
        visible: widget.movable
        height: visible ? 24 * widget.u : 0
        anchors { left: parent.left; right: parent.right; top: parent.top }
        HoverHandler { cursorShape: Qt.SizeAllCursor }
        Grip { onMoved: (from, x, y) => widget.drag(from, x, y) }
        Caption {
            anchors { left: parent.left; right: buttons.left; verticalCenter: parent.verticalCenter; leftMargin: 9 * widget.u }
            text: widget.title
            size: 13
            font.family: Theme.title
            color: Theme.dim
        }
        Row {
            id: buttons
            anchors { right: parent.right; rightMargin: 3 * widget.u; verticalCenter: parent.verticalCenter }
            opacity: over.hovered ? 1 : 0
            ActionButton {
                visible: widget.canLock
                quiet: true
                text: Texts.t(widget.settings.locked ? "unlock" : "lock")
                hint: Texts.t("lock_hint")
                onClicked: widget.edited({ locked: !widget.settings.locked })
            }
            ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("close"); onClicked: widget.edited(widget.settings.key ? { hidden: true } : { shown: false }) }
        }
    }
    Item {
        id: body
        anchors { fill: parent; margins: 8 * widget.u; topMargin: header.visible ? header.height + 2 * widget.u : 8 * widget.u }
        clip: true
    }
    Repeater {
        model: widget.movable ? 4 : 0
        Item {
            id: corner
            required property int index
            readonly property bool isRight: index % 2
            readonly property bool isLow: index > 1
            width: 11 * widget.u
            height: width
            x: isRight ? widget.width - width : 0
            y: isLow ? widget.height - height : 0
            HoverHandler { cursorShape: corner.isRight === corner.isLow ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor }
            Grip { onMoved: (from, x, y) => widget.pull(from, x, y, corner.isRight, corner.isLow) }
            // Two short lines along the edges
            Repeater {
                model: over.hovered || widget.isHeld ? 2 : 0
                Rectangle {
                    required property int index
                    color: Theme.bright
                    width: index ? corner.width : 2 * widget.u
                    height: index ? 2 * widget.u : corner.height
                    x: corner.isRight ? corner.width - width : 0
                    y: corner.isLow ? corner.height - height : 0
                }
            }
        }
    }
}
