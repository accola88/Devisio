import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import Devisio
import Devisio.Native
import org.kde.layershell 1.0 as LS

/// What stays open over the game while the user plays: notes, stopwatch, session, wealth and texts. The window covers the
/// whole monitor, except on Windows, and takes the mouse only on the widgets, and nowhere on those that are locked.
Window {
    id: win

    required property var config
    required property var scaleFor
    required property var gameArea
    required property var stopwatch
    /// The names of the widgets that the user can have. The one of a sheet of notes is `notes` and its number.
    required property var offered
    /// Their settings, by the name.
    required property var placed
    /// The known prices of things, and what the last search by name found.
    property var quotes: ({})
    property var found: null
    /// The folder of the user's pictures and their names.
    property var pictures: null
    /// Null until the engine told.
    property var journal: null
    property var market: null
    property real journalAt: 0
    /// Devisio is switched on.
    required property bool on
    /// The game is open.
    required property bool connected
    /// Another window of Devisio is in front of the game.
    property bool covered: false
    /// The window shows only one widget, and another one shows them all while the user moves them.
    property bool isAlone: false
    signal edited(string name, var changes)
    signal request(var request)
    signal chosen(int index)
    signal changed(string name, var value)

    /// The user moves the widgets and picks them. The game waits behind them.
    property bool arranging: false
    /// The user writes. Only then the window has the keyboard.
    property bool typing: false
    onTypingChanged: {
        if (typing) {
            Desktop.takeKeyboard(win);
        } else {
            nothing.forceActiveFocus();
            Desktop.returnKeyboard(win);
        }
    }

    /// Ends the writing when one of the keys is released. The game gets the keyboard back then, and a key that is still down
    /// would reach it as a new press.
    function finish(event: var, keys: var) {
        if (!event.isAutoRepeat && keys.includes(event.key))
            typing = false;
    }

    property string monitor
    property rect area: Qt.rect(0, 0, 100, 100)
    readonly property var monitorInfo: Qt.application.screens.find(s => Desktop.nameOf(s.name, s.virtualX, s.virtualY) === monitor) ?? null
    readonly property real room: monitorInfo?.height ?? Screen.height
    readonly property real u: scaleFor(monitor || Screen.name, room)
    readonly property var shown: offered.filter(isShown)
    /// While the user moves the widgets, those are there too that their key hides.
    function isShown(name: string): bool { return placed[name].shown && (arranging || (isAlone || !Desktop.fitsWindows) && !placed[name].hidden); }
    readonly property bool wanted: on && (arranging || connected && !covered && shown.length > 0 && (!isAlone || journal !== null && market !== null))

    /// The part of the monitor that the window covers: all of it, or on Windows what the widgets need while they rest.
    readonly property rect whole: Qt.rect(0, 0, monitorInfo?.width ?? Screen.width, room)
    readonly property rect bounds: {
        if (!Desktop.fitsWindows || arranging || typing || frames.length === 0 || frames.some(f => f.isHeld))
            return whole;
        const sides = frames.map(f => f.area), left = Math.min(...sides.map(r => r.x)), top = Math.min(...sides.map(r => r.y));
        return Qt.rect(left, top, Math.max(...sides.map(r => r.x + r.width)) - left, Math.max(...sides.map(r => r.y + r.height)) - top);
    }
    onBoundsChanged: Qt.callLater(fit)
    function fit() { if (visible && Desktop.fitsWindows) Desktop.place(win, monitor, bounds); }

    width: bounds.width
    height: bounds.height
    color: "transparent"
    title: "Devisio"
    flags: Qt.FramelessWindowHint

    LS.Window.scope: "devisio-widgets"
    LS.Window.layer: LS.Window.LayerOverlay
    LS.Window.keyboardInteractivity: typing ? LS.Window.KeyboardInteractivityExclusive : LS.Window.KeyboardInteractivityNone
    LS.Window.exclusionZone: -1
    LS.Window.anchors: LS.Window.AnchorTop | LS.Window.AnchorLeft

    // The user went to another program while writing. What covers the monitor meanwhile would lie over that one
    onActiveChanged: if (!active && Desktop.fitsWindows) typing = false
    onWantedChanged: if (wanted) present(); else end()
    Component.onCompleted: { setInput(); if (wanted) present(); }

    function present() {
        monitor = Desktop.game.monitor ?? Desktop.activeMonitor();
        area = gameArea(monitor, 0);
        Desktop.show(win, monitor, "left", bounds.x, bounds.y);
    }
    function end() {
        typing = false;
        hide();
    }
    function toggle() {
        typing = false;
        arranging = !arranging;
    }

    Connections {
        target: Desktop
        function onGameChanged() { if (win.wanted) win.present(); }
    }

    readonly property var frames: {
        const all = [];
        for (let i = 0; i < widgets.count; ++i) {
            const item = widgets.itemAt(i)?.item;
            if (item)
                all.push({ area: item.place, isOpen: item.movable, isHeld: item.isHeld });
        }
        return all;
    }
    readonly property var everything: [whole]
    // A click beside the notes ends the writing, so that one never reaches the game with the keyboard still here
    readonly property var inputAreas: arranging || typing ? everything : frames.filter(f => f.isOpen).map(f => f.area)
    onInputAreasChanged: Qt.callLater(setInput)
    onFramesChanged: Qt.callLater(setInput)
    function setInput() { Desktop.setInputAreas(win, inputAreas, arranging || typing ? everything : frames.map(f => f.area)); }

    Item { id: nothing; focus: true }
    /// The whole monitor, of which the window may show a part.
    Item {
        id: stage
        x: -win.bounds.x
        y: -win.bounds.y
        width: win.whole.width
        height: win.whole.height
        // On Windows the mouse goes through what is fully transparent
        Rectangle { anchors.fill: parent; visible: win.arranging || win.typing && Desktop.fitsWindows; color: win.arranging ? "#66000000" : "#01000000" }
        TapHandler {
            enabled: win.arranging || win.typing
            // It also hears of clicks on what lies above
            onTapped: point => {
                const isIn = r => point.position.x >= r.x && point.position.x < r.x + r.width && point.position.y >= r.y && point.position.y < r.y + r.height;
                if (win.frames.some(f => isIn(f.area)) || win.arranging && isIn(panel))
                    return;
                win.typing = win.arranging = false;
            }
        }

        Repeater {
            id: widgets
            model: win.offered
            Loader {
                required property string modelData
                active: win.wanted && win.journal !== null && win.market !== null && win.isShown(modelData)
                onLoaded: item.name = modelData
                sourceComponent: modelData.startsWith("notes") ? notes : ({ stopwatch: watch, session: session, overview: overview, wealth: wealth, texts: texts, search: search, pictures: gallery })[modelData]
            }
        }
    }

    function noteOf(name: string): var { return journal?.notes.find(n => n.id === (Number(name.slice(5)) || 1)) ?? { id: 0, name: "", text: "" }; }
    function titleOf(name: string): string {
        return name.startsWith("notes") ? noteOf(name).name || Texts.t("m_notes") + (name === "notes" ? "" : " " + name.slice(5)) : Texts.t(name === "stopwatch" ? name : "m_" + name);
    }

    component Usual: Widget {
        id: usual
        property string name
        // The name comes a moment later
        settings: win.placed[name] ?? win.placed.stopwatch
        area: win.area
        title: win.titleOf(name)
        movable: win.arranging || !settings.locked
        onEdited: changes => win.edited(name, changes)
    }
    /// A name and what belongs to it.
    component Line: RowLayout {
        id: line
        property string text
        property string value
        property color shade: Theme.text
        Layout.fillWidth: true
        spacing: 8 * win.u
        Caption { Layout.fillWidth: true; text: line.text; size: 14; color: Theme.dim }
        Caption { text: line.value; size: 15; color: line.shade }
    }

    function worth(value: var): string { return value === null ? "–" : Texts.price(Texts.inDivines(value, market.divine)); }
    function change(value: var): string { return value === null ? "–" : (value > 0 ? "+" : "") + worth(value); }
    function shade(value: var): color { return !value ? Theme.text : value > 0 ? Theme.good : Theme.bad; }

    Component {
        id: notes
        Usual {
            id: sheet
            readonly property var note: win.noteOf(name)
            typing: win.typing && editor.typing
            NoteEditor {
                id: editor
                anchors.fill: parent
                plain: true
                size: 15
                notes: sheet.note.text
                readOnly: !Desktop.canType
                onStored: text => { if (sheet.note.id) win.request({ kind: "note", id: sheet.note.id, text: text }); }
                onTypingChanged: if (typing && !readOnly) win.typing = true
                Keys.onReleased: event => win.finish(event, [Qt.Key_Escape])
            }
        }
    }
    Component {
        id: watch
        Usual {
            RowLayout {
                anchors.fill: parent
                spacing: 4 * win.u
                Caption { Layout.fillWidth: true; text: Texts.clock(win.stopwatch.seconds); size: 24; font.bold: true; color: win.stopwatch.running ? Theme.bright : Theme.dim }
                ActionButton { quiet: true; text: Texts.t(win.stopwatch.running ? "pause" : "start"); onClicked: win.stopwatch.toggle() }
                ActionButton { quiet: true; visible: win.stopwatch.seconds > 0; text: "↺"; hint: Texts.t("reset"); Accessible.name: Texts.t("reset"); onClicked: win.stopwatch.reset() }
            }
        }
    }
    Component {
        id: session
        Usual {
            id: now
            readonly property var data_: win.journal.session
            /// The seconds since the numbers came.
            property real passed: 0
            function measure() { passed = data_.running ? Math.max(0, (Date.now() - win.journalAt) / 1000) : 0; }
            onData_Changed: measure()
            Component.onCompleted: measure()
            Timer { running: win.visible && !!now.data_.running; interval: 1000; repeat: true; onTriggered: now.measure() }
            ColumnLayout {
                anchors { left: parent.left; right: parent.right; top: parent.top }
                spacing: 2 * win.u
                Line { visible: win.config.read_log; text: Texts.t("time"); value: Texts.clock(now.data_.seconds + now.passed); shade: Theme.bright }
                Line { visible: win.config.read_log; text: Texts.t("maps_run"); value: String(now.data_.maps) }
                Line { visible: win.config.read_log; text: Texts.t("deaths"); value: String(now.data_.deaths); shade: now.data_.deaths ? Theme.bad : Theme.text }
                Line { text: Texts.t("loot"); value: win.worth(now.data_.loot) }
                Line { visible: win.config.read_log; text: Texts.t("profit_hour"); value: win.worth(now.data_.per_hour) }
                Line { visible: now.data_.stash !== null; text: Texts.t("stash_gain"); value: win.change(now.data_.stash?.gain ?? null); shade: win.shade(now.data_.stash?.gain) }
                Caption { Layout.fillWidth: true; visible: !win.config.read_log; text: Texts.t("log_explained"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
            }
        }
    }
    Component {
        id: overview
        Usual {
            least: Qt.size(340, 200)
            SessionTab {
                anchors.fill: parent
                plain: true
                host: ({ u: win.u, config: win.config, journal: win.journal, journalAt: win.journalAt, market: win.market, request: win.request, changed: win.changed })
            }
        }
    }
    Component {
        id: wealth
        Usual {
            ColumnLayout {
                readonly property var wealth: win.journal.wealth
                anchors { left: parent.left; right: parent.right; top: parent.top }
                spacing: 2 * win.u
                Caption { Layout.fillWidth: true; text: win.worth(parent.wealth.total); size: 22; font.bold: true; color: Theme.bright }
                Repeater {
                    model: [["m_session", parent.wealth.session], ["days_1", parent.wealth.day], ["days_7", parent.wealth.week]].filter(([, change]) => change)
                    Line {
                        required property var modelData
                        text: Texts.t(modelData[0])
                        value: win.change(modelData[1].value)
                        shade: win.shade(modelData[1].value)
                    }
                }
            }
        }
    }
    Component {
        id: texts
        Usual {
            canLock: false
            movable: true
            Rows {
                anchors.fill: parent
                hint: Texts.t("texts_empty")
                model: win.config.texts
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    required property int index
                    width: ListView.view.width - 8 * win.u
                    height: 26 * win.u
                    color: hover.hovered ? Theme.chosen : "transparent"
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { enabled: !win.arranging; onTapped: win.chosen(row.index) }
                    Hint { visible: hover.hovered && row.modelData.name !== ""; text: row.modelData.text }
                    Caption {
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 6 * win.u }
                        text: row.modelData.name || row.modelData.text
                        size: 14.5
                    }
                }
            }
        }
    }

    Component {
        id: search
        Usual {
            canLock: false
            movable: true
            typing: win.typing && line.activeFocus
            least: Qt.size(240, 90)
            ColumnLayout {
                anchors.fill: parent
                spacing: 4 * win.u
                TextLine {
                    id: line
                    Layout.fillWidth: true
                    readOnly: !Desktop.canType
                    placeholderText: Texts.t("search_things")
                    onActiveFocusChanged: if (activeFocus && !readOnly) win.typing = true
                    Keys.onReleased: event => win.finish(event, [Qt.Key_Escape, Qt.Key_Return, Qt.Key_Enter])
                    onTextChanged: later.restart()
                    Timer { id: later; interval: 150; onTriggered: win.request({ kind: "find", text: line.text }) }
                }
                Rows {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    hint: line.text.trim() !== "" && !later.running && model.length === 0 ? Texts.t("no_such_thing") : ""
                    model: win.found?.text === line.text ? win.found.things : []
                    delegate: FoundRow {
                        required property var modelData
                        width: ListView.view.width - 8 * win.u
                        thing: modelData
                        onOpened: { win.typing = false; win.request({ kind: "check_thing", subject: modelData.subject }); }
                        onAsked: win.request({ kind: "quote", subjects: [modelData.subject] })
                    }
                }
            }
        }
    }
    Component {
        id: gallery
        Usual {
            id: album
            readonly property var files: win.pictures?.files ?? []
            readonly property string file: files.includes(settings.file) ? settings.file : files[0] ?? ""
            function turn(by: int) { edited({ file: files[(files.indexOf(file) + by + files.length) % files.length] }); }
            title: file ? file.replace(/\.[^.]+$/, "") : Texts.t("m_pictures")
            Image {
                anchors.fill: parent
                source: album.file ? Texts.fileUrl(win.pictures.folder + "/" + album.file) : ""
                asynchronous: true
                mipmap: true
                sourceSize.height: 2160
                fillMode: Image.PreserveAspectFit
            }
            Caption { anchors.fill: parent; visible: album.files.length === 0; text: Texts.t("pictures_empty"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
            Row {
                visible: album.movable && album.isPointed && album.files.length > 1
                anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter }
                spacing: 10 * win.u
                Repeater {
                    model: [["◀", -1], ["▶", 1]]
                    ActionButton {
                        required property var modelData
                        text: modelData[0]
                        onClicked: album.turn(modelData[1])
                    }
                }
            }
        }
    }

    Rectangle {
        id: panel
        parent: stage
        visible: win.arranging
        x: Math.round(win.area.x + (win.area.width - width) / 2)
        // Most widgets lie at an edge
        y: Math.round(win.area.y + (win.area.height - height) / 2)
        width: bar.implicitWidth + 32 * win.u
        height: bar.implicitHeight + 22 * win.u
        color: Theme.ground
        border { width: 1; color: Theme.gold }
        ColumnLayout {
            id: bar
            anchors.centerIn: parent
            spacing: 8 * win.u
            RowLayout {
                spacing: 16 * win.u
                // Several sheets of notes can need more than one row
                Flow {
                    Layout.preferredWidth: Math.min(all.length, win.area.width * 0.8)
                    spacing: 16 * win.u
                    Repeater {
                        id: all
                        readonly property real length: {
                            let sum = 0;
                            for (let i = 0; i < count; ++i)
                                sum += (itemAt(i)?.implicitWidth ?? 0) + 16 * win.u;
                            return Math.ceil(sum - 16 * win.u);
                        }
                        // The session is one widget with two views, as on the page of the widgets
                        model: win.offered.filter(name => name === "overview" ? win.placed.overview.shown : name !== "session" || win.placed.session.shown || !win.placed.overview.shown)
                        Tick {
                            required property string modelData
                            text: win.titleOf(modelData === "overview" ? "session" : modelData)
                            checked: win.placed[modelData].shown
                            onToggled: win.edited(modelData, { shown: checked, hidden: false })
                        }
                    }
                }
                ActionButton { text: Texts.t("done"); onClicked: win.toggle() }
            }
            Caption { Layout.alignment: Qt.AlignHCenter; text: Texts.t("widgets_how"); size: 13; color: Theme.dim }
        }
    }
}
