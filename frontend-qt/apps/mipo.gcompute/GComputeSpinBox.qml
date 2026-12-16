import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: spin
    required property var ctx
    property int from: 0
    property int to: 100
    property int stepSize: 1
    property int value: 0

    signal valueModified(int newValue)

    implicitWidth: 104
    implicitHeight: 28
    radius: 7
    color: enabled ? ctx.cPanelAlt : ctx.cBg
    border.width: 1
    border.color: numInput.activeFocus ? ctx.cAccent : (enabled ? ctx.cBorderStrong : ctx.cBorder)
    opacity: enabled ? 1.0 : 0.6

    function clampValue(v) {
        if (isNaN(v)) return spin.value;
        return Math.max(spin.from, Math.min(spin.to, Math.round(v)));
    }

    function commitValue(nextVal) {
        var clamped = clampValue(nextVal);
        if (clamped !== spin.value) {
            spin.value = clamped;
            spin.valueModified(clamped);
        }
        numInput.text = String(spin.value);
    }

    function stepBy(delta) {
        if (!spin.enabled) return;
        commitValue(spin.value + delta * spin.stepSize);
    }

    onValueChanged: {
        if (!numInput.activeFocus && numInput.text !== String(value)) {
            numInput.text = String(value);
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.preferredWidth: 24
            Layout.fillHeight: true
            radius: 6
            color: (spin.enabled && decMouse.containsMouse && spin.value > spin.from) ? spin.ctx.cHover : "transparent"

            Label {
                anchors.centerIn: parent
                text: "−"
                font.pixelSize: 13
                font.bold: true
                color: (spin.enabled && spin.value > spin.from) ? spin.ctx.cText : spin.ctx.cMuted
            }

            MouseArea {
                id: decMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: spin.enabled && spin.value > spin.from
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: spin.stepBy(-1)
            }
        }

        Rectangle {
            Layout.preferredWidth: 1
            Layout.fillHeight: true
            Layout.topMargin: 4
            Layout.bottomMargin: 4
            color: spin.ctx.cBorder
        }

        TextInput {
            id: numInput
            Layout.fillWidth: true
            Layout.fillHeight: true
            enabled: spin.enabled
            text: String(spin.value)
            color: spin.ctx.cText
            selectionColor: spin.ctx.cAccentSoft
            selectedTextColor: spin.ctx.cText
            font.pixelSize: 12
            font.weight: Font.Medium
            horizontalAlignment: TextInput.AlignHCenter
            verticalAlignment: TextInput.AlignVCenter
            selectByMouse: true
            clip: true
            validator: IntValidator { bottom: spin.from; top: spin.to }
            onEditingFinished: spin.commitValue(parseInt(text, 10))
            Keys.onUpPressed: spin.stepBy(1)
            Keys.onDownPressed: spin.stepBy(-1)
        }

        Rectangle {
            Layout.preferredWidth: 1
            Layout.fillHeight: true
            Layout.topMargin: 4
            Layout.bottomMargin: 4
            color: spin.ctx.cBorder
        }

        Rectangle {
            Layout.preferredWidth: 24
            Layout.fillHeight: true
            radius: 6
            color: (spin.enabled && incMouse.containsMouse && spin.value < spin.to) ? spin.ctx.cHover : "transparent"

            Label {
                anchors.centerIn: parent
                text: "+"
                font.pixelSize: 13
                font.bold: true
                color: (spin.enabled && spin.value < spin.to) ? spin.ctx.cText : spin.ctx.cMuted
            }

            MouseArea {
                id: incMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: spin.enabled && spin.value < spin.to
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: spin.stepBy(1)
            }
        }
    }
}
