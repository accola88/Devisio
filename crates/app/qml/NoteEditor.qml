import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

/// The user's notes. They store themselves, and several editors of the same notes stay in step.
ScrollView {
    id: editor
    readonly property real u: Window.window?.u ?? 1
    /// The stored notes.
    required property string notes
    property bool readOnly: false
    /// Without a background of its own.
    property bool plain: false
    property real size: 16
    readonly property bool typing: area.activeFocus
    signal stored(string text)

    // What the user wrote since the last time is newer than any news
    onNotesChanged: if (!later.running && area.text !== notes) take()

    function take() {
        const at = area.cursorPosition;
        area.text = notes;
        area.cursorPosition = Math.min(at, area.length);
    }
    function store() {
        later.stop();
        if (area.text !== notes)
            stored(area.text);
    }

    TextArea {
        id: area
        readOnly: editor.readOnly
        padding: (editor.plain ? 0 : 6) * editor.u
        color: Theme.text
        placeholderText: Texts.t("notes_hint")
        placeholderTextColor: Theme.dim
        selectionColor: Theme.gold
        selectByMouse: true
        wrapMode: TextArea.Wrap
        textFormat: TextEdit.PlainText
        font { family: Theme.body; pixelSize: editor.size * editor.u * Theme.textSize }
        background: Rectangle { visible: !editor.plain; color: Theme.sunken; border { color: area.activeFocus ? Theme.gold : Theme.edge; width: 1 } }
        Component.onCompleted: text = editor.notes
        onTextChanged: if (text !== editor.notes) later.restart()
        onActiveFocusChanged: if (!activeFocus) editor.store()
        // Also what was typed just before the tab changed
        Component.onDestruction: if (later.running) editor.stored(text)
        Timer { id: later; interval: 800; onTriggered: editor.store() }
    }
}
