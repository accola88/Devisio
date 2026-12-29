import QtQuick
import QtQuick.Layouts

/// How the item differs from what the user wears. Belongs to the price window `win`.
ColumnLayout {
    required property var win
    spacing: 7 * win.u

    Repeater {
        model: win.insight?.compare ?? []
        Fold {
            id: comparison
            open: true
            required property var modelData
            readonly property int better: modelData.differences.filter(d => d.better).length
            text: Texts.t("against", modelData.name)
            summary: "▲ " + better + "  ▼ " + (modelData.differences.length - better)
            Repeater {
                model: comparison.modelData.differences
                RowLayout {
                    required property var modelData
                    Caption { Layout.fillWidth: true; text: parent.modelData.text; size: 14; color: Theme.stat }
                    Caption { text: Texts.number(parent.modelData.old) + " → " + Texts.number(parent.modelData.new); size: 14; color: parent.modelData.better ? Theme.good : Theme.bad }
                }
            }
            Caption {
                visible: comparison.modelData.totals.length > 0
                Layout.topMargin: 4 * win.u
                text: Texts.t(comparison.modelData.is_partial ? "gear_after" : "character_after")
                size: 13
                color: Theme.dim
            }
            Repeater {
                model: comparison.modelData.totals
                RowLayout {
                    id: total
                    required property var modelData
                    readonly property var m: modelData
                    // What is above the highest resistance changes nothing
                    readonly property bool isSame: m.cap !== null && Math.min(m.old, m.cap) === Math.min(m.new, m.cap)
                    readonly property bool isShort: m.needs !== null && m.new < m.needs && !comparison.modelData.is_partial
                    Caption { Layout.fillWidth: true; text: (total.m.is_estimate ? "≈ " : "") + Texts.t("g_" + total.m.kind); size: 14 }
                    Caption {
                        text: Texts.total(total.m.kind, total.m.old) + " → " + Texts.total(total.m.kind, total.m.new)
                            + (total.isShort ? "  (" + Texts.t("g_needs", Math.round(total.m.needs)) + ")" : "")
                        size: 14
                        color: total.isShort ? Theme.bad : total.isSame ? Theme.dim : total.m.better ? Theme.good : Theme.bad
                    }
                }
            }
        }
    }
}
