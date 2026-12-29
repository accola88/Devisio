import QtQuick
import QtQuick.Layouts

/// The user's notes on several sheets. Each can stay open over the game.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var notes: host.journal.notes
    property int chosen: notes[0].id
    readonly property var note: notes.find(n => n.id === chosen) ?? notes[0]
    readonly property string widget: note.id === 1 ? "notes" : "notes" + note.id
    readonly property bool isPinned: host.placed[widget]?.shown ?? false
    /// The user pressed the button once, and the sheet is not empty.
    property bool isSure: false
    onNoteChanged: isSure = false
    spacing: 8 * u

    function save(changes: var) { host.request(Object.assign({ kind: "note", id: note.id }, changes)); }
    function choose(id: int) {
        // What is typed belongs to the sheet from before
        editor.store();
        name.store();
        chosen = id;
    }
    function add() {
        const id = notes.reduce((most, n) => Math.max(most, n.id), 0) + 1;
        editor.store();
        name.store();
        host.request({ kind: "note", id: id });
        chosen = id;
    }
    function drop() {
        if (note.text.trim() !== "" && !isSure) {
            isSure = true;
            return;
        }
        editor.store();
        if (isPinned)
            host.changeWidget(widget, { shown: false });
        host.request({ kind: "drop_note", id: note.id });
    }

    Flow {
        Layout.fillWidth: true
        spacing: 4 * tab.u
        Repeater {
            model: tab.notes
            ActionButton {
                required property var modelData
                readonly property bool isChosen: modelData.id === tab.note.id
                quiet: true
                checked: isChosen
                text: modelData.name || Texts.t("m_notes") + (modelData.id === 1 ? "" : " " + modelData.id)
                onClicked: tab.choose(modelData.id)
                Rectangle { visible: parent.isChosen; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Theme.gold }
            }
        }
        ActionButton { quiet: true; text: "+"; hint: Texts.t("note_add"); Accessible.name: Texts.t("note_add"); onClicked: tab.add() }
    }
    RowLayout {
        spacing: 4 * tab.u
        TextLine {
            id: name
            readonly property string stored: tab.note.name
            function store() { if (text.trim() !== stored) tab.save({ name: text.trim() }); }
            Layout.preferredWidth: 180 * tab.u
            maximumLength: 40
            placeholderText: Texts.t("note_name")
            Component.onCompleted: text = stored
            onStoredChanged: text = stored
            onEditingFinished: store()
        }
        Item { Layout.fillWidth: true }
        ActionButton { quiet: true; visible: tab.isPinned; text: Texts.t("widgets_arrange"); onClicked: tab.host.arrangeWidgets() }
        ActionButton {
            quiet: true
            visible: !tab.host.config.off.includes("widgets")
            text: Texts.t(tab.isPinned ? "unpin" : "pin")
            hint: Texts.t("pin_hint")
            onClicked: tab.host.changeWidget(tab.widget, { shown: !tab.isPinned, hidden: false })
        }
        ActionButton { quiet: true; text: Texts.t(tab.isSure ? "note_sure" : "remove"); onClicked: tab.drop() }
    }
    NoteEditor {
        id: editor
        Layout.fillWidth: true
        Layout.fillHeight: true
        notes: tab.note.text
        onStored: text => tab.save({ text: text })
    }
}
