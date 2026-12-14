//! `kelm trace`: lift leaves out of a woodcut scan as authored glyphs.
//!
//! The scan is paper-on-ink. Leaves sit in a lattice of stems, so a
//! morphological opening (erode, then dilate, by a disc wider than any stem)
//! leaves only broad shapes: leaves and berries. Each surviving blob is then
//! regrown inside the original paper, which restores its teeth and cuts any
//! stem passing through at a short stub. Marching squares on the grey levels
//! gives a smooth sub-pixel outline; the ink cuts inside a leaf become its
//! veins.
//!
//! Input is a binary PGM (P5), e.g. from ImageMagick:
//!   magick scan.png -colorspace gray -resize 400% -depth 8 pgm:scan.pgm

use std::collections::HashMap;
use std::fs;

pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

/// Parse a binary PGM.
pub fn read_pgm(bytes: &[u8]) -> Result<Gray, String> {
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        fields.push(String::from_utf8_lossy(&bytes[start..i]).to_string());
    }
    if fields[0] != "P5" {
        return Err(format!("not a binary PGM: {}", fields[0]));
    }
    let w: usize = fields[1].parse().map_err(|_| "width")?;
    let h: usize = fields[2].parse().map_err(|_| "height")?;
    let max: f32 = fields[3].parse().map_err(|_| "maxval")?;
    i += 1;
    let data = &bytes[i..];
    if data.len() < w * h {
        return Err("truncated PGM".into());
    }
    Ok(Gray { w, h, px: data[..w * h].iter().map(|&v| v as f32 / max).collect() })
}

/// Squared Euclidean distance to the nearest `true` cell (Felzenszwalb).
fn edt(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e12;
    let mut f: Vec<f32> = mask.iter().map(|&m| if m { 0.0 } else { INF }).collect();
    let mut line = vec![0f32; w.max(h)];
    let mut out = vec![0f32; w.max(h)];
    let mut v = vec![0usize; w.max(h)];
    let mut z = vec![0f32; w.max(h) + 1];
    let mut pass = |get: &mut dyn FnMut(usize) -> f32, n: usize, put: &mut dyn FnMut(usize, f32)| {
        for q in 0..n {
            line[q] = get(q);
        }
        let mut k = 0;
        v[0] = 0;
        z[0] = -INF;
        z[1] = INF;
        for q in 1..n {
            let mut s;
            loop {
                let p = v[k];
                s = ((line[q] + (q * q) as f32) - (line[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
                if s <= z[k] && k > 0 {
                    k -= 1;
                } else {
                    break;
                }
            }
            if s <= z[k] {
                // k == 0 and the new parabola dominates everywhere.
                v[0] = q;
                z[0] = -INF;
                z[1] = INF;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = INF;
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - v[k] as f32;
            out[q] = d * d + line[v[k]];
        }
        for q in 0..n {
            put(q, out[q]);
        }
    };
    for x in 0..w {
        let col: Vec<f32> = (0..h).map(|y| f[y * w + x]).collect();
        let mut res = vec![0f32; h];
        pass(&mut |q| col[q], h, &mut |q, val| res[q] = val);
        for y in 0..h {
            f[y * w + x] = res[y];
        }
    }
    for y in 0..h {
        let row: Vec<f32> = f[y * w..(y + 1) * w].to_vec();
        let mut res = vec![0f32; w];
        pass(&mut |q| row[q], w, &mut |q, val| res[q] = val);
        f[y * w..(y + 1) * w].copy_from_slice(&res);
    }
    f
}

/// 4-connected components of `mask`; returns labels (0 = background).
fn components(mask: &[bool], w: usize, h: usize) -> (Vec<u32>, u32) {
    let mut label = vec![0u32; w * h];
    let mut next = 0;
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || label[start] != 0 {
            continue;
        }
        next += 1;
        label[start] = next;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let mut visit = |j: usize| {
                if mask[j] && label[j] == 0 {
                    label[j] = next;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < w {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - w);
            }
            if y + 1 < h {
                visit(i + w);
            }
        }
    }
    (label, next)
}

type P = (f64, f64);

/// Closed iso-contours of `field` at `iso` (marching squares, linked).
fn contours(field: &[f32], w: usize, h: usize, iso: f32) -> Vec<Vec<P>> {
    let at = |x: usize, y: usize| field[y * w + x];
    // Edges keyed by (cell x, cell y, side) so segments can be linked.
    let mut segs: HashMap<(usize, usize, u8), (usize, usize, u8)> = HashMap::new();
    let mut pos: HashMap<(usize, usize, u8), P> = HashMap::new();
    let edge_key = |x: usize, y: usize, side: u8| -> (usize, usize, u8) {
        // Normalise shared edges: 0 top, 1 right, 2 bottom, 3 left.
        match side {
            2 => (x, y + 1, 0),
            1 => (x + 1, y, 3),
            s => (x, y, s),
        }
    };
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let (a, b, c, d) = (at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1));
            let idx = ((a > iso) as u8) | (((b > iso) as u8) << 1) | (((c > iso) as u8) << 2) | (((d > iso) as u8) << 3);
            if idx == 0 || idx == 15 {
                continue;
            }
            let lerp = |p: f32, q: f32| ((iso - p) / (q - p)).clamp(0.0, 1.0) as f64;
            let point = |side: u8| -> P {
                let (xf, yf) = (x as f64, y as f64);
                match side {
                    0 => (xf + lerp(a, b), yf),
                    1 => (xf + 1.0, yf + lerp(b, c)),
                    2 => (xf + lerp(d, c), yf + 1.0),
                    _ => (xf, yf + lerp(a, d)),
                }
            };
            // Segments oriented with paper (above iso) on the left.
            let pairs: &[(u8, u8)] = match idx {
                1 => &[(3, 0)],
                2 => &[(0, 1)],
                3 => &[(3, 1)],
                4 => &[(1, 2)],
                5 => &[(3, 2), (1, 0)],
                6 => &[(0, 2)],
                7 => &[(3, 2)],
                8 => &[(2, 3)],
                9 => &[(2, 0)],
                10 => &[(0, 3), (2, 1)],
                11 => &[(2, 1)],
                12 => &[(1, 3)],
                13 => &[(1, 0)],
                14 => &[(0, 3)],
                _ => &[],
            };
            for &(s0, s1) in pairs {
                let k0 = edge_key(x, y, s0);
                let k1 = edge_key(x, y, s1);
                pos.insert(k0, point(s0));
                pos.insert(k1, point(s1));
                segs.insert(k0, k1);
            }
        }
    }
    let mut loops = Vec::new();
    let keys: Vec<_> = segs.keys().cloned().collect();
    let mut used = std::collections::HashSet::new();
    for k in keys {
        if used.contains(&k) {
            continue;
        }
        let mut lp = Vec::new();
        let mut cur = k;
        while used.insert(cur) {
            lp.push(pos[&cur]);
            match segs.get(&cur) {
                Some(n) => cur = *n,
                None => break,
            }
        }
        if lp.len() >= 4 {
            loops.push(lp);
        }
    }
    loops
}

fn signed_area(lp: &[P]) -> f64 {
    let mut a = 0.0;
    for i in 0..lp.len() {
        let (p, q) = (lp[i], lp[(i + 1) % lp.len()]);
        a += p.0 * q.1 - q.0 * p.1;
    }
    a / 2.0
}

fn rdp(pts: &[P], tol: f64) -> Vec<P> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (pa, pb) = (pts[a], pts[b]);
        let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
        let len = (dx * dx + dy * dy).sqrt();
        let mut best = (0.0, a);
        for i in a + 1..b {
            let (ex, ey) = (pts[i].0 - pa.0, pts[i].1 - pa.1);
            let d = if len > 1e-9 { (ex * dy - ey * dx).abs() / len } else { (ex * ex + ey * ey).sqrt() };
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > tol {
            keep[best.1] = true;
            stack.push((a, best.1));
            stack.push((best.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Light smoothing that keeps sharp corners: average with neighbours only
/// where the turn is gentle.
fn soften(lp: &[P]) -> Vec<P> {
    let n = lp.len();
    (0..n)
        .map(|i| {
            let (a, p, b) = (lp[(i + n - 1) % n], lp[i], lp[(i + 1) % n]);
            let (ux, uy) = (p.0 - a.0, p.1 - a.1);
            let (vx, vy) = (b.0 - p.0, b.1 - p.1);
            let cos = (ux * vx + uy * vy) / ((ux.hypot(uy) * vx.hypot(vy)).max(1e-9));
            if cos > 0.5 {
                ((a.0 + 2.0 * p.0 + b.0) / 4.0, (a.1 + 2.0 * p.1 + b.1) / 4.0)
            } else {
                p
            }
        })
        .collect()
}

fn path_of(loops: &[Vec<P>], scale: f64) -> String {
    let mut s = String::new();
    for lp in loops {
        for (i, p) in lp.iter().enumerate() {
            s.push_str(&format!("{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, p.0 * scale, p.1 * scale));
        }
        s.push('Z');
    }
    s
}

/// Whether (x, y) lies in an area pick: x0,y0,x1,y1 or cx,cy,r.
fn in_area(p: &[f64], x: f64, y: f64) -> bool {
    match p.len() {
        4 => x >= p[0] && x <= p[2] && y >= p[1] && y <= p[3],
        3 => (x - p[0]).hypot(y - p[1]) <= p[2],
        n if n >= 6 && n % 2 == 0 => {
            // Polygon x0,y0,x1,y1,…: even-odd ray test.
            let k = n / 2;
            let mut inside = false;
            for i in 0..k {
                let (ax, ay) = (p[2 * i], p[2 * i + 1]);
                let (bx, by) = (p[2 * ((i + 1) % k)], p[2 * ((i + 1) % k) + 1]);
                if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                    inside = !inside;
                }
            }
            inside
        }
        _ => false,
    }
}

pub struct TraceOpts {
    /// Find blobs on the main image but take outlines and vein cuts from
    /// this one (same size): detect on a vein-closed mask, trace the original.
    pub detail: Option<Gray>,
    /// Opening radius in input pixels: wider than any stem.
    pub open: f32,
    /// Smallest blob kept, as a fraction of the largest.
    pub min_area: f64,
    /// Coordinates are divided by this (the upscale factor).
    pub scale: f64,
    /// Smallest ink hole kept inside a shape, in output pixels squared;
    /// flower centres need their small dots.
    pub min_hole: f64,
    /// Smallest separate piece kept, as a fraction of the largest.
    pub min_piece: f64,
    /// Drop small pieces that touch the clip edge.
    pub drop_edge: bool,
    /// Write holes into the outline rather than as separate veins.
    pub holes_in_outline: bool,
    /// Leaves to lift, each as one or more points (in output coordinates)
    /// on its blobs; a leaf split by a stem crossing it names every piece.
    /// Empty means every blob, for a first look.
    /// A pick with four numbers is a rectangle x0,y0,x1,y1, with three a
    /// circle cx,cy,r, with six or more (even) a polygon. Either clips the shape and, when it has no point
    /// picks, takes every blob whose centre lies inside it.
    pub picks: Vec<Vec<Vec<f64>>>,
}

pub struct Traced {
    pub id: usize,
    pub outline: String,
    pub veins: String,
    pub bbox: [f64; 4],
    pub area: f64,
    pub touches_edge: bool,
}

pub fn trace(img: &Gray, o: &TraceOpts) -> Vec<Traced> {
    let (w, h) = (img.w, img.h);
    let det: &Gray = o.detail.as_ref().unwrap_or(img);
    let paper_det: Vec<bool> = det.px.iter().map(|&v| v > 0.5).collect();
    let paper: Vec<bool> = img.px.iter().map(|&v| v > 0.5).collect();
    let ink: Vec<bool> = paper.iter().map(|p| !p).collect();
    // Opening: erode (far from ink), then dilate back.
    let d_ink = edt(&ink, w, h);
    let r2 = o.open * o.open;
    let core: Vec<bool> = d_ink.iter().map(|&d| d > r2).collect();
    let d_core = edt(&core, w, h);
    // Radius 0 skips the opening: every island of paper is its own blob,
    // which is what petals and the dots of a flower's centre need.
    let opened: Vec<bool> = if o.open <= 0.0 { paper.clone() } else { d_core.iter().map(|&d| d <= r2).collect() };
    let (label, n) = components(&opened, w, h);

    let mut area = vec![0usize; n as usize + 1];
    for &l in &label {
        area[l as usize] += 1;
    }
    let largest = area.iter().skip(1).cloned().max().unwrap_or(0) as f64;
    // The blob nearest a picked point, searching a small square.
    let blob_at = |p: (f64, f64)| -> Option<u32> {
        let (cx, cy) = ((p.0 * o.scale) as i64, (p.1 * o.scale) as i64);
        let reach = (15.0 * o.scale) as i64;
        let mut best = None;
        let mut best_d = i64::MAX;
        for y in (cy - reach).max(0)..(cy + reach).min(h as i64) {
            for x in (cx - reach).max(0)..(cx + reach).min(w as i64) {
                let l = label[y as usize * w + x as usize];
                let d = (x - cx).pow(2) + (y - cy).pow(2);
                if l != 0 && d < best_d {
                    best_d = d;
                    best = Some(l);
                }
            }
        }
        best
    };
    let mut centre = vec![(0.0f64, 0.0f64); n as usize + 1];
    for (i, &l) in label.iter().enumerate() {
        if l != 0 {
            centre[l as usize].0 += (i % w) as f64;
            centre[l as usize].1 += (i / w) as f64;
        }
    }
    for id in 1..=n as usize {
        let a = area[id].max(1) as f64;
        centre[id] = (centre[id].0 / a / o.scale, centre[id].1 / a / o.scale);
    }
    let groups: Vec<Vec<u32>> = if o.picks.is_empty() {
        (1..=n).filter(|&id| area[id as usize] as f64 >= largest * o.min_area).map(|id| vec![id]).collect()
    } else {
        o.picks
            .iter()
            .map(|pts| {
                let mut ids: Vec<u32> = Vec::new();
                // With any point picks, points choose the blobs and
                // rectangles only clip.
                let areas_select = pts.iter().all(|p| p.len() != 2);
                for p in pts {
                    if p.len() != 2 && !areas_select {
                        continue;
                    }
                    if p.len() != 2 {
                        ids.extend((1..=n).filter(|&id| {
                            let c = centre[id as usize];
                            in_area(p, c.0, c.1)
                        }));
                    } else if let Some(id) = blob_at((p[0], p[1])) {
                        ids.push(id);
                    } else {
                        eprintln!("warning: pick {p:?} found no blob");
                    }
                }
                ids.sort();
                ids.dedup();
                ids
            })
            .collect()
    };
    let mut out = Vec::new();
    for (gi, ids) in groups.iter().enumerate() {
        if ids.is_empty() {
            continue;
        }
        let id = if o.picks.is_empty() { ids[0] as usize } else { gi + 1 };
        let blob: Vec<bool> = label.iter().map(|l| ids.binary_search(l).is_ok()).collect();
        let blob_area: usize = blob.iter().filter(|b| **b).count();
        // Regrow inside the original paper to recover teeth; stems that pass
        // through are cut a little beyond the blob.
        let d_blob = edt(&blob, w, h);
        let grow = (o.open + 2.0) * (o.open + 2.0);
        // Rectangle picks also clip the leaf, cutting stems that run on
        // past it down to a stub.
        let clips: Vec<Vec<f64>> = o.picks.get(gi).map(|g| g.iter().filter(|p| p.len() != 2).cloned().collect()).unwrap_or_default();
        let inside = |i: usize| {
            let (x, y) = ((i % w) as f64 / o.scale, (i / w) as f64 / o.scale);
            clips.is_empty() || clips.iter().any(|c| in_area(c, x, y))
        };
        let region: Vec<bool> = (0..w * h).map(|i| paper_det[i] && d_blob[i] <= grow && inside(i)).collect();
        let (rl, _) = components(&region, w, h);
        let mut keep: Vec<u32> = (0..w * h).filter(|&i| blob[i] && rl[i] != 0).map(|i| rl[i]).collect();
        keep.sort();
        keep.dedup();
        let mut field = vec![0f32; w * h];
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for i in 0..w * h {
            if rl[i] != 0 && keep.binary_search(&rl[i]).is_ok() {
                field[i] = det.px[i];
                let (x, y) = (i % w, i / w);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        // Ink round the image border so every outline closes.
        for x in 0..w {
            field[x] = 0.0;
            field[(h - 1) * w + x] = 0.0;
        }
        for y in 0..h {
            field[y * w] = 0.0;
            field[y * w + w - 1] = 0.0;
        }
        let touches_edge = x0 <= 1 || y0 <= 1 || x1 + 2 >= w || y1 + 2 >= h;
        let mut loops = contours(&field, w, h, 0.5);
        loops.sort_by(|a, b| signed_area(b).abs().partial_cmp(&signed_area(a).abs()).unwrap());
        let Some(largest_loop) = loops.first() else { continue };
        let outer_sign = signed_area(largest_loop).signum();
        let tol = 0.35 * o.scale;
        let min_hole = o.min_hole * o.scale * o.scale;
        // Stray berries or stem ends caught with the leaf are small.
        let min_piece = signed_area(largest_loop).abs() * o.min_piece;
        // Outer pieces share the largest loop's winding; holes (opposite
        // winding) of a meaningful size are vein cuts.
        let pick = |outer: bool| -> Vec<Vec<P>> {
            loops
                .iter()
                .filter(|l| (signed_area(l).signum() == outer_sign) == outer && signed_area(l).abs() > if outer { min_piece } else { min_hole })
                .map(|l| rdp(&soften(l), tol))
                .collect()
        };
        let (mut outers, veins) = (pick(true), pick(false));
        // Small pieces cut by the clip are stems passing by, not the motif.
        if o.drop_edge && !clips.is_empty() {
            let big = signed_area(largest_loop).abs() * 0.05;
            let at_edge = |q: &P| {
                let (x, y) = (q.0 / o.scale, q.1 / o.scale);
                clips.iter().all(|c| match c.len() {
                    4 => x < c[0] + 1.0 || x > c[2] - 1.0 || y < c[1] + 1.0 || y > c[3] - 1.0,
                    3 => (x - c[0]).hypot(y - c[1]) > c[2] - 1.0,
                    _ => [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2)].iter().any(|(dx, dy)| !in_area(c, x + dx, y + dy)),
                })
            };
            // In a circle, a piece cut by the edge that never reaches the
            // inner half is a stem passing round the flower, whatever its
            // size; petals run in toward the centre.
            let outside_core = |l: &Vec<P>| {
                clips.iter().all(|c| {
                    c.len() == 3 && l.iter().all(|q| (q.0 / o.scale - c[0]).hypot(q.1 / o.scale - c[1]) > 0.55 * c[2])
                })
            };
            outers.retain(|l| {
                let touches = l.iter().any(at_edge);
                !(touches && (signed_area(l).abs() <= big || outside_core(l)))
            });
        }
        // Holes can go in the outline itself: their winding is opposite, so
        // the default fill rule leaves them open and fills any islands
        // inside them, like the dots in a seed pod.
        let (outers, veins) = if o.holes_in_outline {
            (outers.into_iter().chain(veins).collect::<Vec<_>>(), Vec::new())
        } else {
            (outers, veins)
        };
        let s = 1.0 / o.scale;
        out.push(Traced {
            id,
            outline: path_of(&outers, s),
            veins: path_of(&veins, s),
            bbox: [x0 as f64 * s, y0 as f64 * s, x1 as f64 * s, y1 as f64 * s],
            area: blob_area as f64 * s * s,
            touches_edge,
        });
    }
    out
}

/// `kelm trace --in scan.pgm [--open R] [--scale S] [--min-area F] [--min-hole A] --out traced.json [--svg overlay.svg]`
pub fn run(args: &[String], arg: impl Fn(&str) -> Option<String>) {
    let input = arg("--in").expect("--in scan.pgm");
    let bytes = fs::read(&input).expect("read pgm");
    let img = read_pgm(&bytes).expect("parse pgm");
    let detail = arg("--detail").map(|p| read_pgm(&fs::read(&p).expect("read detail pgm")).expect("parse detail pgm"));
    let o = TraceOpts {
        detail,
        open: arg("--open").map(|s| s.parse().unwrap()).unwrap_or(14.0),
        min_area: arg("--min-area").map(|s| s.parse().unwrap()).unwrap_or(0.12),
        scale: arg("--scale").map(|s| s.parse().unwrap()).unwrap_or(4.0),
        min_hole: arg("--min-hole").map(|s| s.parse().unwrap()).unwrap_or(6.0),
        min_piece: arg("--min-piece").map(|s| s.parse().unwrap()).unwrap_or(0.1),
        drop_edge: args.iter().any(|a| a == "--drop-edge"),
        holes_in_outline: args.iter().any(|a| a == "--holes-in-outline"),
        // "x,y;x,y+x,y" — leaves separated by ';', pieces of one leaf by '+'.
        picks: arg("--pick")
            .map(|s| {
                s.split(';')
                    .filter(|g| !g.trim().is_empty())
                    .map(|g| {
                        g.split('+')
                            .map(|p| p.split(',').map(|x| x.trim().parse().expect("--pick x,y or x0,y0,x1,y1")).collect())
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    let traced = trace(&img, &o);
    let json: Vec<serde_json::Value> = traced
        .iter()
        .map(|t| {
            serde_json::json!({
                "name": format!("blob-{}", t.id),
                "outline": t.outline,
                "veins": t.veins,
                "bbox": t.bbox,
                "area": t.area.round(),
                "touches_edge": t.touches_edge,
            })
        })
        .collect();
    let out = arg("--out").unwrap_or_else(|| "out/traced.json".into());
    fs::write(&out, serde_json::to_string_pretty(&json).unwrap()).expect("write json");
    eprintln!("wrote {out}: {} blobs", traced.len());
    if let Some(svg_path) = arg("--svg") {
        let (w, h) = (img.w as f64 / o.scale, img.h as f64 / o.scale);
        let mut svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{}\" height=\"{}\"><rect width=\"100%\" height=\"100%\" fill=\"#222\"/>", w * 3.0, h * 3.0);
        for t in &traced {
            let colour = if t.touches_edge { "#d88" } else { "#f3ecd8" };
            svg.push_str(&format!("<path d=\"{}\" fill=\"{colour}\"/><path d=\"{}\" fill=\"#222\"/>", t.outline, t.veins));
            svg.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"9\" fill=\"#4af\" font-family=\"monospace\">{}</text>",
                t.bbox[0], t.bbox[1] + 8.0, t.id
            ));
        }
        svg.push_str("</svg>");
        fs::write(&svg_path, svg).expect("write svg");
        eprintln!("wrote {svg_path}");
    }
}
