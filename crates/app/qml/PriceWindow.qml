import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// The price check, over the game or on another monitor. The window covers the whole monitor and shows and takes the mouse
/// only where the frame is, so that a move never has to wait for the desktop. On Windows it is as large as the frame.
Window {
    id: win

    /// For the parts, which have a property with the same name.
    readonly property var self: win
    required property var config
    required property var scaleFor
    signal request(var request)
    signal openSettings()
    signal openCompanion()
    signal changedSetting(string name, var value)
    readonly property bool canType: Desktop.canType

    property string monitor
    /// Where on the monitor: `left`, `center` or `right`.
    property string side: "right"
    /// Where the frame is on the monitor.
    property real left: 0
    property real top: 0
    required property var gameArea
    readonly property bool overGame: config.placement === "game"
    readonly property var monitorInfo: Qt.application.screens.find(s => s.name === monitor) ?? null
    readonly property real room: monitorInfo?.height ?? Screen.height
    readonly property real u: scaleFor(monitor || Screen.name, room)

    property var item: null
    /// Where the item lay in the game, or null.
    property var cursor: null
    property var filters: []
    /// The sockets of a gem are for other gems.
    readonly property bool hasRuneSockets: (item?.sockets ?? 0) > 0 && !item.gem_level
    property var options: ({})
    property var results: null
    /// What is known without the trade site: traded price, trend, danger, crafting and the comparison.
    property var insight: null
    /// The price of one item in Exalted Orbs, or null.
    readonly property var worth: (isPaid ? insight.traded.price : results?.fair)?.exalted ?? null
    /// What players paid counts more than what sellers ask, unless only few traded it.
    readonly property bool isPaid: Boolean(insight?.traded) && (insight.traded.reliability !== "low" || !results?.fair)
    /// The user tries a change, so the price is not that of the item in the game.
    readonly property bool isReworked: reworking.isChanged
    readonly property var trend: (insight?.traded ? insight.trend : results?.trend ?? insight?.trend) ?? null
    /// What plugins tell about the item, as `{ id, name, rows }`.
    property var additions: []
    /// The search began with a highest price, so its field stays.
    property bool hasLimit: false
    /// The known prices of other things, by their id.
    property var quotes: ({})
    /// The buttons that did something for this item, so that none does it twice.
    property var done: []
    property string problem
    property bool searching: false
    /// The search waits for the AI.
    property bool advising: false
    /// What the AI said about the item, or null.
    property var advice: null
    /// The user changed something since the last search.
    property bool changed: false
    /// The search now is for something else than the price that still stands there.
    property bool isOutdated: false
    /// The filters and options as Devisio chose them, to go back to, and whether the user left them.
    property string suggestion
    property bool isEdited: false
    property bool showAll: false
    /// What stands below the price: `offers`, `craft`, `rework`, `compare` or `related`.
    property string tab: "offers"
    readonly property var tabs: {
        const craft = insight?.craft ?? null, all = [{ id: "offers", text: Texts.t("tab_offers"), note: results ? String(results.total >= 10000 ? "10 000+" : results.total) : "" }];
        if (craft)
            all.push({ id: "craft", text: Texts.t("craft"), note: craft.open_prefixes + craft.open_suffixes > 0 ? "+" + (craft.open_prefixes + craft.open_suffixes) : "" });
        if (insight?.rework)
            all.push({ id: "rework", text: Texts.t("tab_rework"), note: reworking.isChanged ? "●" : "" });
        if (insight?.compare.length)
            all.push({ id: "compare", text: Texts.t("tab_compare"), note: "" });
        if (insight?.related)
            all.push({ id: "related", text: Texts.t("tab_related"), note: "" });
        return all;
    }
    /// By number, since a row would get a copy of the filter and change only that.
    readonly property var shownFilters: filters.map((filter, i) => i).filter(i => showAll || (!filters[i].hidden && (filters[i].enabled || filters[i].tag !== "rune" || !insight?.fitted)))
    /// What single modifiers add to the price, by the number of the filter.
    property var values: ({})
    /// The number of the filter whose value is searched now, or -1.
    property int asking: -1
    onChangedChanged: if (changed) { values = {}; asking = -1; }
    onSearchingChanged: { values = {}; asking = -1; }
    /// The user is in a number field. Only then the window has the keyboard, which otherwise stays with the game.
    property bool typing: false
    onTypingChanged: {
        if (typing) {
            Desktop.takeKeyboard(win);
        } else {
            frame.forceActiveFocus();
            Desktop.returnKeyboard(win);
        }
    }
    onVisibleChanged: if (!visible) typing = false

    readonly property real wide: monitorInfo?.width ?? Screen.width
    /// The part of the monitor that the window covers. The open list lies below its field, and there must be room for it.
    readonly property rect bounds: Desktop.fitsWindows ? Qt.rect(left, top, frame.width + outside, Math.min(room - top, frame.height + (isUnfolded ? 250 * u : 0))) : Qt.rect(0, 0, wide, room)
    onBoundsChanged: Qt.callLater(fit)
    function fit() { if (visible && Desktop.fitsWindows) Desktop.place(win, monitor, bounds); }

    width: bounds.width
    height: bounds.height
    color: "transparent"
    opacity: config.opacity
    title: "Devisio"

    LS.Window.scope: "devisio"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: typing ? LS.Window.KeyboardInteractivityExclusive : LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft

    /// The chosen monitor, or without a choice one that does not have the game.
    function fixedMonitor(): string {
        const names = Qt.application.screens.map(s => s.name);
        const game = Desktop.game.monitor ?? Desktop.activeMonitor();
        return names.includes(config.monitor) ? config.monitor : names.find(name => name !== game) ?? names[0];
    }

    /// The name under which the place of this window is remembered.
    readonly property string place: overGame ? "game-" + side : monitor

    /// Right of the frame stand the fields for the limits of the search, each beside its line of the item.
    readonly property bool hasLimits: item !== null && !item.is_goods
    /// The user can fold them away.
    readonly property bool showsLimits: hasLimits && config.limit_fields
    readonly property real outside: showsLimits ? 133 * u : hasLimits ? 20 * u : 0
    // Unfolded they must not reach over the edge of the monitor
    onOutsideChanged: if (visible) put(left, top)
    /// From the right end of a line of the item to its fields.
    readonly property real toOutside: 43 * u + 1

    /// Puts the frame there, but keeps it on the monitor and its title within reach.
    function put(x: real, y: real) {
        left = Math.round(Math.max(0, Math.min(wide - frame.width - outside, x)));
        top = Math.round(Math.max(0, Math.min(room * 0.85, y)));
    }

    /// Remembers how far the user moved the frame from its usual place.
    function remember(x: real, y: real) {
        const old = config.moved[place] ?? [0, 0];
        changedSetting("moved", Object.assign({}, config.moved, { [place]: [old[0] + x / room, old[1] + y / room] }));
    }

    /// `cursor` is where the item lay in the game, or null when it did not come from there.
    function open(cursor: var) {
        let x = 0, y = 0;
        if (overGame) {
            monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
            const area = gameArea(monitor, cursor?.aspect ?? 0);
            // The stash on the left and the inventory on the right are each this wide in the game
            const panel = Math.max(0, Math.min(0.616 * area.height, area.width - frame.width - outside));
            side = !cursor || cursor.x > 0.5 ? "right" : "left";
            x = side === "left" ? area.x + panel : area.x + area.width - panel - frame.width - outside;
            y = area.y + area.height * 0.03;
        } else {
            monitor = fixedMonitor();
            side = config.side;
            x = side === "left" ? 16 * u : side === "right" ? wide - frame.width - outside - 16 * u : (wide - frame.width - outside) / 2;
            y = room * 0.03;
        }
        const moved = config.moved[place] ?? [0, 0];
        put(x + moved[0] * room, y + moved[1] * room);
        Desktop.show(win, monitor, "left", bounds.x, bounds.y);
    }

    /// The search found nothing out.
    function showFailure(text: string) {
        searching = false;
        asking = -1;
        problem = text;
        // The old price is no answer to it
        if (isOutdated)
            results = null;
        isOutdated = false;
    }

    function showItem(event: var) {
        typing = false;
        isOutdated = false;
        filters = event.filters;
        options = event.options;
        insight = event.insight;
        cursor = event.cursor;
        reworking.outcome = null;
        // Last, since its fields read the options once
        item = event.item;
        crafting.goal = null;
        additions = [];
        hasLimit = (options.max_price ?? null) !== null;
        done = [];
        results = null;
        advice = null;
        problem = "";
        // A search for the item before gets no answer any more
        searching = false;
        changed = false;
        values = {};
        asking = -1;
        showAll = false;
        tab = "offers";
        suggestion = JSON.stringify([filters, options]);
        isEdited = false;
        chosenMode = "suggested";
        list.contentY = 0;
        open(event.cursor);
    }

    /// The item after a change the user tries. Its price needs a new search.
    function showReworked(event: var) {
        reworking.outcome = event;
        filters = event.filters;
        options = event.options;
        item = event.item;
        results = advice = null;
        problem = "";
        searching = false;
        values = {};
        asking = -1;
        changed = true;
        suggestion = JSON.stringify([filters, options]);
        isEdited = false;
        chosenMode = "suggested";
    }

    function showProblem(text: string, cursor: var) {
        item = null;
        insight = null;
        filters = [];
        results = null;
        advice = null;
        searching = false;
        problem = text;
        open(cursor);
    }

    function addRows(event: var) {
        additions = additions.filter(a => a.id !== event.id).concat(event.rows.length ? [event] : []);
    }

    /// What Devisio searched in the end, since the filters it began with found too many items.
    function takeNarrowed(used: var) {
        // What the user changed meanwhile stays
        if (changed || typing || mode !== "suggested")
            return;
        filters = used;
        suggestion = JSON.stringify([filters, JSON.parse(suggestion)[1]]);
    }

    function edits(): var {
        return filters.map(f => ({ enabled: f.enabled, min: f.min, max: f.max }));
    }

    function search() {
        request({ kind: "search", filters: edits(), options: options, is_suggested: mode === "suggested" });
        isOutdated = isOutdated || changed;
        changed = false;
        typing = false;
    }

    function act(kind: string) {
        request(Object.assign({ kind: kind }, kind === "watch" ? { filters: edits(), options: options } : {}));
        done = done.concat(kind);
    }

    /// How to search: as Devisio suggests, for an item with every modifier of this one, or only for its base. Empty after the
    /// user changed something.
    property string chosenMode: "suggested"
    readonly property string mode: isEdited ? "" : chosenMode
    function choose(kind: string) {
        // First, so that a field in use shows its new number
        typing = false;
        changed = true;
        const [found, chosen] = JSON.parse(suggestion);
        // Whose offers to look at has nothing to do with the item
        const kept = { sellers: options.sellers, listed: options.listed, paid_with: options.paid_with };
        if (kind === "exact") {
            filters = found.map(f => {
                const own = f.enabled || (!f.hidden && !["rune", "property"].includes(f.tag));
                const value = f.value === null ? null : f.value - (f.from_runes ?? 0);
                return Object.assign({}, f, { enabled: own }, own && value !== null ? { min: f.min === null ? null : Math.max(f.min, value), max: f.max === null ? null : Math.min(f.max, value) } : {});
            });
            options = Object.assign({}, chosen, kept, { any_base: false });
        } else if (kind === "base") {
            filters = found.map(f => Object.assign({}, f, { enabled: false }));
            options = Object.assign({}, chosen, kept, { any_base: false, min_item_level: item.item_level });
        } else {
            [filters, options] = [found, Object.assign({}, chosen, kept)];
        }
        chosenMode = kind;
        isEdited = false;
        search();
    }

    function setOption(name: string, value: var) {
        options = Object.assign({}, options, { [name]: value });
        changed = true;
        if (!["sellers", "listed", "paid_with"].includes(name))
            isEdited = true;
    }

    /// A list is open. It can reach out of the frame, and a click beside it closes it.
    property bool isUnfolded: false
    readonly property rect frameArea: Qt.rect(left, top, frame.width + outside, frame.height)
    /// Below the last field the game gets the mouse.
    readonly property rect fieldArea: Qt.rect(left + frame.width, top, outside, !showsLimits ? handle.y + handle.height : Math.max(0, Math.min(frame.height, sheet.y + sheet.height + 16 * u - list.contentY)))
    readonly property var inputAreas: isUnfolded ? [Qt.rect(0, 0, wide, room)] : [Qt.rect(left, top, frame.width, frame.height)].concat(hasLimits ? [fieldArea] : [])
    onInputAreasChanged: Desktop.setInputAreas(win, inputAreas, inputAreas)
    Component.onCompleted: Desktop.setInputAreas(win, inputAreas, inputAreas)

    Frame {
        id: frame
        x: win.left - win.bounds.x
        y: win.top - win.bounds.y
        width: Math.round(470 * win.u)
        height: Math.min(Math.ceil(content.implicitHeight + 32 * win.u), Math.round(win.room * 0.97 - win.top))
        // Folds the fields beside it
        Rectangle {
            id: handle
            visible: win.hasLimits
            x: parent.width - 1
            y: 46 * win.u
            width: 18 * win.u
            height: 40 * win.u
            color: overHandle.hovered ? Theme.raised : Theme.ground
            border { width: 1; color: overHandle.hovered ? Theme.bright : Theme.gold }
            Caption { anchors.centerIn: parent; text: win.showsLimits ? "«" : "»"; color: overHandle.hovered ? Theme.bright : Theme.gold; size: 17 }
            HoverHandler { id: overHandle; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: { win.typing = false; win.changedSetting("limit_fields", !win.config.limit_fields); } }
            Accessible.role: Accessible.Button
            Accessible.name: Texts.t("limit_fields")
            Hint { visible: overHandle.hovered; text: Texts.t("limit_fields") }
        }
        focus: true
        // The game gets the keyboard back with the search. A key that is still down would reach it as a new press, which also
        // looks like the player going on, so these keys work when they are released
        property int held: 0
        Keys.onPressed: event => {
            if ([Qt.Key_Escape, Qt.Key_Return, Qt.Key_Enter].includes(event.key)) {
                held = event.key;
                event.accepted = true;
            }
        }
        Keys.onReleased: event => {
            if (event.isAutoRepeat || event.key !== held)
                return;
            held = 0;
            event.accepted = true;
            if (event.key === Qt.Key_Escape)
                win.hide();
            else
                win.search();
        }
        // Every place without a button or a field moves it
        DragHandler {
            property point from
            /// Where the mouse took it. The window moves along on Windows, so places in it say nothing there.
            property point taken
            target: null
            grabPermissions: PointerHandler.CanTakeOverFromHandlersOfSameType | PointerHandler.ApprovesTakeOverByAnything
            onActiveChanged: {
                if (active)
                    [from, taken] = [Qt.point(win.left, win.top), Desktop.cursor()];
                else
                    win.remember(win.left - from.x, win.top - from.y);
            }
            onActiveTranslationChanged: {
                if (!active)
                    return;
                const at = Desktop.cursor(), way = Desktop.fitsWindows ? Qt.point(at.x - taken.x, at.y - taken.y) : activeTranslation;
                win.put(from.x + way.x, from.y + way.y);
            }
        }
    }

    Flickable {
        id: list
        parent: frame
        // Wider than the frame, for the fields beside it
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom; margins: 16 * win.u }
        width: frame.width - 32 * win.u + (win.showsLimits ? 16 * win.u + win.outside : 0)
        contentHeight: content.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        // Only the wheel and the bar scroll, since dragging moves the window
        acceptedButtons: Qt.NoButton
        ScrollBar.vertical: ScrollBar {
            parent: frame
            anchors { right: parent.right; top: parent.top; bottom: parent.bottom; margins: 16 * win.u }
            policy: list.contentHeight > list.height + 1 ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            contentItem: Rectangle { implicitWidth: 3 * win.u; color: Theme.gold }
        }

        ColumnLayout {
            id: content
            width: frame.width - 42 * win.u
            spacing: 7 * win.u

            // What the window is, and its buttons
            RowLayout {
                spacing: 4 * win.u
                Caption {
                    Layout.fillWidth: true
                    text: "Devisio" + (win.item && win.config.league ? "  ·  " + win.config.league : "")
                    size: 13
                    color: Theme.dim
                    HoverHandler { cursorShape: Qt.SizeAllCursor }
                }
                ActionButton { quiet: true; text: "☰"; onClicked: win.openCompanion(); Accessible.name: Texts.t("companion") }
                ActionButton { quiet: true; text: "⚙"; onClicked: win.openSettings(); Accessible.name: Texts.t("settings") }
                ActionButton { quiet: true; text: "✕"; onClicked: win.hide(); Accessible.name: Texts.t("close") }
            }
            // The item as the game shows it
            ItemCard { id: sheet; win: win.self }
            Fold {
                readonly property var danger: win.insight?.danger ?? null
                visible: danger !== null
                open: true
                text: Texts.t("danger")
                summary: danger ? Texts.t(danger.rating) + "  ·  " + danger.score + " / 100" : ""
                summaryColor: Theme.rating(danger?.rating ?? "")
                Repeater {
                    model: (win.insight?.danger?.threats ?? []).filter(t => t.rating !== "fine")
                    Caption {
                        required property var modelData
                        Layout.fillWidth: true
                        text: "◆ " + modelData.text
                        color: Theme.rating(modelData.rating)
                        size: 14
                        wrapMode: Text.Wrap
                    }
                }
            }
            Fold {
                readonly property var things: win.insight?.candidates ?? []
                visible: things.length > 0
                open: true
                text: Texts.t("can_be")
                summary: String(things.length)
                Caption { Layout.fillWidth: true; text: Texts.t("can_be_explained"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
                ThingList { things: parent.parent.things; onRequest: request => win.request(request) }
            }
            // What it is worth
            PriceBox { win: win.self }
            RowLayout {
                visible: win.item !== null && !win.item.is_goods
                spacing: 8 * win.u
                Choice {
                    Layout.fillWidth: true
                    model: ["instant", "online", "any"].map(value => ({ value: value, text: Texts.t(value) }))
                    value: win.options.sellers
                    onEdited: value => { win.setOption("sellers", value); win.search(); }
                }
                ActionButton {
                    text: Texts.t("search")
                    enabled: !win.searching
                    onClicked: win.search()
                    Rectangle {
                        visible: win.changed
                        anchors { right: parent.right; top: parent.top; margins: -3 * win.u }
                        width: 8 * win.u; height: width; radius: width / 2
                        color: Theme.warn
                    }
                }
            }
            // What else there is to know, one part at a time
            Flow {
                visible: win.item !== null && win.tabs.length > 1
                Layout.fillWidth: true
                Layout.topMargin: 3 * win.u
                spacing: 16 * win.u
                Repeater {
                    model: win.tabs
                    Row {
                        id: entry
                        required property var modelData
                        spacing: 4 * win.u
                        Choose {
                            size: 15.5
                            text: entry.modelData.text
                            current: win.tab === entry.modelData.id
                            onChosen: win.tab = entry.modelData.id
                        }
                        Caption { visible: text !== ""; text: entry.modelData.note; size: 12; color: Theme.gold }
                    }
                }
            }
            Offers { win: win.self; visible: win.item !== null && win.tab === "offers"; Layout.fillWidth: true }
            Rule { Layout.fillWidth: true; visible: win.item !== null }
            Comparison { win: win.self; visible: win.tab === "compare"; Layout.fillWidth: true }
            ReworkFold {
                id: reworking
                bare: true
                visible: choices !== null && win.tab === "rework"
                choices: win.insight?.rework ?? null
                onTried: change => win.request({ kind: "rework", change: change })
            }
            Fold {
                id: relatives
                readonly property var group: win.insight?.related ?? null
                bare: true
                visible: group !== null && win.tab === "related"
                text: Texts.t("m_related")
                summary: group ? String(group.sources.length + group.drops.length) : ""
                Caption { text: Texts.t("sources"); size: 13; color: Theme.dim }
                ThingList { things: relatives.group?.sources ?? []; onRequest: request => win.request(request) }
                Caption { visible: (relatives.group?.drops.length ?? 0) > 0; text: Texts.t("drops"); size: 13; color: Theme.dim }
                ThingList { things: relatives.group?.drops ?? []; onRequest: request => win.request(request) }
            }
            CraftFold {
                id: crafting
                bare: true
                visible: !!win.insight?.craft && win.tab === "craft"
                info: win.insight?.craft ?? null
                steps: win.insight?.steps ?? []
                worth: win.worth
            }
            ColumnLayout {
                visible: win.advice !== null
                spacing: 3 * win.u
                Caption { text: Texts.t("ai_says") + "  ·  " + Texts.t("ai_" + (win.advice?.action ?? "sell")); size: 14; color: Theme.bright; font.family: Theme.title }
                Repeater {
                    model: win.advice ? [win.advice.reason, win.advice.next].filter(text => text) : []
                    Caption {
                        required property string modelData
                        Layout.fillWidth: true
                        text: modelData
                        textFormat: Text.PlainText
                        size: 14
                        wrapMode: Text.Wrap
                    }
                }
            }
            ActionButton {
                Layout.alignment: Qt.AlignHCenter
                visible: win.config.ai.provider !== "off" && win.item !== null && !win.item.is_goods && win.filters.length > 0 && win.advice === null && !win.searching
                text: Texts.t("advise")
                onClicked: { win.request({ kind: "advise", options: win.options }); win.typing = false; }
            }
            Repeater {
                model: win.additions
                Fold {
                    id: addition
                    required property var modelData
                    open: true
                    text: modelData.name
                    PluginRows { rows: addition.modelData.rows }
                }
            }
            RowLayout {
                visible: win.item !== null
                spacing: 4 * win.u
                component Act: ActionButton {
                    property string kind
                    property bool isDone: win.done.includes(kind)
                    property bool canUndo: false
                    quiet: true
                    text: (isDone ? "✓ " : "") + Texts.t("a_" + kind)
                    enabled: !isDone || canUndo
                    onClicked: win.act(kind)
                }
                Act { kind: "loot"; hint: Texts.t("loot_what"); visible: !win.config.off.includes("session") && win.worth !== null && !reworking.isChanged }
                Act {
                    kind: "hold_item"
                    // A stack in the stash counts by itself, and the button takes that back
                    readonly property var counts: win.insight?.counts ?? null
                    isDone: counts ?? win.done.includes(kind)
                    canUndo: counts !== null
                    hint: Texts.t(counts === null ? "hold_hint" : counts ? "hold_undo" : "hold_add")
                    visible: !win.config.off.includes("wealth") && (win.item?.is_goods ?? false) && (win.item.stack ?? null) !== null
                }
                Act { kind: "watch"; hint: Texts.t("watch_what"); visible: !win.config.off.includes("watch") && !(win.item?.is_goods ?? true) && !reworking.isChanged }
                Act { kind: "equip"; hint: Texts.t("equip_what"); visible: !win.config.off.includes("gear") && (win.insight?.can_equip ?? false) && !reworking.isChanged }
                Item { Layout.fillWidth: true }
            }
            RowLayout {
                visible: linked.count > 0
                spacing: 2 * win.u
                Caption { Layout.fillWidth: true; text: Texts.t("m_links"); size: 13; color: Theme.dim }
                Repeater {
                    id: linked
                    model: win.item ? win.insight?.links ?? [] : []
                    ActionButton {
                        required property var modelData
                        quiet: true
                        text: modelData.site
                        hint: Texts.t(modelData.site === "Craft of Exile" ? "link_with_item" : "link_hint")
                        onClicked: Qt.openUrlExternally(modelData.url)
                    }
                }
            }
        }
    }
}
