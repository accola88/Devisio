import QtQuick
import QtQuick.Layouts

/// Finds anything that is traded by its name, without having it.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var things: host.found?.text === search.text ? host.found.things : []
    readonly property bool hasGems: things.some(t => t.kind === "gem")
    spacing: 6 * u

    function subject(thing: var): var {
        return thing.kind === "gem" && level.value ? Object.assign({}, thing.subject, { level: Math.round(level.value) }) : thing.subject;
    }

    // The only thing in QML that can read a copied text, and only for a key or a click of the user
    TextEdit { id: clipboard; visible: false; textFormat: TextEdit.PlainText }

    /// Checks the price of a copied item, and searches for any other text.
    function paste() {
        clipboard.clear();
        clipboard.paste();
        const text = clipboard.text.trim();
        if (text.includes("\n"))
            host.request({ kind: "check_text", text: text });
        else if (text !== "")
            search.text = text;
    }

    RowLayout {
        spacing: 8 * tab.u
        TextLine {
            id: search
            Layout.fillWidth: true
            placeholderText: Texts.t("search_things")
            onTextChanged: later.restart()
            Keys.onPressed: event => {
                if (event.matches(StandardKey.Paste)) {
                    event.accepted = true;
                    tab.paste();
                }
            }
            Component.onCompleted: { text = tab.host.found?.text ?? ""; forceActiveFocus(); }
            Timer { id: later; interval: 150; onTriggered: tab.host.request({ kind: "find", text: search.text }) }
        }
        ActionButton { quiet: true; text: Texts.t("paste_item"); hint: Texts.t("paste_hint"); onClicked: tab.paste() }
        Caption { visible: tab.hasGems; text: Texts.t("gem") + " " + Texts.t("min"); size: 14; color: Theme.dim }
        NumberInput { id: level; visible: tab.hasGems; least: 1; implicitHeight: 27 * tab.u; onEdited: number => value = number }
    }
    RowLayout {
        visible: search.text.trim() === "" && tab.host.recent.length > 0
        Caption { Layout.fillWidth: true; text: Texts.t("recent"); font.family: Theme.title; size: 16; color: Theme.bright }
        ActionButton { quiet: true; text: Texts.t("recent_forget"); onClicked: tab.host.request({ kind: "forget_recent" }) }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: search.text.trim() === ""
        hint: Texts.t("recent_empty")
        model: tab.host.recent
        delegate: RecentRow {
            required property var modelData
            width: ListView.view.width - 8 * tab.u
            item: modelData
            onOpened: tab.host.request({ kind: "check_text", text: modelData.text })
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: search.text.trim() !== ""
        hint: search.text.trim() !== "" && !later.running ? Texts.t("no_such_thing") : ""
        model: tab.things
        delegate: FoundRow {
            required property var modelData
            width: ListView.view.width - 8 * tab.u
            thing: modelData.kind === "gem" && level.value
                ? Object.assign({}, modelData, { subject: tab.subject(modelData), id: modelData.id + " @ " + Math.round(level.value) }) : modelData
            onOpened: tab.host.request({ kind: "check_thing", subject: tab.subject(modelData) })
            onAsked: tab.host.request({ kind: "quote", subjects: [tab.subject(modelData)] })
        }
    }
}
