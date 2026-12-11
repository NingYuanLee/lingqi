use crate::animation::{RigPose, STEP};
use crate::atlas::PackedAtlas;
use std::io::Cursor;
const TILE: usize = 192;
const STRIDE: usize = TILE * 4;
#[derive(Clone, Copy)]
struct EyeTexel {
    pixel: usize,
    u: f32,
    v: f32,   // Relative to the iris center and half the socket extent.
    row: f32, // Relative to the local, sloping eyelid at this x.
    white: f32,
    cover: f32, // Includes the ink rim when the eye is closed.
    inner_sign: f32,
}

struct Painting {
    bounds: Bounds,
    base: Vec<u8>,
    painted: Vec<u8>,
    eyes: std::sync::Arc<[EyeTexel]>,
    appearance: Option<(usize, i32, i32, i32)>,
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0., 1.)
}

impl Painting {
    fn from_tile(id: usize, atlas: &[u8], mask: &[u8]) -> Result<Self, String> {
        let mut base = vec![0; TILE * TILE * 4];
        let mut eye_mask = vec![0; TILE * TILE];
        for y in 0..TILE {
            let i = (id / 4 * TILE + y) * STRIDE + id % 4 * TILE;
            base[y * TILE * 4..(y + 1) * TILE * 4].copy_from_slice(&atlas[i * 4..(i + TILE) * 4]);
            eye_mask[y * TILE..(y + 1) * TILE].copy_from_slice(&mask[i..i + TILE]);
        }
        Self::from_pixels(id, base, eye_mask)
    }

    fn from_pixels(id: usize, base: Vec<u8>, eye_mask: Vec<u8>) -> Result<Self, String> {
        let range = |x: usize| {
            let mut ys = (0..TILE).filter(|&y| eye_mask[y * TILE + x] > 95);
            let top = ys.next()?;
            Some((top, ys.last().unwrap_or(top)))
        };
        let ranges: Vec<_> = (0..TILE).map(range).collect();
        let range = |x: usize| ranges[x];
        let mut eyes = Vec::new();
        let mut x = 0;
        while x < TILE {
            if range(x).is_none() {
                x += 1;
                continue;
            }
            let l = x;
            while x < TILE && range(x).is_some() {
                x += 1;
            }
            let r = x - 1;
            if r - l < 2 {
                continue;
            }
            let top = (l..=r).filter_map(range).map(|v| v.0).min().unwrap();
            let bottom = (l..=r).filter_map(range).map(|v| v.1).max().unwrap();
            let rx = (r - l + 1) as f32 * 0.5;
            let ry = (bottom - top + 1) as f32 * 0.5;
            let (cx, cy) = ((l + r) as f32 * 0.5, (top + bottom) as f32 * 0.5);
            let inner_sign = if eyes.is_empty() { 1. } else { -1. };
            for xx in l.saturating_sub(3)..=(r + 3).min(TILE - 1) {
                let (yt, yb) = range(xx.clamp(l, r)).unwrap();
                for yy in top.saturating_sub(4)..=(bottom + 7).min(TILE - 1) {
                    let pixel = yy * TILE + xx;
                    let white = eye_mask[pixel] as f32 / 255.;
                    let mut cover = white;
                    // Extend over the painted socket rim for expressive closed lids.
                    for j in yy.saturating_sub(3)..=(yy + 3).min(TILE - 1) {
                        for i in xx.saturating_sub(3)..=(xx + 3).min(TILE - 1) {
                            let distance =
                                ((xx.abs_diff(i).pow(2) + yy.abs_diff(j).pow(2)) as f32).sqrt();
                            cover = cover.max(
                                eye_mask[j * TILE + i] as f32 / 255.
                                    * (3.2 - distance).clamp(0., 1.),
                            );
                        }
                    }
                    eyes.push(EyeTexel {
                        pixel,
                        u: (xx as f32 - cx) / rx,
                        v: (yy as f32 - cy) / ry,
                        row: (yy as f32 - (yt + yb) as f32 * 0.5) / ry,
                        white,
                        cover,
                        inner_sign,
                    });
                }
            }
        }
        if eyes.is_empty() && !matches!(id, 17 | 20 | 23) {
            return Err(format!("第 {} 个方向缺少眼部图层", id + 1));
        }
        Ok(Self {
            bounds: Bounds::measure(&base),
            painted: base.clone(),
            base,
            eyes: eyes.into(),
            appearance: None,
        })
    }

    fn expression(&mut self, mood: usize, gaze: (f32, f32), blink: f32) {
        let key = (
            mood,
            (gaze.0 * 96.).round() as i32,
            (gaze.1 * 96.).round() as i32,
            (blink * 255.).round() as i32,
        );
        if self.appearance == Some(key) {
            return;
        }
        self.appearance = Some(key);
        for e in self.eyes.iter() {
            let i = e.pixel * 4;
            let mut color = [
                self.base[i] as f32,
                self.base[i + 1] as f32,
                self.base[i + 2] as f32,
            ];
            let mut paint = |rgb: [f32; 3], opacity: f32| {
                for c in 0..3 {
                    color[c] = mix(color[c], rgb[c], opacity);
                }
            };
            let ink = [36., 39., 30.];
            let fur = [209., 234., 248.];
            if matches!(mood, 1 | 4 | 7) {
                paint(fur, e.cover);
                let arc = match mood {
                    4 => -0.42 + 0.85 * e.u * e.u,
                    7 => 0.22 - 0.58 * e.u * e.u,
                    _ => -0.20 + 0.60 * e.u * e.u,
                };
                let lid = (1.25 - (e.row - arc).abs() * 4.2).clamp(0., 1.)
                    * (1.15 - e.u.abs()).clamp(0., 0.25)
                    * 4.;
                paint(ink, lid * e.cover);
                if mood == 7 {
                    let tear = (1. - ((e.u + 0.45 * e.inner_sign) / 0.22).powi(2)).clamp(0., 1.)
                        * ((e.row - arc) * 5.).clamp(0., 1.)
                        * ((1.65 - e.v) * 6.).clamp(0., 1.);
                    paint([216., 178., 105.], tear * 0.88);
                }
            } else {
                let scale = match mood {
                    6 => 0.29,
                    5 => 0.57,
                    _ => 0.72,
                };
                let u = (e.u - 0.48 * gaze.0) / scale;
                let v = (e.v - 0.41 * gaze.1) / scale;
                let r = u * u + v * v;
                let amber = ((v + 0.04) * 1.5).clamp(0., 1.);
                let mut iris = [58. - 14. * amber, 61. + 61. * amber, 30. + 126. * amber];
                if r > 0.78 || u * u * 1.8 + (v + 0.20).powi(2) * 2.4 < 0.65 {
                    iris = ink;
                }
                let glint = ((0.085 - (u + 0.24).powi(2) - (v + 0.39).powi(2) * 1.4) * 16. + 0.5)
                    .clamp(0., 1.);
                for c in 0..3 {
                    iris[c] = mix(iris[c], [226., 249., 255.][c], glint);
                }
                paint(iris, ((1. - r) * 4. + 0.5).clamp(0., 1.) * e.white);
                if mood == 2 || mood == 3 {
                    let lid = if mood == 2 {
                        -0.26 + 0.60 * e.u * e.inner_sign
                    } else {
                        -0.21 - 0.36 * e.u * e.inner_sign
                    };
                    paint(fur, ((lid - e.row) * 6. + 0.5).clamp(0., 1.) * e.cover);
                    paint(
                        ink,
                        (1. - (lid - e.row).abs() * 4.8).clamp(0., 1.) * e.cover,
                    );
                }
            }
            if blink > 0. && !matches!(mood, 1 | 4 | 7) {
                // A soft upper lid closes over the independently painted iris.
                let edge = -1.05 + 2.05 * blink;
                let closure = ((edge - e.row) * 7. + 0.5).clamp(0., 1.) * e.cover;
                let line = (1. - ((e.row - edge) * 16.).abs()).clamp(0., 1.)
                    * ((blink - 0.58) / 0.34).clamp(0., 1.)
                    * e.cover;
                for c in 0..3 {
                    color[c] = mix(color[c], fur[c], closure);
                    color[c] = mix(color[c], ink[c], line);
                }
            }
            for c in 0..3 {
                self.painted[i + c] = color[c].round().min(self.base[i + 3] as f32) as u8;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Bounds {
    fn measure(pixels: &[u8]) -> Self {
        let (mut l, mut r, mut t, mut b) = (TILE, 0, TILE, 0);
        for (i, p) in pixels.chunks_exact(4).enumerate() {
            if p[3] > 60 {
                let (x, y) = (i % TILE, i / TILE);
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
        Self {
            x: l as f32,
            y: t as f32,
            w: (r - l) as f32,
            h: (b - t) as f32,
        }
    }
}

struct Sprite {
    pixels: Vec<u8>,
    bounds: Bounds,
}
impl Sprite {
    fn at(atlas: &[u8], id: usize) -> Self {
        let mut pixels = Vec::with_capacity(TILE * TILE * 4);
        for y in 0..TILE {
            let i = ((id / 4 * TILE + y) * STRIDE + id % 4 * TILE) * 4;
            pixels.extend_from_slice(&atlas[i..i + TILE * 4]);
        }
        Self {
            bounds: Bounds::measure(&pixels),
            pixels,
        }
    }
}

type Point = (f32, f32);
#[derive(Clone, Copy)]
struct Placement {
    pos: Point,
    pivot: Point,
    w: f32,
    h: f32,
    cos: f32,
    sin: f32,
}
impl Placement {
    fn new(pos: Point, pivot: Point, w: f32, h: f32, angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            pos,
            pivot,
            w,
            h,
            cos,
            sin,
        }
    }
    fn joint(self, u: f32, v: f32) -> Point {
        let (x, y) = ((u - self.pivot.0) * self.w, (v - self.pivot.1) * self.h);
        (
            self.pos.0 + x * self.cos - y * self.sin,
            self.pos.1 + x * self.sin + y * self.cos,
        )
    }
}

#[derive(Clone, Copy)]
enum BreathingDetail {
    None,
    Face {
        tuft: f32,
        whiskers: f32,
        nose: f32,
        nose_x: f32,
    },
    Torso {
        breath: f32,
        scarf: f32,
        lean: f32,
    },
}

struct Canvas<'a> {
    output: &'a mut [u8],
    size: usize,
}
impl Canvas<'_> {
    fn draw(&mut self, pixels: &[u8], bounds: Bounds, p: Placement, detail: BreathingDetail) {
        let corners = [
            p.joint(-0.02, -0.02),
            p.joint(1.02, -0.02),
            p.joint(-0.02, 1.02),
            p.joint(1.02, 1.02),
        ];
        let scale = self.size as f32 / TILE as f32;
        let (mut l, mut t, mut r, mut b) = (192f32, 192f32, 0f32, 0f32);
        for (x, y) in corners {
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
        }
        for y in (t * scale).floor().max(0.) as usize..((b * scale).ceil() as usize).min(self.size)
        {
            let yy = (y as f32 + 0.5) / scale - p.pos.1;
            for x in
                (l * scale).floor().max(0.) as usize..((r * scale).ceil() as usize).min(self.size)
            {
                let xx = (x as f32 + 0.5) / scale - p.pos.0;
                let mut local_x = p.pivot.0 + (p.cos * xx + p.sin * yy) / p.w;
                let mut local_y = p.pivot.1 + (-p.sin * xx + p.cos * yy) / p.h;
                let bell = |x: f32, center: f32, radius: f32| {
                    (1. - ((x - center) / radius).powi(2)).max(0.)
                };
                match detail {
                    BreathingDetail::Face {
                        tuft,
                        whiskers,
                        nose,
                        nose_x,
                    } => {
                        let tuft_x = 0.50;
                        let tuft_weight = bell(local_x, tuft_x, 0.24) * bell(local_y, 0.10, 0.20);
                        // The forelock pivots at its root, the same way an ear does.
                        local_x += (local_y - 0.17) * tuft * tuft_weight;
                        local_y -= (local_x - tuft_x) * tuft * tuft_weight * 0.16;

                        let left = bell(local_x, 0.09, 0.25) * bell(local_y, 0.66, 0.30);
                        let right = bell(local_x, 0.91, 0.25) * bell(local_y, 0.66, 0.30);
                        local_x += (right - left) * whiskers * 0.025;
                        local_y += (left + right) * whiskers * 0.008;

                        let nose_weight = bell(local_x, nose_x, 0.115) * bell(local_y, 0.69, 0.14);
                        // Lift and quiver around the nose bridge without scaling its shape.
                        let nx = local_x - nose_x;
                        let ny = local_y - 0.69;
                        local_x = nose_x + nx - ny * nose * nose_weight;
                        local_y = 0.69 + ny + nx * nose * nose_weight * 0.20;
                    }
                    BreathingDetail::Torso { breath, scarf, lean } => {
                        // Move the upper body very slightly while leaving the
                        // lower legs and both contact points untouched.
                        let upper = ((0.80 - local_y) / 0.60).clamp(0., 1.);
                        local_x -= lean * upper;
                        local_y -= lean.abs() * 0.12 * upper;
                        let left = bell(local_x, 0.055, 0.22) * bell(local_y, 0.11, 0.18);
                        let right = bell(local_x, 0.945, 0.22) * bell(local_y, 0.11, 0.18);
                        // The two scarf ends respond like loose cloth in a light breeze.
                        local_x += (right - left) * scarf * 0.030;
                        local_y += (left + right) * scarf * 0.010;

                        // Only the cream chest tuft expands with breathing.
                        let chest = bell(local_x, 0.52, 0.28) * bell(local_y, 0.47, 0.32);
                        let expansion = 1. - breath * chest * 0.025;
                        local_x = 0.52 + (local_x - 0.52) * expansion;
                        local_y = 0.47 + (local_y - 0.47) * expansion;
                    }
                    BreathingDetail::None => {}
                }
                let u = bounds.x + local_x * bounds.w - 0.5;
                let v = bounds.y + local_y * bounds.h - 0.5;
                if !(0.0..=(TILE - 2) as f32).contains(&u)
                    || !(0.0..=(TILE - 2) as f32).contains(&v)
                {
                    continue;
                }
                let (ix, iy) = (u as usize, v as usize);
                let src = (iy * TILE + ix) * 4;
                let (fx, fy) = (u - ix as f32, v - iy as f32);
                let sample = |c: usize| {
                    let a = &pixels[src + c..];
                    let top = mix(a[0] as f32, a[4] as f32, fx);
                    let bottom = mix(a[TILE * 4] as f32, a[TILE * 4 + 4] as f32, fx);
                    mix(top, bottom, fy)
                };
                let alpha = sample(3);
                if alpha < 0.5 {
                    continue;
                }
                let dst = (y * self.size + x) * 4;
                let remaining = 1. - alpha / 255.;
                for c in 0..3 {
                    self.output[dst + c] =
                        (sample(c) + self.output[dst + c] as f32 * remaining).round() as u8;
                }
                self.output[dst + 3] =
                    (alpha + self.output[dst + 3] as f32 * remaining).round() as u8;
            }
        }
    }
    fn sprite(&mut self, s: &Sprite, p: Placement) {
        self.draw(&s.pixels, s.bounds, p, BreathingDetail::None);
    }
}

// Intermediate cels are stored at the widget's display resolution. Expand
// only the current cel into the layout used by the existing sprite sampler.
const BETWEEN: usize = 30;
// direct-down-body.png is laid out as 24 horizontal edges and 18 stance
// edges, each with 30 in-between cels, followed by 9 headings × 3 poses.
// Keep these values in sync with examples/bake_upper.py.
const DOWN_STATES: usize = 3; // full quadruped, front half crouch, upright
const DOWN_HEADINGS: usize = 9; // left profile → front → right profile
const DOWN_HORIZONTAL_EDGES: usize = DOWN_STATES * (DOWN_HEADINGS - 1);
const DOWN_VERTICAL_EDGE_BASE: usize = DOWN_HORIZONTAL_EDGES;
const DOWN_ENDPOINT_BASE: usize = (DOWN_HORIZONTAL_EDGES + DOWN_HEADINGS * (DOWN_STATES - 1)) * BETWEEN;
const DOWN_POSE_COUNT: usize = DOWN_HEADINGS * DOWN_STATES;
const DOWN_ATLAS_ROWS: usize = (DOWN_ENDPOINT_BASE + DOWN_POSE_COUNT + 3) / 4;

fn unpack_turn(atlas: &PackedAtlas, id: usize, channels: usize) -> Vec<u8> {
    atlas.unpack(id, channels)
}

fn between_id(t: crate::animation::Transition) -> Option<usize> {
    let step = (t.progress * (BETWEEN + 1) as f32).round() as usize;
    if (1..=BETWEEN).contains(&step) { Some(t.from * BETWEEN + step - 1) } else { None }
}

fn ground_head_proximity(ground: Option<crate::animation::GroundPose>) -> f32 {
    ground.map_or(0., |ground| match ground.edge {
        14 | 15 => 0.,
        0 | 1 | 4 | 12 | 13 => {
            let t=ground.progress.clamp(0.,1.);
            t*t*(3.-2.*t)
        }
        _ => 1.,
    })
}

fn ground_body_index(ground: crate::animation::GroundPose) -> usize {
    if (14..=15).contains(&ground.edge) {
        12 * BETWEEN + 4 + (ground.edge as usize - 14) * BETWEEN
            + ((ground.progress * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
    } else if (12..=13).contains(&ground.edge) {
        10 * BETWEEN + 4 + (ground.edge as usize - 12) * BETWEEN
            + ((ground.progress * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
    } else if ground.edge == 2 && ground.progress > 0. && ground.progress < 0.5 {
        8 * BETWEEN + 4 + ((ground.progress * 2. * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
    } else if ground.edge == 3 && ground.progress > 0.5 && ground.progress < 1. {
        9 * BETWEEN + 4 + (((ground.progress - 0.5) * 2. * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
    } else if ground.edge == 11 { 8 * BETWEEN + 3 }
    else if (8..=10).contains(&ground.edge) {
        5 * BETWEEN + 3 + (ground.edge as usize - 8)*BETWEEN
            + ((ground.progress * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
    } else if ground.edge >= 5 { 5 * BETWEEN + (ground.edge as usize - 5) }
    else { ground.edge as usize * BETWEEN + ((ground.progress * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1 }
}

fn ground_attachment(ground: crate::animation::GroundPose) -> (f32,f32,f32,f32,f32) {
    // Neck and tail anchors in the same 192-unit world as the body atlas.
    let stand = (97.5,108.6,116.,161.,1.);
    let side_right = (102.2,108.6,75.,161.,0.);
    let side_left = (89.8,108.6,117.,161.,1.);
    let down_right = (134.,132.,80.,150.,0.);
    let down_front = (96.,130.,118.,150.,1.);
    let down_left = (58.,132.,112.,150.,1.);
    let (a,b) = match ground.edge {
        0 => (stand,down_front), 1 => (side_right,down_right),
        2 => (down_right,down_front), 3 => (down_front,down_left),
        4 => (side_left,down_left), 5 => (down_right,down_right),
        6 => (down_front,down_front), 7 => (down_left,down_left),
        8 => (down_front,(96.,133.,118.,150.,1.)),
        9 => ((115.,131.,99.,150.,0.5),(96.,133.,118.,150.,1.)),
        10 => ((96.,133.,118.,150.,1.),(77.,131.,115.,150.,1.)),
        11 => ((96.,133.,118.,150.,1.),(96.,133.,118.,150.,1.)),
        12 => ((118.7,108.6,74.,161.,0.),down_right),
        13 => ((73.8,108.6,116.,161.,1.),down_left),
        14 => ((87.,108.6,115.,161.,1.),(73.8,108.6,116.,161.,1.)),
        15 => ((107.,108.6,77.4,161.,0.),(118.7,108.6,74.,161.,0.)),
        _ => (stand,stand),
    };
    let t = ground.progress;
    let smooth = |t: f32| { let t=t.clamp(0.,1.); t*t*(3.-2.*t) };
    let (head_x,head_y) = if matches!(ground.edge, 1 | 4 | 12 | 13) {
        let direction = if matches!(ground.edge, 4 | 13) { -1. } else { 1. };
        let mid = (a.0 + direction * 7., a.1 + 10.);
        let hover = (mix(mid.0,b.0,0.8),mix(mid.1,b.1,0.8));
        if t <= 0.55 {
            let q=smooth(t / 0.55);
            (mix(a.0,mid.0,q),mix(a.1,mid.1,q))
        } else if t <= 0.80 {
            let q=smooth((t-0.55)/0.25);
            (mix(mid.0,hover.0,q),mix(mid.1,hover.1,q))
        } else {
            let q=smooth((t-0.80)/0.20);
            (mix(hover.0,b.0,q),mix(hover.1,b.1,q))
        }
    } else if matches!(ground.edge,14 | 15) {
        (mix(a.0,b.0,smooth(t)),mix(a.1,b.1,smooth(t)))
    } else { (mix(a.0,b.0,t),mix(a.1,b.1,t)) };
    (head_x,head_y,mix(a.2,b.2,t),mix(a.3,b.3,t),mix(a.4,b.4,t))
}

pub struct BodyArt {
    faces: Vec<Painting>,
    parts: Vec<Sprite>,
    turn_faces: PackedAtlas,
    turn_masks: PackedAtlas,
    center_faces: PackedAtlas,
    center_masks: PackedAtlas,
    turn_bodies: PackedAtlas,
    standing_back: PackedAtlas,
    low_back: PackedAtlas,
    down_bodies: PackedAtlas,
    side_bodies: PackedAtlas,
    grounded_bodies: PackedAtlas,
    face_cache: Option<(usize, Painting)>,
    eye_cache: Vec<Option<(Bounds, std::sync::Arc<[EyeTexel]>)>>,
    body_cache: Option<(usize, Sprite)>,
    front_midpoints: Vec<Painting>,
}
impl BodyArt {
    pub fn load() -> Result<Self, String> {
        let faces = crate::pet::load_pixels(
            include_bytes!("../assets/calibrated-rig-faces.png"),
            STRIDE as u32,
            (6 * TILE) as u32,
        )?;
        let parts = crate::pet::load_pixels(
            include_bytes!("../assets/aligned-rig-parts.png"),
            STRIDE as u32,
            (5 * TILE) as u32,
        )?;
        let mut reader = png::Decoder::new(Cursor::new(include_bytes!("../assets/calibrated-rig-eyes.png")))
            .read_info()
            .map_err(|e| e.to_string())?;
        let info = reader.info();
        if (info.width, info.height, info.color_type, info.bit_depth)
            != (
                STRIDE as u32,
                (6 * TILE) as u32,
                png::ColorType::Grayscale,
                png::BitDepth::Eight,
            )
        {
            return Err("眼部遮罩图集格式不正确".into());
        }
        let mut mask = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut mask).map_err(|e| e.to_string())?;
        macro_rules! atlas {
            ($name:literal, $channels:expr, $count:expr) => {
                PackedAtlas::load(include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".lqa")), $channels, $count)?
            };
        }
        let turn_faces = atlas!("adjacent-turn-face", 4, 16*BETWEEN);
        let turn_bodies = atlas!("adjacent-turn-body", 4, 16*BETWEEN);
        let center_faces = atlas!("center-head-transitions", 4, 14*BETWEEN);
        let center_masks = atlas!("center-head-eyes", 1, 14*BETWEEN);
        let low_back = atlas!("low-turn-back", 4, 2*BETWEEN);
        let down_bodies = atlas!("direct-down-body", 4, DOWN_ATLAS_ROWS*4);
        let side_rows = (8 * BETWEEN + 2 + 3) / 4;
        let side_bodies = atlas!("half-side-transitions", 4, side_rows*4);
        let ground_rows = (14 * BETWEEN + 6 + 3) / 4;
        let grounded_bodies = atlas!("grounded-middle-transitions", 4, ground_rows*4);
        let standing_back = atlas!("standing-turn-back", 4, 8*BETWEEN);
        let turn_masks = atlas!("adjacent-turn-eyes", 1, 16*BETWEEN);
        let front_faces = crate::pet::load_pixels(
            include_bytes!("../assets/rig-front-midpoints.png"),
            STRIDE as u32,
            (4 * TILE) as u32,
        )?;
        let mut decoder =
            png::Decoder::new(Cursor::new(include_bytes!("../assets/rig-front-eyes.png")))
                .read_info()
                .map_err(|e| e.to_string())?;
        let info = decoder.info();
        if (info.width, info.height, info.color_type, info.bit_depth)
            != (
                STRIDE as u32,
                (4 * TILE) as u32,
                png::ColorType::Grayscale,
                png::BitDepth::Eight,
            )
        {
            return Err("正面转头眼部遮罩格式不正确".into());
        }
        let mut front_mask = vec![0; decoder.output_buffer_size()];
        decoder
            .next_frame(&mut front_mask)
            .map_err(|e| e.to_string())?;
        let art = Self {
            turn_faces, turn_masks, center_faces, center_masks, turn_bodies, standing_back, low_back, down_bodies, side_bodies, grounded_bodies, eye_cache: vec![None; 16 * BETWEEN + 14 * BETWEEN], face_cache: None, body_cache: None,
            front_midpoints: (0..16)
                .map(|id| Painting::from_tile(id, &front_faces, &front_mask))
                .collect::<Result<_, _>>()?,
            faces: (0..24)
                .map(|id| Painting::from_tile(id, &faces, &mask))
                .collect::<Result<_, _>>()?,
            parts: (0..20).map(|id| Sprite::at(&parts, id)).collect(),
        };
        Ok(art)
    }

    pub fn paint(&mut self, output: &mut [u8], size: usize, mood: usize, pose: RigPose) {
        output.fill(0);
        let mut canvas = Canvas { output, size };
        let bid = pose.body.direction.unwrap_or(12);
        let fid = pose.head.direction.unwrap_or(16 + mood);
        let angle =
            |dir: Option<usize>| dir.map(|i| (i as f32 * STEP).sin_cos()).unwrap_or((0., 0.));
        let smooth = |t: f32| {
            let t=t.clamp(0.,1.);
            t*t*(3.-2.*t)
        };
        let head_angle = |direction: usize| match direction {
            11 => 11.70,
            13 => 12.30,
            _ => direction as f32,
        };
        let head_frame = pose.head_transition.map(|transition| {
            let progress = if matches!(transition.from, 10..=13) {
                smooth(transition.progress)
            } else {
                transition.progress
            };
            let from = head_angle(transition.from);
            let to = if transition.from == 15 { 16. } else { head_angle(transition.from + 1) };
            (mix(from, to, progress) * STEP).sin_cos()
        });
        let (mut pitch, mut yaw) = head_frame.unwrap_or_else(|| {
            pose.head.direction.map(|id| (head_angle(id) * STEP).sin_cos()).unwrap_or((0., 0.))
        });
        if let Some(transition) = pose.head_front_transition {
            let remaining = 1. - transition.progress;
            let (from_pitch, from_yaw) = (head_angle(transition.from) * STEP).sin_cos();
            pitch = from_pitch * remaining;
            yaw = from_yaw * remaining;
        }
        if let Some(transition) = pose.center_head_transition {
            let progress = smooth(transition.progress);
            let (target_pitch, target_yaw) = (head_angle(transition.from) * STEP).sin_cos();
            pitch = target_pitch * progress;
            yaw = target_yaw * progress;
        }
        let body_position = pose.body_transition.map(|t| t.from as f32 + t.progress);
        let (mut bend, mut turn) = body_position
            .map(|v| (v * STEP).sin_cos())
            .unwrap_or_else(|| angle(pose.body.direction));
        let heights = [
            78., 61., 55., 49., 49., 49., 55., 61., 78., 78., 78., 78., 78., 78., 78., 78.,
        ];
        // Dimensions are calibrated in the common character coordinate system.
        // A crouch lowers the shoulders while retaining the torso's width.
        let widths = [
            68., 79., 81., 76., 76., 76., 81., 79., 68., 69., 70., 74., 74., 74., 70., 69.,
        ];
        let neck_positions = [
            0.63, 0.74, 0.70, 0.64, 0.49, 0.32, 0.27, 0.23, 0.36, 0.37, 0.40, 0.46, 0.52, 0.53,
            0.60, 0.66,
        ];
        let mut selected = bid;
        let mut height = heights[bid];
        let mut width = widths[bid];
        let mut neck_world = neck_positions[bid];
        if let Some(transition) = pose.body_transition {
            let next = (transition.from + 1) % 16;
            height = mix(heights[transition.from], heights[next], transition.progress);
            width = mix(widths[transition.from], widths[next], transition.progress);
            neck_world = mix(
                neck_positions[transition.from],
                neck_positions[next],
                transition.progress,
            );
            selected = if transition.progress < 0.5 {
                transition.from
            } else {
                next
            };
        }
        let down_stance = pose.down_stance.map(|value| value.clamp(0., 2.));
        if let Some(stance) = down_stance {
            selected = 4;
            bend = if stance < 1. { 1. } else if stance < 2. { 2. - stance } else { 0. };
            turn = (1. - bend * bend).max(0.).sqrt();
            let yaw=(pose.down_turn.unwrap_or(0.)+4.).clamp(0.,8.);
            let interpolate=[63.,59.,55.,50.,49.,52.,63.,67.,64.];
            let left=yaw.floor() as usize;
            let right=(left+1).min(DOWN_HEADINGS-1);
            let fraction=yaw-left as f32;
            let full_height=mix(interpolate[left],interpolate[right],fraction);
            let semi_profile=[75.,71.,67.,62.,61.,64.,75.,78.,75.];
            let semi_height=mix(semi_profile[left],semi_profile[right],fraction);
            let upright_height=78.;
            height=if stance<1. {mix(full_height,semi_height,stance)} else {mix(semi_height,upright_height,stance-1.)};
            let directional_width=[74.,76.,78.,82.,76.,82.,81.,80.,81.];
            width=mix(directional_width[left],directional_width[right],fraction);
            let directional_neck=[0.20,0.27,0.34,0.42,0.49,0.56,0.63,0.70,0.78];
            neck_world=mix(directional_neck[left],directional_neck[right],fraction);
        }
        if let Some(side) = pose.side_pose {
            let (base_w, base_h, base_neck) = match (side.neighbor, side.left) {
                (0, _) => (74., 78., 0.52), (1, true) => (69., 78., 0.37),
                (1, false) => (69., 78., 0.66), (2, true) => (81., 78., 0.226),
                (3,true) => (74.,78.,0.46),(3,false) => (74.,78.,0.53),
                (2, false) => (81., 78., 0.78), _ => (74., 78., 0.52),
            };
            let target_neck = if side.left { 0.42 } else { 0.58 };
            width = mix(base_w, 78., side.progress);
            height = mix(base_h, 78., side.progress);
            neck_world = mix(base_neck, target_neck, side.progress);
            bend = 0.;
            turn = if side.left { -1. } else { 1. };
        }
        // Held side stands share the transition's world viewport: entering
        // the first frame must not rescale or resample the planted paw.
        let world_stand = if pose.side_pose.is_none() && pose.ground_pose.is_none()
            && down_stance.is_some_and(|stance| (stance-2.).abs() <= 0.025) {
            let yaw=(pose.down_turn.unwrap_or(0.)+4.).clamp(0.,8.);
            if yaw <= 0.025 { Some(14*BETWEEN+5) }
            else if yaw >= 7.975 { Some(14*BETWEEN+4) }
            else { None }
        } else { None };
        let (torso, mirror) = if let Some(index) = pose.ground_pose.map(ground_body_index).or(world_stand) {
            let key = 10000 + index;
            if self.body_cache.as_ref().map(|(cached, _)| *cached) != Some(key) {
                self.body_cache = Some((key, Sprite { pixels: unpack_turn(&self.grounded_bodies,index,4),
                    bounds: Bounds { x:1., y:1., w:96., h:96. } }));
            }
            (&self.body_cache.as_ref().unwrap().1, 1.)
        } else if let Some(side) = pose.side_pose {
            let index = if side.progress >= 1. { 6 * BETWEEN + usize::from(side.left) } else {
                if side.neighbor==3 {
                    6*BETWEEN+2+usize::from(side.left)*BETWEEN
                        +((side.progress*(BETWEEN+1) as f32).round() as usize).clamp(1,BETWEEN)-1
                } else {
                let edge = if side.neighbor == 2 { 4 + usize::from(side.left) }
                    else { usize::from(side.left) * 2 + side.neighbor as usize };
                edge * BETWEEN + ((side.progress * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1
                }
            };
            let key = 9000 + index;
            if self.body_cache.as_ref().map(|(cached, _)| *cached) != Some(key) {
                self.body_cache = Some((key, Sprite { pixels: unpack_turn(&self.side_bodies,index,4),
                    bounds: Bounds { x:3., y:3., w:92., h:92. } }));
            }
            (&self.body_cache.as_ref().unwrap().1,1.)
        } else if let Some(stance) = down_stance {
            let yaw = (pose.down_turn.unwrap_or(0.) + 4.).clamp(0.,8.);
            let stance_base = stance.round() as usize;
            let yaw_base = yaw.round() as usize;
            let transition = if (yaw-yaw_base as f32).abs() > 0.025 {
                let segment = (yaw.floor() as usize).min(DOWN_HEADINGS-2);
                Some((stance_base*(DOWN_HEADINGS-1)+segment,yaw-segment as f32))
            } else if (stance-stance_base as f32).abs() > 0.025 {
                let segment = usize::from(stance >= 1.);
                let progress = if segment == 0 { stance } else { stance-1. };
                Some((DOWN_VERTICAL_EDGE_BASE+yaw_base*(DOWN_STATES-1)+segment,progress))
            } else { None };
            let id = if let Some((edge,progress))=transition {
                edge*BETWEEN+((progress*31.).round() as usize).clamp(1,30)-1
            } else {
                // The 27 endpoint poses follow the 42 transition strips.
                DOWN_ENDPOINT_BASE+yaw_base*DOWN_STATES+stance_base
            };
            {
                let cache_key = 5000+id;
                if self.body_cache.as_ref().map(|(key, _)| *key) != Some(cache_key) {
                    let cel = Sprite { pixels: unpack_turn(&self.down_bodies,id,4),
                        bounds: Bounds { x:3., y:3., w:92., h:92. } };
                    self.body_cache=Some((cache_key,cel));
                }
                (&self.body_cache.as_ref().unwrap().1,1.)
            }
        } else if let Some(id) = pose.body_transition.and_then(between_id) {
            let t = pose.body_transition.unwrap();
            let standing = t.from >= 8;
            // The source direction stays latched until the transition ends.
            // Reversing mid-step unwinds the current planted contact.
            let low = matches!(t.from, 3 | 4);
            let backward = (standing || low) && pose.body.direction == Some((t.from + 1) % 16);
            let (atlas, index, cache_key) = if low && backward {
                (&self.low_back, id - 3 * BETWEEN, id + 16 * BETWEEN)
            } else if backward {
                (&self.standing_back, id - 8 * BETWEEN, id + 16 * BETWEEN)
            } else {
                (&self.turn_bodies, id, id)
            };
            if self.body_cache.as_ref().map(|(key, _)| *key) != Some(cache_key) {
                let cel = Sprite { pixels: unpack_turn(atlas, index, 4),
                    bounds: Bounds { x: 3., y: 3., w: 92., h: 92. } };
                self.body_cache = Some((cache_key, cel));
            }
            (&self.body_cache.as_ref().unwrap().1, 1.)
        } else {
            (
                &self.parts[selected],
                if (8..12).contains(&selected) { -1. } else { 1. },
            )
        };
        let body_angle = 0.; // Keep planted contacts level throughout the crouch.
        let body = if pose.ground_pose.is_some() {
            Placement::new((96.,96.), (0.5,0.5), 192.,192.,0.)
        } else { Placement::new((96., 178.), (0.5, 0.98), mirror * width, height, body_angle) };
        let neck_x = if mirror < 0. {
            1. - neck_world
        } else {
            neck_world
        };
        let mut neck = body.joint(neck_x, 0.09);
        let ground_anchor = pose.ground_pose.map(ground_attachment);
        if let Some(anchor) = ground_anchor {
            neck = (anchor.0,anchor.1);
            // Neck placement already contains the forward lean; do not add
            // an unrelated crouch offset from the generic direction rig.
            bend = 0.;
        }
        if pose.side_pose.is_some() || (pose.ground_pose.is_some() && pose.side_lean != 0.) {
            let (lean_width,lean_height)=if pose.ground_pose.is_some() { (192.*0.3,192.*0.3) } else { (width,height) };
            neck.0 += pose.side_lean * lean_width;
            neck.1 += pose.side_lean.abs() * 0.12 * lean_height;
        }
        // Carry one tail around the hips. The previous standing/crouching
        // switch raised the attachment by roughly a third of the torso.
        let sector = if down_stance.is_some() { 4. } else { body_position.unwrap_or(bid as f32) };
        let smooth = |t: f32| { let t = t.clamp(0., 1.); t*t*(3.-2.*t) };
        let right = if let Some(anchor) = ground_anchor { anchor.4 }
        else if let Some(side) = pose.side_pose {
            let origin = if matches!(side.neighbor,1 | 2) && !side.left { 0. } else { 1. };
            mix(origin, if side.left { 1. } else { 0. }, smooth(side.progress))
        } else if let Some(faces_left) = pose.outer_side_tail {
            // The outer side poses share the down atlas; direction 4 would
            // put the tail under the torso and jump at the ring boundary.
            if faces_left { 1. } else { 0. }
        } else {
            smooth((sector - 2.) / 4.) * (1. - smooth((sector - 13.) / 2.))
        };
        let tail_side = 2. * right - 1.;
        let squat = bend.max(0.);
        let root = if let Some(anchor) = ground_anchor { (anchor.2,anchor.3) }
            else { body.joint(0.5 + tail_side * mirror * 0.27, 0.76 - 0.14 * squat) };
        canvas.sprite(
            &self.parts[18],
            Placement::new(root, (0.91, 0.94), 60., 72. - 8. * squat,
                pose.tail + right * 1.65 + 0.12 * squat * turn),
        );
        canvas.draw(
            &torso.pixels,
            torso.bounds,
            if world_stand.is_some() { Placement::new((96.,96.),(0.5,0.5),192.,192.,0.) } else { body },
            BreathingDetail::Torso {
                breath: pose.breath,
                scarf: pose.scarf_breeze,
                lean: pose.side_lean,
            },
        );
        let face = if let Some(transition) = pose.center_head_transition {
            let frame = ((smooth(transition.progress) * (BETWEEN + 1) as f32).round() as usize).clamp(1, BETWEEN) - 1;
            let direction_index = match transition.from { 0 => 7, 8 => 8, 2 => 12, 6 => 13, 3..=5 => transition.from + 6, 9..=15 => transition.from - 9, _ => 0 };
            let id = direction_index * BETWEEN + frame;
            let key = 16 * BETWEEN + id;
            if self.face_cache.as_ref().map(|(cached, _)| *cached) != Some(key) {
                let image = unpack_turn(&self.center_faces, id, 4);
                let cel = if let Some((bounds, eyes)) = &self.eye_cache[key] {
                    Some(Painting { bounds: *bounds, eyes: eyes.clone(), painted: image.clone(), base: image, appearance: None })
                } else {
                    let cel = Painting::from_pixels(0, image, unpack_turn(&self.center_masks, id, 1)).ok();
                    if let Some(face) = &cel { self.eye_cache[key] = Some((face.bounds, face.eyes.clone())); }
                    cel
                };
                self.face_cache = cel.map(|face| (key, face));
            }
            match &mut self.face_cache {
                Some((_, cel)) => cel,
                None => &mut self.faces[16 + mood],
            }
        } else if let Some(transition) = pose.head_front_transition {
            if transition.progress < 0.20 {
                &mut self.faces[transition.from]
            } else if transition.progress < 0.80 {
                &mut self.front_midpoints[transition.from]
            } else {
                &mut self.faces[16 + mood]
            }
        } else if let Some(transition) = pose.head_transition {
            let frame_id = if matches!(transition.from, 10..=13) {
                between_id(crate::animation::Transition {
                    from: transition.from,
                    progress: smooth(transition.progress),
                })
            } else {
                between_id(transition)
            };
            if let Some(id) = frame_id {
                if self.face_cache.as_ref().map(|(key, _)| *key) != Some(id) {
                    let image = unpack_turn(&self.turn_faces, id, 4);
                    let cel = if let Some((bounds, eyes)) = &self.eye_cache[id] {
                        Some(Painting { bounds: *bounds, eyes: eyes.clone(), painted: image.clone(),
                            base: image, appearance: None })
                    } else {
                        let cel = Painting::from_pixels(0, image, unpack_turn(&self.turn_masks, id, 1)).ok();
                        if let Some(face) = &cel {
                            self.eye_cache[id] = Some((face.bounds, face.eyes.clone()));
                        }
                        cel
                    };
                    self.face_cache = cel.map(|cel| (id, cel));
                }
                match &mut self.face_cache {
                    Some((_, cel)) => cel,
                    None => &mut self.faces[transition.from],
                }
            } else {
                let end = usize::from(transition.progress > 0.5);
                &mut self.faces[(transition.from + end) % 16]
            }
        } else {
            &mut self.faces[fid]
        };
        // The frontal expression cels already contain inked lids and mouths.
        let eye_mood = if pose.head_transition.is_none()
            && pose.head_front_transition.is_none()
            && fid >= 16
            && !matches!(mood, 5 | 6)
        {
            0
        } else {
            mood
        };
        let face_nose_x = if yaw > 0.58 {
            0.93
        } else if yaw < -0.58 {
            0.07
        } else {
            0.52
        };
        face.expression(eye_mood, pose.gaze, pose.blink);
        let proximity = ground_head_proximity(pose.ground_pose);
        let width = (98. - 9. * yaw.abs() + 3. * pitch.max(0.)) * (1. + 0.05 * proximity);
        let fh = width * face.bounds.h / face.bounds.w;
        let position = (
            neck.0 + yaw * 6.,
            neck.1 + 4. + bend.max(0.) * 8. + pitch.max(0.) * 4.,
        );
        let roll = pose.head.offset * 0.042;
        let head = Placement::new(position, (0.50 - 0.055 * yaw, 0.96), width, fh, roll);
        for i in 0..2 {
            // In profile both ears sit toward the back of the skull. The far
            // ear is foreshortened but retains its own attachment and motion.
            let sign = if i == 0 { -1. } else { 1. };
            let far = (sign * yaw).max(0.);
            let ex = 0.5 + sign * (0.29 - 0.105 * yaw.abs()) - 0.14 * yaw;
            let ey = 0.39 + 0.085 * (-pitch).max(0.) - far * 0.155;
            let base = head.joint(ex, ey);
            let w = (35. - 12. * far) * (1. - 0.1 * (-pitch).max(0.));
            let h = (46. - 8. * far) * (1. - 0.20 * (-pitch).max(0.));
            let ear_roll = roll + pose.ears[i] + sign * 0.13 * (-pitch).max(0.) - 0.08 * yaw;
            canvas.sprite(
                &self.parts[16 + i],
                Placement::new(
                    base,
                    (if i == 0 { 0.62 } else { 0.38 }, 0.85),
                    w,
                    h,
                    ear_roll,
                ),
            );
        }
        canvas.draw(
            &face.painted,
            face.bounds,
            head,
            BreathingDetail::Face {
                tuft: pose.tuft_twitch,
                whiskers: pose.whisker_breeze,
                nose: pose.nose_twitch,
                nose_x: face_nose_x,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::{Animation, Turn};
    use std::{
        collections::HashSet,
        hash::{DefaultHasher, Hasher},
    };

    #[test]
    fn center_head_transition_preserves_endpoint_proportions() {
        let art = BodyArt::load().unwrap();
        let aspect = |b: Bounds| b.h / b.w;
        let frontal = aspect(art.faces[16].bounds);
        for direction in 9..=15 {
            let target = aspect(art.faces[direction].bounds);
            let mut previous = frontal;
            for frame in 0..BETWEEN {
                let id = (direction - 9) * BETWEEN + frame;
                let bounds = Bounds::measure(&unpack_turn(&art.center_faces, id, 4));
                let current = aspect(bounds);
                assert!((current - previous).abs() < 0.055,
                    "direction {direction} frame {frame}: head aspect jumped from {previous} to {current}");
                previous = current;
            }
            assert!((previous - target).abs() < 0.055,
                "direction {direction}: final transition aspect {previous} differs from target {target}");
        }
    }

    #[test]
    fn center_to_half_side_keeps_opposite_toe_at_front_contact() {
        let art = BodyArt::load().unwrap();
        // The center pose's left paw toe is x=79 in its normalized 192-unit
        // body. The mirrored right toe is the reference for the left turn.
        let expected_left = (79. / 192. - 0.5) * 74.;
        let expected_right = (117. / 192. - 0.5) * 74.;
        for left in [false, true] {
            for frame in 0..BETWEEN {
                let edge = if left { 2 } else { 0 };
                let pixels = unpack_turn(&art.side_bodies, edge * BETWEEN + frame, 4);
                let xs = if left { 53..95 } else { 3..46 };
                let mut bottom = 0usize;
                for y in 70..97 { for x in xs.clone() {
                    if pixels[(y * TILE + x) * 4 + 3] > 60 { bottom = bottom.max(y); }
                }}
                assert!(bottom >= 92, "toe lifted off ground: edge {edge}, frame {frame}");
                let mut toe = if left { usize::MAX } else { 0 };
                for y in bottom.saturating_sub(2)..=bottom { for x in xs.clone() {
                    if pixels[(y * TILE + x) * 4 + 3] > 60 {
                        toe = if left { toe.min(x) } else { toe.max(x) };
                    }
                }}
                assert_ne!(toe, usize::MAX);
                let t = (frame + 1) as f32 / (BETWEEN + 1) as f32;
                let width = mix(74., 78., t);
                let world = ((toe as f32 - 3.) / 92. - 0.5) * width;
                let desired = if left { expected_right } else { expected_left };
                assert!((world - desired).abs() < 1.8,
                    "toe shifted: edge {edge}, frame {frame}, {world} vs {desired}");
            }
        }
    }

    #[test]
    fn side_lean_does_not_move_lower_legs_or_paws() {
        let art = BodyArt::load().unwrap();
        for left in [false, true] {
            let id = 6 * BETWEEN + usize::from(left);
            let sprite = Sprite { pixels: unpack_turn(&art.side_bodies, id, 4),
                bounds: Bounds { x:3., y:3., w:92., h:92. } };
            let placement = Placement::new((96.,178.), (0.5,0.98), 78.,78.,0.);
            let mut neutral=vec![0; TILE*TILE*4];
            let mut tilted=vec![0; TILE*TILE*4];
            Canvas { output: &mut neutral, size:TILE }.draw(&sprite.pixels,sprite.bounds,placement,
                BreathingDetail::Torso { breath:0., scarf:0., lean:0. });
            Canvas { output: &mut tilted, size:TILE }.draw(&sprite.pixels,sprite.bounds,placement,
                BreathingDetail::Torso { breath:0., scarf:0., lean:if left {-0.045} else {0.045} });
            assert_eq!(&neutral[165*TILE*4..], &tilted[165*TILE*4..],
                "the lower legs or paws moved when leaning");
            assert_ne!(&neutral[..150*TILE*4], &tilted[..150*TILE*4],
                "the upper torso did not lean");
        }
    }

    #[test]
    fn visible_rear_toes_stay_at_standing_contacts_while_grounding() {
        let art=BodyArt::load().unwrap();
        for (edge,left) in [(1,false),(4,true)] {
            for frame in 0..BETWEEN {
                let pixels=unpack_turn(&art.grounded_bodies,edge*BETWEEN+frame,4);
                let xs=if left { 50..65 } else { 33..48 };
                let mut bottom=0;
                for y in 78..95 { for x in xs.clone() {
                    if pixels[(y*TILE+x)*4+3] > 60 { bottom=bottom.max(y); }
                }}
                assert!((89..=91).contains(&bottom), "rear toe moved vertically: edge {edge}, frame {frame}, y {bottom}");
                let mut toe=if left { usize::MAX } else { 0 };
                for y in bottom.saturating_sub(2)..=bottom { for x in xs.clone() {
                    if pixels[(y*TILE+x)*4+3] > 60 {
                        toe=if left { toe.min(x) } else { toe.max(x) };
                    }
                }}
                let allowed=if left { 51..=53 } else { 45..=47 };
                assert!(allowed.contains(&toe), "rear toe moved sideways: edge {edge}, frame {frame}, x {toe}");
            }
        }
    }

    #[test]
    fn grounded_head_proximity_is_gradual_and_stays_consistent_between_grounded_poses() {
        use crate::animation::GroundPose;
        assert_eq!(ground_head_proximity(None),0.);
        for edge in [0,1,4] {
            let mut previous=0.;
            for frame in 0..=30 {
                let p=ground_head_proximity(Some(GroundPose { edge, progress: frame as f32/30. }));
                assert!(p >= previous && p - previous < 0.06);
                previous=p;
            }
            assert_eq!(previous,1.);
        }
        for edge in [2,3,5,6,7] {
            assert_eq!(ground_head_proximity(Some(GroundPose { edge, progress:0.5 })),1.);
        }
    }

    #[test]
    fn grounded_side_arcs_use_all_thirty_new_frames_and_keep_endpoints() {
        use crate::animation::GroundPose;
        for (edge,base,start) in [(2,8*BETWEEN+4,0.),(3,9*BETWEEN+4,0.5)] {
            for i in 1..=BETWEEN {
                let progress=start + 0.5 * i as f32 / (BETWEEN+1) as f32;
                assert_eq!(ground_body_index(GroundPose { edge,progress }),base+i-1);
            }
        }
        assert_eq!(ground_body_index(GroundPose { edge:2,progress:0.5 }),2*BETWEEN+15);
        assert_eq!(ground_body_index(GroundPose { edge:3,progress:0.5 }),3*BETWEEN+15);
        let art=BodyArt::load().unwrap();
        for (base,first,last) in [(8*BETWEEN+4,5*BETWEEN,2*BETWEEN+15),
                                  (9*BETWEEN+4,3*BETWEEN+15,5*BETWEEN+2)] {
            assert_eq!(unpack_turn(&art.grounded_bodies,base,4),
                       unpack_turn(&art.grounded_bodies,first,4),"first turn frame differs from held pose");
            assert_eq!(unpack_turn(&art.grounded_bodies,base+BETWEEN-1,4),
                       unpack_turn(&art.grounded_bodies,last,4),"last turn frame differs from held pose");
        }
    }

    #[test]
    fn lowering_finishes_with_the_held_limbs_and_decelerates_before_arrival() {
        let art=BodyArt::load().unwrap();
        for (base,end) in [(BETWEEN,5*BETWEEN),(4*BETWEEN,5*BETWEEN+2),
                           (10*BETWEEN+4,5*BETWEEN),(11*BETWEEN+4,5*BETWEEN+2)] {
            let before=unpack_turn(&art.grounded_bodies,base+BETWEEN-2,4);
            let last=unpack_turn(&art.grounded_bodies,base+BETWEEN-1,4);
            let held=unpack_turn(&art.grounded_bodies,end,4);
            assert_eq!(last,held,"lowering strip {base} still contains old limbs at arrival");
            let difference:u32=before.iter().zip(&last).map(|(a,b)|a.abs_diff(*b) as u32).sum();
            assert!(difference<100*255,"strip {base} jumps into its final leg shape: {difference}");
        }
    }

    #[test]
    fn outer_upper_standing_arcs_have_thirty_frames_and_do_not_enlarge_head() {
        use crate::animation::GroundPose;
        for (edge,base) in [(14,12*BETWEEN+4),(15,13*BETWEEN+4)] {
            for i in 1..=BETWEEN {
                let pose=GroundPose { edge,progress:i as f32/(BETWEEN+1) as f32 };
                assert_eq!(ground_body_index(pose),base+i-1);
                assert_eq!(ground_head_proximity(Some(pose)),0.);
            }
        }
    }

    #[test]
    fn always_exposed_support_paw_texels_stay_fixed_between_standing_and_grounded() {
        let art=BodyArt::load().unwrap();
        // Only the always-exposed toe core must match. The hidden part should
        // be REVEALED by the moving near leg, not erased to freeze visibility.
        // examples/check_rear_leg_rig.py checks the complete fixed layer and
        // the synchronized occlusion independently of these composited cels.
        for (base,stand,end,x) in [(10*BETWEEN+4,14*BETWEEN+4,5*BETWEEN,55..61),
                                   (11*BETWEEN+4,14*BETWEEN+5,5*BETWEEN+2,37..43)] {
            let reference=unpack_turn(&art.grounded_bodies,stand,4);
            for index in (base..base+BETWEEN).chain(std::iter::once(end)) {
                let pixels=unpack_turn(&art.grounded_bodies,index,4);
                for y in 86..91 {
                    let row=(y*TILE+x.start)*4..(y*TILE+x.end)*4;
                    assert_eq!(&pixels[row.clone()],&reference[row],
                        "support foot changed at tile {index}, row {y}");
                }
            }
        }
    }

    #[test]
    fn side_standing_and_grounding_render_the_same_planted_paw() {
        use crate::animation::GroundPose;
        let mut art=BodyArt::load().unwrap();
        for (left,edge,end,xs) in [(false,12,5,108..118),(true,13,7,74..84)] {
            let reference=render(&mut art,RigPose {
                down_stance:Some(2.),down_turn:Some(if left {-4.} else {4.}),
                ..Default::default()
            },0,192);
            for ground in (1..=BETWEEN).map(|frame| GroundPose {
                edge,progress:frame as f32/(BETWEEN+1) as f32
            }).chain(std::iter::once(GroundPose { edge:end,progress:0. })) {
                let pixels=render(&mut art,RigPose { ground_pose:Some(ground),
                    ..Default::default() },0,192);
                let mut checked=0;
                for y in 172..178 {
                    for x in xs.clone() {
                        let i=(y*192+x)*4;
                        if reference[i+3]>250 {
                            // Source ink is ~98% opaque. The moving leg behind
                            // it may contribute at most the remaining alpha;
                            // the atlas test above checks the foot itself exactly.
                            let background=255-reference[i+3];
                            assert!(pixels[i..i+4].iter().zip(&reference[i..i+4])
                                .all(|(a,b)| a.abs_diff(*b)<=background),
                                "render moved/scaled the support paw: edge {edge}, progress {}, ({x},{y})",ground.progress);
                            checked+=1;
                        }
                    }
                }
                assert!(checked>20);
            }
        }
    }

    #[test]
    fn upper_side_steps_hold_each_support_paw_until_weight_transfer() {
        let art=BodyArt::load().unwrap();
        for (base,near_x,far_x) in [(12*BETWEEN+4,49..53,37..45),
                                   (13*BETWEEN+4,45..49,53..61)] {
            for (frames,xs) in [(0..15,near_x),(15..BETWEEN,far_x)] {
                let reference=unpack_turn(&art.grounded_bodies,base+frames.start,4);
                for frame in frames {
                    let pixels=unpack_turn(&art.grounded_bodies,base+frame,4);
                    for y in 87..90 {
                        let row=(y*TILE+xs.start)*4..(y*TILE+xs.end)*4;
                        assert_eq!(&pixels[row.clone()],&reference[row],
                            "step support paw changed at tile {}, row {y}",base+frame);
                    }
                }
            }
        }
    }

    #[test]
    fn outer_near_hind_paw_remains_visible_through_the_backward_swing() {
        let art=BodyArt::load().unwrap();
        // The gap can contain the newly revealed far paw. Check the moving
        // near paw itself instead of wrongly requiring that gap to be empty.
        for (base,xs) in [(10*BETWEEN+4,31..47),(11*BETWEEN+4,51..67)] {
            for frame in 8..23 {
                let pixels=unpack_turn(&art.grounded_bodies,base+frame,4);
                let mut paw_pixels=0;
                for y in 83..91 {
                    for x in xs.clone() {
                        let i=(y*TILE+x)*4;
                        if pixels[i+3]>180 && pixels[i..i+3].iter().all(|&c|c>140) {
                            paw_pixels+=1;
                        }
                    }
                }
                assert!(paw_pixels>=5,"near paw disappeared during lift: tile {}, area {paw_pixels}",base+frame);
            }
        }
    }

    #[test]
    fn grounded_neck_reaches_forward_and_down_without_jumps() {
        use crate::animation::GroundPose;
        for (edge, sign) in [(1,1.),(4,-1.)] {
            let start=ground_attachment(GroundPose { edge, progress:0. });
            let mut previous=start;
            for i in 1..=100 {
                let current=ground_attachment(GroundPose { edge, progress:i as f32/100. });
                assert!((current.0-previous.0)*sign >= -0.001);
                assert!(current.1 >= previous.1-0.001);
                assert!((current.0-previous.0).abs()<3. && (current.1-previous.1).abs()<3.);
                previous=current;
            }
            assert!((previous.0-start.0)*sign > 25.);
            assert!(previous.1-start.1 > 20.);
        }
    }
    fn render(art: &mut BodyArt, pose: RigPose, mood: usize, size: usize) -> Vec<u8> {
        let mut pixels = vec![0; size * size * 4];
        art.paint(&mut pixels, size, mood, pose);
        pixels
    }
    #[test]
    #[ignore = "local release renderer timing"]
    fn render_timing() {
        let mut art = BodyArt::load().unwrap();
        for size in [86,135,194,256] {
        let mut pixels = vec![0; size*size*4];
        for turning in [false,true] {
            let mut samples = Vec::new();
            for i in 0..1920 {
                let edge = (i/30)%16;
                let change = turning.then_some(crate::animation::Transition {
                    from: edge, progress: ((i%30)+1) as f32 /31.,
                });
                let pose = RigPose { body_transition: change, head_transition: change,
                    breath: (i as f32*0.1).sin(), gaze: ((i as f32*0.08).sin(), 0.),
                    ..Default::default() };
                let start = std::time::Instant::now();
                art.paint(&mut pixels,size,0,pose);
                samples.push(start.elapsed().as_micros());
            }
            samples.sort_unstable();
            println!("size={size} turning={turning} p50={}us p95={}us",samples[960],samples[1824]);
        }
        }
    }

    #[test]
    fn independent_channels_change_separate_parts() {
        let mut art = BodyArt::load().unwrap();
        let base = RigPose::default();
        let first = render(&mut art, base, 0, 192);
        for pose in [
            RigPose {
                gaze: (1., 0.),
                ..base
            },
            RigPose {
                head: Turn {
                    direction: Some(8),
                    offset: 0.,
                },
                ..base
            },
            RigPose {
                body: Turn {
                    direction: Some(2),
                    offset: 0.,
                },
                ..base
            },
            RigPose {
                ears: [0.34, 0.],
                ..base
            },
            RigPose {
                ears: [0., -0.34],
                ..base
            },
            RigPose { tail: 0.38, ..base },
        ] {
            let next = render(&mut art, pose, 0, 192);
            assert!(first != next);
            if pose.body.direction == base.body.direction {
                let feet = |bytes: &[u8]| {
                    bytes
                        .chunks_exact(192 * 4)
                        .skip(170)
                        .flat_map(|row| row[83 * 4..108 * 4].iter().copied())
                        .collect::<Vec<_>>()
                };
                assert!(feet(&first) == feet(&next));
            }
        }
        let mut hashes = HashSet::new();
        for i in 0..16 {
            let turn = Turn {
                direction: Some(i),
                offset: 0.,
            };
            for mood in 0..8 {
                let pixels = render(
                    &mut art,
                    RigPose {
                        head: turn,
                        body: turn,
                        ..base
                    },
                    mood,
                    86,
                );
                assert!(pixels.chunks_exact(4).filter(|p| p[3] > 180).count() > 900);
                let mut hash = DefaultHasher::new();
                hash.write(&pixels);
                assert!(hashes.insert(hash.finish()), "pose {i} mood {mood}");
            }
        }
        for mood in 0..8 {
            assert!(render(&mut art, base, mood, 60)
                .chunks_exact(4)
                .any(|p| p[3] > 200));
        }
    }
    #[test]
    fn all_adjacent_head_frames_and_crouches_are_drawable() {
        let mut art = BodyArt::load().unwrap();
        for edge in 0..16 {
            for mood in 0..8 {
                for progress in [0., 0.5, 1.] {
                    let pose = RigPose {
                        head: Turn {
                            direction: Some(edge),
                            offset: 0.,
                        },
                        head_transition: Some(crate::animation::Transition {
                            from: edge,
                            progress,
                        }),
                        body: Turn {
                            direction: Some(edge),
                            offset: 0.,
                        },
                        gaze: (0.4, -0.5),
                        ..Default::default()
                    };
                    let pixels = render(&mut art, pose, mood, 60);
                    assert!(
                        pixels
                            .chunks_exact(4)
                            .filter(|pixel| pixel[3] > 180)
                            .count()
                            > 350
                    );
                }
            }
        }
        for edge in 0..16 {
            for progress in [0., 0.25, 0.5, 0.75, 1.] {
                let pose = RigPose {
                    body: Turn {
                        direction: Some(edge),
                        offset: 0.,
                    },
                    body_transition: Some(crate::animation::Transition {
                        from: edge,
                        progress,
                    }),
                    ..Default::default()
                };
                let pixels = render(&mut art, pose, 0, 86);
                assert!(
                    pixels
                        .chunks_exact(4)
                        .filter(|pixel| pixel[3] > 180)
                        .count()
                        > 700
                );
            }
        }
    }

    #[test]
    fn upper_neighbour_turns_keep_the_rear_paws_planted() {
        let art = BodyArt::load().unwrap();
        for edge in [11, 12] {
            let first = unpack_turn(&art.turn_bodies, edge * BETWEEN, 4);
            for step in 1..BETWEEN {
                let current = unpack_turn(&art.turn_bodies, edge * BETWEEN + step, 4);
                let bottom = 70 * TILE * 4..TILE * TILE * 4;
                assert_eq!(
                    &current[bottom.clone()],
                    &first[bottom.clone()],
                    "direction edge {edge}, frame {step} moved the planted feet"
                );
            }
        }
    }

    #[test]
    fn downward_crouch_has_distinct_left_center_and_right_poses() {
        let mut art = BodyArt::load().unwrap();
        let mut poses = Vec::new();
        for stance in [0., 1., 2.] {
            for yaw in [-1., 0., 1.] {
                poses.push(render(&mut art, RigPose {
                    down_stance: Some(stance), down_turn: Some(yaw), ..Default::default()
                }, 0, 96));
            }
        }
        for base in [0, 3, 6] {
            assert_ne!(poses[base], poses[base + 1]);
            assert_ne!(poses[base + 1], poses[base + 2]);
        }
        for yaw in 0..3 {
            assert_ne!(poses[yaw], poses[3 + yaw]);
            assert_ne!(poses[3 + yaw], poses[6 + yaw]);
        }
    }

    #[test]
    fn preview_upward_turn() {
        let Some(path) = std::env::var_os("LINGQI_UP_PREVIEW") else {
            return;
        };
        let mut art = BodyArt::load().unwrap();
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), 192, 192);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(48, 0).unwrap();
        enc.set_frame_delay(1, 24).unwrap();
        let mut out = enc.write_header().unwrap();
        for i in 0..48 {
            let progress = if i < 12 {
                0.
            } else if i < 20 {
                (i - 12) as f32 / 8.
            } else if i < 32 {
                1.
            } else if i < 40 {
                1. - (i - 32) as f32 / 8.
            } else {
                0.
            };
            let pose = RigPose {
                head: Turn {
                    direction: Some(12),
                    offset: 0.,
                },
                head_transition: Some(crate::animation::Transition { from: 12, progress }),
                body: Turn {
                    direction: Some(12),
                    offset: 0.,
                },
                gaze: (0.25, -0.8),
                ..Default::default()
            };
            let mut pose = pose;
            pose.blink = if (20..24).contains(&i) || (34..38).contains(&i) {
                (0.5 - ((i % 4) as f32 - 1.5).abs() * 0.25).max(0.)
            } else {
                0.
            };
            let pixels = render(&mut art, pose, 0, 192);
            let mut rgb = Vec::with_capacity(192 * 192 * 3);
            for pixel in pixels.chunks_exact(4) {
                for c in 0..3 {
                    rgb.push(
                        pixel[2 - c].saturating_add(
                            ((255 - pixel[3]) as u32 * [18, 27, 30][c] / 255) as u8,
                        ),
                    );
                }
            }
            out.write_image_data(&rgb).unwrap();
        }
    }

    // Export the same frames as the widget without taking over the desktop pointer.
    #[test]
    fn preview_tracking_sequence() {
        let Some(path) = std::env::var_os("LINGQI_RIG_PREVIEW") else {
            return;
        };
        let mut art = BodyArt::load().unwrap();
        let mut controller = Animation::default();
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), 192, 192);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let route_check=std::env::var_os("LINGQI_BALANCED_GROUND_CHECK").is_some();
        let corner_check=std::env::var_os("LINGQI_UPPER_MIDDLE_CHECK").is_some();
        let frame_count:usize=if route_check || corner_check {400} else {300};
        enc.set_animated(frame_count as u32, 0).unwrap();
        enc.set_frame_delay(1, 24).unwrap();
        let mut out = enc.write_header().unwrap();
        for i in 0..frame_count {
            let (x, y) = if corner_check {
                let regions=if std::env::var_os("LINGQI_CHECK_LEFT").is_some() {
                    [11,10,9,10,0,26,10,0]
                } else { [15,16,1,16,0,32,16,0] };
                let region=regions[(i/50).min(7)];
                if region==0 {(0.,0.5)} else {
                    let (direction,radius)=if region>=17 {(region-17,3.2)} else {(region-1,1.8)};
                    let angle=direction as f32*STEP;
                    (radius*angle.cos(),radius*angle.sin())
                }
            } else if route_check {
                let regions=if std::env::var_os("LINGQI_CHECK_LEFT").is_some() {
                    [0,7,6,7,0,6,0,7]
                } else { [0,3,4,3,0,4,0,3] };
                let region=regions[(i/50).min(7)];
                if region==0 { (0.,0.5) } else {
                    let angle=(region-1) as f32*STEP;
                    (1.8*angle.cos(),1.8*angle.sin())
                }
            } else if std::env::var_os("LINGQI_OUTER_UPPER_NEIGHBORS").is_some() {
                let regions=[26,25,26,32,17,32];
                let region=regions[(i/50).min(5)];
                let angle=(region-17) as f32*STEP;
                (3.2*angle.cos(),3.2*angle.sin())
            } else if std::env::var_os("LINGQI_OUTER_ADJACENT").is_some() {
                let regions=[17,18,17,25,24,25];
                let region=regions[(i/50).min(5)];
                let angle=(region-17) as f32*STEP;
                (3.2*angle.cos(),3.2*angle.sin())
            } else if std::env::var_os("LINGQI_OUTER_GROUND_ORDER").is_some() {
                let regions=[18,19,20,21,22,23,24];
                let region=regions[(i/42).min(6)];
                let angle=(region-17) as f32*STEP;
                (3.2*angle.cos(),3.2*angle.sin())
            } else if std::env::var_os("LINGQI_GROUND_ORDER").is_some() {
                let regions = [3,4,5,6,7];
                let region = regions[(i/60).min(4)];
                let angle = (region - 1) as f32 * STEP;
                (1.8 * angle.cos(), 1.8 * angle.sin())
            } else if std::env::var_os("LINGQI_GROUNDED_ROUTE").is_some() {
                let regions = [0,4,0,6,0];
                let region = regions[(i/60).min(4)];
                if region == 0 { (0.,0.5) } else {
                    let angle = (region - 1) as f32 * STEP;
                    (1.8 * angle.cos(), 1.8 * angle.sin())
                }
            } else if std::env::var_os("LINGQI_GROUNDED_MIDDLE").is_some() {
                let regions = [0,5,4,3,4,5,6,7,6,5];
                let region = regions[(i/30).min(9)];
                if region == 0 { (0.,0.5) } else {
                    let angle = (region - 1) as f32 * STEP;
                    (1.8 * angle.cos(), 1.8 * angle.sin())
                }
            } else if std::env::var_os("LINGQI_MIDDLE_SIDES").is_some() {
                let regions = [1,2,3,2,1,9,8,7,8,9];
                let angle = (regions[(i/30).min(9)] - 1) as f32 * STEP;
                (1.8 * angle.cos(), 1.8 * angle.sin())
            } else if std::env::var_os("LINGQI_SIDE_PAIRS").is_some() {
                let paths = if std::env::var_os("LINGQI_SIDE_OUTER").is_some() {
                    [[0,1,17],[17,1,0],[0,9,25],[25,9,0]]
                } else { [[0,1,16],[16,1,0],[0,9,8],[8,9,0]] };
                let region = paths[(i / 75).min(3)][(i % 75) / 25];
                if region == 0 { (0.2, 0.) } else {
                    let (direction, radius) = if region >= 17 { (region - 17, 3.2) } else { (region - 1, 1.8) };
                    let angle = direction as f32 * STEP;
                    (radius * angle.cos(), radius * angle.sin())
                }
            } else if std::env::var_os("LINGQI_CENTER_SECTORS").is_some() {
                let direction = 9 + (i / 42).min(6);
                let angle = direction as f32 * STEP;
                let radius = if (12..30).contains(&(i % 42)) { 1.8 } else { 0.7 };
                (radius * angle.cos(), radius * angle.sin())
            } else if std::env::var_os("LINGQI_LOW_CROUCH_SEQUENCE").is_some() {
                let direction = [4., 3., 2., 1., 0., 4., 5., 6., 7., 8.][i / 30];
                let angle = direction * STEP;
                (3.2 * angle.cos(), 3.2 * angle.sin())
            } else if std::env::var_os("LINGQI_DOWN_STANCES").is_some() {
                match i {
                    0..=24 => (0.,3.2),
                    25..=49 => (0.8,2.3),
                    50..=74 => (1.8,1.8),
                    75..=99 => (0.,3.2),
                    100..=124 => (-0.8,2.3),
                    125..=149 => (-1.8,1.8),
                    150..=174 => (0.,3.2),
                    175..=199 => (0.,1.8),
                    200..=224 => (-0.7,1.8),
                    225..=249 => (0.,0.8),
                    250..=274 => (0.6,1.8),
                    _ => (0.,3.2),
                }
            } else if std::env::var_os("LINGQI_SIDE_STANCE").is_some() {
                let sector = match i { 0..=59 | 150.. => 0., 60..=119 => 15., 120..=149 => 8., _ => 0. };
                let (y,x)=(sector*STEP).sin_cos();
                (4.5*x,4.5*y)
            } else if std::env::var_os("LINGQI_TOP_HEAD_ENTRY").is_some() {
                match i {
                    0..=59 | 120..=149 | 210.. => (0.,0.),
                    60..=119 => (0.75,-1.8),
                    150..=209 => (-0.75,-1.8),
                    _ => (0.,0.),
                }
            } else if std::env::var_os("LINGQI_TOP_HEAD_SWEEP").is_some() {
                let sector = match i { 0..=79 | 190.. => 12., 80..=189 => 13., _ => 12. };
                let (y,x) = (sector*STEP).sin_cos();
                (1.8*x,1.8*y)
            } else if std::env::var_os("LINGQI_LOW_TURN").is_some() {
                let sector = match i { 0..=65 | 180..=215 => 3., 100..=142 | 250.. => 5., _ => 4. };
                let (y,x) = (sector * STEP).sin_cos();
                (4.*x,4.*y)
            } else if std::env::var_os("LINGQI_RIGHT_SQUAT").is_some() {
                let sector = if (70..155).contains(&i) || i >= 215 { 1. } else { 0. };
                let (y,x) = (sector * STEP).sin_cos();
                (4.*x,4.*y)
            } else if std::env::var_os("LINGQI_PLANTED_TURN").is_some() {
                let sector = match i {
                    0..=35 | 130..=164 | 265.. => 12.,
                    36..=129 => 13.,
                    _ => 11.,
                };
                let (y, x) = (sector * STEP).sin_cos();
                (4.*x, 4.*y)
            } else if std::env::var_os("LINGQI_SQUAT_SWEEP").is_some() {
                let angle = i as f32 * std::f32::consts::TAU / 240.;
                (4. * angle.cos(), 4. * angle.sin())
            } else if std::env::var_os("LINGQI_UPPER_SWEEP").is_some() {
                let phase = i as f32 * std::f32::consts::TAU / 120.;
                (4.8 * phase.sin(), -2.)
            } else { match i {
                0..=95 => (3.6, 0.90),
                96..=155 => (1.7, 0.56),
                156..=215 => (0.28, 0.06),
                216..=251 => (-1.6, -0.8),
                _ => (0.28, 0.06),
            } };
            let pose = controller.update(x, y, 1. / 24., 0);
            let pix = render(&mut art, pose, 0, 192);
            let mut rgb = Vec::with_capacity(192 * 192 * 3);
            for p in pix.chunks_exact(4) {
                for c in 0..3 {
                    rgb.push(
                        p[2 - c]
                            .saturating_add(((255 - p[3]) as u32 * [18, 27, 30][c] / 255) as u8),
                    );
                }
            }
            out.write_image_data(&rgb).unwrap();
        }
    }
}
