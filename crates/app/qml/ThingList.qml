import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// Some things with their prices, and a button that asks for all of them.
ColumnLayout {
    id: list
    required property var things
    readonly property real u: Window.window?.u ?? 1
    readonly property var quotes: Window.window?.quotes ?? {}
    readonly property var unknown: things.filter(t => !quotes[t.id])
    signal request(var request)

    Layout.fillWidth: true
    spacing: 0
    Repeater {
        model: list.things
        ThingRow {
            required property var modelData
            thing: modelData
            onOpened: list.request({ kind: "check_thing", subject: modelData.subject })
            onAsked: list.request({ kind: "quote", subjects: [modelData.subject] })
        }
    }
    ActionButton {
        Layout.alignment: Qt.AlignRight
        visible: list.unknown.length > 1
        quiet: true
        text: Texts.t("get_all_prices", list.unknown.length)
        onClicked: list.request({ kind: "quote", subjects: list.unknown.map(t => t.subject) })
    }
}
