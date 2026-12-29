import QtQuick
import QtQuick.Layouts

/// The experience in each area, and what the line over the game shows of it.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var hud: host.config.hud
    readonly property var session: host.journal.session
    spacing: 8 * u

    function change(field: string, value: var) {
        host.changed("hud", Object.assign({}, hud, { [field]: value }));
    }

    Caption { text: Texts.t("level_help"); font.family: Theme.title; size: 16; color: Theme.bright }
    ColumnLayout {
        visible: !tab.host.config.read_log
        Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: Texts.t("log_explained"); color: Theme.dim }
        ActionButton { text: Texts.t("log_allow"); onClicked: tab.host.changed("read_log", true) }
    }
    Caption {
        Layout.fillWidth: true
        visible: tab.host.config.read_log
        wrapMode: Text.Wrap
        text: tab.session.character ? tab.session.character[0] + " " + Texts.t("level_n", tab.session.character[1]) : Texts.t("no_character")
    }
    SettingRow {
        visible: tab.host.config.read_log && (tab.session.characters.length > 1 || tab.hud.character !== "")
        text: Texts.t("s_character")
        Choice {
            readonly property var names: tab.session.characters.concat(tab.session.characters.includes(tab.hud.character) ? [] : [tab.hud.character]).filter(name => name !== "")
            model: [{ value: "", text: Texts.t("automatic") }].concat(names.map(name => ({ value: name, text: name })))
            value: tab.hud.character
            onEdited: value => tab.change("character", value)
        }
    }
    Grid {
        visible: tab.session.table.length > 0
        columns: 8
        spacing: 4 * tab.u
        Repeater {
            model: tab.session.table
            Rectangle {
                id: cell
                required property var modelData
                readonly property bool isHere: tab.session.place?.level === modelData[0]
                width: 66 * tab.u
                height: 42 * tab.u
                color: Theme.sunken
                border { width: isHere ? 2 : 1; color: isHere ? Theme.bright : Theme.edge }
                Column {
                    anchors.centerIn: parent
                    Caption { anchors.horizontalCenter: parent.horizontalCenter; text: Texts.t("area_n", cell.modelData[0]); size: 12; color: Theme.dim }
                    Caption {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: Texts.estimate(cell.modelData[1], cell.modelData[0]) + " %"
                        color: cell.modelData[1] >= 99.5 ? Theme.good : cell.modelData[1] >= 80 ? Theme.warn : Theme.bad
                    }
                }
            }
        }
    }
    Rule { Layout.fillWidth: true }

    Caption { text: Texts.t("over_the_game"); font.family: Theme.title; size: 16; color: Theme.bright }
    Tick { text: Texts.t("hud_shows_experience"); checked: tab.hud.experience; onToggled: tab.change("experience", checked) }
    SettingRow {
        text: Texts.t("s_side")
        Choice {
            model: ["left", "center", "right"].map(side => ({ value: side, text: Texts.t(side) }))
            value: tab.hud.side
            onEdited: value => tab.change("side", value)
        }
    }
    Item { Layout.fillHeight: true }
}
