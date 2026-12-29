import QtQuick
import QtQuick.Layouts

/// The user's own pictures, one of which can stay over the game.
ColumnLayout {
    id: tab
    required property var host
    readonly property real u: host.u
    readonly property var settings: host.config.pictures
    readonly property var files: host.pictures?.files ?? []
    spacing: 8 * u

    function change(field: string, value: var) {
        host.changed("pictures", Object.assign({}, settings, { [field]: value }));
    }

    Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; color: Theme.dim; size: 14; text: Texts.t("pictures_explained") }
    RowLayout {
        spacing: 8 * tab.u
        ActionButton {
            text: Texts.t("open_folder")
            onClicked: {
                tab.host.request({ kind: "pictures" });
                later.start();
            }
            // The first time the folder has to be made
            Timer { id: later; interval: 250; onTriggered: Qt.openUrlExternally(Texts.fileUrl(tab.host.pictures.folder)) }
        }
        ActionButton { quiet: true; text: Texts.t("look_again"); onClicked: tab.host.request({ kind: "pictures" }) }
        Item { Layout.fillWidth: true }
        Caption { text: Texts.t("s_picture_key"); color: Theme.dim; size: 14 }
        HotkeyInput { implicitWidth: 130 * tab.u; value: tab.settings.key || "–"; onEdited: value => tab.change("key", value) }
        ActionButton { quiet: true; visible: tab.settings.key !== ""; text: "✕"; Accessible.name: Texts.t("remove"); onClicked: tab.change("key", "") }
    }
    RowLayout {
        spacing: 10 * tab.u
        Choice {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            model: ["left", "center", "right"].map(v => ({ value: v, text: Texts.t(v) }))
            value: tab.settings.side
            onEdited: value => tab.change("side", value)
        }
        Choice {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            model: [30, 45, 60, 80, 100].map(v => ({ value: v, text: Texts.t("height_share", v) }))
            value: tab.settings.size
            onEdited: value => tab.change("size", value)
        }
        Choice {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            model: [0.5, 0.7, 0.9, 1].map(v => ({ value: v, text: Texts.t("opaque", Math.round(v * 100)) }))
            value: tab.settings.opacity
            onEdited: value => tab.change("opacity", value)
        }
    }
    GridView {
        id: grid
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        cellWidth: width / Math.max(1, Math.floor(width / (170 * tab.u)))
        cellHeight: 150 * tab.u
        model: tab.files
        Caption {
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 * tab.u }
            visible: grid.count === 0
            text: Texts.t("pictures_empty")
            color: Theme.dim
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignHCenter
        }
        delegate: Item {
            id: entry
            required property string modelData
            readonly property bool isShown: tab.host.picture === modelData
            width: grid.cellWidth
            height: grid.cellHeight
            Rectangle {
                anchors { fill: parent; margins: 4 * tab.u }
                color: hover.hovered ? Theme.pointed : Theme.sunken
                border { width: entry.isShown ? 2 : 1; color: entry.isShown ? Theme.bright : Theme.edge }
                activeFocusOnTab: true
                Accessible.role: Accessible.CheckBox
                Accessible.name: entry.modelData
                Accessible.checked: entry.isShown
                Keys.onSpacePressed: tap.tapped(null, 0)
                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { id: tap; onTapped: tab.host.showPicture(entry.isShown ? "" : entry.modelData) }
                Image {
                    anchors { left: parent.left; right: parent.right; top: parent.top; bottom: name.top; margins: 6 * tab.u }
                    source: Texts.fileUrl(tab.host.pictures.folder + "/" + entry.modelData)
                    sourceSize { width: 400; height: 400 }
                    asynchronous: true
                    fillMode: Image.PreserveAspectFit
                }
                Caption {
                    id: name
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 5 * tab.u }
                    horizontalAlignment: Text.AlignHCenter
                    text: entry.modelData.replace(/\.[^.]+$/, "")
                    size: 13
                    color: entry.isShown ? Theme.bright : Theme.text
                }
            }
        }
    }
}
