import QtQuick
import QtQuick.Window

/// Takes the next key combination as the hotkey.
Rectangle {
    id: input
    readonly property real u: Window.window?.u ?? 1
    property string value
    signal edited(string value)

    implicitWidth: 200 * u
    implicitHeight: 27 * u
    color: Theme.sunken
    border { color: activeFocus ? Theme.bright : Theme.edge; width: 1 }
    activeFocusOnTab: true

    Caption {
        anchors.centerIn: parent
        text: input.activeFocus ? Texts.t("s_press") : input.value
        color: input.activeFocus ? Theme.dim : Theme.bright
    }
    TapHandler { onTapped: input.forceActiveFocus() }
    Keys.onPressed: event => {
        const names = ({});
        names[Qt.Key_Space] = "Space";
        names[Qt.Key_Home] = "Home";
        names[Qt.Key_End] = "End";
        names[Qt.Key_Insert] = "Insert";
        names[Qt.Key_Delete] = "Delete";
        names[Qt.Key_PageUp] = "PageUp";
        names[Qt.Key_PageDown] = "PageDown";
        let key = names[event.key] ?? "";
        if (event.key >= Qt.Key_F1 && event.key <= Qt.Key_F24)
            key = "F" + (event.key - Qt.Key_F1 + 1);
        else if ((event.key >= Qt.Key_A && event.key <= Qt.Key_Z) || (event.key >= Qt.Key_0 && event.key <= Qt.Key_9))
            key = String.fromCharCode(event.key);
        event.accepted = event.key !== Qt.Key_Tab;
        if (event.key === Qt.Key_Escape)
            focus = false;
        if (!key)
            return;
        const held = [[Qt.ControlModifier, "Ctrl+"], [Qt.AltModifier, "Alt+"], [Qt.ShiftModifier, "Shift+"]];
        edited(held.map(([bit, name]) => event.modifiers & bit ? name : "").join("") + key);
        focus = false;
    }
}
