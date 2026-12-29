import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts

/// What stays open over the game while the user plays.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    spacing: 8 * u

    /// The session is one widget with a short and a full view, unless the user shows both.
    readonly property var names: host.widgets.filter(name => name === "overview" ? host.placed.overview.shown : name !== "session" || host.placed.session.shown || !host.placed.overview.shown)

    /// Shows the other view of the session with the same settings.
    function swap(from: string, to: string) {
        const { key, locked, opacity } = host.placed[from];
        host.changeWidget(from, { shown: false, key: "" });
        host.changeWidget(to, { shown: true, hidden: false, key: key, locked: locked, opacity: opacity });
    }

    // With many widgets the button below would leave the window
    Flickable {
        id: scroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.maximumHeight: contentHeight
        contentHeight: rows.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        Controls.ScrollBar.vertical: Controls.ScrollBar { policy: scroll.contentHeight > scroll.height + 1 ? Controls.ScrollBar.AlwaysOn : Controls.ScrollBar.AlwaysOff; contentItem: Rectangle { implicitWidth: 3 * tab.u; color: Theme.gold } }
        ColumnLayout {
            id: rows
            width: scroll.width - 10 * tab.u
            spacing: 8 * tab.u
            Repeater {
                model: tab.names
                ColumnLayout {
                    id: row
                    required property string modelData
                    readonly property var settings: tab.host.placed[modelData]
                    readonly property bool isSession: ["session", "overview"].includes(modelData)
                    spacing: 4 * tab.u
                    RowLayout {
                        spacing: 14 * tab.u
                        Tick {
                            Layout.fillWidth: true
                            text: row.isSession ? Texts.t("m_session") : tab.host.titleOf(row.modelData)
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
                    SettingRow {
                        visible: row.settings.shown && row.isSession
                        Layout.leftMargin: 23 * tab.u
                        text: Texts.t("widget_view")
                        Row {
                            spacing: 14 * tab.u
                            Repeater {
                                model: [["session", "view_short"], ["overview", "view_full"]]
                                Choose {
                                    required property var modelData
                                    text: Texts.t(modelData[1])
                                    current: row.modelData === modelData[0]
                                    onChosen: if (!tab.host.placed[modelData[0]].shown) tab.swap(row.modelData, modelData[0])
                                }
                            }
                        }
                    }
                    Repeater {
                        model: row.modelData === "stopwatch" && row.settings.shown ? [["stopwatch_key", "s_stopwatch_key"], ["reset_key", "s_reset_key"]] : []
                        SettingRow {
                            id: keyRow
                            required property var modelData
                            readonly property string key: tab.host.config.hud[modelData[0]]
                            function change(key: string) { tab.host.changed("hud", Object.assign({}, tab.host.config.hud, { [modelData[0]]: key })); }
                            Layout.leftMargin: 23 * tab.u
                            text: Texts.t(modelData[1])
                            ActionButton { quiet: true; visible: keyRow.key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: keyRow.change("") }
                            HotkeyInput { implicitWidth: 120 * tab.u; value: keyRow.key; onEdited: value => keyRow.change(value) }
                        }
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
