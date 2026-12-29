import QtQuick
import QtQuick.Layouts
import QtQuick.Window

/// The first steps with Devisio, with the hotkeys the user has.
ColumnLayout {
    id: start
    required property var config
    readonly property real u: Window.window?.u ?? 1
    signal opened(string page)

    spacing: 10 * u
    Caption { Layout.fillWidth: true; text: Texts.t("start_title"); font.family: Theme.title; size: 18; color: Theme.bright; wrapMode: Text.Wrap }
    Caption { Layout.fillWidth: true; text: Texts.t("start_about"); color: Theme.dim; wrapMode: Text.Wrap }
    Repeater {
        model: [
            [start.config.price_check_key, "start_price", "keys"],
            [start.config.companion_key || "–", "start_companion", "keys"],
            [start.config.toggle_key, "start_toggle", "keys"],
            [start.config.stash.key, "start_stash", "stash"],
            [Texts.t("start_tray_key"), "start_tray", "display"]
        ]
        RowLayout {
            id: row
            required property var modelData
            Layout.fillWidth: true
            spacing: 14 * start.u
            Rectangle {
                Layout.preferredWidth: 104 * start.u
                Layout.alignment: Qt.AlignTop
                implicitHeight: 28 * start.u
                color: Theme.sunken
                border { width: 1; color: Theme.gold }
                Caption { anchors { fill: parent; margins: 3 * start.u } text: row.modelData[0] || "–"; font.bold: true; color: Theme.bright; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
            Caption { Layout.fillWidth: true; text: Texts.t(row.modelData[1]); wrapMode: Text.Wrap }
            ActionButton { quiet: true; text: Texts.t("start_change"); Accessible.name: Texts.t("start_change") + ": " + Texts.t("p_" + row.modelData[2]); onClicked: start.opened(row.modelData[2]) }
        }
    }
    Caption { Layout.fillWidth: true; Layout.topMargin: 4 * start.u; text: Texts.t("start_rules"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
}
