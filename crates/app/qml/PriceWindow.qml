import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// The price check, over the game or on another monitor. The window covers the whole monitor and shows and takes the mouse
/// only where the frame is, so that a move never has to wait for the desktop.
Window {
    id: win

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

    width: monitorInfo?.width ?? Screen.width
    height: room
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
    readonly property real outside: showsLimits ? 128 * u : hasLimits ? 20 * u : 0
    // Unfolded they must not reach over the edge of the monitor
    onOutsideChanged: if (visible) put(left, top)
    /// From the right end of a line of the item to its fields.
    readonly property real toOutside: 43 * u + 1

    /// Puts the frame there, but keeps it on the monitor and its title within reach.
    function put(x: real, y: real) {
        left = Math.round(Math.max(0, Math.min(width - frame.width - outside, x)));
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
            x = side === "left" ? 16 * u : side === "right" ? width - frame.width - outside - 16 * u : (width - frame.width - outside) / 2;
            y = room * 0.03;
        }
        const moved = config.moved[place] ?? [0, 0];
        put(x + moved[0] * room, y + moved[1] * room);
        Desktop.show(win, monitor, "left", 0, 0);
    }

    function showItem(event: var) {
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

    function edits(): var {
        return filters.map(f => ({ enabled: f.enabled, min: f.min, max: f.max }));
    }

    function search() {
        request({ kind: "search", filters: edits(), options: options });
        changed = false;
        typing = false;
    }

    function act(kind: string) {
        request(Object.assign({ kind: kind }, kind === "watch" ? { filters: edits(), options: options } : {}));
        done = done.concat(kind);
    }

    /// Searches what the base is worth to someone who crafts on it.
    function searchBase() {
        filters = filters.map(f => Object.assign({}, f, { enabled: false }));
        options = Object.assign({}, options, { any_base: false, min_item_level: item.item_level });
        isEdited = true;
        search();
    }

    /// Back to what Devisio chose.
    function reset() {
        [filters, options] = JSON.parse(suggestion);
        search();
        isEdited = false;
    }

    function setOption(name: string, value: var) {
        options = Object.assign({}, options, { [name]: value });
        changed = isEdited = true;
    }

    /// A list is open. It can reach out of the frame, and a click beside it closes it.
    property bool isUnfolded: false
    readonly property rect frameArea: Qt.rect(left, top, frame.width + outside, frame.height)
    /// Below the last field the game gets the mouse.
    readonly property rect fieldArea: Qt.rect(left + frame.width, top, outside, !showsLimits ? handle.y + handle.height : Math.max(0, Math.min(frame.height, sheet.y + sheet.height + 16 * u - list.contentY)))
    readonly property var inputAreas: isUnfolded ? [Qt.rect(0, 0, width, height)] : [Qt.rect(left, top, frame.width, frame.height)].concat(hasLimits ? [fieldArea] : [])
    onInputAreasChanged: Desktop.setInputAreas(win, inputAreas, inputAreas)
    Component.onCompleted: Desktop.setInputAreas(win, inputAreas, inputAreas)

    Frame {
        id: frame
        x: win.left
        y: win.top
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
            TapHandler { onTapped: win.changedSetting("limit_fields", !win.config.limit_fields) }
            Accessible.role: Accessible.Button
            Accessible.name: Texts.t("limit_fields")
            Hint { visible: overHandle.hovered; text: Texts.t("limit_fields") }
        }
        focus: true
        Keys.onEscapePressed: win.hide()
        Keys.onReturnPressed: win.search()
        Keys.onEnterPressed: win.search()
        // Every place without a button or a field moves it
        DragHandler {
            property point from
            target: null
            grabPermissions: PointerHandler.CanTakeOverFromHandlersOfSameType | PointerHandler.ApprovesTakeOverByAnything
            onActiveChanged: {
                if (active)
                    from = Qt.point(win.left, win.top);
                else
                    win.remember(win.left - from.x, win.top - from.y);
            }
            onActiveTranslationChanged: if (active) win.put(from.x + activeTranslation.x, from.y + activeTranslation.y)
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
            Rectangle {
                id: sheet
                visible: win.item !== null
                Layout.fillWidth: true
                implicitHeight: card.implicitHeight + (win.item?.is_goods ? 2 : 10 * win.u)
                color: Qt.alpha(Theme.sunken, 0.75)
                border { width: 1; color: Theme.edge }
                ColumnLayout {
                    id: card
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 1 }
                    spacing: 6 * win.u
                    Rectangle {
                        id: banner
                        readonly property color tone: Theme.rarity(win.item?.rarity ?? "")
                        Layout.fillWidth: true
                        implicitHeight: names.implicitHeight + 12 * win.u
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: Qt.alpha(banner.tone, 0.03) }
                            GradientStop { position: 0.5; color: Qt.alpha(banner.tone, 0.2) }
                            GradientStop { position: 1; color: Qt.alpha(banner.tone, 0.03) }
                        }
                        HoverHandler { cursorShape: Qt.SizeAllCursor }
                        ColumnLayout {
                            id: names
                            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 8 * win.u }
                            spacing: 0
                            Caption {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                text: win.item?.name ?? ""
                                color: banner.tone
                                font.family: Theme.title
                                size: 20
                            }
                            Caption {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                visible: text !== "" && text !== win.item?.name
                                text: win.item?.base ?? ""
                                color: banner.tone
                                font.family: Theme.title
                                size: 15
                            }
                        }
                        Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Qt.alpha(banner.tone, 0.45) }
                    }
                    ColumnLayout {
                        // Goods have a name and nothing else
                        visible: !win.item?.is_goods
                        Layout.fillWidth: true
                        Layout.leftMargin: 9 * win.u
                        Layout.rightMargin: 9 * win.u
                        spacing: 5 * win.u
                        RowLayout {
                            visible: win.hasLimits && rarity.name !== ""
                            spacing: 0
                            Caption {
                                id: rarity
                                readonly property string name: win.item?.rarity ?? ""
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.StyledText
                                text: Texts.t("rarity") + ": <font color=\"" + banner.tone + "\">" + (name ? Texts.t("rarity_" + name.toLowerCase()) : "") + "</font>"
                                color: Theme.dim
                            }
                            Outside {
                                Choice {
                                    // A unique is searched by its name
                                    visible: rarity.name !== "Unique"
                                    implicitWidth: 120 * win.u
                                    implicitHeight: 23 * win.u
                                    model: [["", "automatic"], ["nonunique", "rarity_any"], ["normal", "rarity_normal"], ["magic", "rarity_magic"], ["rare", "rarity_rare"]].map(([value, text]) => ({ value: value, text: Texts.t(text) }))
                                    value: win.options.rarity ?? ""
                                    onEdited: value => win.setOption("rarity", value)
                                }
                            }
                        }
                        Repeater {
                            model: win.item ? [["tier", "", win.item.map_tier], ["level", "min_item_level", win.item.item_level], ["quality", "min_quality", win.item.quality],
                                ["gem", "min_gem_level", win.item.gem_level], ["sockets", "min_sockets", win.hasRuneSockets ? null : win.item.sockets]].filter(f => f[2] || (f[0] === "level" && win.item.is_looked_up && win.item.rarity === "Normal")) : []
                            RowLayout {
                                id: fact
                                required property var modelData
                                readonly property var limit: fact.modelData[1] ? win.options[fact.modelData[1]] ?? null : null
                                spacing: 0
                                Caption {
                                    readonly property var limit: fact.limit
                                    Layout.fillWidth: true
                                    horizontalAlignment: Text.AlignHCenter
                                    textFormat: Text.StyledText
                                    text: Texts.t(fact.modelData[0]) + ": <font color=\"" + Theme.text + "\">" + (fact.modelData[2] || "–") + "</font>" + (limit === null || win.showsLimits ? "" : "   ≥ " + limit)
                                    color: Theme.dim
                                }
                                Outside {
                                    visible: win.hasLimits && fact.modelData[1] !== ""
                                    NumberInput {
                                        least: 0
                                        readonly property var current: win.options[fact.modelData[1]] ?? null
                                        placeholderText: Texts.t("min")
                                        onCurrentChanged: value = current
                                        Component.onCompleted: value = current
                                        onEdited: value => win.setOption(fact.modelData[1], value === null ? null : Math.round(value))
                                    }
                                }
                            }
                        }
                        RowLayout {
                            visible: win.hasRuneSockets
                            spacing: 6 * win.u
                            Tick {
                                id: countsSockets
                                checked: (win.options.min_sockets ?? null) !== null
                                onToggled: win.setOption("min_sockets", checked ? win.item.sockets : null)
                            }
                            Caption {
                                readonly property int free: win.insight?.fitted?.free ?? 0
                                Layout.fillWidth: true
                                text: Texts.t("rune_sockets") + " " + (win.item?.sockets ?? 0) + (free > 0 ? "  ·  " + Texts.t("sockets_free", free) : "")
                                color: countsSockets.checked ? Theme.rune : Theme.dim
                                size: 14.5
                                TapHandler { onTapped: { countsSockets.toggle(); countsSockets.toggled(); } }
                            }
                            Outside {
                                NumberInput {
                                    least: 0
                                    readonly property var current: win.options.min_sockets ?? null
                                    placeholderText: Texts.t("min")
                                    onCurrentChanged: value = current
                                    Component.onCompleted: value = current
                                    onEdited: value => win.setOption("min_sockets", value === null ? null : Math.round(value))
                                }
                            }
                        }
                        Repeater {
                            readonly property var fitted: win.item ? win.insight?.fitted ?? null : null
                            model: fitted ? fitted.runes.concat(fitted.unnamed.map(effect => ({ name: "", effect: effect, count: 1, is_sure: true, price: null }))) : []
                            RowLayout {
                                id: rune
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 6 * win.u
                                Caption {
                                    Layout.fillWidth: true
                                    text: "◆ " + (rune.modelData.count > 1 ? rune.modelData.count + "× " : "") + (rune.modelData.name || Texts.t("rune") + ": " + rune.modelData.effect) + (rune.modelData.is_sure ? "" : " ?")
                                    color: Theme.rune
                                    size: 14
                                    HoverHandler { id: overRune }
                                    Hint {
                                        visible: overRune.hovered && rune.modelData.name !== ""
                                        text: rune.modelData.effect + (rune.modelData.is_sure ? "" : "\n" + Texts.t("runes_guess"))
                                    }
                                }
                                Money { visible: rune.modelData.price !== null; price: rune.modelData.price; size: 13; color: Theme.dim }
                            }
                        }
                        Rule { Layout.fillWidth: true; visible: win.shownFilters.length > 0 }
                        Repeater {
                            model: win.shownFilters
                            delegate: ColumnLayout {
                                id: line
                                required property int modelData
                                required property int index
                                // The values of the base, what always belongs to it, and its modifiers stand apart
                                function part(number: int): string {
                                    const tag = win.filters[number]?.tag;
                                    return tag === "property" ? "base" : ["implicit", "enchant", "rune", "skill"].includes(tag) ? "always" : "own";
                                }
                                readonly property var before: win.shownFilters[index - 1]
                                Layout.fillWidth: true
                                spacing: 4 * win.u
                                Rule { Layout.fillWidth: true; opacity: 0.5; visible: line.index > 0 && line.before !== undefined && line.part(line.before) !== line.part(line.modelData) }
                                FilterRow {
                                    filter: win.filters[line.modelData]
                                    Layout.fillWidth: true
                                    onEdited: win.changed = win.isEdited = true
                                    // Only next to a price the same filters gave, and not where a part of it is not worth a search
                                    canAsk: (win.results?.fair?.exalted ?? 0) >= 5 && !win.results.similar && !win.changed && !win.searching && !win.config.off.includes("value")
                                    asking: win.asking === line.modelData
                                    worth: win.values[line.modelData] ?? null
                                    onAsked: {
                                        if (win.asking >= 0)
                                            return;
                                        win.asking = line.modelData;
                                        win.problem = "";
                                        win.request({ kind: "value_of", index: line.modelData, filters: win.edits(), options: win.options });
                                    }
                                }
                            }
                        }
                        Caption {
                            readonly property var info: win.insight?.craft ?? null
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            visible: !!info && info.open_prefixes + info.open_suffixes > 0
                            text: info ? Texts.t("open_affixes", [info.open_prefixes, info.open_suffixes]) : ""
                            color: Theme.dim
                            size: 14
                        }
                        Caption {
                            Layout.fillWidth: true
                            visible: (win.item?.unknown.length ?? 0) > 0
                            text: Texts.t("unknown", win.item?.unknown.join(", ") ?? "")
                            color: Theme.warn
                            size: 13
                            wrapMode: Text.Wrap
                        }
                        Caption {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            visible: text !== ""
                            text: ["corrupted", "mirrored", "unidentified"].filter(f => win.item?.[f]).map(f => Texts.t(f)).join("  ·  ")
                            color: Theme.bad
                            size: 14.5
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 8 * win.u
                            visible: win.item !== null && !win.item.is_goods
                            readonly property int hiddenCount: win.filters.length - win.shownFilters.length
                            Tick {
                                visible: win.item?.can_any_base ?? false
                                text: Texts.t("any_base")
                                checked: win.options.any_base ?? false
                                onToggled: win.setOption("any_base", checked)
                            }
                            ActionButton {
                                quiet: true
                                visible: win.item?.can_any_base ?? false
                                text: Texts.t("base_only")
                                hint: Texts.t("base_only_explained")
                                onClicked: win.searchBase()
                            }
                            ActionButton {
                                quiet: true
                                text: win.showAll ? Texts.t("less") : Texts.t("more", parent.hiddenCount)
                                visible: win.showAll || parent.hiddenCount > 0
                                onClicked: win.showAll = !win.showAll
                            }
                        }
                        RowLayout {
                            visible: win.hasLimits && win.hasLimit
                            spacing: 0
                            Caption { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: Texts.t("max_price"); color: Theme.dim }
                            Outside {
                                NumberInput {
                                    least: 0
                                    unit: "ex"
                                    readonly property var current: win.options.max_price ?? null
                                    onCurrentChanged: value = current
                                    Component.onCompleted: value = current
                                    onEdited: value => win.setOption("max_price", value)
                                }
                            }
                        }
                    }
                }
            }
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
            Rectangle {
                visible: win.item !== null || win.problem !== ""
                Layout.fillWidth: true
                implicitHeight: priced.implicitHeight + 16 * win.u
                color: Qt.alpha(Theme.raised, 0.8)
                border { width: 1; color: win.results?.reliability === "high" ? Qt.alpha(Theme.good, 0.6) : Theme.edge }
                ColumnLayout {
                    id: priced
                    // What the user changed since then makes the price an old one
                    opacity: win.changed && !win.searching ? 0.4 : 1
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 * win.u }
                    spacing: 5 * win.u
                    Caption {
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: win.searching ? Texts.t(win.advising ? "advising" : "searching") : win.problem
                        color: win.searching ? Theme.dim : Theme.warn
                        wrapMode: Text.Wrap
                        maximumLineCount: 5
                        horizontalAlignment: Text.AlignHCenter
                    }
                    ColumnLayout {
                        id: paid
                        readonly property var traded: win.insight?.traded ?? null
                        visible: win.isPaid
                        RowLayout {
                            PriceTag { text: Texts.t("low_day"); price: paid.traded?.low }
                            PriceTag { text: Texts.t("traded"); price: paid.traded?.price; main: true }
                            PriceTag { text: Texts.t("high_day"); price: paid.traded?.high }
                        }
                        Money {
                            Layout.alignment: Qt.AlignHCenter
                            visible: !!paid.traded?.stack
                            sign: Texts.t("stack") + ":"
                            price: paid.traded?.stack ?? null
                        }
                        Caption {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            size: 13.5
                            color: paid.traded?.reliability === "low" ? Theme.warn : Theme.dim
                            text: paid.traded ? [Texts.t("per_hour", Texts.amount(paid.traded.per_hour)), Texts.t("as_of", Texts.traded(paid.traded.time)), Texts.t("source")].join("  ·  ") : ""
                        }
                        ActionButton {
                            Layout.alignment: Qt.AlignHCenter
                            visible: win.results === null && !win.searching && win.problem === ""
                            text: Texts.t("show_offers")
                            onClicked: win.search()
                        }
                    }
                    RowLayout {
                        // For goods, what players paid stands above
                        visible: win.results !== null && win.results.fair !== null && !paid.visible
                        PriceTag { text: Texts.t("quick"); price: win.results?.quick }
                        PriceTag { text: Texts.t("estimated"); price: win.results?.fair; main: true }
                        PriceTag { text: Texts.t("high"); price: win.results?.high }
                    }
                    Money {
                        Layout.alignment: Qt.AlignHCenter
                        visible: !!win.results?.stack && !paid.visible
                        sign: Texts.t("stack") + ":"
                        price: win.results?.stack ?? null
                    }
                    Caption {
                        Layout.fillWidth: true
                        visible: win.results !== null
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        size: 13.5
                        color: { const r = win.results?.limit ? "medium" : win.results?.reliability; return r === "high" ? Theme.good : r === "medium" ? Theme.dim : Theme.warn; }
                        text: {
                            const r = win.results;
                            if (!r)
                                return "";
                            if (r.listings.length === 0)
                                return r.limit ? Texts.t("none_in_budget", Texts.price(r.limit)) : Texts.t("none_found");
                            if (r.limit)
                                return Texts.t("in_budget", Texts.price(r.limit));
                            if (r.fair === null && r.unpriced > 0)
                                return Texts.t("no_rate", r.unpriced);
                            const parts = [Texts.t("rely_" + r.reliability)];
                            if (r.sellers > 0)
                                parts.push(Texts.t("based_on", r.sellers));
                            if (r.left_out > 0)
                                parts.push(Texts.t("left_out", r.left_out));
                            return parts.join("  ·  ");
                        }
                    }
                    Caption {
                        Layout.fillWidth: true
                        visible: win.results?.similar ?? false
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        size: 13.5
                        text: Texts.t("similar")
                    }
                    RowLayout {
                        visible: win.trend !== null
                        Caption { text: Texts.change(win.trend?.change ?? 0) + "  " + Texts.t("since", Texts.age((win.trend?.hours ?? 0) * 3600)); color: Theme.trend(win.trend?.change ?? 0); size: 14 }
                        Trace { Layout.fillWidth: true; points: win.trend?.points ?? [] }
                    }
                }
            }
            RowLayout {
                visible: win.item !== null && !win.item.is_goods
                spacing: 8 * win.u
                Choice {
                    Layout.fillWidth: true
                    model: ["instant", "online", "any"].map(value => ({ value: value, text: Texts.t(value) }))
                    value: win.options.sellers
                    onEdited: value => { win.setOption("sellers", value); win.search(); }
                }
                ActionButton { visible: win.isEdited; leftPadding: 9 * win.u; text: "↺"; hint: Texts.t("reset"); Accessible.name: hint; onClicked: win.reset() }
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
            RowLayout {
                visible: win.item !== null && !win.item.is_goods && win.tab === "offers"
                spacing: 8 * win.u
                Repeater {
                    model: [["listed", ["", "1day", "3days", "1week", "2weeks", "1month", "2months"]], ["paid_with", ["", "exalted", "chaos", "divine", "exalted_divine"]]]
                    Choice {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        // Next to a highest price the currency would change what that price means
                        enabled: modelData[0] === "listed" || !win.hasLimit
                        opacity: enabled ? 1 : 0.4
                        model: modelData[1].map(value => ({ value: value, text: Texts.t(modelData[0] + "_" + (value || "any")) }))
                        value: win.options[modelData[0]] ?? ""
                        onEdited: value => win.setOption(modelData[0], value)
                    }
                }
            }
            RowLayout {
                visible: win.tab === "offers" && (win.results?.listings.length ?? 0) > 0
                Layout.leftMargin: 6 * win.u
                Layout.rightMargin: 6 * win.u
                spacing: 8 * win.u
                component Head: Caption { size: 12.5; color: Theme.gold }
                Head { Layout.preferredWidth: 160 * win.u; text: Texts.t("l_price") + "  ↑" }
                Head { Layout.preferredWidth: (win.results?.is_goods ? 78 : 44) * win.u; text: win.results?.is_goods ? "" : "iLvl" }
                Head { Layout.fillWidth: true; text: Texts.t("l_seller") }
                Head { Layout.preferredWidth: 52 * win.u; horizontalAlignment: Text.AlignRight; text: Texts.t("l_age") }
            }
            ColumnLayout {
                spacing: 0
                visible: win.results !== null && win.tab === "offers"
                Repeater {
                    model: win.results?.listings.slice(0, 10) ?? []
                    ListingRow {
                        required property var modelData
                        listing: modelData
                        Layout.fillWidth: true
                    }
                }
            }
            RowLayout {
                visible: win.results !== null && win.tab === "offers"
                Caption {
                    Layout.fillWidth: true
                    text: win.results ? Texts.t("found", win.results.total >= 10000 ? "10 000+" : win.results.total) : ""
                    color: Theme.dim
                    size: 13
                }
                ActionButton { quiet: true; text: Texts.t("browser"); onClicked: Qt.openUrlExternally(win.results.url) }
            }
            Rule { Layout.fillWidth: true; visible: win.item !== null }
            Repeater {
                model: win.insight?.compare ?? []
                Fold {
                    id: comparison
                    visible: win.tab === "compare"
                    open: true
                    required property var modelData
                    readonly property int better: modelData.differences.filter(d => d.better).length
                    text: Texts.t("against", modelData.name)
                    summary: "▲ " + better + "  ▼ " + (modelData.differences.length - better)
                    Repeater {
                        model: comparison.modelData.differences
                        RowLayout {
                            required property var modelData
                            Caption { Layout.fillWidth: true; text: parent.modelData.text; size: 14; color: Theme.stat }
                            Caption { text: Texts.number(parent.modelData.old) + " → " + Texts.number(parent.modelData.new); size: 14; color: parent.modelData.better ? Theme.good : Theme.bad }
                        }
                    }
                    Caption {
                        visible: comparison.modelData.totals.length > 0
                        Layout.topMargin: 4 * win.u
                        text: Texts.t(comparison.modelData.is_partial ? "gear_after" : "character_after")
                        size: 13
                        color: Theme.dim
                    }
                    Repeater {
                        model: comparison.modelData.totals
                        RowLayout {
                            id: total
                            required property var modelData
                            readonly property var m: modelData
                            // What is above the highest resistance changes nothing
                            readonly property bool isSame: m.cap !== null && Math.min(m.old, m.cap) === Math.min(m.new, m.cap)
                            readonly property bool isShort: m.needs !== null && m.new < m.needs && !comparison.modelData.is_partial
                            Caption { Layout.fillWidth: true; text: (total.m.is_estimate ? "≈ " : "") + Texts.t("g_" + total.m.kind); size: 14 }
                            Caption {
                                text: Texts.total(total.m.kind, total.m.old) + " → " + Texts.total(total.m.kind, total.m.new)
                                    + (total.isShort ? "  (" + Texts.t("g_needs", Math.round(total.m.needs)) + ")" : "")
                                size: 14
                                color: total.isShort ? Theme.bad : total.isSame ? Theme.dim : total.m.better ? Theme.good : Theme.bad
                            }
                        }
                    }
                }
            }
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
