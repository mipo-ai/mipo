use crate::csg::{BoolOp, csg_boolean, union_meshes_list};
use crate::expr::resolve_param_number;
use crate::math::{
    Aabb, Body, K_PI, Pt2, SketchVisual, Triangle, Vec3, clamp_f64, clamp_i32,
    compute_body_metrics, ensure_outward_winding, find_material, make_revolved_profile,
    make_rounded_rect_2d, push_quad, push_tri, rotate_rodrigues, transform_mesh, translate_mesh,
    triangulate_polygon_2d,
};
use crate::primitives::{
    build_sketch_loops, make_box, make_cone, make_cylinder, make_extrude, make_revolve,
    make_sphere, make_torus,
};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub struct EvalResult {
    pub bodies: Vec<Body>,
    pub sketches: Vec<SketchVisual>,
    pub warnings: Vec<String>,
    pub rebuild_ms: f64,
    pub total_metrics: Value,
}

fn str_or<'a>(m: &'a Map<String, Value>, k: &str, fallback: &'a str) -> &'a str {
    m.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

fn find_body_index(bodies: &[Body], target_id: &str) -> Option<usize> {
    if bodies.is_empty() {
        return None;
    }
    if !target_id.is_empty()
        && let Some(pos) = bodies.iter().position(|b| b.id == target_id)
    {
        return Some(pos);
    }
    for i in (0..bodies.len()).rev() {
        if bodies[i].visible {
            return Some(i);
        }
    }
    Some(bodies.len() - 1)
}

fn is_axisymmetric_footprint(body: &Body) -> Option<(f64, f64, f64, f64, f64)> {
    let sx = body.bb_max.x - body.bb_min.x;
    let sy = body.bb_max.y - body.bb_min.y;
    if sx < 1.0 || sy < 1.0 {
        return None;
    }
    if (sx - sy).abs() > 0.08 * sx.max(sy) {
        return None;
    }
    let cx = 0.5 * (body.bb_min.x + body.bb_max.x);
    let cy = 0.5 * (body.bb_min.y + body.bb_max.y);
    let half_max = 0.5 * sx.max(sy);

    let (mut max_r, mut top_r, mut bot_r) = (0.0f64, 0.0f64, 0.0f64);
    for t in &body.tris {
        for v in [t.a, t.b, t.c] {
            let r = (v.x - cx).hypot(v.y - cy);
            max_r = max_r.max(r);
            if v.z >= body.bb_max.z - 0.15 {
                top_r = top_r.max(r);
            }
            if v.z <= body.bb_min.z + 0.15 {
                bot_r = bot_r.max(r);
            }
        }
    }
    let ratio = max_r / half_max.max(0.1);
    if ratio < 1.12 {
        Some((cx, cy, top_r, bot_r, max_r))
    } else {
        None
    }
}

fn make_beveled_envelope_box(
    bb_min: Vec3,
    bb_max: Vec3,
    dist: f64,
    scope: &str,
    round_steps: i32,
) -> Vec<Triangle> {
    let sx = bb_max.x - bb_min.x;
    let sy = bb_max.y - bb_min.y;
    let sz = bb_max.z - bb_min.z;
    let center = bb_min.add(bb_max).mul(0.5);
    let d = clamp_f64(dist, 0.2, sx.min(sy).min(sz) * 0.42);
    let hw = sx * 0.5 + 0.02;
    let hd = sy * 0.5 + 0.02;
    let z_bot = bb_min.z - 0.02;
    let z_top = bb_max.z + 0.02;
    let sc = scope.trim().to_ascii_lowercase();
    let bevel_top = sc != "bottom" && sc != "vertical";
    let bevel_bot = matches!(sc.as_str(), "bottom" | "all" | "all_outer");

    let c = clamp_f64(d, 0.0, hw.min(hd) * 0.9);
    let outer_2d: Vec<Pt2> = if c < 0.05 {
        vec![
            Pt2::new(hw, -hd),
            Pt2::new(hw, hd),
            Pt2::new(-hw, hd),
            Pt2::new(-hw, -hd),
        ]
    } else if round_steps <= 1 {
        vec![
            Pt2::new(hw - c, -hd),
            Pt2::new(hw, -hd + c),
            Pt2::new(hw, hd - c),
            Pt2::new(hw - c, hd),
            Pt2::new(-hw + c, hd),
            Pt2::new(-hw, hd - c),
            Pt2::new(-hw, -hd + c),
            Pt2::new(-hw + c, -hd),
        ]
    } else {
        make_rounded_rect_2d(0.0, 0.0, hw * 2.0, hd * 2.0, c, 0.0)
    };
    let n_ring = outer_2d.len();
    let steps = round_steps.max(1);
    let mut slices: Vec<(f64, f64)> = Vec::new();
    if bevel_bot {
        for i in 0..=steps {
            let ang = (K_PI * 0.5) * (i as f64 / steps as f64);
            let ins = if steps == 1 {
                d * (1.0 - i as f64)
            } else {
                d * (1.0 - ang.sin())
            };
            let zz = z_bot
                + if steps == 1 {
                    d * i as f64
                } else {
                    d * (1.0 - ang.cos())
                };
            slices.push((zz, ins));
        }
    } else {
        slices.push((z_bot, 0.0));
    }
    if bevel_top {
        for i in 0..=steps {
            let ang = (K_PI * 0.5) * (i as f64 / steps as f64);
            let ins = if steps == 1 {
                d * i as f64
            } else {
                d * (1.0 - ang.cos())
            };
            let zz = z_top - d
                + if steps == 1 {
                    d * i as f64
                } else {
                    d * ang.sin()
                };
            slices.push((zz, ins));
        }
    } else {
        slices.push((z_top, 0.0));
    }

    let rings_3d: Vec<Vec<Vec3>> = slices
        .iter()
        .map(|&(z, inset)| {
            let scale_x = ((hw - inset) / hw).max(0.1);
            let scale_y = ((hd - inset) / hd).max(0.1);
            outer_2d
                .iter()
                .map(|p| Vec3::new(center.x + p.x * scale_x, center.y + p.y * scale_y, z))
                .collect()
        })
        .collect();

    let mut tris = Vec::new();
    for s in 0..(rings_3d.len() - 1) {
        for i in 0..n_ring {
            let j = (i + 1) % n_ring;
            push_quad(
                &mut tris,
                rings_3d[s][i],
                rings_3d[s][j],
                rings_3d[s + 1][j],
                rings_3d[s + 1][i],
            );
        }
    }
    let tri_idx = triangulate_polygon_2d(&outer_2d);
    let first = &rings_3d[0];
    let last = rings_3d.last().unwrap();
    for chunk in tri_idx.chunks_exact(3) {
        let (a, b, c) = (chunk[0], chunk[1], chunk[2]);
        push_tri(&mut tris, first[a], first[c], first[b]);
        push_tri(&mut tris, last[a], last[b], last[c]);
    }
    ensure_outward_winding(&mut tris);
    tris
}

#[allow(clippy::too_many_arguments)]
fn make_axisymmetric_bevel_envelope(
    body: &Body,
    cx: f64,
    cy: f64,
    top_r: f64,
    bot_r: f64,
    max_r: f64,
    dist: f64,
    scope: &str,
    round_steps: i32,
) -> Vec<Triangle> {
    let h = body.bb_max.z - body.bb_min.z;
    let d = clamp_f64(dist, 0.2, (max_r * 0.45).min(h * 0.45));
    let z0 = body.bb_min.z - 0.02;
    let z1 = body.bb_max.z + 0.02;
    let r_mid = max_r + 0.2;
    let r_top = if top_r > 0.2 { top_r } else { max_r };
    let r_bot = if bot_r > 0.2 { bot_r } else { max_r };
    let sc = scope.trim().to_ascii_lowercase();
    let bevel_top = sc != "bottom";
    let bevel_bot = matches!(sc.as_str(), "bottom" | "all" | "all_outer");
    let steps = round_steps.max(1);

    let mut profile = Vec::new();
    profile.push(Pt2::new(0.0, z0));
    if bevel_bot && r_bot > d + 0.2 {
        let rb = r_mid.min(r_bot + 0.02);
        if steps == 1 {
            profile.push(Pt2::new(rb - d, z0));
            profile.push(Pt2::new(rb, z0 + d));
        } else {
            for i in 0..=steps {
                let a = (K_PI * 0.5) * (i as f64 / steps as f64);
                profile.push(Pt2::new(rb - d * (1.0 - a.sin()), z0 + d * (1.0 - a.cos())));
            }
        }
        if rb < r_mid - 0.1 {
            profile.push(Pt2::new(r_mid, z0 + d));
        }
    } else {
        profile.push(Pt2::new(r_mid, z0));
    }

    if bevel_top && r_top > d + 0.2 {
        let rt = r_mid.min(r_top + 0.02);
        if rt < r_mid - 0.1 {
            profile.push(Pt2::new(r_mid, z1 - d));
        }
        if steps == 1 {
            profile.push(Pt2::new(rt, z1 - d));
            profile.push(Pt2::new(rt - d, z1));
        } else {
            for i in 0..=steps {
                let a = (K_PI * 0.5) * (i as f64 / steps as f64);
                profile.push(Pt2::new(rt - d * (1.0 - a.cos()), z1 - d + d * a.sin()));
            }
        }
    } else {
        profile.push(Pt2::new(r_mid, z1));
    }
    profile.push(Pt2::new(0.0, z1));

    make_revolved_profile(&profile, 0.0, Vec3::new(cx, cy, 0.0), 32)
}

#[allow(clippy::too_many_arguments)]
fn apply_operation_to_bodies(
    bodies: &mut Vec<Body>,
    mut solid: Vec<Triangle>,
    operation: &str,
    target_body_id: &str,
    feature_id: &str,
    feature_name: &str,
    material_id: &str,
    color: &str,
    warnings: &mut Vec<String>,
    next_body_seq: &mut i32,
) {
    if solid.is_empty() {
        return;
    }
    ensure_outward_winding(&mut solid);
    let op = operation.trim().to_ascii_lowercase();
    if matches!(op.as_str(), "join" | "cut" | "intersect")
        && let Some(idx) = find_body_index(bodies, target_body_id)
    {
        let bool_op = match op.as_str() {
            "join" => BoolOp::Union,
            "cut" => BoolOp::Subtract,
            _ => BoolOp::Intersect,
        };
        let next = csg_boolean(&bodies[idx].tris, &solid, bool_op);
        if !next.is_empty() || matches!(bool_op, BoolOp::Subtract) {
            bodies[idx].tris = next;
            compute_body_metrics(&mut bodies[idx]);
        } else {
            warnings.push(format!("{feature_name}：布尔求交结果为空"));
        }
        return;
    }

    *next_body_seq += 1;
    let mat_id = if material_id.is_empty() {
        "aluminum"
    } else {
        material_id
    };
    let resolved_color = if color.trim().is_empty() {
        find_material(mat_id).default_hex.to_owned()
    } else {
        color.to_owned()
    };
    let mut body = Body {
        id: format!("body_{}", *next_body_seq),
        name: feature_name.to_owned(),
        feature_id: feature_id.to_owned(),
        material_id: mat_id.to_owned(),
        color: resolved_color,
        visible: true,
        tris: solid,
        edges: Vec::new(),
        volume_mm3: 0.0,
        area_mm2: 0.0,
        mass_grams: 0.0,
        bb_min: Vec3::default(),
        bb_max: Vec3::default(),
    };
    compute_body_metrics(&mut body);
    bodies.push(body);
}

pub fn evaluate_document(doc: &Value) -> EvalResult {
    let t0 = Instant::now();
    let empty_map = Map::new();
    let doc_map = doc.as_object().unwrap_or(&empty_map);
    let params = doc_map
        .get("parameters")
        .and_then(Value::as_object)
        .unwrap_or(&empty_map);
    let empty_vec: Vec<Value> = Vec::new();
    let features = doc_map
        .get("features")
        .and_then(Value::as_array)
        .unwrap_or(&empty_vec);

    let mut rollback = doc_map
        .get("rollbackIndex")
        .and_then(Value::as_i64)
        .unwrap_or(-1) as i32;
    if rollback < 0 || rollback >= features.len() as i32 {
        rollback = features.len() as i32 - 1;
    }

    let mut bodies: Vec<Body> = Vec::new();
    let mut sketches: Vec<SketchVisual> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut sketch_by_id: HashMap<String, SketchVisual> = HashMap::new();
    let mut next_body_seq = 0i32;

    for f_idx in 0..features.len() {
        if (f_idx as i32) > rollback {
            break;
        }
        let Some(feat) = features[f_idx].as_object() else {
            continue;
        };
        if feat.get("suppressed").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }

        let f_id = feat.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        let f_type = feat
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let f_name = str_or(feat, "name", &f_type).to_owned();
        let material_id = str_or(feat, "material", "aluminum").to_owned();
        let color_str = feat.get("color").and_then(Value::as_str).unwrap_or("");
        let color = if color_str.trim().is_empty() {
            find_material(&material_id).default_hex.to_owned()
        } else {
            color_str.to_owned()
        };
        let op = str_or(feat, "operation", "new").to_owned();
        let target_id = feat.get("targetBodyId").and_then(Value::as_str).unwrap_or("").to_owned();

        match f_type.as_str() {
            "sketch" => {
                let entities = feat
                    .get("entities")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let sv = SketchVisual {
                    id: f_id.clone(),
                    name: f_name,
                    plane: str_or(feat, "plane", "XY").to_ascii_uppercase(),
                    plane_offset: resolve_param_number(feat, "planeOffset", params, 0.0),
                    loops: build_sketch_loops(&entities, params),
                    entities,
                };
                sketch_by_id.insert(sv.id.clone(), sv.clone());
                sketches.push(sv);
            }
            "extrude" => {
                let sk_id = feat.get("sketchId").and_then(Value::as_str).unwrap_or("");
                let sk = sketch_by_id
                    .get(sk_id)
                    .or_else(|| sketches.last())
                    .cloned();
                let Some(sk) = sk else {
                    warnings.push(format!("{f_name}：未找到关联草图"));
                    continue;
                };
                let dist = resolve_param_number(feat, "distance", params, 20.0);
                let start_off = resolve_param_number(feat, "startOffset", params, 0.0);
                let sym = feat.get("symmetric").and_then(Value::as_bool).unwrap_or(false);
                let taper = resolve_param_number(feat, "taperDeg", params, 0.0);
                let thin = resolve_param_number(feat, "thinWall", params, 0.0);
                let (solid, warn) = make_extrude(&sk, dist, start_off, sym, taper, thin);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "revolve" => {
                let sk_id = feat.get("sketchId").and_then(Value::as_str).unwrap_or("");
                let sk = sketch_by_id
                    .get(sk_id)
                    .or_else(|| sketches.last())
                    .cloned();
                let Some(sk) = sk else {
                    warnings.push(format!("{f_name}：未找到关联草图"));
                    continue;
                };
                let ax = str_or(feat, "axis", "Z");
                let ax_off = resolve_param_number(feat, "axisOffset", params, 0.0);
                let angle = resolve_param_number(feat, "angleDeg", params, 360.0);
                let segs = clamp_i32(resolve_param_number(feat, "segments", params, 28.0) as i32, 8, 64);
                let (solid, warn) = make_revolve(&sk, ax, ax_off, angle, segs);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "box" => {
                let solid = make_box(
                    resolve_param_number(feat, "w", params, 40.0),
                    resolve_param_number(feat, "d", params, 30.0),
                    resolve_param_number(feat, "h", params, 20.0),
                    resolve_param_number(feat, "cx", params, 0.0),
                    resolve_param_number(feat, "cy", params, 0.0),
                    resolve_param_number(feat, "cz", params, 10.0),
                    resolve_param_number(feat, "chamfer", params, 0.0),
                );
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "cylinder" => {
                let fallback_r = if feat.contains_key("diameter") {
                    resolve_param_number(feat, "diameter", params, 30.0) * 0.5
                } else {
                    16.0
                };
                let solid = make_cylinder(
                    resolve_param_number(feat, "radius", params, fallback_r),
                    resolve_param_number(feat, "height", params, 30.0),
                    resolve_param_number(feat, "innerRadius", params, 0.0),
                    resolve_param_number(feat, "segments", params, 24.0) as i32,
                    str_or(feat, "axis", "Z"),
                    resolve_param_number(feat, "cx", params, 0.0),
                    resolve_param_number(feat, "cy", params, 0.0),
                    resolve_param_number(feat, "cz", params, 15.0),
                );
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "sphere" => {
                let solid = make_sphere(
                    resolve_param_number(feat, "radius", params, 18.0),
                    resolve_param_number(feat, "segU", params, 24.0) as i32,
                    resolve_param_number(feat, "segV", params, 14.0) as i32,
                    resolve_param_number(feat, "cx", params, 0.0),
                    resolve_param_number(feat, "cy", params, 0.0),
                    resolve_param_number(feat, "cz", params, 18.0),
                );
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "cone" => {
                let solid = make_cone(
                    resolve_param_number(feat, "bottomR", params, 20.0),
                    resolve_param_number(feat, "topR", params, 4.0),
                    resolve_param_number(feat, "height", params, 30.0),
                    resolve_param_number(feat, "segments", params, 24.0) as i32,
                    resolve_param_number(feat, "cx", params, 0.0),
                    resolve_param_number(feat, "cy", params, 0.0),
                    resolve_param_number(feat, "cz", params, 15.0),
                );
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "torus" => {
                let solid = make_torus(
                    resolve_param_number(feat, "majorR", params, 24.0),
                    resolve_param_number(feat, "minorR", params, 7.0),
                    resolve_param_number(feat, "majorSeg", params, 28.0) as i32,
                    resolve_param_number(feat, "minorSeg", params, 14.0) as i32,
                    resolve_param_number(feat, "cx", params, 0.0),
                    resolve_param_number(feat, "cy", params, 0.0),
                    resolve_param_number(feat, "cz", params, 7.0),
                );
                apply_operation_to_bodies(
                    &mut bodies,
                    solid,
                    &op,
                    &target_id,
                    &f_id,
                    &f_name,
                    &material_id,
                    &color,
                    &mut warnings,
                    &mut next_body_seq,
                );
            }
            "hole" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：没有可打孔的目标实体"));
                    continue;
                };
                let hole_type = str_or(feat, "holeType", "through").to_ascii_lowercase();
                let face = str_or(feat, "face", "top").to_ascii_lowercase();
                let diam = resolve_param_number(feat, "diameter", params, 8.0).max(0.5);
                let rad = diam * 0.5;
                let depth = resolve_param_number(feat, "depth", params, 10.0).max(0.5);
                let cb_diam = resolve_param_number(feat, "cbDiameter", params, diam * 1.7).max(diam + 1.0);
                let cb_depth = resolve_param_number(feat, "cbDepth", params, 3.0).max(0.5);
                let hx = resolve_param_number(feat, "x", params, 0.0);
                let hy = resolve_param_number(feat, "y", params, 0.0);

                let pat_mode = str_or(feat, "patternMode", "none").to_ascii_lowercase();
                let pat_count = clamp_i32(resolve_param_number(feat, "patternCount", params, 1.0) as i32, 1, 24);
                let pat_radius = resolve_param_number(feat, "patternRadius", params, 30.0);
                let pat_start_deg = resolve_param_number(feat, "patternStartAngleDeg", params, 0.0);
                let step_x = resolve_param_number(feat, "patternStepX", params, 20.0);
                let step_y = resolve_param_number(feat, "patternStepY", params, 0.0);

                let mut hole_centers = Vec::new();
                if pat_mode == "circular" && pat_count > 1 {
                    for i in 0..pat_count {
                        let ang = (pat_start_deg * K_PI / 180.0) + (2.0 * K_PI * i as f64) / pat_count as f64;
                        hole_centers.push(Pt2::new(hx + pat_radius * ang.cos(), hy + pat_radius * ang.sin()));
                    }
                } else if pat_mode == "linear" && pat_count > 1 {
                    for i in 0..pat_count {
                        hole_centers.push(Pt2::new(hx + step_x * i as f64, hy + step_y * i as f64));
                    }
                } else {
                    hole_centers.push(Pt2::new(hx, hy));
                }

                let target = &mut bodies[b_idx];
                let sx = target.bb_max.x - target.bb_min.x;
                let sy = target.bb_max.y - target.bb_min.y;
                let sz = target.bb_max.z - target.bb_min.z;
                let mut cutters = Vec::new();
                for hc in hole_centers {
                    if face == "front" || face == "back" {
                        let cut_h = if hole_type == "through" { sy + 0.1 } else { depth + 0.05 };
                        let cy = if hole_type == "through" {
                            0.5 * (target.bb_min.y + target.bb_max.y)
                        } else if face == "front" {
                            target.bb_min.y + 0.5 * depth - 0.025
                        } else {
                            target.bb_max.y - 0.5 * depth + 0.025
                        };
                        cutters.push(make_cylinder(rad, cut_h, 0.0, 20, "Y", hc.x, cy, hc.y));
                    } else if face == "left" || face == "right" {
                        let cut_h = if hole_type == "through" { sx + 0.1 } else { depth + 0.05 };
                        let cx = if hole_type == "through" {
                            0.5 * (target.bb_min.x + target.bb_max.x)
                        } else if face == "left" {
                            target.bb_min.x + 0.5 * depth - 0.025
                        } else {
                            target.bb_max.x - 0.5 * depth + 0.025
                        };
                        cutters.push(make_cylinder(rad, cut_h, 0.0, 20, "X", cx, hc.x, hc.y));
                    } else {
                        let cut_h = if hole_type == "through" { sz + 0.1 } else { depth + 0.05 };
                        let cz = if hole_type == "through" {
                            0.5 * (target.bb_min.z + target.bb_max.z)
                        } else if face == "bottom" {
                            target.bb_min.z + 0.5 * depth - 0.025
                        } else {
                            target.bb_max.z - 0.5 * depth + 0.025
                        };
                        cutters.push(make_cylinder(rad, cut_h, 0.0, 20, "Z", hc.x, hc.y, cz));
                        if hole_type == "counterbore" {
                            let cb_z = if face == "bottom" {
                                target.bb_min.z + 0.5 * cb_depth - 0.025
                            } else {
                                target.bb_max.z - 0.5 * cb_depth + 0.025
                            };
                            cutters.push(make_cylinder(cb_diam * 0.5, cb_depth + 0.05, 0.0, 20, "Z", hc.x, hc.y, cb_z));
                        }
                    }
                }
                let combined = union_meshes_list(&cutters);
                target.tris = csg_boolean(&target.tris, &combined, BoolOp::Subtract);
                compute_body_metrics(target);
            }
            "shell" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：没有可抽壳的目标实体"));
                    continue;
                };
                let target = &mut bodies[b_idx];
                let sx = target.bb_max.x - target.bb_min.x;
                let sy = target.bb_max.y - target.bb_min.y;
                let sz = target.bb_max.z - target.bb_min.z;
                let req_wall = resolve_param_number(feat, "wallThickness", params, 2.5);
                let max_allowed = sx.min(sy).min(sz) * 0.42;
                let wall = clamp_f64(req_wall, 0.3, max_allowed.max(0.3));
                if req_wall > max_allowed {
                    warnings.push(format!("{f_name}：壁厚过大，已自动限制为最大安全值"));
                }
                let open_face = str_or(feat, "openFace", "top").to_ascii_lowercase();
                let bb_center = target.bb_min.add(target.bb_max).mul(0.5);
                let scale_x = ((sx - 2.0 * wall) / sx.max(0.1)).max(0.05);
                let scale_y = ((sy - 2.0 * wall) / sy.max(0.1)).max(0.05);
                let shrink_pt = |mut p: Vec3| -> Vec3 {
                    p.x = bb_center.x + (p.x - bb_center.x) * scale_x;
                    p.y = bb_center.y + (p.y - bb_center.y) * scale_y;
                    if open_face == "top" {
                        let z_low = target.bb_min.z + wall;
                        let z_high = target.bb_max.z + 0.05;
                        let t = (p.z - target.bb_min.z) / sz.max(0.1);
                        p.z = z_low + t * (z_high - z_low);
                    } else if open_face == "bottom" {
                        let z_low = target.bb_min.z - 0.05;
                        let z_high = target.bb_max.z - wall;
                        let t = (p.z - target.bb_min.z) / sz.max(0.1);
                        p.z = z_low + t * (z_high - z_low);
                    } else {
                        let scale_z = ((sz - 2.0 * wall) / sz.max(0.1)).max(0.05);
                        p.z = bb_center.z + (p.z - bb_center.z) * scale_z;
                    }
                    p
                };
                let mut cavity = Vec::with_capacity(target.tris.len());
                for t in &target.tris {
                    push_tri(&mut cavity, shrink_pt(t.a), shrink_pt(t.b), shrink_pt(t.c));
                }
                ensure_outward_winding(&mut cavity);
                target.tris = csg_boolean(&target.tris, &cavity, BoolOp::Subtract);
                compute_body_metrics(target);
            }
            "chamfer" | "fillet" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：没有可倒边修饰的目标实体"));
                    continue;
                };
                let is_fillet = f_type == "fillet";
                let dist = resolve_param_number(
                    feat,
                    if is_fillet { "radius" } else { "distance" },
                    params,
                    if is_fillet { 2.5 } else { 1.5 },
                );
                let scope = str_or(feat, "scope", "top");
                let segs = if is_fillet {
                    clamp_i32(resolve_param_number(feat, "segments", params, 4.0) as i32, 2, 6)
                } else {
                    1
                };
                let target = &mut bodies[b_idx];
                let envelope = if let Some((cx, cy, top_r, bot_r, max_r)) = is_axisymmetric_footprint(target) {
                    make_axisymmetric_bevel_envelope(target, cx, cy, top_r, bot_r, max_r, dist, scope, segs)
                } else {
                    make_beveled_envelope_box(target.bb_min, target.bb_max, dist, scope, segs)
                };
                let beveled = csg_boolean(&target.tris, &envelope, BoolOp::Intersect);
                if !beveled.is_empty() {
                    target.tris = beveled;
                    compute_body_metrics(target);
                } else {
                    warnings.push(format!("{f_name}：倒角/圆角参数超出边界"));
                }
            }
            "linear_pattern" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：未找到阵列目标实体"));
                    continue;
                };
                let proto = bodies[b_idx].clone();
                let cx_cnt = clamp_i32(resolve_param_number(feat, "countX", params, 2.0) as i32, 1, 10);
                let cy_cnt = clamp_i32(resolve_param_number(feat, "countY", params, 1.0) as i32, 1, 10);
                let cz_cnt = clamp_i32(resolve_param_number(feat, "countZ", params, 1.0) as i32, 1, 6);
                let sx = resolve_param_number(feat, "spacingX", params, 45.0);
                let sy = resolve_param_number(feat, "spacingY", params, 45.0);
                let sz = resolve_param_number(feat, "spacingZ", params, 30.0);
                let merge = feat.get("mergeBodies").and_then(Value::as_bool).unwrap_or(true);

                let mut copies = Vec::new();
                for iz in 0..cz_cnt {
                    for iy in 0..cy_cnt {
                        for ix in 0..cx_cnt {
                            if ix == 0 && iy == 0 && iz == 0 {
                                continue;
                            }
                            let moved = translate_mesh(
                                &proto.tris,
                                Vec3::new(ix as f64 * sx, iy as f64 * sy, iz as f64 * sz),
                            );
                            if merge {
                                copies.push(moved);
                            } else {
                                let nm = format!("{} ({},{},{})", proto.name, ix + 1, iy + 1, iz + 1);
                                apply_operation_to_bodies(
                                    &mut bodies,
                                    moved,
                                    "new",
                                    "",
                                    &f_id,
                                    &nm,
                                    &proto.material_id,
                                    &proto.color,
                                    &mut warnings,
                                    &mut next_body_seq,
                                );
                            }
                        }
                    }
                }
                if merge && !copies.is_empty() {
                    copies.insert(0, bodies[b_idx].tris.clone());
                    bodies[b_idx].tris = union_meshes_list(&copies);
                    compute_body_metrics(&mut bodies[b_idx]);
                }
            }
            "circular_pattern" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：未找到环形阵列目标实体"));
                    continue;
                };
                let proto = bodies[b_idx].clone();
                let count = clamp_i32(resolve_param_number(feat, "count", params, 6.0) as i32, 2, 24);
                let angle_deg = clamp_f64(resolve_param_number(feat, "angleDeg", params, 360.0), 15.0, 360.0);
                let ax = str_or(feat, "axis", "Z").to_ascii_uppercase();
                let center_x = resolve_param_number(feat, "centerX", params, 0.0);
                let center_y = resolve_param_number(feat, "centerY", params, 0.0);
                let merge = feat.get("mergeBodies").and_then(Value::as_bool).unwrap_or(true);
                let origin = Vec3::new(center_x, center_y, 0.0);
                let unit_ax = match ax.as_str() {
                    "X" => Vec3::new(1.0, 0.0, 0.0),
                    "Y" => Vec3::new(0.0, 1.0, 0.0),
                    _ => Vec3::new(0.0, 0.0, 1.0),
                };
                let step_rad = if angle_deg >= 359.5 {
                    2.0 * K_PI / count as f64
                } else {
                    (angle_deg * K_PI / 180.0) / (count - 1).max(1) as f64
                };
                let mut copies = Vec::new();
                for i in 1..count {
                    let rad = step_rad * i as f64;
                    let mut rot_mesh = Vec::with_capacity(proto.tris.len());
                    for t in &proto.tris {
                        push_tri(
                            &mut rot_mesh,
                            rotate_rodrigues(t.a, origin, unit_ax, rad),
                            rotate_rodrigues(t.b, origin, unit_ax, rad),
                            rotate_rodrigues(t.c, origin, unit_ax, rad),
                        );
                    }
                    ensure_outward_winding(&mut rot_mesh);
                    if merge {
                        copies.push(rot_mesh);
                    } else {
                        let nm = format!("{} #{}", proto.name, i + 1);
                        apply_operation_to_bodies(
                            &mut bodies,
                            rot_mesh,
                            "new",
                            "",
                            &f_id,
                            &nm,
                            &proto.material_id,
                            &proto.color,
                            &mut warnings,
                            &mut next_body_seq,
                        );
                    }
                }
                if merge && !copies.is_empty() {
                    copies.insert(0, bodies[b_idx].tris.clone());
                    bodies[b_idx].tris = union_meshes_list(&copies);
                    compute_body_metrics(&mut bodies[b_idx]);
                }
            }
            "mirror" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    warnings.push(format!("{f_name}：未找到镜像目标实体"));
                    continue;
                };
                let proto = bodies[b_idx].clone();
                let plane = str_or(feat, "plane", "YZ").to_ascii_uppercase();
                let offset = resolve_param_number(feat, "planeOffset", params, 0.0);
                let keep_orig = feat.get("keepOriginal").and_then(Value::as_bool).unwrap_or(true);
                let merge = feat.get("mergeBodies").and_then(Value::as_bool).unwrap_or(false);
                let reflect_pt = |mut p: Vec3| -> Vec3 {
                    match plane.as_str() {
                        "XY" => p.z = 2.0 * offset - p.z,
                        "XZ" => p.y = 2.0 * offset - p.y,
                        _ => p.x = 2.0 * offset - p.x,
                    }
                    p
                };
                let mut mirrored = Vec::with_capacity(proto.tris.len());
                for t in &proto.tris {
                    push_tri(&mut mirrored, reflect_pt(t.a), reflect_pt(t.c), reflect_pt(t.b));
                }
                ensure_outward_winding(&mut mirrored);
                if !keep_orig {
                    bodies[b_idx].tris = mirrored;
                    compute_body_metrics(&mut bodies[b_idx]);
                } else if merge {
                    bodies[b_idx].tris = csg_boolean(&bodies[b_idx].tris, &mirrored, BoolOp::Union);
                    compute_body_metrics(&mut bodies[b_idx]);
                } else {
                    let nm = format!("{} (镜像)", proto.name);
                    apply_operation_to_bodies(
                        &mut bodies,
                        mirrored,
                        "new",
                        "",
                        &f_id,
                        &nm,
                        &proto.material_id,
                        &proto.color,
                        &mut warnings,
                        &mut next_body_seq,
                    );
                }
            }
            "boolean" => {
                let bool_type = str_or(feat, "op", "cut").to_ascii_lowercase();
                let keep_tool = feat.get("keepTool").and_then(Value::as_bool).unwrap_or(false);
                let mut t_idx = find_body_index(&bodies, &target_id);
                let mut u_idx = find_body_index(
                    &bodies,
                    feat.get("toolBodyId").and_then(Value::as_str).unwrap_or(""),
                );
                if t_idx == u_idx && bodies.len() >= 2 {
                    t_idx = Some(bodies.len() - 2);
                    u_idx = Some(bodies.len() - 1);
                }
                let (Some(ti), Some(ui)) = (t_idx, u_idx) else {
                    warnings.push(format!("{f_name}：布尔操作需要至少两个不同实体"));
                    continue;
                };
                if ti == ui {
                    warnings.push(format!("{f_name}：布尔操作需要至少两个不同实体"));
                    continue;
                }
                let b_op = match bool_type.as_str() {
                    "union" => BoolOp::Union,
                    "intersect" => BoolOp::Intersect,
                    _ => BoolOp::Subtract,
                };
                let next_tris = csg_boolean(&bodies[ti].tris, &bodies[ui].tris, b_op);
                bodies[ti].tris = next_tris;
                compute_body_metrics(&mut bodies[ti]);
                if !keep_tool {
                    bodies.remove(ui);
                }
            }
            "transform" => {
                let Some(b_idx) = find_body_index(&bodies, &target_id) else {
                    continue;
                };
                bodies[b_idx].tris = transform_mesh(
                    &bodies[b_idx].tris,
                    resolve_param_number(feat, "tx", params, 0.0),
                    resolve_param_number(feat, "ty", params, 0.0),
                    resolve_param_number(feat, "tz", params, 0.0),
                    resolve_param_number(feat, "rx", params, 0.0),
                    resolve_param_number(feat, "ry", params, 0.0),
                    resolve_param_number(feat, "rz", params, 0.0),
                    resolve_param_number(feat, "sx", params, 1.0).max(0.05),
                    resolve_param_number(feat, "sy", params, 1.0).max(0.05),
                    resolve_param_number(feat, "sz", params, 1.0).max(0.05),
                );
                compute_body_metrics(&mut bodies[b_idx]);
            }
            "mesh_import" => {
                if let Some(coords) = feat.get("triangles").and_then(Value::as_array) {
                    let mut imported = Vec::with_capacity(coords.len() / 9);
                    for chunk in coords.chunks_exact(9) {
                        let a = Vec3::new(
                            chunk[0].as_f64().unwrap_or(0.0),
                            chunk[1].as_f64().unwrap_or(0.0),
                            chunk[2].as_f64().unwrap_or(0.0),
                        );
                        let b = Vec3::new(
                            chunk[3].as_f64().unwrap_or(0.0),
                            chunk[4].as_f64().unwrap_or(0.0),
                            chunk[5].as_f64().unwrap_or(0.0),
                        );
                        let c = Vec3::new(
                            chunk[6].as_f64().unwrap_or(0.0),
                            chunk[7].as_f64().unwrap_or(0.0),
                            chunk[8].as_f64().unwrap_or(0.0),
                        );
                        push_tri(&mut imported, a, b, c);
                    }
                    if !imported.is_empty() {
                        apply_operation_to_bodies(
                            &mut bodies,
                            imported,
                            "new",
                            "",
                            &f_id,
                            &f_name,
                            &material_id,
                            &color,
                            &mut warnings,
                            &mut next_body_seq,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(hidden) = doc_map.get("hiddenBodyIds").and_then(Value::as_array) {
        let hidden_set: HashSet<&str> = hidden.iter().filter_map(Value::as_str).collect();
        for b in &mut bodies {
            if hidden_set.contains(b.id.as_str()) {
                b.visible = false;
            }
        }
    }

    let (mut total_vol, mut total_area, mut total_mass, mut total_tris) = (0.0, 0.0, 0.0, 0usize);
    let mut total_box = Aabb::default();
    for b in &bodies {
        if !b.visible {
            continue;
        }
        total_vol += b.volume_mm3;
        total_area += b.area_mm2;
        total_mass += b.mass_grams;
        total_tris += b.tris.len();
        if !b.tris.is_empty() {
            total_box.expand(b.bb_min);
            total_box.expand(b.bb_max);
        }
    }

    let rebuild_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let bbox_size = if total_box.is_valid() {
        json!([
            total_box.max.x - total_box.min.x,
            total_box.max.y - total_box.min.y,
            total_box.max.z - total_box.min.z
        ])
    } else {
        json!([0.0, 0.0, 0.0])
    };
    let total_metrics = json!({
        "bodyCount": bodies.len(),
        "sketchCount": sketches.len(),
        "triangleCount": total_tris,
        "volumeMm3": total_vol,
        "volumeCm3": total_vol * 0.001,
        "areaMm2": total_area,
        "areaCm2": total_area * 0.01,
        "massGrams": total_mass,
        "bboxSize": bbox_size,
        "rebuildMs": rebuild_ms,
        "warningCount": warnings.len()
    });

    EvalResult {
        bodies,
        sketches,
        warnings,
        rebuild_ms,
        total_metrics,
    }
}

pub fn encode_eval_result(res: &EvalResult, include_geometry: bool) -> Value {
    let bodies_json: Vec<Value> = res
        .bodies
        .iter()
        .map(|b| {
            let mut obj = json!({
                "id": b.id,
                "name": b.name,
                "featureId": b.feature_id,
                "materialId": b.material_id,
                "color": b.color,
                "visible": b.visible,
                "volumeMm3": b.volume_mm3,
                "volumeCm3": b.volume_mm3 * 0.001,
                "areaMm2": b.area_mm2,
                "massGrams": b.mass_grams,
                "triangles": b.tris.len(),
                "edgeCount": b.edges.len(),
                "bbMin": [b.bb_min.x, b.bb_min.y, b.bb_min.z],
                "bbMax": [b.bb_max.x, b.bb_max.y, b.bb_max.z],
                "size": [
                    b.bb_max.x - b.bb_min.x,
                    b.bb_max.y - b.bb_min.y,
                    b.bb_max.z - b.bb_min.z
                ]
            });
            if include_geometry && let Some(m) = obj.as_object_mut() {
                let mut tri_bytes = Vec::with_capacity(b.tris.len() * 12 * 4);
                for t in &b.tris {
                    for v in [
                        t.a.x, t.a.y, t.a.z, t.b.x, t.b.y, t.b.z, t.c.x, t.c.y, t.c.z, t.normal.x,
                        t.normal.y, t.normal.z,
                    ] {
                        tri_bytes.extend_from_slice(&(v as f32).to_le_bytes());
                    }
                }
                let mut edge_bytes = Vec::with_capacity(b.edges.len() * 7 * 4);
                for e in &b.edges {
                    for v in [
                        e.a.x,
                        e.a.y,
                        e.a.z,
                        e.b.x,
                        e.b.y,
                        e.b.z,
                        if e.is_crease { 1.0 } else { 0.0 },
                    ] {
                        edge_bytes.extend_from_slice(&(v as f32).to_le_bytes());
                    }
                }
                m.insert("trianglesB64".to_owned(), Value::String(B64.encode(&tri_bytes)));
                m.insert("edgesB64".to_owned(), Value::String(B64.encode(&edge_bytes)));
            }
            obj
        })
        .collect();

    let sketches_json: Vec<Value> = res
        .sketches
        .iter()
        .map(|s| {
            let loops_json: Vec<Value> = s
                .loops
                .iter()
                .map(|l| {
                    let pts_json: Vec<Value> = l.pts.iter().map(|p| json!([p.x, p.y])).collect();
                    json!({
                        "entityId": l.entity_id,
                        "role": l.role,
                        "pts": pts_json
                    })
                })
                .collect();
            json!({
                "id": s.id,
                "name": s.name,
                "plane": s.plane,
                "planeOffset": s.plane_offset,
                "entityCount": s.entities.len(),
                "entities": s.entities,
                "loops": loops_json
            })
        })
        .collect();

    json!({
        "ok": true,
        "bodies": bodies_json,
        "sketches": sketches_json,
        "warnings": res.warnings,
        "rebuildMs": res.rebuild_ms,
        "totalMetrics": res.total_metrics
    })
}
