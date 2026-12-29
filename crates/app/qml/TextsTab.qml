import QtQuick
import QtQuick.Layouts

/// The user's texts for the chat and the search fields of the game.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var texts: host.config.texts
    /// The number of the text that is changed now, or -1 for a new one.
    property int editing: -1
    spacing: 6 * u

    /// Those that the user does not have yet.
    readonly property var suggestions: host.suggestions.filter(s => !texts.some(t => t.text === s.text))

    function store() {
        const entry = { name: name.text.trim(), text: body.text.trim(), kind: kind.value, key: key.value };
        host.changed("texts", editing < 0 ? texts.concat(entry) : texts.map((t, i) => i === editing ? entry : t));
        stop();
    }

    function edit(index: int, entry: var) {
        editing = index;
        name.text = entry.name;
        body.text = entry.text;
        kind.value = entry.kind;
        key.value = entry.key;
    }

    function stop() {
        edit(-1, { name: "", text: "", kind: "search", key: "" });
    }

    Caption { Layout.fillWidth: true; text: Texts.t("texts_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
    SettingRow {
        text: Texts.t("s_texts_key")
        HotkeyInput { value: tab.host.config.texts_key; onEdited: value => tab.host.changed("texts_key", value) }
        ActionButton { quiet: true; visible: tab.host.config.texts_key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.changed("texts_key", "") }
    }
    Rule { Layout.fillWidth: true }
    RowLayout {
        spacing: 6 * tab.u
        TextLine { id: name; Layout.preferredWidth: 150 * tab.u; placeholderText: Texts.t("text_name") }
        TextLine { id: body; Layout.fillWidth: true; maximumLength: 250; placeholderText: Texts.t("text_body"); onAccepted: if (text.trim()) tab.store() }
        Caption { text: body.text.length + "/250"; size: 13; color: Theme.dim }
    }
    RowLayout {
        spacing: 6 * tab.u
        Choice {
            id: kind
            value: "search"
            model: ["search", "chat", "draft"].map(value => ({ value: value, text: Texts.t("kind_" + value) }))
            onEdited: chosen => value = chosen
        }
        Caption { text: Texts.t("text_key"); size: 14; color: Theme.dim }
        HotkeyInput { id: key; implicitWidth: 130 * tab.u; onEdited: pressed => value = pressed }
        ActionButton { quiet: true; visible: key.value !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: key.value = "" }
        Item { Layout.fillWidth: true }
        ActionButton { text: Texts.t(tab.editing < 0 ? "add" : "save"); enabled: body.text.trim() !== ""; onClicked: tab.store() }
        ActionButton { visible: tab.editing >= 0; quiet: true; text: "✕"; Accessible.name: Texts.t("close"); onClicked: tab.stop() }
    }
    Flow {
        Layout.fillWidth: true
        visible: tab.suggestions.length > 0
        spacing: 4 * tab.u
        Repeater {
            model: tab.suggestions
            ActionButton {
                required property var modelData
                quiet: true
                text: "+ " + modelData.text
                Accessible.name: Texts.t("add") + " " + modelData.text
                onClicked: tab.host.changed("texts", tab.texts.concat(modelData))
            }
        }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("texts_empty")
        model: tab.texts
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width - 8 * tab.u
            height: 34 * tab.u
            color: hover.hovered ? Theme.pointed : index % 2 ? Theme.stripe : "transparent"
            HoverHandler { id: hover }
            RowLayout {
                anchors { fill: parent; leftMargin: 8 * tab.u; rightMargin: 4 * tab.u }
                spacing: 8 * tab.u
                Caption { visible: row.modelData.name !== ""; Layout.preferredWidth: 110 * tab.u; text: row.modelData.name; color: Theme.bright }
                Caption { Layout.fillWidth: true; text: row.modelData.text; size: 14 }
                Caption { text: Texts.t("kind_" + row.modelData.kind) + (row.modelData.key ? "  ·  " + row.modelData.key : ""); size: 13; color: Theme.dim }
                ActionButton { quiet: true; text: Texts.t(tab.host.copied === row.modelData.text ? "copied" : "copy"); onClicked: tab.host.copy(row.modelData.text) }
                ActionButton { quiet: true; text: "✎"; Accessible.name: Texts.t("edit"); onClicked: tab.edit(row.index, row.modelData) }
                ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: { tab.stop(); tab.host.changed("texts", tab.texts.filter((t, i) => i !== row.index)); } }
            }
        }
    }
}
