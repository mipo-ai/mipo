use crate::csg::{BoolOp, csg_boolean, union_meshes_list};
use crate::expr::{evaluate_expression, resolve_param_number};
use crate::math::{
    K_PI, PlaneFrame, Pt2, SketchLoop, SketchVisual, Triangle, Vec3, clamp_f64, clamp_i32,
    clean_loop_points, ensure_outward_winding, make_circle_2d, make_polygon_2d,
    make_rounded_rect_2d, make_slot_2d, map_sketch_point, plane_frame_for, push_quad, push_tri,
    rotate_rodrigues, signed_area_2d, transform_mesh, triangulate_polygon_2d,
};
use serde_json::{Map, Value};

pub fn build_sketch_loops(entities: &[Value], params: &Map<String, Value>) -> Vec<SketchLoop> {
    let mut loops = Vec::new();
    for (idx_zero, item) in entities.iter().enumerate() {
        let idx = idx_zero + 1;
        let Some(e) = item.as_object() else { continue };
        let kind = e
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let role = if e
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("inner")
        {
            "inner".to_owned()
        } else {
            "outer".to_owned()
        };
        let entity_id = e
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ent_{idx}"));

        let centered = e.get("centered").and_then(Value::as_bool).unwrap_or(false);
        let equal = e.get("equal").and_then(Value::as_bool).unwrap_or(false);
        let cx = if centered {
            0.0
        } else {
            resolve_param_number(e, "cx", params, 0.0)
        };
        let cy = if centered {
            0.0
        } else {
            resolve_param_number(e, "cy", params, 0.0)
        };
        let rot = resolve_param_number(e, "rotation", params, 0.0);

        let mut pts = Vec::new();
        match kind.as_str() {
            "rect" => {
                let w = resolve_param_number(e, "w", params, 40.0).max(0.2);
                let h = if equal {
                    w
                } else {
                    resolve_param_number(e, "h", params, 30.0)
                }
                .max(0.2);
                let cr = resolve_param_number(e, "cornerRadius", params, 0.0);
                pts = make_rounded_rect_2d(cx, cy, w, h, cr, rot);
            }
            "circle" => {
                let fallback_r = if e.contains_key("diameter") {
                    resolve_param_number(e, "diameter", params, 30.0) * 0.5
                } else {
                    20.0
                };
                let r = resolve_param_number(e, "radius", params, fallback_r).max(0.2);
                let segs = clamp_i32(resolve_param_number(e, "segments", params, 24.0) as i32, 8, 64);
                pts = make_circle_2d(cx, cy, r, segs);
            }
            "polygon" => {
                let r = resolve_param_number(e, "radius", params, 20.0).max(0.2);
                let sides = clamp_i32(resolve_param_number(e, "sides", params, 6.0) as i32, 3, 24);
                pts = make_polygon_2d(cx, cy, r, sides, rot);
            }
            "slot" => {
                let len = resolve_param_number(e, "length", params, 36.0).max(1.0);
                let wid = resolve_param_number(e, "width", params, 12.0).max(0.5);
                pts = make_slot_2d(cx, cy, len.max(wid + 0.5), wid, rot);
            }
            "polyline" => {
                if let Some(raw_pts) = e.get("points").and_then(Value::as_array) {
                    for pv in raw_pts {
                        if let Some(pair) = pv.as_array()
                            && pair.len() >= 2
                        {
                            let px = if let Some(s) = pair[0].as_str() {
                                evaluate_expression(s, params)
                            } else {
                                pair[0].as_f64()
                            };
                            let py = if let Some(s) = pair[1].as_str() {
                                evaluate_expression(s, params)
                            } else {
                                pair[1].as_f64()
                            };
                            if let (Some(x), Some(y)) = (px, py)
                                && x.is_finite()
                                && y.is_finite()
                            {
                                pts.push(Pt2::new(x, y));
                            }
                        } else if let Some(pm) = pv.as_object() {
                            pts.push(Pt2::new(
                                resolve_param_number(pm, "x", params, 0.0),
                                resolve_param_number(pm, "y", params, 0.0),
                            ));
                        }
                    }
                    pts = clean_loop_points(&pts);
                }
            }
            _ => {}
        }

        if pts.len() >= 3 {
            if signed_area_2d(&pts) < 0.0 {
                pts.reverse();
            }
            loops.push(SketchLoop {
                entity_id,
                role,
                pts,
            });
        }
    }
    loops
}

pub fn make_box(w: f64, d: f64, h: f64, cx: f64, cy: f64, cz: f64, chamfer: f64) -> Vec<Triangle> {
    let bw = w.max(0.2);
    let bd = d.max(0.2);
    let bh = h.max(0.2);
    let c = clamp_f64(chamfer, 0.0, bw.min(bd).min(bh) * 0.42);
    if c < 0.05 {
        let (x0, x1) = (cx - bw * 0.5, cx + bw * 0.5);
        let (y0, y1) = (cy - bd * 0.5, cy + bd * 0.5);
        let (z0, z1) = (cz - bh * 0.5, cz + bh * 0.5);
        let p000 = Vec3::new(x0, y0, z0);
        let p100 = Vec3::new(x1, y0, z0);
        let p110 = Vec3::new(x1, y1, z0);
        let p010 = Vec3::new(x0, y1, z0);
        let p001 = Vec3::new(x0, y0, z1);
        let p101 = Vec3::new(x1, y0, z1);
        let p111 = Vec3::new(x1, y1, z1);
        let p011 = Vec3::new(x0, y1, z1);
        let mut out = Vec::with_capacity(12);
        push_quad(&mut out, p001, p101, p111, p011);
        push_quad(&mut out, p000, p010, p110, p100);
        push_quad(&mut out, p000, p100, p101, p001);
        push_quad(&mut out, p110, p010, p011, p111);
        push_quad(&mut out, p100, p110, p111, p101);
        push_quad(&mut out, p010, p000, p001, p011);
        return out;
    }

    let hw = bw * 0.5;
    let hd = bd * 0.5;
    let base_ring = [
        Pt2::new(hw - c, -hd),
        Pt2::new(hw, -hd + c),
        Pt2::new(hw, hd - c),
        Pt2::new(hw - c, hd),
        Pt2::new(-hw + c, hd),
        Pt2::new(-hw, hd - c),
        Pt2::new(-hw, -hd + c),
        Pt2::new(-hw + c, -hd),
    ];
    let ihw = (hw - c).max(0.05);
    let ihd = (hd - c).max(0.05);
    let ic = (c * 0.5).max(0.02);
    let inset_pts = [
        Pt2::new(ihw - ic, -ihd),
        Pt2::new(ihw, -ihd + ic),
        Pt2::new(ihw, ihd - ic),
        Pt2::new(ihw - ic, ihd),
        Pt2::new(-ihw + ic, ihd),
        Pt2::new(-ihw, ihd - ic),
        Pt2::new(-ihw, -ihd + ic),
        Pt2::new(-ihw + ic, -ihd),
    ];
    let z0 = cz - bh * 0.5;
    let z1 = cz - bh * 0.5 + c;
    let z2 = cz + bh * 0.5 - c;
    let z3 = cz + bh * 0.5;
    let mut r0 = [Vec3::default(); 8];
    let mut r1 = [Vec3::default(); 8];
    let mut r2 = [Vec3::default(); 8];
    let mut r3 = [Vec3::default(); 8];
    for i in 0..8 {
        r0[i] = Vec3::new(cx + inset_pts[i].x, cy + inset_pts[i].y, z0);
        r1[i] = Vec3::new(cx + base_ring[i].x, cy + base_ring[i].y, z1);
        r2[i] = Vec3::new(cx + base_ring[i].x, cy + base_ring[i].y, z2);
        r3[i] = Vec3::new(cx + inset_pts[i].x, cy + inset_pts[i].y, z3);
    }
    let mut cap = Vec::new();
    for i in 0..8 {
        let j = (i + 1) % 8;
        push_quad(&mut cap, r0[i], r1[i], r1[j], r0[j]);
        push_quad(&mut cap, r1[i], r2[i], r2[j], r1[j]);
        push_quad(&mut cap, r2[i], r3[i], r3[j], r2[j]);
    }
    let tri_idx = triangulate_polygon_2d(&inset_pts);
    for chunk in tri_idx.chunks_exact(3) {
        push_tri(&mut cap, r3[chunk[0]], r3[chunk[1]], r3[chunk[2]]);
        push_tri(&mut cap, r0[chunk[0]], r0[chunk[2]], r0[chunk[1]]);
    }
    ensure_outward_winding(&mut cap);
    cap
}

#[allow(clippy::too_many_arguments)]
pub fn make_cylinder(
    radius: f64,
    height: f64,
    inner_radius: f64,
    segments: i32,
    axis: &str,
    cx: f64,
    cy: f64,
    cz: f64,
) -> Vec<Triangle> {
    let r = radius.max(0.1);
    let h = height.max(0.1);
    let ir = clamp_f64(inner_radius, 0.0, (r - 0.1).max(0.0));
    let n = clamp_i32(segments, 8, 64) as usize;

    let mut tris = Vec::new();
    let z0 = -h * 0.5;
    let z1 = h * 0.5;

    let mut ob = Vec::with_capacity(n);
    let mut ot = Vec::with_capacity(n);
    for i in 0..n {
        let a = (2.0 * K_PI * i as f64) / n as f64;
        let x = r * a.cos();
        let y = r * a.sin();
        ob.push(Vec3::new(x, y, z0));
        ot.push(Vec3::new(x, y, z1));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        push_quad(&mut tris, ob[i], ob[j], ot[j], ot[i]);
    }

    if ir >= 0.08 {
        let mut ib = Vec::with_capacity(n);
        let mut it = Vec::with_capacity(n);
        for i in 0..n {
            let a = (2.0 * K_PI * i as f64) / n as f64;
            let x = ir * a.cos();
            let y = ir * a.sin();
            ib.push(Vec3::new(x, y, z0));
            it.push(Vec3::new(x, y, z1));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            push_quad(&mut tris, ib[j], ib[i], it[i], it[j]);
            push_quad(&mut tris, it[i], ot[i], ot[j], it[j]);
            push_quad(&mut tris, ib[j], ob[j], ob[i], ib[i]);
        }
    } else {
        let bot_c = Vec3::new(0.0, 0.0, z0);
        let top_c = Vec3::new(0.0, 0.0, z1);
        for i in 0..n {
            let j = (i + 1) % n;
            push_tri(&mut tris, top_c, ot[i], ot[j]);
            push_tri(&mut tris, bot_c, ob[j], ob[i]);
        }
    }

    let ax = axis.trim().to_ascii_uppercase();
    let (rx, ry) = match ax.as_str() {
        "X" => (0.0, 90.0),
        "Y" => (90.0, 0.0),
        _ => (0.0, 0.0),
    };
    let mut tris = transform_mesh(&tris, cx, cy, cz, rx, ry, 0.0, 1.0, 1.0, 1.0);
    ensure_outward_winding(&mut tris);
    tris
}

pub fn make_sphere(radius: f64, seg_u: i32, seg_v: i32, cx: f64, cy: f64, cz: f64) -> Vec<Triangle> {
    let r = radius.max(0.1);
    let su = clamp_i32(seg_u, 8, 48) as usize;
    let sv = clamp_i32(seg_v, 6, 32) as usize;
    let mut tris = Vec::new();
    let north = Vec3::new(cx, cy, cz + r);
    let south = Vec3::new(cx, cy, cz - r);

    let mut rings = vec![vec![Vec3::default(); su]; sv - 1];
    for iv in 1..sv {
        let phi = (K_PI * iv as f64) / sv as f64;
        let sp = phi.sin();
        let cp = phi.cos();
        for iu in 0..su {
            let th = (2.0 * K_PI * iu as f64) / su as f64;
            rings[iv - 1][iu] = Vec3::new(cx + r * sp * th.cos(), cy + r * sp * th.sin(), cz + r * cp);
        }
    }
    for iu in 0..su {
        let inn = (iu + 1) % su;
        push_tri(&mut tris, north, rings[0][inn], rings[0][iu]);
        push_tri(&mut tris, south, rings[sv - 2][iu], rings[sv - 2][inn]);
    }
    for iv in 0..(sv - 2) {
        for iu in 0..su {
            let inn = (iu + 1) % su;
            push_quad(&mut tris, rings[iv][iu], rings[iv][inn], rings[iv + 1][inn], rings[iv + 1][iu]);
        }
    }
    ensure_outward_winding(&mut tris);
    tris
}

pub fn make_cone(
    bottom_r: f64,
    top_r: f64,
    height: f64,
    segments: i32,
    cx: f64,
    cy: f64,
    cz: f64,
) -> Vec<Triangle> {
    let br = bottom_r.max(0.1);
    let tr = top_r.max(0.0);
    let h = height.max(0.1);
    let n = clamp_i32(segments, 8, 64) as usize;
    let z0 = cz - h * 0.5;
    let z1 = cz + h * 0.5;

    let mut bot = Vec::with_capacity(n);
    let mut top = Vec::with_capacity(n);
    for i in 0..n {
        let a = (2.0 * K_PI * i as f64) / n as f64;
        bot.push(Vec3::new(cx + br * a.cos(), cy + br * a.sin(), z0));
        top.push(Vec3::new(cx + tr * a.cos(), cy + tr * a.sin(), z1));
    }

    let mut tris = Vec::new();
    let bot_c = Vec3::new(cx, cy, z0);
    let top_c = Vec3::new(cx, cy, z1);
    for i in 0..n {
        let j = (i + 1) % n;
        push_tri(&mut tris, bot_c, bot[j], bot[i]);
        if tr < 0.05 {
            push_tri(&mut tris, bot[i], bot[j], top_c);
        } else {
            push_quad(&mut tris, bot[i], bot[j], top[j], top[i]);
            push_tri(&mut tris, top_c, top[i], top[j]);
        }
    }
    ensure_outward_winding(&mut tris);
    tris
}

pub fn make_torus(
    major_r: f64,
    minor_r: f64,
    major_seg: i32,
    minor_seg: i32,
    cx: f64,
    cy: f64,
    cz: f64,
) -> Vec<Triangle> {
    let big_r = major_r.max(0.5);
    let r = clamp_f64(minor_r, 0.1, big_r * 0.92);
    let maj = clamp_i32(major_seg, 10, 48) as usize;
    let min = clamp_i32(minor_seg, 8, 32) as usize;

    let mut grid = vec![vec![Vec3::default(); min]; maj];
    for (i, row) in grid.iter_mut().enumerate() {
        let u = (2.0 * K_PI * i as f64) / maj as f64;
        let (cu, su) = (u.cos(), u.sin());
        for (j, cell) in row.iter_mut().enumerate() {
            let v = (2.0 * K_PI * j as f64) / min as f64;
            let rad = big_r + r * v.cos();
            *cell = Vec3::new(cx + rad * cu, cy + rad * su, cz + r * v.sin());
        }
    }
    let mut tris = Vec::new();
    for i in 0..maj {
        let inn = (i + 1) % maj;
        for j in 0..min {
            let jn = (j + 1) % min;
            push_quad(&mut tris, grid[i][j], grid[inn][j], grid[inn][jn], grid[i][jn]);
        }
    }
    ensure_outward_winding(&mut tris);
    tris
}

fn extrude_single_loop(
    frame: &PlaneFrame,
    pts: &[Pt2],
    mut d0: f64,
    mut d1: f64,
    taper_deg: f64,
) -> Vec<Triangle> {
    if pts.len() < 3 {
        return Vec::new();
    }
    if d1 < d0 {
        std::mem::swap(&mut d0, &mut d1);
    }
    let h = (d1 - d0).max(0.05);
    let tri_idx = triangulate_polygon_2d(pts);
    if tri_idx.is_empty() {
        return Vec::new();
    }

    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in pts {
        cx += p.x;
        cy += p.y;
    }
    cx /= pts.len() as f64;
    cy /= pts.len() as f64;

    let mut max_rad = 1.0f64;
    for p in pts {
        max_rad = max_rad.max((p.x - cx).hypot(p.y - cy));
    }
    let tan_taper = (clamp_f64(taper_deg, -45.0, 45.0) * K_PI / 180.0).tan();
    let scale_top = (1.0 + (h * tan_taper) / max_rad).max(0.12);

    let n = pts.len();
    let mut bot = Vec::with_capacity(n);
    let mut top = Vec::with_capacity(n);
    for p in pts {
        bot.push(map_sketch_point(frame, *p, d0));
        let top_pt = Pt2::new(cx + (p.x - cx) * scale_top, cy + (p.y - cy) * scale_top);
        top.push(map_sketch_point(frame, top_pt, d1));
    }

    let mut tris = Vec::new();
    for chunk in tri_idx.chunks_exact(3) {
        let (i0, i1, i2) = (chunk[0], chunk[1], chunk[2]);
        push_tri(&mut tris, top[i0], top[i1], top[i2]);
        push_tri(&mut tris, bot[i0], bot[i2], bot[i1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        push_quad(&mut tris, bot[i], bot[j], top[j], top[i]);
    }
    ensure_outward_winding(&mut tris);
    tris
}

fn inset_loop_about_center(pts: &[Pt2], wall_thickness: f64) -> Vec<Pt2> {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (1e9f64, -1e9f64, 1e9f64, -1e9f64);
    for p in pts {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);
    let sx = ((max_x - min_x - 2.0 * wall_thickness) / (max_x - min_x).max(0.1)).max(0.1);
    let sy = ((max_y - min_y - 2.0 * wall_thickness) / (max_y - min_y).max(0.1)).max(0.1);
    pts.iter()
        .map(|p| Pt2::new(cx + (p.x - cx) * sx, cy + (p.y - cy) * sy))
        .collect()
}

pub fn make_extrude(
    sketch: &SketchVisual,
    distance: f64,
    start_offset: f64,
    symmetric: bool,
    taper_deg: f64,
    thin_wall: f64,
) -> (Vec<Triangle>, Option<String>) {
    let frame = plane_frame_for(&sketch.plane, sketch.plane_offset);
    let dist = if distance.abs() < 0.05 { 10.0 } else { distance };
    let (d0, d1) = if symmetric {
        (start_offset - dist * 0.5, start_offset + dist * 0.5)
    } else {
        (start_offset, start_offset + dist)
    };

    let mut outer_solids = Vec::new();
    let mut inner_cutters = Vec::new();
    for l in &sketch.loops {
        if l.role == "inner" {
            let cut = extrude_single_loop(&frame, &l.pts, d0.min(d1) - 0.05, d0.max(d1) + 0.05, taper_deg);
            if !cut.is_empty() {
                inner_cutters.push(cut);
            }
        } else {
            let mut sol = extrude_single_loop(&frame, &l.pts, d0, d1, taper_deg);
            if !sol.is_empty() {
                if thin_wall >= 0.15 {
                    let inner_pts = inset_loop_about_center(&l.pts, thin_wall);
                    let hollow_cut = extrude_single_loop(
                        &frame,
                        &inner_pts,
                        d0.min(d1) - 0.05,
                        d0.max(d1) + 0.05,
                        taper_deg,
                    );
                    if !hollow_cut.is_empty() {
                        sol = csg_boolean(&sol, &hollow_cut, BoolOp::Subtract);
                    }
                }
                outer_solids.push(sol);
            }
        }
    }

    if outer_solids.is_empty() {
        return (Vec::new(), Some("拉伸草图缺少有效的实体闭合轮廓".to_owned()));
    }

    let mut result = union_meshes_list(&outer_solids);
    if !inner_cutters.is_empty() {
        let cutters = union_meshes_list(&inner_cutters);
        result = csg_boolean(&result, &cutters, BoolOp::Subtract);
    }
    ensure_outward_winding(&mut result);
    (result, None)
}

pub fn make_revolve(
    sketch: &SketchVisual,
    axis: &str,
    axis_offset: f64,
    angle_deg: f64,
    segments: i32,
) -> (Vec<Triangle>, Option<String>) {
    let frame = plane_frame_for(&sketch.plane, sketch.plane_offset);
    let sweep_deg = clamp_f64(angle_deg, 5.0, 360.0);
    let full_loop = sweep_deg >= 359.5;
    let n_seg = clamp_i32(segments, 8, 64) as usize;

    let (rot_origin, rot_axis) = match axis.trim().to_ascii_uppercase().as_str() {
        "X" => (Vec3::new(0.0, axis_offset, 0.0), Vec3::new(1.0, 0.0, 0.0)),
        "Y" => (Vec3::new(axis_offset, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        _ => (Vec3::new(axis_offset, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
    };

    let sweep_rad = sweep_deg * K_PI / 180.0;
    let revolve_loop = |pts: &[Pt2]| -> Vec<Triangle> {
        let n_pts = pts.len();
        if n_pts < 3 {
            return Vec::new();
        }
        let ring_count = if full_loop { n_seg } else { n_seg + 1 };
        let mut rings = vec![vec![Vec3::default(); n_pts]; ring_count];
        for (s, ring) in rings.iter_mut().enumerate() {
            let ang = (sweep_rad * s as f64) / n_seg as f64;
            for (i, pt) in pts.iter().enumerate() {
                let p = map_sketch_point(&frame, *pt, 0.0);
                ring[i] = rotate_rodrigues(p, rot_origin, rot_axis, ang);
            }
        }
        let mut tris = Vec::new();
        for s in 0..n_seg {
            let sn = if full_loop { (s + 1) % n_seg } else { s + 1 };
            for i in 0..n_pts {
                let inn = (i + 1) % n_pts;
                push_quad(&mut tris, rings[s][i], rings[sn][i], rings[sn][inn], rings[s][inn]);
            }
        }
        if !full_loop {
            let tri_idx = triangulate_polygon_2d(pts);
            let first = &rings[0];
            let last = rings.last().unwrap();
            for chunk in tri_idx.chunks_exact(3) {
                let (i0, i1, i2) = (chunk[0], chunk[1], chunk[2]);
                push_tri(&mut tris, first[i0], first[i2], first[i1]);
                push_tri(&mut tris, last[i0], last[i1], last[i2]);
            }
        }
        ensure_outward_winding(&mut tris);
        tris
    };

    let mut outers = Vec::new();
    let mut inners = Vec::new();
    for l in &sketch.loops {
        let mesh = revolve_loop(&l.pts);
        if mesh.is_empty() {
            continue;
        }
        if l.role == "inner" {
            inners.push(mesh);
        } else {
            outers.push(mesh);
        }
    }
    if outers.is_empty() {
        return (Vec::new(), Some("旋转特征缺少有效的闭合草图轮廓".to_owned()));
    }
    let mut res = union_meshes_list(&outers);
    if !inners.is_empty() {
        res = csg_boolean(&res, &union_meshes_list(&inners), BoolOp::Subtract);
    }
    ensure_outward_winding(&mut res);
    (res, None)
}
