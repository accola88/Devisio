import QtQuick
import QtQuick.Layouts

/// How dangerous the user finds each waystone modifier, and what the maps gave.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var own: host.config.map_ratings
    property string part: "danger"
    spacing: 8 * u

    Choice {
        Layout.fillWidth: true
        model: [{ value: "danger", text: Texts.t("maps_danger") }, { value: "yield", text: Texts.t("maps_yield") }, { value: "atlas", text: Texts.t("maps_atlas") }, { value: "strategies", text: Texts.t("maps_strategies") }]
        value: tab.part
        onEdited: value => tab.part = value
    }
    Loader {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: active
        active: tab.part === "yield"
        sourceComponent: YieldView { host: tab.host }
    }
    Loader {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: active
        active: tab.part === "atlas"
        sourceComponent: AtlasView { host: tab.host }
    }
    Loader {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: active
        active: tab.part === "strategies"
        sourceComponent: StrategyView { host: tab.host }
    }
    Caption {
        visible: tab.part === "danger"
        Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.dim; size: 14; text: Texts.t("maps_explained") }
    SettingRow {
        visible: tab.part === "danger"
        text: Texts.t("k_map")
        HotkeyInput { value: tab.host.config.maps_key; onEdited: value => tab.host.changed("maps_key", value) }
        ActionButton { quiet: true; visible: tab.host.config.maps_key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.changed("maps_key", "") }
    }
    TextLine { id: search; visible: tab.part === "danger"; Layout.fillWidth: true; placeholderText: Texts.t("search_mods") }
    Rows {
        visible: tab.part === "danger"
        Layout.fillWidth: true
        Layout.fillHeight: true
        model: tab.host.market.ratings.filter(r => r.text.toLowerCase().includes(search.text.trim().toLowerCase()))
        delegate: RowLayout {
            id: row
            required property var modelData
            width: ListView.view.width - 8 * tab.u
            height: Math.max(36 * tab.u, text.implicitHeight + 6 * tab.u)
            spacing: 10 * tab.u
            Caption { id: text; Layout.fillWidth: true; Layout.leftMargin: 8 * tab.u; wrapMode: Text.Wrap; text: row.modelData.text; color: Theme.rating(tab.own[row.modelData.id] ?? row.modelData.usual); size: 14 }
            Choice {
                implicitWidth: 190 * tab.u
                model: [{ value: "", text: Texts.t("usual", Texts.t(row.modelData.usual)) }].concat(["fine", "careful", "avoid"].map(v => ({ value: v, text: Texts.t(v) })))
                value: tab.own[row.modelData.id] ?? ""
                onEdited: value => {
                    const ratings = Object.assign({}, tab.own);
                    delete ratings[row.modelData.id];
                    tab.host.changed("map_ratings", value ? Object.assign(ratings, { [row.modelData.id]: value }) : ratings);
                }
            }
        }
    }
}
