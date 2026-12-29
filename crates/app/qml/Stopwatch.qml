import QtQuick

/// A stopwatch. It counts by the clock, so it stays right while nothing is drawn.
QtObject {
    id: watch
    property bool running: false
    /// Milliseconds up to the last start, and when that was.
    property real before: 0
    property real since: 0
    property real now: 0
    readonly property real seconds: Math.floor((before + (running ? Math.max(0, now - since) : 0)) / 1000)
    readonly property Timer tick: Timer { interval: 250; repeat: true; running: watch.running; onTriggered: watch.now = Date.now() }

    function toggle() {
        now = Date.now();
        if (running)
            before += now - since;
        else
            since = now;
        running = !running;
    }

    function reset() {
        now = since = Date.now();
        before = 0;
    }
}
