import QtQuick
import QtQuick.Window
import Devisio.Native

/// The edge and the slim title bar of a window that the desktop does not decorate. It moves by the bar and changes its size at
/// each side.
Frame {
    id: chrome
    required property string title
    /// Where the content of the window can start.
    readonly property real barHeight: (Theme.isEpic ? 44 : 34) * u
    readonly property Window host: Window.window
    readonly property bool isLarge: host?.visibility === Window.Maximized || host?.visibility === Window.FullScreen

    /// The size to open with again. A hidden or minimized window does not tell.
    property bool wasLarge: false
    /// The size before the window filled the monitor. One that opens large has none that the desktop could restore.
    property size normal: Qt.size(0, 0)
    Connections {
        target: chrome.host
        function onVisibilityChanged() {
            if (chrome.isLarge || chrome.host.visibility === Window.Windowed)
                chrome.wasLarge = chrome.isLarge;
        }
    }

    function resize() {
        if (!isLarge) {
            normal = Qt.size(host.width, host.height);
            host.showMaximized();
            return;
        }
        host.showNormal();
        if (normal.width > 0)
            shrink.restart();
    }

    Timer {
        id: shrink
        // The desktop answers first with the size it thinks right, which would replace an earlier one
        interval: 80
        onTriggered: {
            if (chrome.isLarge || chrome.host.width <= chrome.normal.width)
                return;
            chrome.host.width = chrome.normal.width;
            chrome.host.height = chrome.normal.height;
        }
    }

    /// The window lies above the game, which keeps the keyboard until the user writes here.
    property bool overGame: false
    Item { id: nothing }
    Connections {
        target: chrome.host
        enabled: chrome.overGame
        function onActiveFocusItemChanged() {
            const item = chrome.host.activeFocusItem;
            if (item instanceof TextInput || item instanceof TextEdit || item instanceof HotkeyInput)
                Desktop.takeKeyboard(chrome.host);
        }
        function onActiveChanged() {
            if (chrome.host.active)
                return;
            // The next click into the same field has to take it again
            nothing.forceActiveFocus();
            Desktop.returnKeyboard(chrome.host);
        }
    }

    /// Shows the window before all others, also when it was hidden or minimized.
    function present() {
        overGame = Desktop.presentOverGame(host);
        if (overGame)
            return;
        if (wasLarge)
            host.showMaximized();
        else
            host.showNormal();
        host.raise();
        host.requestActivate();
    }

    // Only the sign itself, which lights up below the cursor
    component Sign: Item {
        id: sign
        required property string kind
        required property string label
        signal chosen()
        readonly property color ink: hover.hovered || activeFocus ? (kind === "close" ? Theme.bad : Theme.bright) : Theme.dim
        opacity: press.pressed ? 0.6 : 1
        width: 28 * chrome.u
        height: 24 * chrome.u
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: label
        Accessible.onPressAction: chosen()
        Keys.onSpacePressed: chosen()
        Keys.onReturnPressed: chosen()
        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        TapHandler { id: press; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: sign.chosen() }
        Hint { visible: hover.hovered; text: sign.label }

        readonly property real line: Math.max(1, Math.round(chrome.u))
        Rectangle { visible: sign.kind === "small"; anchors.centerIn: parent; width: 9 * chrome.u; height: sign.line; color: sign.ink }
        Rectangle {
            visible: sign.kind === "large"
            anchors.centerIn: parent
            width: (chrome.isLarge ? 7 : 9) * chrome.u
            height: width
            // A diamond, like the studs of the frame, while the window fills the monitor
            rotation: chrome.isLarge ? 45 : 0
            color: "transparent"
            border { width: sign.line; color: sign.ink }
        }
        Repeater {
            model: sign.kind === "close" ? [45, -45] : []
            Rectangle { required property int modelData; anchors.centerIn: parent; width: 12 * chrome.u; height: sign.line; rotation: modelData; antialiasing: true; color: sign.ink }
        }
    }

    // A gilded sun on the wall behind the content
    Image {
        visible: Theme.isEpic
        source: Theme.isEpic ? "qrc:/qt/qml/Devisio/images/halo.png" : ""
        width: Math.min(chrome.width, chrome.height) * 0.8
        height: width
        x: chrome.width - width * 0.8
        y: chrome.height - height * 0.8
        opacity: 0.2
        mipmap: true
    }

    // The corners cut off what of the sun lies outside
    clip: true

    Item {
        id: bar
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 5 * chrome.u }
        height: chrome.barHeight - 5 * chrome.u
        // The desktop takes over the mouse from here
        DragHandler { target: null; onActiveChanged: if (active) chrome.host.startSystemMove() }
        TapHandler { onDoubleTapped: chrome.resize() }

        Rule { visible: !Theme.isMuted; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } }
        Caption {
            visible: !Theme.isEpic
            anchors { left: parent.left; leftMargin: 16 * chrome.u; verticalCenter: parent.verticalCenter }
            text: chrome.title
            font.family: Theme.title
            size: 14
            color: Theme.isMuted ? Theme.dim : Theme.gold
        }
        // The title on a plate of beaten gold, like the panels of the game
        Rectangle {
            visible: Theme.isEpic
            anchors.centerIn: parent
            width: plate.implicitWidth + 64 * chrome.u
            height: 30 * chrome.u
            color: "#1a130a"
            border { width: 1; color: "#8a6c38" }
            Image {
                anchors { fill: parent; margins: 3 * chrome.u }
                source: Theme.isEpic ? "qrc:/qt/qml/Devisio/images/gold.png" : ""
                fillMode: Image.PreserveAspectCrop
            }
            Repeater {
                model: Theme.isEpic ? 2 : 0
                Rectangle {
                    required property int index
                    anchors.verticalCenter: parent.verticalCenter
                    x: (index ? parent.width : 0) - width / 2
                    width: 9 * chrome.u
                    height: width
                    rotation: 45
                    color: "#c9a85e"
                    border { width: Math.max(1, Math.round(1.5 * chrome.u)); color: "#1a130a" }
                }
            }
            Caption { id: plate; anchors.centerIn: parent; text: chrome.title; font { family: Theme.title; bold: true } size: 15; color: "#1c1206" }
        }
        Row {
            anchors { right: parent.right; rightMargin: 6 * chrome.u; verticalCenter: parent.verticalCenter }
            spacing: 2 * chrome.u
            Sign { kind: "small"; label: Texts.t("minimize"); onChosen: if (chrome.overGame) chrome.host.hide(); else chrome.host.showMinimized() }
            Sign { kind: "large"; label: Texts.t(chrome.isLarge ? "restore" : "maximize"); onChosen: chrome.resize() }
            Sign { kind: "close"; label: Texts.t("close"); onChosen: chrome.host.close() }
        }
    }

    Repeater {
        model: chrome.isLarge ? [] : [Qt.LeftEdge, Qt.RightEdge, Qt.TopEdge, Qt.BottomEdge, Qt.LeftEdge | Qt.TopEdge, Qt.RightEdge | Qt.TopEdge, Qt.LeftEdge | Qt.BottomEdge, Qt.RightEdge | Qt.BottomEdge]
        MouseArea {
            required property int modelData
            readonly property bool atLeft: modelData & Qt.LeftEdge
            readonly property bool atRight: modelData & Qt.RightEdge
            readonly property bool atTop: modelData & Qt.TopEdge
            readonly property bool atBottom: modelData & Qt.BottomEdge
            readonly property bool isCorner: (atLeft || atRight) && (atTop || atBottom)
            readonly property real side: (isCorner ? 12 : 5) * chrome.u
            x: atRight ? chrome.width - width : 0
            y: atBottom ? chrome.height - height : 0
            width: atLeft || atRight ? side : chrome.width
            height: atTop || atBottom ? side : chrome.height
            cursorShape: !isCorner ? (atLeft || atRight ? Qt.SizeHorCursor : Qt.SizeVerCursor) : atLeft === atTop ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
            onPressed: chrome.host.startSystemResize(modelData)
        }
    }
}
