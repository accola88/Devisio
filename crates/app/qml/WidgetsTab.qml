import QtQuick
import QtQuick.Layouts

/// What stays open over the game while the user plays.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    spacing: 8 * u

    Caption { Layout.fillWidth: true; text: Texts.t("widgets_explained"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
    Repeater {
        model: tab.host.widgets
        ColumnLayout {
            id: row
            required property string modelData
            readonly property var settings: tab.host.placed[modelData]
            spacing: 4 * tab.u
            RowLayout {
                spacing: 14 * tab.u
                Tick {
                    Layout.fillWidth: true
                    text: tab.host.titleOf(row.modelData)
                    checked: row.settings.shown
                    onToggled: tab.host.changeWidget(row.modelData, { shown: checked, hidden: false })
                }
                Tick {
                    visible: row.settings.shown && !["texts", "search"].includes(row.modelData)
                    text: Texts.t("locked")
                    checked: row.settings.locked
                    onToggled: tab.host.changeWidget(row.modelData, { locked: checked })
                    Hint { visible: parent.hovered; text: Texts.t("lock_hint") }
                }
                Dial {
                    visible: row.settings.shown
                    implicitWidth: 120 * tab.u
                    from: 0.3; to: 1; stepSize: 0.05
                    value: row.settings.opacity
                    Accessible.name: Texts.t("s_opacity")
                    onMoved: tab.host.changeWidget(row.modelData, { opacity: Math.round(value * 100) / 100 })
                    Hint { visible: parent.hovered; text: Texts.t("s_opacity") + " " + Math.round(parent.value * 100) + " %" }
                }
            }
            SettingRow {
                visible: row.settings.shown
                Layout.leftMargin: 23 * tab.u
                text: Texts.t("widget_key")
                ActionButton { quiet: true; visible: row.settings.key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.changeWidget(row.modelData, { key: "", hidden: false }) }
                HotkeyInput { implicitWidth: 120 * tab.u; value: row.settings.key; onEdited: value => tab.host.changeWidget(row.modelData, { key: value }) }
            }
            Caption {
                Layout.fillWidth: true
                Layout.leftMargin: 23 * tab.u
                visible: row.settings.shown && text !== ""
                text: tab.host.keyWarning(row.settings.key)
                size: 14
                color: Theme.warn
                wrapMode: Text.Wrap
            }
        }
    }
    Rule { Layout.fillWidth: true }
    SettingRow {
        text: Texts.t("s_widgets_key")
        HotkeyInput { value: tab.host.config.widgets_key; onEdited: value => tab.host.changed("widgets_key", value) }
        ActionButton { quiet: true; visible: tab.host.config.widgets_key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.changed("widgets_key", "") }
    }
    ActionButton { text: Texts.t("widgets_arrange"); onClicked: tab.host.arrangeWidgets() }
    Item { Layout.fillHeight: true }
}
