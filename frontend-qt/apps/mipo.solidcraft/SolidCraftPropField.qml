import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

RowLayout {
    id: propRow
    required property var cadRoot
    required property var cadViewport
    property string label: ""
    property var fieldValue: ""
    property string unitText: "mm"
    signal committed(var parsedValue)

    Layout.fillWidth: true
    spacing: 6

    readonly property var evalInfo: cadRoot ? cadRoot.evaluateExpression(String(propRow.fieldValue !== undefined ? propRow.fieldValue : "")) : null

    Label {
        text: propRow.label
        color: propRow.cadRoot.cMuted
        font.pixelSize: 11
        Layout.preferredWidth: 74
        elide: Text.ElideRight
    }

    TextField {
        id: tf
        Layout.fillWidth: true
        implicitHeight: 28
        text: propRow.fieldValue !== undefined ? String(propRow.fieldValue) : ""
        color: propRow.cadRoot.cText
        font.pixelSize: 11
        selectByMouse: true
        background: Rectangle {
            radius: 6
            color: propRow.cadRoot.cInput
            border.color: tf.activeFocus ? propRow.cadRoot.cAccent : propRow.cadRoot.cBorder
            border.width: 1
        }
        onEditingFinished: propRow.committed(propRow.cadRoot.parseScalarOrExpr(text))
        onAccepted: propRow.committed(propRow.cadRoot.parseScalarOrExpr(text))
    }

    Label {
        visible: propRow.unitText.length > 0
        text: propRow.evalInfo && propRow.evalInfo.ok && isNaN(Number(propRow.fieldValue))
            ? ("=" + Number(propRow.evalInfo.value).toFixed(1) + propRow.unitText)
            : propRow.unitText
        color: propRow.cadRoot.cMuted
        font.pixelSize: 10
        Layout.preferredWidth: 48
        horizontalAlignment: Text.AlignRight
    }
}
