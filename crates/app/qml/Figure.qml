import QtQuick
import QtQuick.Layouts

/// A number with its name below.
ColumnLayout {
    property string text
    property string value
    property color shade: Theme.text
    spacing: 0
    Layout.fillWidth: true
    Layout.preferredWidth: 1
    Caption { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: parent.value; size: 21; font.bold: true; color: parent.shade }
    Caption { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: parent.text; size: 13; color: Theme.dim }
}
