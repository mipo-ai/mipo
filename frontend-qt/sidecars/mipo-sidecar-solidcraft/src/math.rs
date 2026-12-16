use serde_json::{Value, json};
use std::collections::HashMap;
use std::f64::consts::PI;

pub const K_PI: f64 = PI;
pub const K_EPS: f64 = 1e-5;

#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    pub fn div(self, s: f64) -> Self {
        if s != 0.0 {
            Self::new(self.x / s, self.y / s, self.z / s)
        } else {
            Self::default()
        }
    }
    pub fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn length_sq(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn length(self) -> f64 {
        self.length_sq().sqrt()
    }
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > 1e-12 {
            self.div(len)
        } else {
            Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pt2 {
    pub x: f64,
    pub y: f64,
}

impl Pt2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct EdgeSegment {
    pub a: Vec3,
    pub b: Vec3,
    pub is_crease: bool,
}

#[derive(Clone, Debug)]
pub struct MaterialSpec {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub default_hex: &'static str,
    pub density_gcm3: f64,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub id: String,
    pub name: String,
    pub feature_id: String,
    pub material_id: String,
    pub color: String,
    pub visible: bool,
    pub tris: Vec<Triangle>,
    pub edges: Vec<EdgeSegment>,
    pub volume_mm3: f64,
    pub area_mm2: f64,
    pub mass_grams: f64,
    pub bb_min: Vec3,
    pub bb_max: Vec3,
}

#[derive(Clone, Debug)]
pub struct SketchLoop {
    pub entity_id: String,
    pub role: String,
    pub pts: Vec<Pt2>,
}

#[derive(Clone, Debug)]
pub struct SketchVisual {
    pub id: String,
    pub name: String,
    pub plane: String,
    pub plane_offset: f64,
    pub loops: Vec<SketchLoop>,
    pub entities: Vec<Value>,
}

#[derive(Clone, Copy, Debug)]
pub struct PlaneFrame {
    pub origin: Vec3,
    pub axis_u: Vec3,
    pub axis_v: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for Aabb {
    fn default() -> Self {
        Self {
            min: Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }
}

impl Aabb {
    pub fn expand(&mut self, p: Vec3) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.min.z = self.min.z.min(p.z);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
        self.max.z = self.max.z.max(p.z);
    }

    pub fn is_valid(&self) -> bool {
        self.min.x <= self.max.x && self.min.y <= self.max.y && self.min.z <= self.max.z
    }

    pub fn overlaps(&self, o: &Self, eps: f64) -> bool {
        self.min.x <= o.max.x + eps
            && self.max.x + eps >= o.min.x
            && self.min.y <= o.max.y + eps
            && self.max.y + eps >= o.min.y
            && self.min.z <= o.max.z + eps
            && self.max.z + eps >= o.min.z
    }
}

pub fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

pub fn clamp_i32(v: i32, lo: i32, hi: i32) -> i32 {
    v.max(lo).min(hi)
}

pub fn compute_face_normal(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    b.sub(a).cross(c.sub(a)).normalized()
}

pub fn push_tri(out: &mut Vec<Triangle>, a: Vec3, b: Vec3, c: Vec3) {
    let n = compute_face_normal(a, b, c);
    if n.length_sq() < 1e-12 {
        return;
    }
    out.push(Triangle { a, b, c, normal: n });
}

pub fn push_quad(out: &mut Vec<Triangle>, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    push_tri(out, a, b, c);
    push_tri(out, a, c, d);
}

pub fn compute_aabb(tris: &[Triangle]) -> Aabb {
    let mut b = Aabb::default();
    for t in tris {
        b.expand(t.a);
        b.expand(t.b);
        b.expand(t.c);
    }
    b
}

pub fn compute_signed_volume(tris: &[Triangle]) -> f64 {
    let mut vol6 = 0.0;
    for t in tris {
        vol6 += t.a.dot(t.b.cross(t.c));
    }
    vol6 / 6.0
}

pub fn ensure_outward_winding(tris: &mut [Triangle]) {
    if tris.is_empty() {
        return;
    }
    if compute_signed_volume(tris) < 0.0 {
        for t in tris.iter_mut() {
            std::mem::swap(&mut t.b, &mut t.c);
            t.normal = compute_face_normal(t.a, t.b, t.c);
        }
    } else {
        for t in tris.iter_mut() {
            t.normal = compute_face_normal(t.a, t.b, t.c);
        }
    }
}

pub fn material_library() -> Vec<MaterialSpec> {
    vec![
        MaterialSpec { id: "aluminum", name_zh: "6061 铝合金", name_en: "Aluminum 6061", default_hex: "#b8c4d0", density_gcm3: 2.70 },
        MaterialSpec { id: "steel", name_zh: "304 不锈钢", name_en: "Stainless 304", default_hex: "#8e9aa8", density_gcm3: 7.93 },
        MaterialSpec { id: "titanium", name_zh: "TC4 钛合金", name_en: "Titanium TC4", default_hex: "#9aa0a8", density_gcm3: 4.43 },
        MaterialSpec { id: "brass", name_zh: "黄铜 H62", name_en: "Brass H62", default_hex: "#d4a84f", density_gcm3: 8.50 },
        MaterialSpec { id: "copper", name_zh: "紫铜 T2", name_en: "Copper T2", default_hex: "#c87450", density_gcm3: 8.96 },
        MaterialSpec { id: "pla", name_zh: "PLA 3D打印", name_en: "PLA Filament", default_hex: "#3b82f6", density_gcm3: 1.24 },
        MaterialSpec { id: "abs", name_zh: "ABS 工程塑料", name_en: "ABS Plastic", default_hex: "#f59e0b", density_gcm3: 1.04 },
        MaterialSpec { id: "acrylic", name_zh: "亚克力", name_en: "Acrylic", default_hex: "#67e8f9", density_gcm3: 1.18 },
    ]
}

pub fn find_material(material_id: &str) -> MaterialSpec {
    let key = material_id.trim().to_ascii_lowercase();
    let lib = material_library();
    for m in &lib {
        if m.id == key {
            return m.clone();
        }
    }
    lib.into_iter().next().unwrap()
}

pub fn material_library_json() -> Value {
    let arr: Vec<Value> = material_library()
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "nameZh": m.name_zh,
                "nameEn": m.name_en,
                "defaultHex": m.default_hex,
                "densityGcm3": m.density_gcm3
            })
        })
        .collect();
    Value::Array(arr)
}

pub fn plane_frame_for(plane_name: &str, offset: f64) -> PlaneFrame {
    match plane_name.trim().to_ascii_uppercase().as_str() {
        "XZ" => PlaneFrame {
            origin: Vec3::new(0.0, offset, 0.0),
            axis_u: Vec3::new(1.0, 0.0, 0.0),
            axis_v: Vec3::new(0.0, 0.0, 1.0),
            normal: Vec3::new(0.0, 1.0, 0.0),
        },
        "YZ" => PlaneFrame {
            origin: Vec3::new(offset, 0.0, 0.0),
            axis_u: Vec3::new(0.0, 1.0, 0.0),
            axis_v: Vec3::new(0.0, 0.0, 1.0),
            normal: Vec3::new(1.0, 0.0, 0.0),
        },
        _ => PlaneFrame {
            origin: Vec3::new(0.0, 0.0, offset),
            axis_u: Vec3::new(1.0, 0.0, 0.0),
            axis_v: Vec3::new(0.0, 1.0, 0.0),
            normal: Vec3::new(0.0, 0.0, 1.0),
        },
    }
}

pub fn map_sketch_point(frame: &PlaneFrame, pt: Pt2, normal_shift: f64) -> Vec3 {
    frame
        .origin
        .add(frame.axis_u.mul(pt.x))
        .add(frame.axis_v.mul(pt.y))
        .add(frame.normal.mul(normal_shift))
}

pub fn signed_area_2d(pts: &[Pt2]) -> f64 {
    let n = pts.len();
    let mut area2 = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        area2 += a.x * b.y - b.x * a.y;
    }
    0.5 * area2
}

pub fn cross_2d(a: Pt2, b: Pt2, c: Pt2) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

pub fn point_in_triangle_2d(p: Pt2, a: Pt2, b: Pt2, c: Pt2) -> bool {
    let c1 = cross_2d(a, b, p);
    let c2 = cross_2d(b, c, p);
    let c3 = cross_2d(c, a, p);
    c1 >= -1e-7 && c2 >= -1e-7 && c3 >= -1e-7
}

pub fn clean_loop_points(raw: &[Pt2]) -> Vec<Pt2> {
    let mut cleaned: Vec<Pt2> = Vec::with_capacity(raw.len());
    for &pt in raw {
        if let Some(prev) = cleaned.last()
            && (pt.x - prev.x).hypot(pt.y - prev.y) < 1e-5
        {
            continue;
        }
        cleaned.push(pt);
    }
    if cleaned.len() >= 2 {
        let first = cleaned[0];
        let last = *cleaned.last().unwrap();
        if (first.x - last.x).hypot(first.y - last.y) < 1e-5 {
            cleaned.pop();
        }
    }
    cleaned
}

fn rotate_2d_loop(mut pts: Vec<Pt2>, rot_deg: f64, cx: f64, cy: f64) -> Vec<Pt2> {
    if rot_deg.abs() < 1e-6 {
        for p in &mut pts {
            p.x += cx;
            p.y += cy;
        }
        return pts;
    }
    let rad = rot_deg * K_PI / 180.0;
    let co = rad.cos();
    let si = rad.sin();
    for p in &mut pts {
        let x = p.x * co - p.y * si + cx;
        let y = p.x * si + p.y * co + cy;
        *p = Pt2::new(x, y);
    }
    pts
}

pub fn make_rounded_rect_2d(cx: f64, cy: f64, w: f64, h: f64, corner_radius: f64, rot_deg: f64) -> Vec<Pt2> {
    let hw = (w * 0.5).max(0.1);
    let hh = (h * 0.5).max(0.1);
    let r = clamp_f64(corner_radius, 0.0, hw.min(hh) * 0.96);
    let mut pts = Vec::new();
    if r < 0.05 {
        pts.extend_from_slice(&[
            Pt2::new(-hw, -hh),
            Pt2::new(hw, -hh),
            Pt2::new(hw, hh),
            Pt2::new(-hw, hh),
        ]);
    } else {
        let arc_seg = 5;
        let corners = [
            (hw - r, -hh + r, -K_PI * 0.5),
            (hw - r, hh - r, 0.0),
            (-hw + r, hh - r, K_PI * 0.5),
            (-hw + r, -hh + r, K_PI),
        ];
        for (ccx, ccy, a0) in corners {
            for i in 0..=arc_seg {
                let a = a0 + (K_PI * 0.5) * (i as f64 / arc_seg as f64);
                pts.push(Pt2::new(ccx + r * a.cos(), ccy + r * a.sin()));
            }
        }
    }
    rotate_2d_loop(pts, rot_deg, cx, cy)
}

pub fn make_circle_2d(cx: f64, cy: f64, radius: f64, segments: i32) -> Vec<Pt2> {
    let n = clamp_i32(segments, 8, 64) as usize;
    let r = radius.max(0.1);
    (0..n)
        .map(|i| {
            let a = (2.0 * K_PI * i as f64) / n as f64;
            Pt2::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

pub fn make_polygon_2d(cx: f64, cy: f64, radius: f64, sides: i32, rot_deg: f64) -> Vec<Pt2> {
    let n = clamp_i32(sides, 3, 24) as usize;
    let r = radius.max(0.1);
    let rot_rad = rot_deg * K_PI / 180.0;
    (0..n)
        .map(|i| {
            let a = (2.0 * K_PI * i as f64) / n as f64 + rot_rad;
            Pt2::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

pub fn make_slot_2d(cx: f64, cy: f64, length: f64, width: f64, rot_deg: f64) -> Vec<Pt2> {
    let r = (width * 0.5).max(0.2);
    let half_span = ((length - width) * 0.5).max(0.0);
    let arc_seg = 8;
    let mut pts = Vec::new();
    for i in 0..=arc_seg {
        let a = -K_PI * 0.5 + K_PI * (i as f64 / arc_seg as f64);
        pts.push(Pt2::new(half_span + r * a.cos(), r * a.sin()));
    }
    for i in 0..=arc_seg {
        let a = K_PI * 0.5 + K_PI * (i as f64 / arc_seg as f64);
        pts.push(Pt2::new(-half_span + r * a.cos(), r * a.sin()));
    }
    rotate_2d_loop(pts, rot_deg, cx, cy)
}

pub fn triangulate_polygon_2d(pts: &[Pt2]) -> Vec<usize> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        if cross_2d(pts[0], pts[1], pts[2]).abs() < 1e-10 {
            return Vec::new();
        }
        return if signed_area_2d(pts) >= 0.0 {
            vec![0, 1, 2]
        } else {
            vec![0, 2, 1]
        };
    }

    let mut ring: Vec<usize> = (0..n).collect();
    if signed_area_2d(pts) < 0.0 {
        ring.reverse();
    }

    let mut out = Vec::new();
    let max_iters = n * n + 16;
    let mut guard = 0;
    while ring.len() > 3 && guard < max_iters {
        guard += 1;
        let mut clipped = false;
        let m = ring.len();
        for i in 0..m {
            let prev = ring[(i + m - 1) % m];
            let curr = ring[i];
            let next = ring[(i + 1) % m];
            let a = pts[prev];
            let b = pts[curr];
            let c = pts[next];
            if cross_2d(a, b, c) <= 1e-8 {
                continue;
            }
            let mut contains_other = false;
            for &idx in &ring {
                if idx == prev || idx == curr || idx == next {
                    continue;
                }
                if point_in_triangle_2d(pts[idx], a, b, c) {
                    contains_other = true;
                    break;
                }
            }
            if contains_other {
                continue;
            }
            out.push(prev);
            out.push(curr);
            out.push(next);
            ring.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if ring.len() == 3 {
        out.push(ring[0]);
        out.push(ring[1]);
        out.push(ring[2]);
    }
    out
}

pub fn rotate_rodrigues(p: Vec3, origin: Vec3, unit_axis: Vec3, rad: f64) -> Vec3 {
    let v = p.sub(origin);
    let co = rad.cos();
    let si = rad.sin();
    origin
        .add(v.mul(co))
        .add(unit_axis.cross(v).mul(si))
        .add(unit_axis.mul(unit_axis.dot(v) * (1.0 - co)))
}

#[allow(clippy::too_many_arguments)]
pub fn transform_mesh(
    src: &[Triangle],
    tx: f64,
    ty: f64,
    tz: f64,
    rx_deg: f64,
    ry_deg: f64,
    rz_deg: f64,
    sx: f64,
    sy: f64,
    sz: f64,
) -> Vec<Triangle> {
    let rx = rx_deg * K_PI / 180.0;
    let ry = ry_deg * K_PI / 180.0;
    let rz = rz_deg * K_PI / 180.0;
    let ax_x = Vec3::new(1.0, 0.0, 0.0);
    let ax_y = Vec3::new(0.0, 1.0, 0.0);
    let ax_z = Vec3::new(0.0, 0.0, 1.0);
    let xform = |mut p: Vec3| -> Vec3 {
        p = Vec3::new(p.x * sx, p.y * sy, p.z * sz);
        if rx.abs() > 1e-8 {
            p = rotate_rodrigues(p, Vec3::default(), ax_x, rx);
        }
        if ry.abs() > 1e-8 {
            p = rotate_rodrigues(p, Vec3::default(), ax_y, ry);
        }
        if rz.abs() > 1e-8 {
            p = rotate_rodrigues(p, Vec3::default(), ax_z, rz);
        }
        p.add(Vec3::new(tx, ty, tz))
    };
    let flips_winding = (sx * sy * sz) < 0.0;
    let mut out = Vec::with_capacity(src.len());
    for t in src {
        let a = xform(t.a);
        let mut b = xform(t.b);
        let mut c = xform(t.c);
        if flips_winding {
            std::mem::swap(&mut b, &mut c);
        }
        push_tri(&mut out, a, b, c);
    }
    out
}

pub fn translate_mesh(src: &[Triangle], delta: Vec3) -> Vec<Triangle> {
    src.iter()
        .map(|t| Triangle {
            a: t.a.add(delta),
            b: t.b.add(delta),
            c: t.c.add(delta),
            normal: t.normal,
        })
        .collect()
}

pub fn make_revolved_profile(
    profile_rz: &[Pt2],
    axis_offset: f64,
    center: Vec3,
    segments: i32,
) -> Vec<Triangle> {
    let n_seg = clamp_i32(segments, 12, 64) as usize;
    let n_pts = profile_rz.len();
    if n_pts < 3 {
        return Vec::new();
    }
    let mut rings = vec![vec![Vec3::default(); n_pts]; n_seg];
    for (s, ring) in rings.iter_mut().enumerate() {
        let a = (2.0 * K_PI * s as f64) / n_seg as f64;
        let co = a.cos();
        let si = a.sin();
        for (i, pt) in profile_rz.iter().enumerate() {
            let r = (pt.x + axis_offset).max(0.0);
            let z = pt.y;
            ring[i] = Vec3::new(center.x + r * co, center.y + r * si, center.z + z);
        }
    }
    let mut tris = Vec::new();
    for s in 0..n_seg {
        let sn = (s + 1) % n_seg;
        for i in 0..n_pts {
            let inn = (i + 1) % n_pts;
            push_quad(&mut tris, rings[s][i], rings[sn][i], rings[sn][inn], rings[s][inn]);
        }
    }
    ensure_outward_winding(&mut tris);
    tris
}

pub fn extract_crease_edges(tris: &[Triangle], angle_deg: f64) -> Vec<EdgeSegment> {
    if tris.is_empty() {
        return Vec::new();
    }
    let cos_threshold = (clamp_f64(angle_deg, 1.0, 179.0) * K_PI / 180.0).cos();
    let quantize = |v: Vec3| -> [i64; 3] {
        [
            (v.x * 1000.0).round() as i64,
            (v.y * 1000.0).round() as i64,
            (v.z * 1000.0).round() as i64,
        ]
    };

    struct EdgeInfo {
        a: Vec3,
        b: Vec3,
        n1: Vec3,
        count: i32,
        crease: bool,
    }

    let mut map: HashMap<([i64; 3], [i64; 3]), usize> = HashMap::with_capacity(tris.len() * 2);
    let mut infos: Vec<EdgeInfo> = Vec::with_capacity(tris.len() * 2);

    let mut add_edge = |u: Vec3, v: Vec3, normal: Vec3| {
        let qu = quantize(u);
        let qv = quantize(v);
        if qu == qv {
            return;
        }
        let key = if qu < qv { (qu, qv) } else { (qv, qu) };
        if let Some(&idx) = map.get(&key) {
            let e = &mut infos[idx];
            e.count += 1;
            if e.n1.dot(normal) < cos_threshold {
                e.crease = true;
            }
        } else {
            let idx = infos.len();
            map.insert(key, idx);
            infos.push(EdgeInfo {
                a: u,
                b: v,
                n1: normal,
                count: 1,
                crease: false,
            });
        }
    };

    for t in tris {
        add_edge(t.a, t.b, t.normal);
        add_edge(t.b, t.c, t.normal);
        add_edge(t.c, t.a, t.normal);
    }

    let mut edges = Vec::with_capacity(infos.len() / 2);
    for e in infos {
        if e.count == 1 || e.count > 2 || e.crease {
            edges.push(EdgeSegment {
                a: e.a,
                b: e.b,
                is_crease: e.crease || e.count == 1,
            });
        }
    }
    edges
}

pub fn compute_body_metrics(body: &mut Body) {
    let mut vol6 = 0.0;
    let mut area = 0.0;
    let mut bx = Aabb::default();
    for t in &body.tris {
        vol6 += t.a.dot(t.b.cross(t.c));
        area += 0.5 * t.b.sub(t.a).cross(t.c.sub(t.a)).length();
        bx.expand(t.a);
        bx.expand(t.b);
        bx.expand(t.c);
    }
    body.volume_mm3 = (vol6 / 6.0).abs();
    body.area_mm2 = area;
    let mat = find_material(&body.material_id);
    body.mass_grams = (body.volume_mm3 * 0.001) * mat.density_gcm3;
    if bx.is_valid() {
        body.bb_min = bx.min;
        body.bb_max = bx.max;
    } else {
        body.bb_min = Vec3::default();
        body.bb_max = Vec3::default();
    }
    body.edges = extract_crease_edges(&body.tris, 22.0);
}
