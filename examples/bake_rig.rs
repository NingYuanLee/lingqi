//! Pack cutout artwork and isolate the keyed pupil sockets. All sprites share
//! a cell size but keep their native aspect ratio and independent alpha.
use std::{fs::File, io::BufWriter};

const TILE: usize = 192;
const COLS: usize = 4;
const W: usize = TILE * COLS;

fn save(
    name: &str,
    data: &[u8],
    rows: usize,
    color: png::ColorType,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut enc = png::Encoder::new(
        BufWriter::new(File::create(format!("assets/{name}.png"))?),
        W as u32,
        (rows * TILE) as u32,
    );
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(data)?;
    Ok(())
}

fn pack(
    path: &str,
    cols: usize,
    rows: usize,
    start: usize,
    atlas: &mut [u8],
    mut eyes: Option<&mut [u8]>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut dec = png::Decoder::new(File::open(path)?).read_info()?;
    let mut src = vec![0; dec.output_buffer_size()];
    let info = dec.next_frame(&mut src)?;
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight)
    );
    let (w, h) = (info.width as usize, info.height as usize);
    for n in 0..cols * rows {
        let (x0, x1) = (n % cols * w / cols, (n % cols + 1) * w / cols);
        let (y0, y1) = (n / cols * h / rows, (n / cols + 1) * h / rows);
        let (mut l, mut r, mut t, mut b) = (x1, x0, y1, y0);
        for y in y0..y1 {
            for x in x0..x1 {
                if src[(y * w + x) * 4 + 3] > 100 {
                    l = l.min(x);
                    r = r.max(x + 1);
                    t = t.min(y);
                    b = b.max(y + 1);
                }
            }
        }
        assert!(r > l && b > t);
        let zoom = (r - l).max(b - t) as f32 / (TILE - 6) as f32;
        let id = start + n;
        for y in 0..TILE {
            for x in 0..TILE {
                let mut sum = [0.; 4];
                let mut coverage = 0.;
                for oy in [0.125, 0.375, 0.625, 0.875] {
                    for ox in [0.125, 0.375, 0.625, 0.875] {
                        let xx = ((x as f32 + ox - TILE as f32 * 0.5) * zoom + (l + r) as f32 * 0.5)
                            .floor() as i32;
                        let yy = ((y as f32 + oy - TILE as f32 * 0.5) * zoom + (t + b) as f32 * 0.5)
                            .floor() as i32;
                        if !(x0 as i32..x1 as i32).contains(&xx)
                            || !(y0 as i32..y1 as i32).contains(&yy)
                        {
                            continue;
                        }
                        let p = &src[(yy as usize * w + xx as usize) * 4..];
                        let a = p[3] as f32;
                        let chroma = p[0].min(p[2]) as f32 - p[1] as f32;
                        let key = ((chroma - 10.) / 174.).clamp(0., 1.);
                        for c in 0..3 {
                            let rgb = if eyes.is_some() && chroma > 10. {
                                let ink = [33., 36., 31.][c];
                                ink + ([255., 244., 221.][c] - ink) * key
                            } else {
                                p[c] as f32
                            };
                            sum[c] += rgb * a;
                        }
                        sum[3] += a;
                        coverage += key * a / 255.;
                    }
                }
                let dst = (id / COLS * TILE + y) * W + id % COLS * TILE + x;
                if sum[3] > 0. {
                    for c in 0..3 {
                        atlas[4 * dst + c] = (sum[c] / sum[3]).round() as u8;
                    }
                }
                atlas[4 * dst + 3] = (sum[3] / 16.).round() as u8;
                if let Some(mask) = eyes.as_deref_mut() {
                    mask[dst] = (coverage * 255. / 16.).round() as u8;
                }
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut faces = vec![0; W * TILE * 6 * 4];
    let mut mask = vec![0; W * TILE * 6];
    for i in 0..4 {
        pack(
            &format!("assets/rig-face-{i}.png"),
            2,
            2,
            i * 4,
            &mut faces,
            Some(&mut mask),
        )?;
    }
    pack(
        "assets/rig-face-center.png",
        4,
        2,
        16,
        &mut faces,
        Some(&mut mask),
    )?;
    save("rig-faces", &faces, 6, png::ColorType::Rgba)?;
    save("rig-eyes", &mask, 6, png::ColorType::Grayscale)?;
    let mut parts = vec![0; W * TILE * 5 * 4];
    for i in 0..2 {
        pack(
            &format!("assets/rig-source-{i}.png"),
            4,
            2,
            i * 8,
            &mut parts,
            None,
        )?;
    }
    pack("assets/rig-source-2.png", 2, 2, 16, &mut parts, None)?;
    save("rig-parts", &parts, 5, png::ColorType::Rgba)?;
    let mut transitions = vec![0; W * TILE * 4];
    let mut transition_eyes = vec![0; W * TILE];
    pack(
        "assets/rig-head-up-inbetweens.png",
        3,
        1,
        0,
        &mut transitions,
        Some(&mut transition_eyes),
    )?;
    save("rig-head-up-frames", &transitions, 1, png::ColorType::Rgba)?;
    save(
        "rig-head-up-eyes",
        &transition_eyes,
        1,
        png::ColorType::Grayscale,
    )?;
    let mut midpoint_faces = vec![0; W * TILE * 4 * 4];
    let mut midpoint_eyes = vec![0; W * TILE * 4];
    for i in 0..4 {
        pack(
            &format!("assets/transition-source-{i}.png"),
            2,
            2,
            i * 4,
            &mut midpoint_faces,
            Some(&mut midpoint_eyes),
        )?;
    }
    save(
        "rig-midpoint-faces",
        &midpoint_faces,
        4,
        png::ColorType::Rgba,
    )?;
    save(
        "rig-midpoint-eyes",
        &midpoint_eyes,
        4,
        png::ColorType::Grayscale,
    )?;
    let mut front_faces = vec![0; W * TILE * 4 * 4];
    let mut front_eyes = vec![0; W * TILE * 4];
    for i in 0..4 {
        pack(
            &format!("assets/front-transition-source-{i}.png"),
            2,
            2,
            i * 4,
            &mut front_faces,
            Some(&mut front_eyes),
        )?;
    }
    save("rig-front-midpoints", &front_faces, 4, png::ColorType::Rgba)?;
    save("rig-front-eyes", &front_eyes, 4, png::ColorType::Grayscale)?;

    let mut crouch = vec![0; W * TILE * 4];
    pack("assets/transition-source-4.png", 3, 1, 0, &mut crouch, None)?;
    save("rig-crouch-frames", &crouch, 1, png::ColorType::Rgba)?;
    let mut body_midpoints = vec![0; W * TILE * 4 * 4];
    for i in 0..2 {
        pack(
            &format!("assets/body-transition-source-{i}.png"),
            4,
            2,
            i * 8,
            &mut body_midpoints,
            None,
        )?;
    }
    save(
        "rig-body-midpoints",
        &body_midpoints,
        4,
        png::ColorType::Rgba,
    )?;
    Ok(())
}
