//! Pack the sixteen full-body paintings into a foot-aligned atlas and extract
//! the artist's keyed eye interiors into a matching grayscale stencil.
use std::{fs::File, io::BufWriter};

const SIDE: usize = 192;

fn save(path: &str, data: &[u8], color: png::ColorType) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        (4 * SIDE) as u32,
        (4 * SIDE) as u32,
    );
    out.set_color(color);
    out.set_depth(png::BitDepth::Eight);
    out.write_header()?.write_image_data(data)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stride = 4 * SIDE;
    let mut atlas = vec![0; stride * stride * 4];
    let mut eyes = vec![0; stride * stride];
    for sheet in 0..4 {
        let mut reader =
            png::Decoder::new(File::open(format!("assets/direction-source-{sheet}.png"))?)
                .read_info()?;
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data)?;
        assert_eq!(
            (info.color_type, info.bit_depth),
            (png::ColorType::Rgba, png::BitDepth::Eight)
        );
        let (w, h) = (info.width as usize, info.height as usize);
        for tile in 0..4 {
            let dir = sheet * 4 + tile;
            let (x0, x1) = (tile % 2 * w / 2, (tile % 2 + 1) * w / 2);
            let (y0, y1) = (tile / 2 * h / 2, (tile / 2 + 1) * h / 2);
            let solid = |x, y| data[(y * w + x) * 4 + 3] > 110u8;
            let mut rows = vec![0usize; y1 - y0];
            let mut cols = vec![0usize; x1 - x0];
            for y in y0..y1 {
                for x in x0..x1 {
                    if solid(x, y) {
                        rows[y - y0] += 1;
                        cols[x - x0] += 1;
                    }
                }
            }
            let extent = |counts: &[usize]| {
                (
                    counts.iter().position(|&n| n > 5).unwrap(),
                    1 + counts.iter().rposition(|&n| n > 5).unwrap(),
                )
            };
            let (l, r) = extent(&cols);
            let (t, b) = extent(&rows);
            let (l, r, t, b) = (x0 + l, x0 + r, y0 + t, y0 + b);
            let height = [
                164., 153., 144., 140., 140., 140., 144., 153., 164., 164., 164., 164., 164., 164.,
                164., 164.,
            ][dir];
            let scale = (height / (b - t) as f32).min(176. / (r - l) as f32);
            let (mut feet, mut count) = (0usize, 0usize);
            for y in b - (b - t) / 14..b {
                for x in l..r {
                    if solid(x, y) {
                        feet += x;
                        count += 1;
                    }
                }
            }
            let anchor = feet as f32 / count as f32;
            let left = (96. - (anchor - l as f32) * scale).clamp(6., 186. - (r - l) as f32 * scale);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let mut sum = [0.; 4];
                    let mut eye = 0.;
                    for sy in [0.125, 0.375, 0.625, 0.875] {
                        for sx in [0.125, 0.375, 0.625, 0.875] {
                            let xx = (l as f32 + (x as f32 + sx - left) / scale).floor() as i32;
                            let yy = (b as f32 + (y as f32 + sy - 180.) / scale).floor() as i32;
                            if !(x0 as i32..x1 as i32).contains(&xx)
                                || !(y0 as i32..y1 as i32).contains(&yy)
                            {
                                continue;
                            }
                            let offset = (yy as usize * w + xx as usize) * 4;
                            let p = &data[offset..offset + 4];
                            let alpha = p[3] as f32;
                            let chroma = (p[0].min(p[2]) as f32 - p[1] as f32).max(0.);
                            let key = ((chroma - 8.) / 185.).clamp(0., 1.);
                            for c in 0..3 {
                                let rgb = if chroma > 8. {
                                    // Ink at the antialiased boundary stays dark.
                                    let ink = [35., 36., 31.][c];
                                    ink + ([255., 244., 219.][c] - ink) * key
                                } else {
                                    p[c] as f32
                                };
                                sum[c] += rgb * alpha;
                            }
                            sum[3] += alpha;
                            eye += key;
                        }
                    }
                    let dst = (sheet * SIDE + y) * stride + tile * SIDE + x;
                    if sum[3] > 0. {
                        for c in 0..3 {
                            atlas[dst * 4 + c] = (sum[c] / sum[3]).round() as u8;
                        }
                    }
                    atlas[dst * 4 + 3] = (sum[3] / 16.).round() as u8;
                    eyes[dst] = (eye * 255. / 16.).round() as u8;
                }
            }
        }
    }
    save("assets/lingqi-compass.png", &atlas, png::ColorType::Rgba)?;
    save(
        "assets/lingqi-compass-eyes.png",
        &eyes,
        png::ColorType::Grayscale,
    )
}
