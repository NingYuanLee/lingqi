//! Rebuild the embedded animation atlas from the eight illustrated poses.
#[path = "../src/eyes.rs"]
#[allow(dead_code)]
mod eyes;
#[path = "../src/pose_map.rs"]
mod pose_map;
use std::{fs::File, io::BufWriter};

const SIDE: usize = 192;
const FRAMES: usize = 16;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reader = png::Decoder::new(File::open("assets/lingqi-poses.png")?).read_info()?;
    let mut source = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut source)?;
    assert_eq!(
        (info.width, info.height, info.color_type),
        (1774, 887, png::ColorType::Rgba)
    );
    let stride = SIDE * FRAMES;
    let mut atlas = vec![0; stride * SIDE * 8 * 4];
    for mood in 0..8 {
        let column = mood % 4;
        let left = column * 1774 / 4;
        let right = (column + 1) * 1774 / 4;
        let (top, bottom) = if mood < 4 { (0, 440) } else { (440, 887) };
        for frame in 0..FRAMES {
            let map = pose_map::PoseMap::new(mood, frame);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let mut sum = [0.0f32; 4];
                    // Four area samples preserve the watercolor outline when shrinking.
                    for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                        let (px, py) = map
                            .source((x as f32 + sx) / SIDE as f32, (y as f32 + sy) / SIDE as f32);
                        if px < left as f32
                            || px >= right as f32
                            || py < top as f32
                            || py >= bottom as f32
                        {
                            continue;
                        }
                        let (px, py) = (px as usize, py as usize);
                        let p = &source[(py * 1774 + px) * 4..][..4];
                        let rgb = eyes::eyes(mood)
                            .iter()
                            .find_map(|eye| eye.white(px as f32 + 0.5, py as f32 + 0.5))
                            .unwrap_or([p[0], p[1], p[2]]);
                        let a = p[3] as f32;
                        for i in 0..3 {
                            sum[i] += rgb[i] as f32 * a;
                        }
                        sum[3] += a;
                    }
                    if sum[3] > 0.0 {
                        let dest = ((mood * SIDE + y) * stride + frame * SIDE + x) * 4;
                        for i in 0..3 {
                            atlas[dest + i] = (sum[i] / sum[3]).round() as u8;
                        }
                        atlas[dest + 3] = (sum[3] / 4.0).round() as u8;
                    }
                }
            }
        }
    }
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create("assets/lingqi-motion.png")?),
        stride as u32,
        (SIDE * 8) as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_filter(png::FilterType::Sub);
    encoder.write_header()?.write_image_data(&atlas)?;
    Ok(())
}
