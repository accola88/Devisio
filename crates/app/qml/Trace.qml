import QtQuick
import QtQuick.Window

/// A price over time, as a small line. `points` are pairs of a time and a price, the oldest first.
Canvas {
    id: trace
    property var points: []
    property color line: Theme.gold
    readonly property real u: Window.window?.u ?? 1

    implicitWidth: 120 * u
    implicitHeight: 30 * u
    onPointsChanged: requestPaint()
    onLineChanged: requestPaint()
    onPaint: {
        const pen = getContext("2d");
        pen.reset();
        if (points.length < 2)
            return;
        const prices = points.map(p => p[1]);
        const low = Math.min(...prices), high = Math.max(...prices);
        const start = points[0][0], time = Math.max(1, points[points.length - 1][0] - start);
        const edge = 2 * u;
        const x = p => edge + (p[0] - start) / time * (width - 2 * edge);
        const y = p => high === low ? height / 2 : height - edge - (p[1] - low) / (high - low) * (height - 2 * edge);
        pen.strokeStyle = line;
        pen.lineWidth = 1.5 * u;
        pen.lineJoin = "round";
        pen.beginPath();
        points.forEach((p, i) => i ? pen.lineTo(x(p), y(p)) : pen.moveTo(x(p), y(p)));
        pen.stroke();
        const last = points[points.length - 1];
        pen.fillStyle = Theme.bright;
        pen.beginPath();
        pen.arc(x(last), y(last), 2 * u, 0, 2 * Math.PI);
        pen.fill();
    }
}
