import QtQuick
import QtQuick.Layouts

/// Time, maps, loot and profit since the start of the session, and the sessions before.
ColumnLayout {
    id: tab
    required property var host
    /// Over the game, where nobody writes.
    property bool plain: false
    readonly property real u: host.u
    /// The one that runs, or one that is over and that the user opened. The widget always shows the running one.
    readonly property var session: (plain ? null : host.journal.opened) ?? host.journal.session
    readonly property bool isOver: session !== host.journal.session
    function open(started: var) { host.request({ kind: "open_session", started: started }); }
    function worth(value: var): string { return value === null ? "–" : Texts.price(Texts.inDivines(value, host.market.divine)); }
    /// The seconds since the numbers came, while the player is somewhere in the game.
    property real passed: 0
    readonly property var times: session.running ? Object.assign({}, session.times, { [session.running]: session.times[session.running] + passed }) : session.times
    readonly property real seconds: session.seconds + (session.running ? passed : 0)
    function change(value: var): string { return value === null ? "–" : (value > 0 ? "+" : "") + worth(value); }
    function shade(value: var): color { return !value ? Theme.text : value > 0 ? Theme.good : Theme.bad; }
    function measure() { passed = Math.max(0, (Date.now() - host.journalAt) / 1000); }
    onSessionChanged: measure()
    Component.onCompleted: measure()
    Timer { running: tab.visible && !!tab.session.running; interval: 1000; repeat: true; onTriggered: tab.measure() }
    spacing: 8 * u

    component Heading: RowLayout {
        id: heading
        property string text
        property string hint
        Layout.fillWidth: true
        spacing: 8 * tab.u
        Caption {
            text: heading.text
            font.family: Theme.title
            size: 14
            color: Theme.bright
            HoverHandler { id: over; enabled: heading.hint !== "" }
            Hint { visible: over.hovered; text: heading.hint }
        }
        Rule { Layout.fillWidth: true }
    }

    ColumnLayout {
        visible: !tab.host.config.read_log
        Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: Texts.t("log_explained"); color: Theme.dim }
        ActionButton { text: Texts.t("log_allow"); onClicked: tab.host.changed("read_log", true) }
        Rule { Layout.fillWidth: true }
    }
    RowLayout {
        visible: tab.host.config.read_log
        spacing: 8 * tab.u
        Caption { text: Texts.clock(tab.seconds); size: 22; font.bold: true; color: Theme.bright }
        Caption { Layout.fillWidth: true; text: tab.session.started > 0 && !tab.isOver ? Texts.t("session_since", Texts.moment(tab.session.started)) : ""; size: 13; color: Theme.dim }
        Choice {
            visible: !tab.plain && tab.host.journal.past.length > 0
            implicitWidth: 230 * tab.u
            model: [{ value: 0, text: Texts.t("session_now") }].concat(tab.host.journal.past.map(p => ({ value: p.started, text: Texts.moment(p.started) })))
            value: tab.isOver ? tab.session.started : 0
            onEdited: value => tab.open(value || null)
        }
    }
    TimeBar { visible: tab.host.config.read_log; Layout.fillWidth: true; times: tab.times; running: tab.session.running ?? "" }

    Heading { text: Texts.t("mapping") }
    RowLayout {
        Figure { text: Texts.t("maps_run"); value: String(tab.session.maps) }
        Figure { text: Texts.t("maps_hour"); value: tab.session.maps_per_hour === null ? "–" : Texts.number(tab.session.maps_per_hour) }
        Figure { text: Texts.t("map_average"); value: tab.session.map_seconds === null ? "–" : Texts.clock(tab.session.map_seconds) }
        Figure { text: Texts.t("deaths"); value: String(tab.session.deaths); shade: tab.session.deaths ? Theme.bad : Theme.text }
    }
    RowLayout {
        Figure { text: Texts.t("loot"); value: tab.worth(tab.session.loot); shade: Theme.bright }
        Figure { text: Texts.t("profit_hour"); value: tab.worth(tab.session.per_hour) }
        Figure { text: Texts.t("per_map"); value: tab.worth(tab.session.loot_per_map) }
    }
    Heading { visible: tab.session.stash !== null; text: Texts.t("stash_gain"); hint: Texts.t("stash_gain_hint") }
    RowLayout {
        visible: tab.session.stash !== null
        readonly property var gains: tab.session.stash ?? { value: null, gain: null, per_hour: null, per_map: null }
        Figure { text: Texts.t("value_now"); value: tab.worth(parent.gains.value) }
        Figure { text: Texts.t("gain"); value: tab.change(parent.gains.gain); shade: tab.shade(parent.gains.gain) }
        Figure { text: Texts.t("profit_hour"); value: tab.change(parent.gains.per_hour); shade: tab.shade(parent.gains.per_hour) }
        Figure { text: Texts.t("per_map"); value: tab.change(parent.gains.per_map); shade: tab.shade(parent.gains.per_map) }
    }
    Caption {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        visible: text !== ""
        size: 14
        color: Theme.dim
        text: {
            const s = tab.session, parts = [];
            if (s.character)
                parts.push(s.character[0] + " " + Texts.t("level_n", s.character[1]));
            if (s.current)
                parts.push((s.current.name || s.current.area) + " (" + s.current.level + ")");
            if (s.experience !== null)
                parts.push(Texts.t("experience", Math.round(s.experience)));
            return parts.join("  ·  ");
        }
    }
    Fold {
        visible: !tab.plain && !tab.isOver
        text: Texts.t("session_enter")
        summary: open ? "" : tab.host.journal.strategy
        RowLayout {
            spacing: 6 * tab.u
            Caption { text: Texts.t("strategy"); size: 14; color: Theme.dim }
            TextLine {
                id: strategy
                Layout.fillWidth: true
                placeholderText: Texts.t("strategy_hint")
                // Other news of the journal must not take away what the user is writing
                readonly property string stored: tab.host.journal.strategy
                onStoredChanged: text = stored
                onEditingFinished: if (text.trim() !== tab.host.journal.strategy) tab.host.request({ kind: "set_strategy", name: text })
            }
            Choice {
                readonly property var names: tab.host.journal.strategies.map(s => s.name)
                visible: names.length > 0
                implicitWidth: 170 * tab.u
                model: [{ value: "", text: Texts.t("strategy_none") }].concat(names.concat(names.includes(value) || !value ? [] : [value]).map(name => ({ value: name, text: name })))
                value: tab.host.journal.strategy
                onEdited: value => { strategy.text = value; tab.host.request({ kind: "set_strategy", name: value }); }
            }
        }
        RowLayout {
            spacing: 6 * tab.u
            TextLine { id: name; Layout.fillWidth: true; placeholderText: Texts.t("loot_name") }
            NumberInput { id: value; least: 0; implicitWidth: 84 * tab.u; implicitHeight: 27 * tab.u; placeholderText: "ex"; onEdited: number => value.value = number }
            ActionButton {
                text: Texts.t("add")
                enabled: name.text.trim() !== "" && value.value !== null
                onClicked: { tab.host.request({ kind: "add_loot", name: name.text.trim(), value: value.value }); name.clear(); value.value = null; value.show(); }
            }
        }
        Caption { Layout.fillWidth: true; text: Texts.t("loot_hint"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
    }

    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: tab.isOver ? "" : Texts.t("session_empty")
        model: {
            const line = (left, middle, right, shade, session) => ({ left: left, middle: middle, right: right, shade: shade ?? Theme.text, session: session ?? 0 });
            const rows = [];
            const part = (title, lines) => { if (lines.length) rows.push({ title: title }, ...lines); };
            part(Texts.t("map_history"), tab.session.runs.slice(0, 100).map(r => line(
                (r.name || r.area) + "  ·  " + Texts.t("level_n", r.level),
                (r.deaths ? Texts.t("deaths") + ": " + r.deaths + "  ·  " : "") + Texts.clock(r.seconds),
                r.loot ? tab.worth(r.loot) : "–", r.loot > 0 ? Theme.bright : r.loot < 0 ? Theme.bad : Theme.dim)));
            part(Texts.t("loot"), tab.session.entries.slice(0, 100).map(l => line((l.count > 1 ? l.count + "× " : "") + l.name, l.map, tab.worth(l.value), l.value < 0 ? Theme.bad : Theme.bright)));
            part(Texts.t("by_map"), tab.session.by_map.map(m => line(m.name, m.runs + "×  ·  ⌀ " + Texts.number(m.minutes) + " " + Texts.t("u_minutes"), "⌀ " + tab.worth(m.loot))));
            if (!tab.isOver)
                part(Texts.t("past"), tab.host.journal.past.map(p => line(Texts.moment(p.started) + (p.best ? "  ·  " + p.best : ""), (p.seconds === null ? "" : Texts.duration(p.seconds) + "  ·  ") + Texts.t("past_counts", [p.maps, p.deaths]), tab.worth(p.loot), Theme.text, p.started)));
            return rows;
        }
        delegate: Item {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width - 8 * tab.u
            height: (modelData.title ? 34 : 24) * tab.u
            readonly property bool opens: !tab.plain && !!modelData.session
            Rectangle { anchors.fill: parent; visible: row.opens && over.hovered; color: Theme.pointed }
            HoverHandler { id: over; enabled: row.opens; cursorShape: Qt.PointingHandCursor }
            TapHandler { enabled: row.opens; onTapped: tab.open(row.modelData.session) }
            Caption { anchors.bottom: parent.bottom; anchors.bottomMargin: 3 * tab.u; visible: !!row.modelData.title; text: row.modelData.title ?? ""; font.family: Theme.title; color: Theme.bright }
            RowLayout {
                visible: !row.modelData.title
                anchors { fill: parent; leftMargin: 8 * tab.u }
                spacing: 10 * tab.u
                Caption { Layout.fillWidth: true; text: row.modelData.left ?? ""; size: 14 }
                Caption { text: row.modelData.middle ?? ""; size: 13; color: Theme.dim }
                Caption { Layout.preferredWidth: 90 * tab.u; horizontalAlignment: Text.AlignRight; text: row.modelData.right ?? ""; size: 14; color: row.modelData.shade ?? Theme.text }
            }
        }
    }
    ActionButton { visible: tab.isOver; text: Texts.t("session_back"); onClicked: tab.open(null) }
    RowLayout {
        visible: !tab.isOver
        ActionButton { quiet: true; text: Texts.t("undo_loot"); enabled: tab.session.entries.length > 0; onClicked: tab.host.request({ kind: "undo_loot" }) }
        Item { Layout.fillWidth: true }
        ActionButton { text: Texts.t("end_session"); enabled: tab.seconds > 0 || tab.session.maps > 0 || tab.session.entries.length > 0; onClicked: tab.host.request({ kind: "end_session" }) }
    }
}
