import QtQuick
import QtQuick.Window

/// What the user owned over time. Below the cursor it tells the amount at that time.
Item {
    id: chart
    /// Pairs of a time and an amount in Exalted Orbs, the oldest first.
    required property var points
    required property var divine
    readonly property real u: Window.window?.u ?? 1
    readonly property var amounts: points.map(p => p[1])
    readonly property real low: Math.min(...amounts)
    readonly property real high: Math.max(...amounts)
    readonly property real start: points[0]?.[0] ?? 0
    readonly property real time: Math.max(1, (points[points.length - 1]?.[0] ?? 0) - start)
    /// The step next to the cursor.
    readonly property var pointed: over.hovered && points.length > 1 ? points.reduce((best, p) => Math.abs(placeX(p) - over.point.position.x) < Math.abs(placeX(best) - over.point.position.x) ? p : best) : null
    function placeX(p: var): real { return line.x + edge + (p[0] - start) / time * (line.width - 2 * edge); }
    function placeY(p: var): real { return line.y + (high === low ? line.height / 2 : line.height - edge - (p[1] - low) / (high - low) * (line.height - 2 * edge)); }
    readonly property real edge: 4 * u
    function worth(value: real): string { return Texts.price(Texts.inDivines(value, divine)); }

    HoverHandler { id: over }
    Rectangle { anchors.fill: line; color: Theme.sunken; border { color: Theme.edge; width: 1 } }
    Canvas {
        id: line
        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: from.top; bottomMargin: 2 * chart.u }
        property var watched: [chart.points, Theme.style, width, height]
        onWatchedChanged: requestPaint()
        onPaint: {
            const pen = getContext("2d");
            pen.reset();
            if (chart.points.length < 2)
                return;
            const all = chart.points.map(p => [chart.placeX(p) - x, chart.placeY(p) - y]);
            const draw = () => all.forEach((p, i) => i ? pen.lineTo(p[0], p[1]) : pen.moveTo(p[0], p[1]));
            pen.beginPath();
            draw();
            pen.lineTo(all[all.length - 1][0], height);
            pen.lineTo(all[0][0], height);
            pen.closePath();
            const fill = pen.createLinearGradient(0, 0, 0, height);
            fill.addColorStop(0, String(Qt.alpha(Theme.gold, 0.35)));
            fill.addColorStop(1, String(Qt.alpha(Theme.gold, 0.02)));
            pen.fillStyle = fill;
            pen.fill();
            pen.beginPath();
            draw();
            pen.strokeStyle = Theme.gold;
            pen.lineWidth = 1.5 * chart.u;
            pen.lineJoin = "round";
            pen.stroke();
        }
    }
    Caption { anchors { left: line.left; top: line.top; margins: 5 * chart.u } visible: chart.high > chart.low; text: chart.worth(chart.high); size: 12; color: Theme.dim }
    Caption { anchors { left: line.left; bottom: line.bottom; margins: 5 * chart.u } visible: chart.high > chart.low; text: chart.worth(chart.low); size: 12; color: Theme.dim }
    Caption { id: from; anchors { left: parent.left; bottom: parent.bottom } text: chart.points.length ? Texts.moment(chart.start) : " "; size: 12; color: Theme.dim }
    Caption { anchors { right: parent.right; bottom: parent.bottom } text: Texts.t("now"); size: 12; color: Theme.dim }
    Rectangle {
        readonly property var at: chart.pointed ?? chart.points[chart.points.length - 1]
        visible: chart.points.length > 1
        x: at ? chart.placeX(at) - width / 2 : 0
        y: at ? chart.placeY(at) - height / 2 : 0
        width: 6 * chart.u
        height: width
        rotation: 45
        color: Theme.bright
        Hint { visible: chart.pointed !== null; delay: 0; text: chart.pointed ? chart.worth(chart.pointed[1]) + "  ·  " + Texts.moment(chart.pointed[0]) : "" }
    }
}
