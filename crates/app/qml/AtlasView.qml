import QtQuick
import QtQuick.Layouts

/// All maps by their level and all fights against the great bosses, with deaths and times.
ColumnLayout {
    id: view
    required property var host
    readonly property real u: host.u
    readonly property var atlas: host.journal.atlas
    function worth(value: real): string { return value ? Texts.price(Texts.inDivines(value, host.market.divine)) : "–"; }
    function share(part: int, whole: int): string { return whole ? Math.round(part / whole * 100) + " %" : "–"; }
    spacing: 8 * u

    component Cell: Caption { Layout.preferredWidth: 58 * view.u; horizontalAlignment: Text.AlignRight; size: 14; color: Theme.dim }

    RowLayout {
        visible: view.atlas.maps > 0
        Figure { text: Texts.t("maps_run"); value: String(view.atlas.maps) }
        Figure { text: Texts.t("map_time"); value: Texts.number(view.atlas.seconds / 3600) + " " + Texts.t("u_hours") }
        Figure { text: Texts.t("map_average"); value: Texts.clock(view.atlas.seconds / Math.max(1, view.atlas.maps)) }
        Figure { text: Texts.t("deaths"); value: String(view.atlas.deaths); shade: view.atlas.deaths ? Theme.bad : Theme.text }
        Figure { text: Texts.t("without_death"); value: view.share(view.atlas.clean, view.atlas.maps) }
    }
    Rows {
        Layout.fillWidth: true
        Layout.fillHeight: true
        hint: Texts.t("atlas_empty")
        model: {
            const rows = [];
            if (view.atlas.levels.length)
                rows.push({ title: true, cells: [Texts.t("mapping"), Texts.t("maps_run"), Texts.t("deaths"), Texts.t("map_average"), Texts.t("per_map")] });
            for (const l of view.atlas.levels)
                rows.push({ title: false, cells: [Texts.t("level_n", l.level), l.runs, l.deaths, Texts.clock(l.seconds), view.worth(l.loot)], bad: l.deaths > 0 });
            if (view.atlas.bosses.length)
                rows.push({ title: true, cells: [Texts.t("bosses"), Texts.t("fights"), Texts.t("deaths"), Texts.t("map_average"), Texts.t("without_death")], hint: Texts.t("bosses_hint") });
            for (const b of view.atlas.bosses)
                rows.push({ title: false, cells: [b.name, b.fights, b.deaths, Texts.clock(b.seconds), view.share(b.clean, b.fights)], bad: b.deaths > 0 });
            return rows;
        }
        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width - 8 * view.u
            height: (modelData.title ? 38 : 28) * view.u
            color: !modelData.title && index % 2 ? Theme.stripe : "transparent"
            HoverHandler { id: over; enabled: !!row.modelData.hint }
            Hint { visible: over.hovered; text: row.modelData.hint ?? "" }
            RowLayout {
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 8 * view.u; bottomMargin: 5 * view.u }
                spacing: 8 * view.u
                Caption {
                    Layout.fillWidth: true
                    text: row.modelData.cells[0]
                    font.family: row.modelData.title ? Theme.title : Theme.body
                    size: row.modelData.title ? 14 : 15
                    color: row.modelData.title ? Theme.bright : Theme.text
                }
                Repeater {
                    model: 4
                    Cell {
                        required property int index
                        text: String(row.modelData.cells[index + 1])
                        size: row.modelData.title ? 13 : 14
                        color: row.modelData.title ? Theme.dim : index === 1 && row.modelData.bad ? Theme.bad : Theme.text
                    }
                }
            }
        }
    }
}
