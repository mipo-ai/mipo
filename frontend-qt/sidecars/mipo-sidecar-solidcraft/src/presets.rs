use crate::features::{encode_eval_result, evaluate_document};
use crate::math::{Body, Vec3};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;

pub fn export_stl(bodies: &[Body], solid_name: &str) -> String {
    let safe_name = if solid_name.trim().is_empty() {
        "MIPO_SolidCraft"
    } else {
        solid_name.trim()
    };
    let mut out = String::with_capacity(4096);
    let _ = writeln!(out, "solid {safe_name}");
    for b in bodies {
        if !b.visible {
            continue;
        }
        for t in &b.tris {
            let _ = writeln!(out, "  facet normal {:.7} {:.7} {:.7}", t.normal.x, t.normal.y, t.normal.z);
            out.push_str("    outer loop\n");
            let _ = writeln!(out, "      vertex {:.7} {:.7} {:.7}", t.a.x, t.a.y, t.a.z);
            let _ = writeln!(out, "      vertex {:.7} {:.7} {:.7}", t.b.x, t.b.y, t.b.z);
            let _ = writeln!(out, "      vertex {:.7} {:.7} {:.7}", t.c.x, t.c.y, t.c.z);
            out.push_str("    endloop\n  endfacet\n");
        }
    }
    let _ = writeln!(out, "endsolid {safe_name}");
    out
}

pub fn export_obj(bodies: &[Body]) -> String {
    let mut out = String::from("# Exported by MIPO SolidCraft\n");
    let mut v_base = 1usize;
    let mut n_base = 1usize;
    for b in bodies {
        if !b.visible || b.tris.is_empty() {
            continue;
        }
        let _ = writeln!(out, "o {}", b.id);
        for t in &b.tris {
            let _ = writeln!(out, "v {:.7} {:.7} {:.7}", t.a.x, t.a.y, t.a.z);
            let _ = writeln!(out, "v {:.7} {:.7} {:.7}", t.b.x, t.b.y, t.b.z);
            let _ = writeln!(out, "v {:.7} {:.7} {:.7}", t.c.x, t.c.y, t.c.z);
            let _ = writeln!(out, "vn {:.7} {:.7} {:.7}", t.normal.x, t.normal.y, t.normal.z);
            let _ = writeln!(
                out,
                "f {}//{} {}//{} {}//{}",
                v_base,
                n_base,
                v_base + 1,
                n_base,
                v_base + 2,
                n_base
            );
            v_base += 3;
            n_base += 1;
        }
    }
    out
}

pub fn export_step(bodies: &[Body], model_name: &str) -> String {
    let safe = if model_name.trim().is_empty() {
        "MIPO_SolidCraft"
    } else {
        model_name.trim()
    };
    let mut out = String::with_capacity(8192);
    let _ = write!(
        out,
        "ISO-10303-21;\n\
HEADER;\n\
FILE_DESCRIPTION(('MIPO SolidCraft Parametric CAD Model'),'2;1');\n\
FILE_NAME('{safe}.step','2026-11-22T00:00:00',('MIPO SolidCraft'),('MIPO HUB'),'MIPO CAD Kernel','1.0','');\n\
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\n\
ENDSEC;\n\
DATA;\n\
#1=APPLICATION_CONTEXT('automotive design');\n\
#2=APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1);\n\
#3=PRODUCT_CONTEXT('',#1,'mechanical');\n\
#4=PRODUCT('{safe}','{safe}','',(#3));\n\
#5=PRODUCT_DEFINITION_FORMATION('','',#4);\n\
#6=PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design');\n\
#7=PRODUCT_DEFINITION('design','',#5,#6);\n\
#8=PRODUCT_DEFINITION_SHAPE('','',#7);\n"
    );

    let mut id = 10usize;
    let mut solid_refs = Vec::new();
    for b in bodies {
        if !b.visible || b.tris.is_empty() {
            continue;
        }
        let mut face_refs = Vec::with_capacity(b.tris.len());
        for t in &b.tris {
            let p_a = id; id += 1;
            let p_b = id; id += 1;
            let p_c = id; id += 1;
            let v_a = id; id += 1;
            let v_b = id; id += 1;
            let v_c = id; id += 1;
            let lp = id; id += 1;
            let fb = id; id += 1;
            let pl = id; id += 1;
            let fs = id; id += 1;
            let dir_n = id; id += 1;
            let _ = writeln!(out, "#{p_a}=CARTESIAN_POINT('',({:.4},{:.4},{:.4}));", t.a.x, t.a.y, t.a.z);
            let _ = writeln!(out, "#{p_b}=CARTESIAN_POINT('',({:.4},{:.4},{:.4}));", t.b.x, t.b.y, t.b.z);
            let _ = writeln!(out, "#{p_c}=CARTESIAN_POINT('',({:.4},{:.4},{:.4}));", t.c.x, t.c.y, t.c.z);
            let _ = writeln!(out, "#{dir_n}=DIRECTION('',({:.6},{:.6},{:.6}));", t.normal.x, t.normal.y, t.normal.z);
            let _ = writeln!(out, "#{v_a}=VERTEX_POINT('',#{p_a});");
            let _ = writeln!(out, "#{v_b}=VERTEX_POINT('',#{p_b});");
            let _ = writeln!(out, "#{v_c}=VERTEX_POINT('',#{p_c});");
            let _ = writeln!(out, "#{lp}=POLY_LOOP('',(#{p_a},#{p_b},#{p_c}));");
            let _ = writeln!(out, "#{fb}=FACE_OUTER_BOUND('',#{lp},.T.);");
            let _ = writeln!(out, "#{pl}=AXIS2_PLACEMENT_3D('',#{p_a},#{dir_n},$);");
            let plane_id = id; id += 1;
            let _ = writeln!(out, "#{plane_id}=PLANE('',#{pl});");
            let _ = writeln!(out, "#{fs}=ADVANCED_FACE('',(#{fb}),#{plane_id},.T.);");
            face_refs.push(format!("#{fs}"));
        }
        let shell_id = id; id += 1;
        let solid_id = id; id += 1;
        let _ = writeln!(out, "#{shell_id}=CLOSED_SHELL('',({}));", face_refs.join(","));
        let _ = writeln!(out, "#{solid_id}=MANIFOLD_SOLID_BREP('{}',#{shell_id});", b.name);
        solid_refs.push(format!("#{solid_id}"));
    }
    if !solid_refs.is_empty() {
        let abrep = id; id += 1;
        let _ = writeln!(
            out,
            "#{abrep}=ADVANCED_BREP_SHAPE_REPRESENTATION('',({}),#3);",
            solid_refs.join(",")
        );
        let _ = writeln!(out, "#{id}=SHAPE_DEFINITION_REPRESENTATION(#8,#{abrep});");
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

pub fn parse_imported_mesh(filename: &str, content: &str) -> Value {
    let lower = filename.trim().to_ascii_lowercase();
    let mut flat_coords: Vec<f64> = Vec::new();
    if lower.ends_with(".obj") {
        let mut verts: Vec<Vec3> = Vec::new();
        for line in content.lines() {
            let s = line.trim();
            if let Some(rest) = s.strip_prefix("v ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 3 {
                    verts.push(Vec3::new(
                        parts[0].parse().unwrap_or(0.0),
                        parts[1].parse().unwrap_or(0.0),
                        parts[2].parse().unwrap_or(0.0),
                    ));
                }
            } else if let Some(rest) = s.strip_prefix("f ") {
                let mut face_idx = Vec::new();
                for tok in rest.split_whitespace() {
                    if let Ok(v_idx) = tok.split('/').next().unwrap_or("").parse::<isize>() {
                        let resolved = if v_idx > 0 {
                            v_idx - 1
                        } else {
                            verts.len() as isize + v_idx
                        };
                        if resolved >= 0 && (resolved as usize) < verts.len() {
                            face_idx.push(resolved as usize);
                        }
                    }
                }
                for i in 1..face_idx.len().saturating_sub(1) {
                    for k in [face_idx[0], face_idx[i], face_idx[i + 1]] {
                        flat_coords.push(verts[k].x);
                        flat_coords.push(verts[k].y);
                        flat_coords.push(verts[k].z);
                    }
                }
            }
        }
    } else {
        let mut tri_verts: Vec<Vec3> = Vec::with_capacity(3);
        for line in content.lines() {
            let s = line.trim();
            if s.len() > 7 && s[..7].eq_ignore_ascii_case("vertex ") {
                let parts: Vec<&str> = s[7..].split_whitespace().collect();
                if parts.len() >= 3 {
                    tri_verts.push(Vec3::new(
                        parts[0].parse().unwrap_or(0.0),
                        parts[1].parse().unwrap_or(0.0),
                        parts[2].parse().unwrap_or(0.0),
                    ));
                    if tri_verts.len() == 3 {
                        for v in &tri_verts {
                            flat_coords.push(v.x);
                            flat_coords.push(v.y);
                            flat_coords.push(v.z);
                        }
                        tri_verts.clear();
                    }
                }
            }
        }
    }
    if flat_coords.is_empty() {
        return json!({
            "ok": false,
            "message": "未能在文件中解析出有效的 ASCII STL 或 OBJ 三角网格"
        });
    }
    json!({
        "ok": true,
        "triangleCount": flat_coords.len() / 9,
        "feature": {
            "type": "mesh_import",
            "name": format!("导入网格 {filename}"),
            "material": "pla",
            "triangles": flat_coords
        }
    })
}

pub fn preset_document(preset_name: &str) -> Value {
    match preset_name.trim().to_ascii_lowercase().as_str() {
        "bracket" => json!({
            "schema": "solidcraft-mipo-v1",
            "name": "L型安装支架",
            "rollbackIndex": -1,
            "parameters": {
                "width": 84.0, "depth": 54.0, "height": 58.0,
                "thick": 8.0, "hole_d": 10.0, "rib_t": 6.0
            },
            "features": [
                { "id": "f1", "type": "box", "name": "底板基座", "material": "steel", "operation": "new",
                  "w": "width", "d": "depth", "h": "thick", "cx": 0.0, "cy": 0.0, "cz": "thick / 2" },
                { "id": "f2", "type": "box", "name": "竖直立板", "operation": "join",
                  "w": "width", "d": "thick", "h": "height - thick + 0.2",
                  "cx": 0.0, "cy": "(depth - thick) / 2", "cz": "thick + (height - thick) / 2 - 0.1" },
                { "id": "f3", "type": "sketch", "name": "加强筋草图", "plane": "YZ", "planeOffset": 0.0,
                  "entities": [{ "id": "rib_poly", "kind": "polyline", "role": "outer",
                    "points": [
                      ["-depth / 2 + 6", "thick - 0.1"],
                      ["depth / 2 - thick + 0.1", "thick - 0.1"],
                      ["depth / 2 - thick + 0.1", "height - 4"]
                    ] }] },
                { "id": "f4", "type": "extrude", "name": "拉伸加强筋", "sketchId": "f3",
                  "operation": "join", "distance": "rib_t", "symmetric": true },
                { "id": "f5", "type": "hole", "name": "底板安装双孔", "holeType": "through", "face": "top",
                  "diameter": "hole_d", "x": -24.0, "y": -6.0, "patternMode": "linear",
                  "patternCount": 2, "patternStepX": 48.0, "patternStepY": 0.0 },
                { "id": "f6", "type": "hole", "name": "立板定位孔", "holeType": "through", "face": "back",
                  "diameter": "hole_d", "x": -24.0, "y": "height * 0.68", "patternMode": "linear",
                  "patternCount": 2, "patternStepX": 48.0, "patternStepY": 0.0 },
                { "id": "f7", "type": "fillet", "name": "外轮廓圆角", "radius": 2.0, "segments": 3, "scope": "top" }
            ]
        }),
        "enclosure" => json!({
            "schema": "solidcraft-mipo-v1",
            "name": "铝合金电子外壳",
            "rollbackIndex": -1,
            "parameters": {
                "len": 110.0, "wid": 72.0, "hei": 36.0, "wall": 3.0, "corner_r": 7.0, "port_d": 14.0
            },
            "features": [
                { "id": "f1", "type": "sketch", "name": "外壳轮廓草图", "plane": "XY", "planeOffset": 0.0,
                  "entities": [{ "id": "outer_rect", "kind": "rect", "role": "outer", "centered": true,
                    "w": "len", "h": "wid", "cornerRadius": "corner_r" }] },
                { "id": "f2", "type": "extrude", "name": "拉伸壳体毛坯", "sketchId": "f1",
                  "material": "titanium", "operation": "new", "distance": "hei" },
                { "id": "f3", "type": "shell", "name": "顶部敞口抽壳", "wallThickness": "wall", "openFace": "top" },
                { "id": "f4", "type": "hole", "name": "侧面接口开孔", "holeType": "blind", "face": "left",
                  "diameter": "port_d", "depth": 12.0, "x": 0.0, "y": "hei * 0.55" },
                { "id": "f5", "type": "chamfer", "name": "底边倒角", "distance": 1.5, "scope": "bottom" }
            ]
        }),
        "pulley" => json!({
            "schema": "solidcraft-mipo-v1",
            "name": "同步带轮坯件",
            "rollbackIndex": -1,
            "parameters": {
                "outer_r": 38.0, "bore_r": 9.0, "width": 24.0, "light_d": 10.0, "light_count": 5.0
            },
            "features": [
                { "id": "f1", "type": "sketch", "name": "带轮半截面草图", "plane": "XZ", "planeOffset": 0.0,
                  "entities": [{ "id": "pulley_profile", "kind": "polyline", "role": "outer",
                    "points": [
                      ["bore_r", 0.0], ["outer_r", 0.0], ["outer_r", 3.0],
                      ["outer_r - 5.5", 6.0], ["outer_r - 5.5", "width - 6"],
                      ["outer_r", "width - 3"], ["outer_r", "width"], ["bore_r", "width"]
                    ] }] },
                { "id": "f2", "type": "revolve", "name": "360° 旋转成型", "sketchId": "f1",
                  "material": "brass", "axis": "Z", "angleDeg": 360.0, "segments": 28 },
                { "id": "f3", "type": "hole", "name": "减重孔阵列", "holeType": "through", "face": "top",
                  "diameter": "light_d", "patternMode": "circular", "patternCount": "light_count",
                  "patternRadius": "(outer_r - 5.5 + bore_r) * 0.5" },
                { "id": "f4", "type": "chamfer", "name": "端面倒角", "distance": 1.0, "scope": "all_outer" }
            ]
        }),
        "empty" => json!({
            "schema": "solidcraft-mipo-v1",
            "name": "未命名零件",
            "rollbackIndex": -1,
            "parameters": { "base_size": 40.0, "height": 20.0 },
            "features": []
        }),
        _ => json!({
            "schema": "solidcraft-mipo-v1",
            "name": "机械法兰盘",
            "rollbackIndex": -1,
            "parameters": {
                "outer_d": 96.0, "bore_d": 34.0, "flange_h": 12.0, "boss_d": 56.0,
                "boss_h": 14.0, "bolt_pcd": 76.0, "bolt_d": 8.0, "bolt_count": 6.0
            },
            "features": [
                { "id": "f1", "type": "sketch", "name": "法兰盘底面草图", "plane": "XY", "planeOffset": 0.0,
                  "entities": [
                    { "id": "outer_ring", "kind": "circle", "role": "outer", "radius": "outer_d / 2", "segments": 28 },
                    { "id": "center_bore", "kind": "circle", "role": "inner", "radius": "bore_d / 2", "segments": 24 }
                  ] },
                { "id": "f2", "type": "extrude", "name": "拉伸法兰基板", "sketchId": "f1",
                  "material": "aluminum", "operation": "new", "distance": "flange_h" },
                { "id": "f3", "type": "sketch", "name": "中心轴颈草图", "plane": "XY", "planeOffset": "flange_h",
                  "entities": [
                    { "id": "hub_outer", "kind": "circle", "role": "outer", "radius": "boss_d / 2", "segments": 24 },
                    { "id": "hub_bore", "kind": "circle", "role": "inner", "radius": "bore_d / 2", "segments": 24 }
                  ] },
                { "id": "f4", "type": "extrude", "name": "拉伸轴颈凸台", "sketchId": "f3",
                  "operation": "join", "distance": "boss_h + 0.1", "startOffset": -0.1 },
                { "id": "f5", "type": "hole", "name": "6×螺栓通孔", "holeType": "through", "face": "top",
                  "diameter": "bolt_d", "patternMode": "circular", "patternCount": "bolt_count", "patternRadius": "bolt_pcd / 2" },
                { "id": "f6", "type": "chamfer", "name": "轴颈顶面倒角", "distance": 1.5, "scope": "top" }
            ]
        }),
    }
}

pub fn execute_command(doc: &Value, json_text: &str, include_scene: bool) -> (Value, Option<Vec<Body>>) {
    let parsed: Value = match serde_json::from_str(json_text) {
        Ok(v) => v,
        Err(e) => {
            return (
                json!({ "ok": false, "message": format!("JSON 解析失败：{e}"), "document": doc }),
                None,
            );
        }
    };
    let commands: Vec<Value> = if let Some(arr) = parsed.as_array() {
        arr.clone()
    } else if parsed.is_object() {
        vec![parsed]
    } else {
        return (
            json!({ "ok": false, "message": "指令必须是 JSON 对象或指令数组", "document": doc }),
            None,
        );
    };

    let mut next_doc = if doc.is_object() { doc.clone() } else { json!({}) };
    let mut log_messages: Vec<String> = Vec::new();

    for cmd_val in commands {
        let Some(cmd) = cmd_val.as_object() else { continue };
        let action = cmd
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match action.as_str() {
            "set_param" => {
                let key = cmd.get("name").and_then(Value::as_str).unwrap_or("").trim();
                if key.is_empty() {
                    return (
                        json!({ "ok": false, "message": "set_param 缺少 name", "document": doc }),
                        None,
                    );
                }
                let val = cmd.get("value").and_then(Value::as_f64).unwrap_or(0.0);
                let obj = next_doc.as_object_mut().unwrap();
                let params = obj
                    .entry("parameters")
                    .or_insert_with(|| Value::Object(Map::new()));
                if !params.is_object() {
                    *params = Value::Object(Map::new());
                }
                params.as_object_mut().unwrap().insert(key.to_owned(), json!(val));
                log_messages.push(format!("已设置参数 {key} = {val}"));
            }
            "add_feature" => {
                let mut feat = cmd
                    .get("feature")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_else(|| cmd.clone());
                feat.remove("op");
                let obj = next_doc.as_object_mut().unwrap();
                let list = obj
                    .entry("features")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !list.is_array() {
                    *list = Value::Array(Vec::new());
                }
                let arr = list.as_array_mut().unwrap();
                let has_id = feat.get("id").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
                if !has_id {
                    feat.insert("id".to_owned(), json!(format!("f{}", arr.len() + 1)));
                }
                let label = feat
                    .get("name")
                    .or_else(|| feat.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                arr.push(Value::Object(feat));
                obj.insert("rollbackIndex".to_owned(), json!(-1));
                log_messages.push(format!("已添加特征：{label}"));
            }
            "update_feature" => {
                let id = cmd.get("id").and_then(Value::as_str).unwrap_or("");
                let patch = cmd.get("patch").and_then(Value::as_object);
                let obj = next_doc.as_object_mut().unwrap();
                let mut found = false;
                if let Some(arr) = obj.get_mut("features").and_then(Value::as_array_mut) {
                    for item in arr.iter_mut() {
                        if item.get("id").and_then(Value::as_str) == Some(id) {
                            if let (Some(fm), Some(pm)) = (item.as_object_mut(), patch) {
                                for (k, v) in pm {
                                    fm.insert(k.clone(), v.clone());
                                }
                            }
                            found = true;
                            break;
                        }
                    }
                }
                if !found {
                    return (
                        json!({ "ok": false, "message": format!("未找到特征：{id}"), "document": doc }),
                        None,
                    );
                }
                log_messages.push(format!("已更新特征 {id}"));
            }
            "suppress_feature" => {
                let id = cmd.get("id").and_then(Value::as_str).unwrap_or("");
                let sup = cmd.get("suppressed").and_then(Value::as_bool).unwrap_or(true);
                if let Some(arr) = next_doc.get_mut("features").and_then(Value::as_array_mut) {
                    for item in arr.iter_mut() {
                        if item.get("id").and_then(Value::as_str) == Some(id)
                            && let Some(fm) = item.as_object_mut()
                        {
                            fm.insert("suppressed".to_owned(), json!(sup));
                        }
                    }
                }
                log_messages.push(format!("特征 {id} 已{}", if sup { "抑制" } else { "恢复" }));
            }
            "delete_feature" => {
                let id = cmd.get("id").and_then(Value::as_str).unwrap_or("");
                if let Some(arr) = next_doc.get_mut("features").and_then(Value::as_array_mut) {
                    arr.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
                }
                log_messages.push(format!("已删除特征 {id}"));
            }
            "rollback" => {
                let idx = cmd.get("index").and_then(Value::as_i64).unwrap_or(-1);
                next_doc
                    .as_object_mut()
                    .unwrap()
                    .insert("rollbackIndex".to_owned(), json!(idx));
                log_messages.push("已切换时间轴回滚点".to_owned());
            }
            "load_preset" => {
                let name = cmd.get("name").and_then(Value::as_str).unwrap_or("flange");
                next_doc = preset_document(name);
                let nm = next_doc.get("name").and_then(Value::as_str).unwrap_or(name);
                log_messages.push(format!("已加载模板：{nm}"));
            }
            "get_metrics" | "list_features" => {
                log_messages.push("已查询工程指标与特征列表".to_owned());
            }
            _ => {
                return (
                    json!({ "ok": false, "message": format!("不支持的指令操作：{action}"), "document": doc }),
                    None,
                );
            }
        }
    }

    let evaluated = evaluate_document(&next_doc);
    let feat_summary: Vec<Value> = next_doc
        .get("features")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|fv| {
                    json!({
                        "id": fv.get("id").cloned().unwrap_or(Value::Null),
                        "type": fv.get("type").cloned().unwrap_or(Value::Null),
                        "name": fv.get("name").cloned().unwrap_or(Value::Null),
                        "suppressed": fv.get("suppressed").and_then(Value::as_bool).unwrap_or(false)
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut out = json!({
        "ok": true,
        "message": log_messages.join("；"),
        "document": next_doc,
        "metrics": evaluated.total_metrics,
        "features": feat_summary,
        "warnings": evaluated.warnings,
        "featureCount": feat_summary.len(),
        "bodyCount": evaluated.bodies.len()
    });
    if include_scene && let Some(m) = out.as_object_mut() {
        m.insert("scene".to_owned(), encode_eval_result(&evaluated, true));
    }
    (out, Some(evaluated.bodies))
}
