import QtQuick

/// One result of a search by name: something with a price, or an anointment.
Loader {
    id: entry
    required property var thing
    signal opened()
    signal asked()

    sourceComponent: thing.kind === "anoint" ? anointment : usual
    Component { id: anointment; AnointRow { thing: entry.thing } }
    Component { id: usual; ThingRow { thing: entry.thing; onOpened: entry.opened(); onAsked: entry.asked() } }
}
