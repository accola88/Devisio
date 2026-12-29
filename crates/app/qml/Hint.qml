import QtQuick
import QtQuick.Controls.Basic

/// A short explanation next to what the cursor rests on.
ToolTip {
    id: hint
    delay: 400
    popupType: Popup.Item
    contentWidth: Math.min(contentItem.implicitWidth, 330 * contentItem.u)
    contentItem: Caption { text: hint.text; size: 14; wrapMode: Text.Wrap }
    background: Rectangle { color: Theme.raised; border { color: Theme.gold; width: 1 } }
}
