import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window

/// A list of `{ value, text }` to choose from.
ComboBox {
    id: choice
    readonly property real u: Window.window?.u ?? 1
    property var value
    signal edited(var value)

    implicitWidth: 200 * u
    implicitHeight: 27 * u
    textRole: "text"
    valueRole: "value"
    /// What the user chose is not in the list, such as a league that is over or a monitor that is off.
    readonly property bool isGone: Boolean(value) && !(model ?? []).some(entry => entry.value === value)
    currentIndex: isGone ? -1 : Math.max(0, (model ?? []).findIndex(entry => entry.value === value))
    displayText: isGone ? String(value) : currentText
    onActivated: index => { if (model[index].value !== value) edited(model[index].value); }
    HoverHandler { cursorShape: Qt.PointingHandCursor }

    /// The list can reach out of the part of the window that takes the mouse, so that window has to know.
    readonly property bool isUnfolded: popup.visible
    onIsUnfoldedChanged: if (Window.window?.isUnfolded !== undefined) Window.window.isUnfolded = isUnfolded
    Window.onVisibilityChanged: if (Window.visibility === Window.Hidden) popup.close()

    contentItem: Caption {
        leftPadding: 9 * u
        // The arrow lies there
        rightPadding: 20 * u
        text: choice.displayText
        verticalAlignment: Text.AlignVCenter
    }
    indicator: Caption {
        x: choice.width - width - 8 * u
        y: (choice.height - height) / 2
        text: "▾"
        color: Theme.gold
    }
    background: Rectangle {
        color: Theme.sunken
        border { color: choice.hovered || choice.visualFocus ? Theme.bright : Theme.edge; width: 1 }
    }
    delegate: ItemDelegate {
        id: entry
        required property var modelData
        required property int index
        width: choice.width
        height: 26 * choice.u
        // The usual ones leave no room for the text
        padding: 0
        leftPadding: 9 * choice.u
        highlighted: choice.highlightedIndex === index
        contentItem: Caption {
            text: entry.modelData.text
            color: entry.highlighted ? Theme.bright : Theme.text
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle { color: entry.highlighted ? Theme.chosen : Theme.raised }
    }
    popup: Popup {
        popupType: Popup.Item
        y: choice.height
        width: choice.width
        height: Math.min(contentItem.implicitHeight + 2, 240 * choice.u)
        padding: 1
        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: choice.popup.visible ? choice.delegateModel : null
            currentIndex: choice.highlightedIndex
        }
        background: Rectangle { color: Theme.raised; border { color: Theme.gold; width: 1 } }
    }
}
