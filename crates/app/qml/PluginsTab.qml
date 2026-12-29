import QtQuick
import QtQuick.Layouts

/// Programs from elsewhere that add something to Devisio, and what they say.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var all: host.plugins?.plugins ?? []
    spacing: 8 * u

    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; size: 14; color: Theme.dim; text: Texts.t("plugins_explained") }
    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; size: 14; color: Theme.warn; text: Texts.t("plugins_warning") }
    RowLayout {
        spacing: 6 * tab.u
        ActionButton { text: Texts.t("open_folder"); enabled: tab.host.plugins !== null; onClicked: Qt.openUrlExternally(Texts.fileUrl(tab.host.plugins.folder)) }
        ActionButton { text: Texts.t("look_again"); onClicked: tab.host.request({ kind: "read_plugins" }) }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 6 * tab.u
        hint: Texts.t("plugins_empty")
        model: tab.all
        delegate: Rectangle {
            id: row
            required property var modelData
            width: ListView.view.width - 8 * tab.u
            height: column.implicitHeight + 14 * tab.u
            color: Theme.sunken
            border { width: 1; color: Theme.edge }
            ColumnLayout {
                id: column
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 * tab.u }
                spacing: 3 * tab.u
                RowLayout {
                    Tick {
                        text: row.modelData.name
                        checked: row.modelData.wanted
                        enabled: row.modelData.problem !== "plugin_bad" || checked
                        onToggled: tab.host.changed("plugins", tab.host.config.plugins.filter(p => p !== row.modelData.id).concat(checked ? [row.modelData.id] : []))
                    }
                    Item { Layout.fillWidth: true }
                    Caption { visible: row.modelData.running; text: Texts.t("plugin_runs"); size: 13; color: Theme.good }
                }
                Caption { Layout.fillWidth: true; visible: text !== ""; text: row.modelData.about; wrapMode: Text.Wrap; size: 14 }
                Caption { Layout.fillWidth: true; visible: row.modelData.command !== ""; text: Texts.t("plugin_command", row.modelData.command); wrapMode: Text.WrapAnywhere; size: 13; color: Theme.dim }
                Caption { Layout.fillWidth: true; visible: row.modelData.problem !== ""; text: visible ? Texts.t(row.modelData.problem, row.modelData.detail) : ""; wrapMode: Text.Wrap; size: 14; color: Theme.warn }
                PluginRows { visible: rows.length > 0; Layout.topMargin: 4 * tab.u; rows: row.modelData.rows }
            }
        }
    }
}
