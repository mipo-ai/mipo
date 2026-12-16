import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8

Item {
    id: dialogs
    required property var cadRoot
    required property var cadViewport

    function openProject() { openProjectDialog.open(); }
    function saveProject() { saveProjectDialog.open(); }
    function importMesh() { importMeshDialog.open(); }
    function openExportMenu(anchorItem) {
        var pt = anchorItem.mapToItem(dialogs.cadRoot, 0, anchorItem.height + 4);
        exportMenuPopup.x = Math.min(dialogs.cadRoot.width - 210, Math.max(8, pt.x));
        exportMenuPopup.y = pt.y;
        exportMenuPopup.open();
    }

    FileDialog {
        id: openProjectDialog
        title: qsTr("打开 MIPO SolidCraft 工程 (.sc.json)")
        nameFilters: [qsTr("SolidCraft 工程 (*.sc.json *.json)")]
        onAccepted: {
            var res = appRegistry.readTextFile(selectedFile);
            if (!res.ok) { dialogs.cadRoot.notifyRequested(res.message || qsTr("打开工程失败")); return; }
            try {
                var obj = JSON.parse(res.content);
                dialogs.cadRoot.applyDoc(obj, true);
                dialogs.cadViewport.fitToView();
                dialogs.cadRoot.notifyRequested(qsTr("已打开工程：") + (obj.name || qsTr("未命名")));
            } catch (err) {
                dialogs.cadRoot.notifyRequested(qsTr("工程 JSON 格式无效：") + err.message);
            }
        }
    }

    FileDialog {
        id: saveProjectDialog
        title: qsTr("保存 MIPO SolidCraft 工程")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "sc.json"
        nameFilters: [qsTr("SolidCraft 工程 (*.sc.json *.json)")]
        onAccepted: {
            var res = appRegistry.writeTextFile(selectedFile, JSON.stringify(dialogs.cadRoot.cadDoc, null, 2));
            dialogs.cadRoot.notifyRequested(res.ok ? (qsTr("工程已保存：") + res.path) : (res.message || qsTr("保存失败")));
        }
    }

    FileDialog {
        id: importMeshDialog
        title: qsTr("导入 STL / OBJ 网格模型")
        nameFilters: [qsTr("3D 网格 (*.stl *.obj)")]
        onAccepted: {
            var readRes = appRegistry.readTextFile(selectedFile);
            if (!readRes.ok) { dialogs.cadRoot.notifyRequested(readRes.message || qsTr("读取网格文件失败")); return; }
            var parts = String(selectedFile).split("/");
            var fname = parts[parts.length - 1] || "mesh.stl";
            var parsed = dialogs.cadRoot.importMeshText(fname, readRes.content);
            if (!parsed.ok) { dialogs.cadRoot.notifyRequested(parsed.message || qsTr("导入失败")); return; }
            dialogs.cadRoot.addFeature(parsed.feature);
            dialogs.cadViewport.fitToView();
            dialogs.cadRoot.notifyRequested(qsTr("已导入 ") + fname + "（" + parsed.triangleCount + qsTr(" 个三角面）"));
        }
    }

    FileDialog {
        id: exportStlDialog
        title: qsTr("导出 ASCII STL")
        fileMode: FileDialog.SaveFile; defaultSuffix: "stl"; nameFilters: [qsTr("STL 网格 (*.stl)")]
        onAccepted: {
            var res = appRegistry.writeTextFile(selectedFile, dialogs.cadRoot.exportStl());
            dialogs.cadRoot.notifyRequested(res.ok ? (qsTr("已导出 STL：") + res.path) : (res.message || qsTr("导出失败")));
        }
    }

    FileDialog {
        id: exportObjDialog
        title: qsTr("导出 Wavefront OBJ")
        fileMode: FileDialog.SaveFile; defaultSuffix: "obj"; nameFilters: [qsTr("OBJ 模型 (*.obj)")]
        onAccepted: {
            var res = appRegistry.writeTextFile(selectedFile, dialogs.cadRoot.exportObj());
            dialogs.cadRoot.notifyRequested(res.ok ? (qsTr("已导出 OBJ：") + res.path) : (res.message || qsTr("导出失败")));
        }
    }

    FileDialog {
        id: exportStepDialog
        title: qsTr("导出 STEP (ISO 10303-21 AP214)")
        fileMode: FileDialog.SaveFile; defaultSuffix: "step"; nameFilters: ["STEP CAD (*.step *.stp)"]
        onAccepted: {
            var res = appRegistry.writeTextFile(selectedFile, dialogs.cadRoot.exportStep());
            dialogs.cadRoot.notifyRequested(res.ok ? (qsTr("已导出 STEP：") + res.path) : (res.message || qsTr("导出失败")));
        }
    }

    FileDialog {
        id: exportPngDialog
        title: qsTr("导出 3D 视口截图 (PNG)")
        fileMode: FileDialog.SaveFile; defaultSuffix: "png"; nameFilters: [qsTr("PNG 图片 (*.png)")]
        onAccepted: {
            var url = dialogs.cadViewport.capturePngDataUrl();
            var res = appRegistry.saveDataUrlImage(selectedFile, url);
            dialogs.cadRoot.notifyRequested(res.ok ? (qsTr("已导出视口截图：") + res.path) : (res.message || qsTr("截图保存失败")));
        }
    }

    Popup {
        id: exportMenuPopup
        modal: false; focus: true; padding: 6
        background: Rectangle {
            radius: 10; color: dialogs.cadRoot.cPanel
            border.color: dialogs.cadRoot.cBorder; border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 4
            SolidCraftChipBtn { cadRoot: dialogs.cadRoot; Layout.fillWidth: true; text: qsTr("导出 STL（3D 打印网格）"); onClicked: { exportMenuPopup.close(); exportStlDialog.open(); } }
            SolidCraftChipBtn { cadRoot: dialogs.cadRoot; Layout.fillWidth: true; text: qsTr("导出 OBJ（通用 3D 模型）"); onClicked: { exportMenuPopup.close(); exportObjDialog.open(); } }
            SolidCraftChipBtn { cadRoot: dialogs.cadRoot; Layout.fillWidth: true; text: qsTr("导出 STEP（工业 CAD 格式）"); onClicked: { exportMenuPopup.close(); exportStepDialog.open(); } }
            SolidCraftChipBtn { cadRoot: dialogs.cadRoot; Layout.fillWidth: true; text: qsTr("导出 PNG 渲染截图"); onClicked: { exportMenuPopup.close(); exportPngDialog.open(); } }
        }
    }
}
