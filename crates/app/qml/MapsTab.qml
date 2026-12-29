import QtQuick
import QtQuick.Layouts

/// How dangerous the user finds each waystone modifier, and what the maps gave.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property string profile: Theme.profiles[host.config.map_profile] ?? Theme.profiles[0]
    readonly property var own: host.config[profile]
    property string part: "danger"
    /// Empty for the usual rating.
    function rate(id: string, value: string) {
        const ratings = Object.assign({}, own);
        delete ratings[id];
        host.changed(profile, value ? Object.assign(ratings, { [id]: value }) : ratings);
    }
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
    SettingRow {
        visible: tab.part === "danger"
        text: Texts.t("k_map")
        HotkeyInput { value: tab.host.config.maps_key; onEdited: value => tab.host.changed("maps_key", value) }
        ActionButton { quiet: true; visible: tab.host.config.maps_key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.changed("maps_key", "") }
    }
    SettingRow {
        visible: tab.part === "danger"
        text: Texts.t("map_profile")
        Profiles { u: tab.u; value: tab.host.config.map_profile; onEdited: value => tab.host.changed("map_profile", value) }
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
            RowLayout {
                spacing: 0
                Repeater {
                    model: ["good", "fine", "careful", "avoid"]
                    Rectangle {
                        id: step
                        required property string modelData
                        readonly property bool isOwn: tab.own[row.modelData.id] === modelData
                        readonly property bool isUsual: !(row.modelData.id in tab.own) && row.modelData.usual === modelData
                        readonly property color shade: Theme.rating(modelData)
                        implicitWidth: 34 * tab.u
                        implicitHeight: 26 * tab.u
                        color: isOwn ? shade : over.hovered ? Theme.pointed : "transparent"
                        border { width: 1; color: isOwn || isUsual ? shade : Theme.edge }
                        Accessible.role: Accessible.RadioButton
                        Accessible.name: Texts.t(modelData)
                        Accessible.checked: isOwn || isUsual
                        HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: tab.rate(row.modelData.id, step.isOwn ? "" : step.modelData) }
                        Hint { visible: over.hovered; text: step.isOwn ? Texts.t("rating_off") : step.isUsual ? Texts.t("usual", Texts.t(step.modelData)) : Texts.t(step.modelData) }
                        Text {
                            anchors.centerIn: parent
                            text: ({ good: "★", fine: "✓", careful: "!", avoid: "✕" })[step.modelData]
                            textFormat: Text.PlainText
                            color: step.isOwn ? Theme.ground : step.isUsual ? step.shade : Theme.dim
                            font { bold: true; pixelSize: 14 * tab.u * Theme.textSize }
                        }
                    }
                }
            }
        }
    }
}
