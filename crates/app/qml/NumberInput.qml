import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

/// A number that can be empty, which is `null`.
TextField {
    id: field
    readonly property real u: Window.window?.u ?? 1
    /// False in a window that cannot get the keyboard.
    readonly property bool canType: Window.window?.canType ?? true
    property var value: null
    property real least: -Infinity
    /// Shown inside at the right edge, so that fields with different units stay in line.
    property string unit
    signal edited(var value)

    implicitWidth: (unit ? 88 : 58) * u
    implicitHeight: 23 * u
    padding: 0
    rightPadding: unit ? 32 * u : 0
    horizontalAlignment: Text.AlignHCenter
    verticalAlignment: Text.AlignVCenter
    color: Theme.bright
    placeholderTextColor: Theme.edge
    // The wheel still changes the number where the keyboard cannot
    readOnly: !canType
    activeFocusOnPress: canType
    selectByMouse: canType
    selectionColor: Theme.gold
    font { family: Theme.body; pixelSize: 15 * u * Theme.textSize; features: ({ lnum: 1 }) }
    validator: RegularExpressionValidator { regularExpression: /-?\d{0,7}([.,]\d{0,2})?/ }
    background: Rectangle {
        color: Theme.sunken
        border { color: field.activeFocus ? Theme.bright : Theme.edge; width: 1 }
    }

    Caption {
        anchors { right: parent.right; rightMargin: 7 * field.u; verticalCenter: parent.verticalCenter }
        visible: field.unit !== ""
        text: field.unit
        size: 14
        color: Theme.dim
    }

    function show() {
        text = value === null || value === undefined ? "" : written(value);
    }
    function written(number: real): string { return String(Math.round(number * 100) / 100).replace(".", Texts.region.decimalPoint); }
    /// Another number came while the user was in the field.
    property bool isBehind: false
    onValueChanged: if (activeFocus) isBehind = true; else show()
    onActiveFocusChanged: if (!activeFocus && isBehind) { isBehind = false; show(); }
    Component.onCompleted: show()
    onPressed: if (canType) Window.window.typing = true
    onTextEdited: {
        const number = parseFloat(text.replace(",", "."));
        edited(isNaN(number) ? null : Math.max(least, number));
    }
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        cursorShape: field.canType ? Qt.IBeamCursor : Qt.SizeVerCursor
        onWheel: wheel => {
            // Otherwise the wheel scrolls the window
            wheel.accepted = (field.activeFocus || !field.canType) && wheel.angleDelta.y !== 0;
            if (!wheel.accepted)
                return;
            // Without setting `value`, which would no longer follow the item
            const number = Math.max(field.least, (parseFloat(field.text.replace(",", ".")) || 0) + Math.sign(wheel.angleDelta.y));
            field.text = field.written(number);
            field.edited(number);
        }
    }
}
