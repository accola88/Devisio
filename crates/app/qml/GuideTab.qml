import QtQuick
import QtQuick.Layouts

/// The way through the campaign, the bosses of the endgame, or a guide of the user, with what is done.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var guide: host.guide
    readonly property var settings: host.config.guide
    readonly property var steps: guide?.steps ?? []
    readonly property bool hasBosses: guide?.has_bosses ?? false
    readonly property var rewards: steps.filter(s => s.reward !== null)
    readonly property var acts: [...new Set(steps.map(s => s.act))].filter(act => act > 0)
    /// Where the player is, or 0.
    readonly property int actNow: steps[guide?.now[0] ?? 0]?.act ?? 0
    /// The one the user looks at, or 0 to follow the player.
    property int act: 0
    readonly property int shownAct: acts.length < 2 ? 0 : acts.includes(act) ? act : acts.includes(actNow) ? actNow : acts[0]
    /// The areas of the act with their steps, in the order of the way. One can come twice.
    readonly property var places: {
        const all = [];
        steps.forEach((step, number) => {
            if (step.optional && !settings.optional || shownAct && step.act !== shownAct)
                return;
            const entry = Object.assign({ number: number }, step), last = all[all.length - 1];
            if (last && last.name === step.place && step.place)
                last.steps.push(entry);
            else
                all.push({ id: step.id, name: step.place, steps: [entry] });
        });
        return all;
    }
    /// The areas that the user opened or closed, by their first step.
    property var turned: ({})
    property string part: "steps"
    onHasBossesChanged: if (part === "rewards") part = "steps"
    spacing: 6 * u

    function change(field: string, value: var) {
        host.changed("guide", Object.assign({}, settings, { [field]: value }));
    }
    function isNow(place: var): bool { return place.steps.some(s => guide.now.includes(s.number)); }
    function isOpen(place: var): bool { return turned[place.id] ?? isNow(place); }
    function showNow() {
        const at = list.model.findIndex(row => row.group && isNow(row.group));
        if (at >= 0)
            list.positionViewAtIndex(at, ListView.Beginning);
    }

    RowLayout {
        spacing: 14 * tab.u
        Choice {
            implicitWidth: 170 * tab.u
            model: [{ value: "", text: Texts.t("guide_own") }, { value: "bosses", text: Texts.t("guide_bosses") }].concat((tab.guide?.files ?? []).map(name => ({ value: name, text: name.replace(/\.json$/, "") })))
            value: tab.settings.name
            onEdited: value => { list.place = 0; tab.act = 0; tab.turned = {}; tab.change("name", value); }
        }
        Choose { visible: !tab.hasBosses || tab.part !== "steps"; text: Texts.t(tab.hasBosses ? "bosses" : "guide_way"); current: tab.part === "steps"; onChosen: tab.part = "steps" }
        Choose {
            visible: tab.rewards.length > 0 && !tab.hasBosses
            text: Texts.t("guide_rewards_short") + "  " + tab.rewards.filter(s => s.done).length + "/" + tab.rewards.length
            current: tab.part === "rewards"
            onChosen: tab.part = "rewards"
        }
        Item { Layout.fillWidth: true }
        Choose { text: "⚙"; Accessible.name: Texts.t("guide_setup"); current: tab.part === "setup"; onChosen: tab.part = "setup"; HoverHandler { id: overSetup } Hint { visible: overSetup.hovered; text: Texts.t("guide_setup") } }
    }
    ColumnLayout {
        visible: !tab.host.config.read_log && tab.part === "steps"
        Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: Texts.t("guide_log"); size: 14; color: Theme.dim }
        ActionButton { text: Texts.t("log_allow"); onClicked: tab.host.changed("read_log", true) }
    }
    Loader {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: active
        active: tab.hasBosses && tab.part === "steps"
        sourceComponent: BossView { host: tab.host }
    }
    RowLayout {
        visible: tab.part === "steps" && !tab.hasBosses && tab.acts.length > 1
        spacing: 16 * tab.u
        Repeater {
            model: tab.acts
            Choose {
                required property int modelData
                text: Texts.t("act_n", modelData)
                current: tab.shownAct === modelData
                onChosen: { list.place = 0; tab.act = modelData; }
            }
        }
    }
    Rows {
        id: list
        visible: tab.part === "rewards" || tab.part === "steps" && !tab.hasBosses
        Layout.fillWidth: true
        Layout.fillHeight: true
        cacheBuffer: 2000
        Component.onCompleted: Qt.callLater(() => { tab.showNow(); place = contentY; })
        model: {
            if (tab.part === "rewards")
                return tab.rewards.filter(s => tab.settings.optional || !s.optional);
            const rows = [];
            for (const place of tab.places) {
                rows.push({ group: place });
                if (tab.isOpen(place))
                    rows.push(...place.steps);
            }
            return rows;
        }
        delegate: Rectangle {
            id: row
            required property var modelData
            readonly property var area: modelData.group ?? null
            readonly property var open: area?.steps.filter(s => !s.done) ?? []
            readonly property bool isNow: area ? tab.isNow(area) : tab.guide?.now.includes(modelData.number) ?? false
            width: ListView.view.width - 8 * tab.u
            height: line.implicitHeight + (area ? 12 : 8) * tab.u
            color: isNow && !area ? Theme.chosen : hover.hovered ? Theme.stripe : "transparent"
            HoverHandler { id: hover; cursorShape: row.area ? Qt.PointingHandCursor : Qt.ArrowCursor }
            TapHandler {
                enabled: row.area !== null
                onTapped: { list.place = list.contentY; tab.turned = Object.assign({}, tab.turned, { [row.area.id]: !tab.isOpen(row.area) }); }
            }
            Rectangle { visible: row.isNow; width: 2 * tab.u; height: parent.height; color: Theme.bright }
            RowLayout {
                id: line
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: (row.area || tab.part === "rewards" ? 8 : 28) * tab.u; rightMargin: 6 * tab.u }
                spacing: 10 * tab.u
                Caption { visible: row.area !== null; text: row.area && tab.isOpen(row.area) ? "▾" : "▸"; color: Theme.gold }
                Caption {
                    Layout.fillWidth: true
                    visible: row.area !== null
                    text: row.area ? row.area.name || Texts.t("guide_way") : ""
                    font.family: Theme.title
                    size: 14.5
                    color: row.isNow ? Theme.bright : row.open.length ? Theme.text : Theme.dim
                }
                // What the character keeps is worth to see without opening the area
                Caption {
                    visible: text !== ""
                    Layout.maximumWidth: 220 * tab.u
                    text: row.area ? row.area.steps.filter(s => s.reward !== null).map(s => "◆ " + s.reward).join("   ") : ""
                    size: 13
                    color: row.open.some(s => s.reward !== null) ? Theme.good : Theme.dim
                }
                Caption {
                    visible: row.area !== null
                    Layout.preferredWidth: 58 * tab.u
                    horizontalAlignment: Text.AlignRight
                    text: !row.area ? "" : row.open.length ? Texts.t("guide_open", row.open.length) : "✓"
                    size: 13
                    color: row.open.length ? Theme.dim : Theme.good
                }
                Tick {
                    visible: row.area === null
                    checked: row.modelData.done ?? false
                    Accessible.name: row.modelData.text ?? ""
                    onToggled: { list.place = list.contentY; tab.host.request({ kind: "guide_step", id: row.modelData.id, done: checked }); }
                }
                ColumnLayout {
                    visible: row.area === null
                    spacing: 0
                    Caption { Layout.fillWidth: true; visible: tab.part === "rewards"; text: row.area ? "" : row.modelData.place + (row.modelData.act ? "  ·  " + Texts.t("act_n", row.modelData.act) : ""); size: 13; color: Theme.dim }
                    Caption { Layout.fillWidth: true; visible: tab.part === "steps"; text: row.modelData.text ?? ""; wrapMode: Text.Wrap; size: 14.5; color: row.modelData.done ? Theme.dim : Theme.text }
                    Caption {
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: (row.modelData.reward ? "◆ " + row.modelData.reward : "") + (row.modelData.optional && tab.part === "steps" ? (row.modelData.reward ? "  ·  " : "") + Texts.t("optional") : "")
                        wrapMode: Text.Wrap
                        size: 13.5
                        color: row.modelData.reward && !row.modelData.done ? Theme.good : Theme.dim
                    }
                }
                ActionButton {
                    visible: row.area === null && tab.part === "steps" && hover.hovered && !row.isNow
                    quiet: true
                    text: Texts.t("guide_here")
                    hint: Texts.t("guide_here_hint")
                    onClicked: { list.place = list.contentY; tab.act = 0; tab.host.request({ kind: "guide_from", id: row.modelData.id }); }
                }
            }
        }
    }
    ColumnLayout {
        visible: tab.part === "setup"
        spacing: 8 * tab.u
        Tick { text: Texts.t("guide_optional"); checked: tab.settings.optional; onToggled: tab.change("optional", checked) }
        Tick { text: Texts.t("guide_over_game"); checked: tab.settings.over_game; onToggled: tab.change("over_game", checked) }
        SettingRow {
            text: Texts.t("s_guide_key")
            HotkeyInput { value: tab.settings.key; onEdited: value => tab.change("key", value) }
            ActionButton { quiet: true; visible: tab.settings.key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.change("key", "") }
        }
        SettingRow {
            text: Texts.t("guide_progress")
            ActionButton { text: Texts.t("guide_reset"); enabled: tab.steps.some(s => s.done); onClicked: tab.host.request({ kind: "guide_reset" }) }
        }
        Rule { Layout.fillWidth: true }
        Caption { Layout.fillWidth: true; text: Texts.t("guide_files"); size: 14; color: Theme.dim; wrapMode: Text.Wrap }
        RowLayout {
            spacing: 6 * tab.u
            TextLine { id: path; Layout.fillWidth: true; placeholderText: Texts.t("guide_path") }
            ActionButton { text: Texts.t("import"); enabled: path.text.trim() !== ""; onClicked: { tab.host.request({ kind: "import_guide", path: path.text }); path.clear(); } }
        }
        RowLayout {
            spacing: 6 * tab.u
            ActionButton { text: Texts.t("guide_export"); onClicked: tab.host.request({ kind: "export_guide" }) }
            ActionButton { text: Texts.t("open_folder"); enabled: tab.guide !== null; onClicked: Qt.openUrlExternally(Texts.fileUrl(tab.guide.folder)) }
        }
        Item { Layout.fillHeight: true }
    }
}
