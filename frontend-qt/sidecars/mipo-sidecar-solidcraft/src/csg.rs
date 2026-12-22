use crate::math::{K_EPS, Triangle, Vec3, clamp_f64, compute_aabb, push_tri};

const K_MAX_BSP_DEPTH: usize = 48;

#[derive(Clone, Copy)]
pub enum BoolOp {
    Union,
    Subtract,
    Intersect,
}

#[derive(Clone, Copy)]
struct BspPlane {
    normal: Vec3,
    w: f64,
}

impl BspPlane {
    fn from_points(a: Vec3, b: Vec3, c: Vec3) -> Self {
        let n = b.sub(a).cross(c.sub(a)).normalized();
        Self {
            normal: n,
            w: n.dot(a),
        }
    }

    fn flip(&mut self) {
        self.normal = self.normal.neg();
        self.w = -self.w;
    }
}

#[derive(Clone)]
struct BspPoly {
    plane: BspPlane,
    verts: Vec<Vec3>,
}

impl BspPoly {
    fn flip(&mut self) {
        self.verts.reverse();
        self.plane.flip();
    }
}

fn clean_poly_verts(input: &[Vec3]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(input.len());
    for &p in input {
        if let Some(&last) = out.last()
            && p.sub(last).length_sq() < 1e-10
        {
            continue;
        }
        out.push(p);
    }
    while out.len() >= 2 && out[0].sub(*out.last().unwrap()).length_sq() < 1e-10 {
        out.pop();
    }
    out
}

fn split_polygon(
    plane: &BspPlane,
    poly: BspPoly,
    coplanar_front: &mut Vec<BspPoly>,
    coplanar_back: &mut Vec<BspPoly>,
    front: &mut Vec<BspPoly>,
    back: &mut Vec<BspPoly>,
) {
    const COPLANAR: u8 = 0;
    const FRONT: u8 = 1;
    const BACK: u8 = 2;
    const SPANNING: u8 = 3;

    let mut polygon_type = 0u8;
    let mut types = Vec::with_capacity(poly.verts.len());
    for &v in &poly.verts {
        let t = plane.normal.dot(v) - plane.w;
        let ty = if t < -K_EPS {
            BACK
        } else if t > K_EPS {
            FRONT
        } else {
            COPLANAR
        };
        polygon_type |= ty;
        types.push(ty);
    }

    match polygon_type {
        COPLANAR => {
            if plane.normal.dot(poly.plane.normal) > 0.0 {
                coplanar_front.push(poly);
            } else {
                coplanar_back.push(poly);
            }
        }
        FRONT => front.push(poly),
        BACK => back.push(poly),
        _ => {
            let mut f = Vec::new();
            let mut b = Vec::new();
            let n = poly.verts.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let ti = types[i];
                let tj = types[j];
                let vi = poly.verts[i];
                let vj = poly.verts[j];
                if ti != BACK {
                    f.push(vi);
                }
                if ti != FRONT {
                    b.push(vi);
                }
                if (ti | tj) == SPANNING {
                    let denom = plane.normal.dot(vj.sub(vi));
                    let alpha = if denom.abs() > 1e-12 {
                        clamp_f64((plane.w - plane.normal.dot(vi)) / denom, 0.0, 1.0)
                    } else {
                        0.5
                    };
                    let v = vi.add(vj.sub(vi).mul(alpha));
                    f.push(v);
                    b.push(v);
                }
            }
            let f = clean_poly_verts(&f);
            let b = clean_poly_verts(&b);
            if f.len() >= 3 {
                front.push(BspPoly {
                    plane: poly.plane,
                    verts: f,
                });
            }
            if b.len() >= 3 {
                back.push(BspPoly {
                    plane: poly.plane,
                    verts: b,
                });
            }
        }
    }
}

struct BspNode {
    plane: Option<BspPlane>,
    polygons: Vec<BspPoly>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
}

impl BspNode {
    fn new() -> Self {
        Self {
            plane: None,
            polygons: Vec::new(),
            front: None,
            back: None,
        }
    }

    fn build(&mut self, mut polys: Vec<BspPoly>, depth: usize) {
        if polys.is_empty() {
            return;
        }
        if depth >= K_MAX_BSP_DEPTH {
            self.polygons.extend(polys);
            return;
        }
        let plane = if let Some(p) = self.plane {
            p
        } else {
            let mut best_idx = 0usize;
            if polys.len() > 8 {
                let mut best_score = i32::MAX;
                let step = (polys.len() / 6).max(1);
                let check_step = (polys.len() / 16).max(1);
                let mut cand = 0;
                while cand < polys.len() {
                    let cand_plane = polys[cand].plane;
                    let (mut f_cnt, mut b_cnt, mut s_cnt) = (0i32, 0i32, 0i32);
                    let mut k = 0;
                    while k < polys.len() {
                        let mut mask = 0u8;
                        for &v in &polys[k].verts {
                            let t = cand_plane.normal.dot(v) - cand_plane.w;
                            if t > K_EPS {
                                mask |= 1;
                            } else if t < -K_EPS {
                                mask |= 2;
                            }
                        }
                        match mask {
                            1 => f_cnt += 1,
                            2 => b_cnt += 1,
                            3 => s_cnt += 1,
                            _ => {}
                        }
                        k += check_step;
                    }
                    let score = (f_cnt - b_cnt).abs() + s_cnt * 2;
                    if score < best_score {
                        best_score = score;
                        best_idx = cand;
                    }
                    cand += step;
                }
            }
            if best_idx != 0 {
                polys.swap(0, best_idx);
            }
            let chosen = polys[0].plane;
            self.plane = Some(chosen);
            chosen
        };

        let mut front_list = Vec::new();
        let mut back_list = Vec::new();
        for p in polys {
            let mut cf = Vec::new();
            let mut cb = Vec::new();
            split_polygon(&plane, p, &mut cf, &mut cb, &mut front_list, &mut back_list);
            self.polygons.extend(cf);
            self.polygons.extend(cb);
        }
        if !front_list.is_empty() {
            self.front
                .get_or_insert_with(|| Box::new(BspNode::new()))
                .build(front_list, depth + 1);
        }
        if !back_list.is_empty() {
            self.back
                .get_or_insert_with(|| Box::new(BspNode::new()))
                .build(back_list, depth + 1);
        }
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(ref mut pl) = self.plane {
            pl.flip();
        }
        if let Some(ref mut f) = self.front {
            f.invert();
        }
        if let Some(ref mut b) = self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polys: Vec<BspPoly>) -> Vec<BspPoly> {
        let Some(plane) = self.plane else {
            return polys;
        };
        let mut front_list = Vec::new();
        let mut back_list = Vec::new();
        for p in polys {
            let mut cf = Vec::new();
            let mut cb = Vec::new();
            split_polygon(&plane, p, &mut cf, &mut cb, &mut front_list, &mut back_list);
            front_list.extend(cf);
            back_list.extend(cb);
        }
        if let Some(ref f) = self.front {
            front_list = f.clip_polygons(front_list);
        }
        if let Some(ref b) = self.back {
            back_list = b.clip_polygons(back_list);
        } else {
            back_list.clear();
        }
        front_list.extend(back_list);
        front_list
    }

    fn clip_to(&mut self, bsp: &BspNode) {
        let polys = std::mem::take(&mut self.polygons);
        self.polygons = bsp.clip_polygons(polys);
        if let Some(ref mut f) = self.front {
            f.clip_to(bsp);
        }
        if let Some(ref mut b) = self.back {
            b.clip_to(bsp);
        }
    }

    fn collect_polygons(&self, out: &mut Vec<BspPoly>) {
        out.extend(self.polygons.iter().cloned());
        if let Some(ref f) = self.front {
            f.collect_polygons(out);
        }
        if let Some(ref b) = self.back {
            b.collect_polygons(out);
        }
    }
}

fn triangles_to_polys(tris: &[Triangle]) -> Vec<BspPoly> {
    let mut polys = Vec::with_capacity(tris.len());
    for t in tris {
        let plane = BspPlane::from_points(t.a, t.b, t.c);
        if plane.normal.length_sq() < 1e-12 {
            continue;
        }
        polys.push(BspPoly {
            plane,
            verts: vec![t.a, t.b, t.c],
        });
    }
    polys
}

fn polys_to_triangles(polys: &[BspPoly]) -> Vec<Triangle> {
    let mut out = Vec::with_capacity(polys.len());
    for p in polys {
        if p.verts.len() < 3 {
            continue;
        }
        for i in 1..(p.verts.len() - 1) {
            push_tri(&mut out, p.verts[0], p.verts[i], p.verts[i + 1]);
        }
    }
    out
}

pub fn csg_boolean(a: &[Triangle], b: &[Triangle], op: BoolOp) -> Vec<Triangle> {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    if a.is_empty() {
        return match op {
            BoolOp::Union => b.to_vec(),
            _ => Vec::new(),
        };
    }
    if b.is_empty() {
        return match op {
            BoolOp::Intersect => Vec::new(),
            _ => a.to_vec(),
        };
    }

    let box_a = compute_aabb(a);
    let box_b = compute_aabb(b);
    if !box_a.overlaps(&box_b, K_EPS) {
        return match op {
            BoolOp::Union => {
                let mut merged = a.to_vec();
                merged.extend_from_slice(b);
                merged
            }
            BoolOp::Subtract => a.to_vec(),
            BoolOp::Intersect => Vec::new(),
        };
    }

    let mut tree_a = BspNode::new();
    tree_a.build(triangles_to_polys(a), 0);
    let mut tree_b = BspNode::new();
    tree_b.build(triangles_to_polys(b), 0);

    match op {
        BoolOp::Union => {
            tree_a.clip_to(&tree_b);
            tree_b.clip_to(&tree_a);
            tree_b.invert();
            tree_b.clip_to(&tree_a);
            tree_b.invert();
        }
        BoolOp::Subtract => {
            tree_a.invert();
            tree_a.clip_to(&tree_b);
            tree_b.clip_to(&tree_a);
            tree_b.invert();
            tree_b.clip_to(&tree_a);
            tree_b.invert();
        }
        BoolOp::Intersect => {
            tree_a.invert();
            tree_b.clip_to(&tree_a);
            tree_b.invert();
            tree_a.clip_to(&tree_b);
            tree_b.clip_to(&tree_a);
        }
    }

    let mut final_polys = Vec::new();
    tree_a.collect_polygons(&mut final_polys);
    tree_b.collect_polygons(&mut final_polys);
    if matches!(op, BoolOp::Subtract | BoolOp::Intersect) {
        for p in &mut final_polys {
            p.flip();
        }
    }
    polys_to_triangles(&final_polys)
}

pub fn union_meshes_list(parts: &[Vec<Triangle>]) -> Vec<Triangle> {
    let mut acc: Vec<Triangle> = Vec::new();
    for p in parts {
        if p.is_empty() {
            continue;
        }
        if acc.is_empty() {
            acc = p.clone();
        } else {
            acc = csg_boolean(&acc, p, BoolOp::Union);
        }
    }
    acc
}
