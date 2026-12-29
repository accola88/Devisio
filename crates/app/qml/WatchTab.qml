import QtQuick
import QtQuick.Layouts

/// Items and searches the user wants to look at again, in folders. Each check is one click, never a timer.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    /// Only new when it changed, since each new list closes the row the user is writing in.
    property var all: []
    readonly property string latest: JSON.stringify(host.journal.watched)
    onLatestChanged: all = JSON.parse(latest)
    readonly property var folders: [...new Set(all.map(w => w.folder))].filter(f => f !== "").sort((a, b) => a.localeCompare(b))
    /// The folders the user closed.
    property var closed: []
    /// The number of the entry whose name and folder the user changes, or -1.
    property int editing: -1
    onAllChanged: editing = -1
    spacing: 6 * u

    component Chip: ActionButton { quiet: true }

    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("watch_empty")
        model: {
            const numbered = tab.all.map((entry, number) => ({ entry: entry, number: number }));
            const rows = [];
            for (const folder of tab.folders.concat("")) {
                const inside = numbered.filter(n => n.entry.folder === folder);
                // Without folders the list needs no titles
                if (inside.length && tab.folders.length)
                    rows.push({ folder: folder, count: inside.length });
                if (!tab.closed.includes(folder))
                    rows.push(...inside);
            }
            return rows;
        }
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            readonly property bool isTitle: modelData.entry === undefined
            readonly property var entry: modelData.entry ?? null
            readonly property bool isOpen: !isTitle && tab.editing === modelData.number
            readonly property real change: entry?.price && entry?.before ? (entry.price / entry.before - 1) * 100 : NaN
            width: ListView.view.width - 8 * tab.u
            height: column.implicitHeight + 8 * tab.u
            color: isTitle ? "transparent" : isOpen ? Theme.pointed : index % 2 ? Theme.stripe : "transparent"
            ColumnLayout {
                id: column
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 8 * tab.u; rightMargin: 4 * tab.u }
                spacing: 4 * tab.u
                Caption {
                    visible: row.isTitle
                    Layout.fillWidth: true
                    text: row.isTitle ? (tab.closed.includes(row.modelData.folder) ? "▸ " : "▾ ") + (row.modelData.folder || Texts.t("no_folder")) + "  (" + row.modelData.count + ")" : ""
                    font.family: Theme.title
                    size: 14
                    color: Theme.bright
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: { const name = row.modelData.folder; tab.closed = tab.closed.includes(name) ? tab.closed.filter(f => f !== name) : tab.closed.concat(name); } }
                }
                RowLayout {
                    visible: !row.isTitle
                    spacing: 10 * tab.u
                    ColumnLayout {
                        spacing: 0
                        HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: tab.host.request({ kind: "open_watched", index: row.modelData.number }) }
                        Caption { Layout.fillWidth: true; text: row.entry?.name ?? ""; color: over.hovered ? Theme.bright : Theme.text }
                        Caption { Layout.fillWidth: true; text: row.entry ? row.entry.league + "  ·  " + Texts.moment(row.entry.time) : ""; size: 13; color: Theme.dim }
                    }
                    Caption { visible: !isNaN(row.change); text: Texts.change(row.change); color: Theme.trend(row.change); size: 14 }
                    Caption { text: !row.entry || row.entry.price === null ? "–" : (row.entry.is_rough ? "≈ " : "") + Texts.price(Texts.inDivines(row.entry.price, tab.host.market.divine)); color: Theme.bright }
                    ActionButton { text: Texts.t("recheck"); onClicked: tab.host.request({ kind: "recheck", index: row.modelData.number }) }
                    ActionButton { quiet: true; text: "✎"; Accessible.name: Texts.t("edit"); onClicked: tab.editing = row.isOpen ? -1 : row.modelData.number }
                    ActionButton { quiet: true; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.host.request({ kind: "unwatch", index: row.modelData.number }) }
                }
                Loader {
                    Layout.fillWidth: true
                    active: row.isOpen
                    visible: active
                    sourceComponent: ColumnLayout {
                        spacing: 4 * tab.u
                        function save() { tab.host.request({ kind: "sort_watched", index: row.modelData.number, name: name.text, folder: folder.text }); }
                        RowLayout {
                            spacing: 6 * tab.u
                            TextLine { id: name; Layout.fillWidth: true; placeholderText: Texts.t("text_name"); text: row.entry?.name ?? ""; onAccepted: parent.parent.save(); Component.onCompleted: forceActiveFocus() }
                            TextLine { id: folder; Layout.preferredWidth: 170 * tab.u; placeholderText: Texts.t("folder"); text: row.entry?.folder ?? ""; onAccepted: parent.parent.save() }
                            ActionButton { text: Texts.t("save"); onClicked: parent.parent.save() }
                        }
                        Flow {
                            Layout.fillWidth: true
                            visible: tab.folders.length > 0
                            Repeater {
                                model: tab.folders
                                Chip { required property string modelData; text: "▸ " + modelData; onClicked: folder.text = modelData }
                            }
                        }
                    }
                }
            }
        }
    }
    Caption { Layout.fillWidth: true; visible: tab.all.length > 0; text: Texts.t("watch_explained"); size: 13; color: Theme.dim; wrapMode: Text.Wrap }
}
