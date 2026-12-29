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
    readonly property var rewards: steps.filter(s => s.reward !== null)
    readonly property var shown: steps.map((s, i) => Object.assign({ number: i }, s)).filter(s => settings.optional || !s.optional)
    property string part: "steps"
    spacing: 6 * u

    function change(field: string, value: var) {
        host.changed("guide", Object.assign({}, settings, { [field]: value }));
    }
    function showNow() {
        const at = list.model.findIndex(row => row.number === tab.guide?.now[0]);
        if (at >= 0)
            list.positionViewAtIndex(at, ListView.Center);
    }

    RowLayout {
        spacing: 8 * tab.u
        Choice {
            implicitWidth: 170 * tab.u
            model: [{ value: "", text: Texts.t("guide_own") }, { value: "bosses", text: Texts.t("guide_bosses") }].concat((tab.guide?.files ?? []).map(name => ({ value: name, text: name.replace(/\.json$/, "") })))
            value: tab.settings.name
            onEdited: value => { list.place = 0; tab.change("name", value); }
        }
        Choice {
            Layout.fillWidth: true
            model: [["steps", "guide_steps"], ["rewards", "guide_rewards"], ["setup", "guide_setup"]].map(([value, text]) => ({ value: value, text: Texts.t(text) }))
            value: tab.part
            onEdited: value => tab.part = value
        }
        Caption { visible: tab.rewards.length > 0; text: Texts.t("guide_count", [tab.rewards.filter(s => s.done).length, tab.rewards.length]); size: 14; color: Theme.dim }
    }
    ColumnLayout {
        visible: !tab.host.config.read_log && tab.part === "steps"
        Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; text: Texts.t("guide_log"); size: 14; color: Theme.dim }
        ActionButton { text: Texts.t("log_allow"); onClicked: tab.host.changed("read_log", true) }
    }
    Caption { Layout.fillWidth: true; visible: tab.part === "steps" && text !== ""; text: tab.guide?.about ?? ""; size: 13; color: Theme.dim; wrapMode: Text.Wrap }
    Rows {
        id: list
        visible: tab.part !== "setup"
        Layout.fillWidth: true
        Layout.fillHeight: true
        cacheBuffer: 2000
        // Kept when a tick changes the model
        property real place: 0
        onModelChanged: Qt.callLater(() => list.contentY = Math.max(0, Math.min(place, contentHeight - height)))
        onMovementEnded: place = contentY
        onContentYChanged: if (moving) place = contentY
        Component.onCompleted: Qt.callLater(() => { tab.showNow(); place = contentY; })
        model: {
            const rows = [];
            let act = 0;
            for (const step of tab.part === "rewards" ? tab.shown.filter(s => s.reward !== null) : tab.shown) {
                if (step.act !== act && step.act > 0)
                    rows.push({ title: Texts.t("act_n", step.act) });
                act = step.act;
                rows.push(step);
            }
            return rows;
        }
        delegate: Rectangle {
            id: row
            required property var modelData
            readonly property bool isTitle: modelData.title !== undefined
            readonly property bool isNow: !isTitle && (tab.guide?.now.includes(modelData.number) ?? false)
            width: ListView.view.width - 8 * tab.u
            height: line.implicitHeight + (isTitle ? 14 : 8) * tab.u
            color: isNow ? Theme.chosen : hover.hovered && !isTitle ? Theme.stripe : "transparent"
            HoverHandler { id: hover }
            Rectangle { visible: row.isNow; width: 2 * tab.u; height: parent.height; color: Theme.bright }
            RowLayout {
                id: line
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 8 * tab.u }
                spacing: 10 * tab.u
                Caption { visible: row.isTitle; text: row.modelData.title ?? ""; font.family: Theme.title; size: 16; color: Theme.bright }
                Tick {
                    visible: !row.isTitle
                    checked: row.modelData.done ?? false
                    Accessible.name: row.modelData.text ?? ""
                    onToggled: { list.place = list.contentY; tab.host.request({ kind: "guide_step", id: row.modelData.id, done: checked }); }
                }
                ColumnLayout {
                    visible: !row.isTitle
                    spacing: 0
                    Caption {
                        Layout.fillWidth: true
                        text: (row.modelData.place ?? "") + (row.modelData.optional ? "  ·  " + Texts.t("optional") : "")
                        size: 13
                        color: Theme.dim
                    }
                    Caption { Layout.fillWidth: true; visible: tab.part === "steps"; text: row.modelData.text ?? ""; wrapMode: Text.Wrap; size: 14.5; color: row.modelData.done ? Theme.dim : Theme.text }
                    Caption { Layout.fillWidth: true; visible: !!row.modelData.reward; text: "◆ " + (row.modelData.reward ?? ""); wrapMode: Text.Wrap; size: 14; color: row.modelData.done ? Theme.dim : Theme.good }
                }
                ActionButton {
                    visible: !row.isTitle && tab.part === "steps" && hover.hovered && !row.isNow
                    quiet: true
                    text: Texts.t("guide_here")
                    hint: Texts.t("guide_here_hint")
                    onClicked: { list.place = list.contentY; tab.host.request({ kind: "guide_from", id: row.modelData.id }); }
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
