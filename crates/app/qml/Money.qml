import QtQuick
import QtQuick.Window

/// An amount with the picture of its currency, or with its name as long as the picture is missing.
Row {
    id: money
    /// A price, in place of `amount` and `kind`.
    property var price: null
    property real amount: price ? Texts.coins(price)[0] : 0
    property string kind: price ? Texts.coins(price)[1] : ""
    /// Stands before the number, such as `≈`.
    property string sign
    property real size: 15
    property bool bold: false
    property color color: Theme.text
    readonly property real u: Window.window?.u ?? 1

    spacing: size * 0.22 * u
    Accessible.role: Accessible.StaticText
    Accessible.name: number.text + " " + Texts.currency(kind)
    Caption {
        id: number
        anchors.verticalCenter: parent.verticalCenter
        text: (money.sign ? money.sign + " " : "") + (money.kind ? Texts.amount(money.amount) : "–")
        size: money.size
        font.bold: money.bold
        color: money.color
    }
    Coin { id: coin; visible: money.kind !== ""; kind: money.kind; size: money.size * 1.45; anchors.verticalCenter: parent.verticalCenter }
    Caption { anchors.verticalCenter: parent.verticalCenter; visible: coin.visible && coin.isDrawn; text: Texts.currency(money.kind); size: money.size; font.bold: money.bold; color: money.color }
}
