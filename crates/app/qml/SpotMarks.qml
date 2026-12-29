import QtQuick

/// The prices on the items of a Ritual or beside the rewards of an Expedition.
Item {
    id: marks
    /// What the engine found, see `SpotsView`.
    required property var found
    required property var quotes
    required property real u
    /// The prices lie at the top right of the items of a Ritual, and not at the bottom.
    required property bool atCorner
    readonly property bool isRitual: found.mode === "ritual"
    readonly property real unit: height
    readonly property var best: {
        // Among those whose number is known
        const worth = found.spots.map(s => s.quantity && s.id ? (quotes[s.id]?.price?.exalted ?? 0) * s.quantity : 0);
        const most = Math.max(0, ...worth);
        return worth.filter(w => w > 0).length > 1 ? worth.indexOf(most) : -1;
    }

    Repeater {
        model: marks.found.spots
        Item {
            id: spot
            required property var modelData
            required property int index
            readonly property var quote: marks.quotes[modelData.id] ?? null
            readonly property bool isBest: marks.best === index
            readonly property var price: quote?.price ? Texts.times(quote.price, modelData.quantity ?? 1, marks.quotes) : null
            readonly property string text: {
                if (modelData.state === "ask")
                    return "?";
                if (modelData.state === "unknown" || quote?.state === "none")
                    return "–";
                if (!price)
                    return "…";
                const amount = marks.isRitual ? Texts.brief(price) : Texts.price(price);
                return modelData.quantity === null ? Texts.t("each", amount) : amount;
            }
            readonly property color shade: !price ? Theme.dim : quote.reliability === "low" ? Theme.text : Theme.bright
            x: modelData.x * marks.unit
            y: modelData.y * marks.unit
            width: modelData.w * marks.unit
            height: modelData.h * marks.unit

            Rectangle {
                anchors.fill: parent
                visible: !marks.isRitual && spot.isBest
                color: "transparent"
                border { width: Math.max(1, Math.round(2 * marks.u)); color: Theme.bright }
            }
            Rectangle {
                /// Items get no frame, so the best one has a bright label.
                readonly property bool isLit: marks.isRitual && spot.isBest
                readonly property real side: spot.x + spot.width * 1.02
                // On the item, or beside the row while there is room
                x: marks.isRitual ? spot.width - width - 1 : side + width > marks.width ? -width - spot.width * 0.02 : spot.width * 1.02
                y: marks.isRitual ? (marks.atCorner ? 1 : spot.height - height - 1) : (spot.height - height) / 2
                width: marks.isRitual ? (marks.atCorner ? Math.min(spot.width - 2, label.implicitWidth + 6 * marks.u) : spot.width - 2) : label.implicitWidth + 12 * marks.u
                height: label.implicitHeight + 2
                visible: !(marks.isRitual && spot.modelData.state === "ask") || spot.height > 0
                color: isLit ? Qt.alpha(Theme.bright, 0.94) : Theme.shade
                border { width: marks.isRitual ? 0 : 1; color: spot.isBest ? Theme.bright : Theme.edge }
                Caption {
                    id: label
                    anchors.centerIn: parent
                    text: spot.text
                    font.bold: spot.price !== null
                    font.pixelSize: marks.isRitual ? Math.max(8, Math.min(marks.unit * 0.0175, (spot.width - 4) / Math.max(3, text.length) * 1.75))
                        : Math.max(10, 0.48 * Math.min(spot.height, 0.09 * spot.width))
                    elide: Text.ElideNone
                    color: parent.isLit ? Theme.ground : spot.shade
                }
            }
        }
    }
}
