//! MIPO SolidCraft (`mipo.solidcraft`) MAPS v4 native sidecar.
//! Parametric 3D CAD kernel (expressions, 2D sketch loops, primitives, BSP CSG,
//! feature timeline, presets, STL/OBJ/STEP I/O) over JSON-RPC 2.0 stdio.

mod csg;
mod expr;
mod features;
mod math;
mod presets;
mod primitives;

use features::{encode_eval_result, evaluate_document};
use math::{Body, material_library_json};
use mipo_sidecar_rpc::{RpcContext, RpcErr, SidecarHandler, serve_stdio};
use serde_json::{Map, Value, json};
use std::sync::Mutex;

struct SolidCraftSidecar {
    last_doc: Mutex<Value>,
    last_bodies: Mutex<Vec<Body>>,
}

impl SolidCraftSidecar {
    fn new() -> Self {
        let initial = presets::preset_document("flange");
        let eval = evaluate_document(&initial);
        Self {
            last_doc: Mutex::new(initial),
            last_bodies: Mutex::new(eval.bodies),
        }
    }

    fn bodies_for_export(&self, params: &Value) -> (Vec<Body>, String) {
        if let Some(doc) = params.get("document").filter(|v| v.is_object()) {
            let eval = evaluate_document(doc);
            let name = params
                .get("solidName")
                .or_else(|| params.get("modelName"))
                .and_then(Value::as_str)
                .or_else(|| doc.get("name").and_then(Value::as_str))
                .unwrap_or("MIPO_SolidCraft")
                .to_owned();
            return (eval.bodies, name);
        }
        let bodies = self.last_bodies.lock().unwrap().clone();
        let name = params
            .get("solidName")
            .or_else(|| params.get("modelName"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                self.last_doc
                    .lock()
                    .unwrap()
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("MIPO_SolidCraft")
                    .to_owned()
            });
        (bodies, name)
    }
}

impl SidecarHandler for SolidCraftSidecar {
    fn handle(&self, _ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "materialLibrary" => Ok(json!({ "materials": material_library_json() })),
            "evaluateExpression" => {
                let expr_str = params["expr"].as_str().unwrap_or("");
                let empty = Map::new();
                let p_map = params
                    .get("parameters")
                    .and_then(Value::as_object)
                    .unwrap_or(&empty);
                match expr::evaluate_expression(expr_str, p_map) {
                    Some(v) => Ok(json!({ "ok": true, "value": v })),
                    None => Ok(json!({ "ok": false, "value": 0.0 })),
                }
            }
            "presetDocument" => {
                let name = params["name"].as_str().unwrap_or("flange");
                let doc = presets::preset_document(name);
                let include_scene = params["includeScene"].as_bool().unwrap_or(false);
                if include_scene {
                    let eval = evaluate_document(&doc);
                    let scene = encode_eval_result(&eval, true);
                    *self.last_doc.lock().unwrap() = doc.clone();
                    *self.last_bodies.lock().unwrap() = eval.bodies;
                    Ok(json!({ "ok": true, "document": doc, "scene": scene }))
                } else {
                    Ok(json!({ "ok": true, "document": doc }))
                }
            }
            "evaluateDocument" => {
                let doc = params.get("document").cloned().unwrap_or_else(|| json!({}));
                let include_geom = params["includeGeometry"].as_bool().unwrap_or(true);
                let eval = evaluate_document(&doc);
                let encoded = encode_eval_result(&eval, include_geom);
                *self.last_doc.lock().unwrap() = doc;
                *self.last_bodies.lock().unwrap() = eval.bodies;
                Ok(encoded)
            }
            "exportStl" => {
                let (bodies, name) = self.bodies_for_export(&params);
                Ok(json!({ "ok": true, "content": presets::export_stl(&bodies, &name) }))
            }
            "exportObj" => {
                let (bodies, _) = self.bodies_for_export(&params);
                Ok(json!({ "ok": true, "content": presets::export_obj(&bodies) }))
            }
            "exportStep" => {
                let (bodies, name) = self.bodies_for_export(&params);
                Ok(json!({ "ok": true, "content": presets::export_step(&bodies, &name) }))
            }
            "parseImportedMesh" => {
                let filename = params["filename"].as_str().unwrap_or("mesh.stl");
                let content = params["content"].as_str().unwrap_or("");
                Ok(presets::parse_imported_mesh(filename, content))
            }
            "executeCommand" => {
                let doc = params
                    .get("document")
                    .cloned()
                    .unwrap_or_else(|| self.last_doc.lock().unwrap().clone());
                let json_text = params["jsonText"].as_str().unwrap_or("");
                let include_scene = params["includeScene"].as_bool().unwrap_or(true);
                let (reply, bodies_opt) = presets::execute_command(&doc, json_text, include_scene);
                if reply["ok"].as_bool().unwrap_or(false)
                    && let Some(new_doc) = reply.get("document").cloned()
                {
                    *self.last_doc.lock().unwrap() = new_doc;
                }
                if let Some(bodies) = bodies_opt {
                    *self.last_bodies.lock().unwrap() = bodies;
                }
                Ok(reply)
            }
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "solidcraft.get_model_tree" => {
                        let doc = self.last_doc.lock().unwrap().clone();
                        let eval = evaluate_document(&doc);
                        Ok(json!({
                            "ok": true,
                            "document": doc,
                            "metrics": eval.total_metrics,
                            "warnings": eval.warnings
                        }))
                    }
                    "solidcraft.create_sketch_feature" | "solidcraft.modify_feature" => {
                        let doc = self.last_doc.lock().unwrap().clone();
                        let cmd = if args.is_object() && args.get("op").is_some() {
                            args
                        } else {
                            json!({ "op": "add_feature", "feature": args })
                        };
                        let text = serde_json::to_string(&cmd).unwrap_or_default();
                        let (reply, bodies_opt) = presets::execute_command(&doc, &text, false);
                        if reply["ok"].as_bool().unwrap_or(false)
                            && let Some(nd) = reply.get("document").cloned()
                        {
                            *self.last_doc.lock().unwrap() = nd;
                        }
                        if let Some(b) = bodies_opt {
                            *self.last_bodies.lock().unwrap() = b;
                        }
                        Ok(reply)
                    }
                    "solidcraft.run_json_command" => {
                        let doc = self.last_doc.lock().unwrap().clone();
                        let text = if let Some(s) = args["commands"].as_str().or_else(|| args["jsonText"].as_str()) {
                            s.to_owned()
                        } else if let Some(c) = args.get("commands") {
                            serde_json::to_string(c).unwrap_or_default()
                        } else {
                            serde_json::to_string(&args).unwrap_or_default()
                        };
                        let (reply, bodies_opt) = presets::execute_command(&doc, &text, false);
                        if reply["ok"].as_bool().unwrap_or(false)
                            && let Some(nd) = reply.get("document").cloned()
                        {
                            *self.last_doc.lock().unwrap() = nd;
                        }
                        if let Some(b) = bodies_opt {
                            *self.last_bodies.lock().unwrap() = b;
                        }
                        Ok(reply)
                    }
                    "solidcraft.export_cad" => {
                        let fmt = args["format"].as_str().unwrap_or("stl").trim().to_ascii_lowercase();
                        let (bodies, name) = self.bodies_for_export(&args);
                        let content = match fmt.as_str() {
                            "obj" => presets::export_obj(&bodies),
                            "step" | "stp" => presets::export_step(&bodies, &name),
                            _ => presets::export_stl(&bodies, &name),
                        };
                        Ok(json!({ "ok": true, "format": fmt, "content": content }))
                    }
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported solidcraft action: {action}"),
                    )),
                }
            }
            _ => Err(RpcErr::new(
                "UNKNOWN_METHOD",
                format!("Unknown method: {method}"),
            )),
        }
    }
}

fn main() {
    serve_stdio(SolidCraftSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn evaluates_expressions_and_cycles_safely() {
        let mut params = Map::new();
        params.insert("outer_d".to_owned(), json!(96.0));
        params.insert("half_d".to_owned(), json!("outer_d / 2"));
        params.insert("cyc_a".to_owned(), json!("cyc_b + 1"));
        params.insert("cyc_b".to_owned(), json!("cyc_a + 1"));

        assert_eq!(expr::evaluate_expression("half_d + 12 * 2", &params), Some(72.0));
        assert_eq!(
            expr::evaluate_expression("max(10, sqrt(144)) + min(3, 7)", &params).map(f64::round),
            Some(15.0)
        );
        assert_eq!(
            expr::evaluate_expression("sin(30) * 100", &params).map(f64::round),
            Some(50.0)
        );
        assert_eq!(expr::evaluate_expression("cyc_a", &params), None);
    }

    #[test]
    fn evaluates_all_builtin_presets_without_warnings() {
        for name in ["flange", "bracket", "enclosure", "pulley"] {
            let doc = presets::preset_document(name);
            let res = evaluate_document(&doc);
            assert!(res.warnings.is_empty(), "{name}: {:?}", res.warnings);
            assert_eq!(res.bodies.len(), 1, "{name}");
            let b = &res.bodies[0];
            assert!(b.volume_mm3 > 1000.0, "{name}");
            assert!(b.area_mm2 > 500.0, "{name}");
            assert!(!b.edges.is_empty(), "{name}");
            assert!(b.bb_max.x > b.bb_min.x && b.bb_max.y > b.bb_min.y && b.bb_max.z > b.bb_min.z);
        }
        let empty = evaluate_document(&presets::preset_document("empty"));
        assert!(empty.warnings.is_empty());
        assert_eq!(empty.bodies.len(), 0);
    }

    #[test]
    fn csg_through_hole_and_shell_and_patterns_and_io_and_commands() {
        // Through hole analytic check
        let hole_doc = json!({
            "features": [
                { "id": "b1", "type": "box", "w": 20.0, "d": 20.0, "h": 20.0, "cz": 10.0 },
                { "id": "h1", "type": "hole", "holeType": "through", "face": "top", "diameter": 10.0 }
            ]
        });
        let res = evaluate_document(&hole_doc);
        assert!(res.warnings.is_empty());
        let expected = 20.0 * 20.0 * 20.0 - PI * 5.0 * 5.0 * 20.0;
        let rel_err = (res.bodies[0].volume_mm3 - expected).abs() / expected;
        assert!(rel_err < 0.04, "actual={} expected={}", res.bodies[0].volume_mm3, expected);

        // Shell + linear pattern + mirror
        let shell_doc = json!({
            "features": [
                { "id": "b1", "type": "box", "w": 40.0, "d": 40.0, "h": 20.0, "cz": 10.0 },
                { "id": "s1", "type": "shell", "wallThickness": 3.0, "openFace": "top" },
                { "id": "lp1", "type": "linear_pattern", "countX": 2, "spacingX": 50.0, "mergeBodies": false },
                { "id": "m1", "type": "mirror", "plane": "XZ", "planeOffset": 40.0, "keepOriginal": true, "mergeBodies": false }
            ]
        });
        let sres = evaluate_document(&shell_doc);
        assert!(sres.warnings.is_empty());
        assert_eq!(sres.bodies.len(), 3);
        let expected_shell = 32000.0 - 34.0 * 34.0 * 17.0;
        for b in &sres.bodies {
            assert!((b.volume_mm3 - expected_shell).abs() < 50.0);
        }

        // STL / OBJ / STEP round-trip
        let bracket = evaluate_document(&presets::preset_document("bracket"));
        let stl = presets::export_stl(&bracket.bodies, "Bracket");
        assert!(stl.starts_with("solid Bracket"));
        let obj = presets::export_obj(&bracket.bodies);
        assert!(obj.contains("v "));
        let step = presets::export_step(&bracket.bodies, "Bracket");
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.contains("MANIFOLD_SOLID_BREP"));
        let parsed_stl = presets::parse_imported_mesh("test.stl", &stl);
        assert_eq!(parsed_stl["ok"], true);
        assert_eq!(parsed_stl["triangleCount"], bracket.bodies[0].tris.len());
        let parsed_obj = presets::parse_imported_mesh("test.obj", &obj);
        assert_eq!(parsed_obj["ok"], true);
        assert_eq!(parsed_obj["triangleCount"], bracket.bodies[0].tris.len());

        // Declarative command layer
        let flange = presets::preset_document("flange");
        let orig_vol = evaluate_document(&flange).bodies[0].volume_mm3;
        let (cmd_reply, _) = presets::execute_command(
            &flange,
            r#"[{"op":"set_param","name":"outer_d","value":120},{"op":"set_param","name":"bolt_count","value":8}]"#,
            false,
        );
        assert_eq!(cmd_reply["ok"], true);
        let new_vol = cmd_reply["metrics"]["volumeMm3"].as_f64().unwrap();
        assert!(new_vol > orig_vol * 1.25);
    }
}
