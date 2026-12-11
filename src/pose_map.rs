use std::f32::consts::TAU;

// Inverse of the animation rig. The atlas baker and live eye layers use the
// same mapping so that a glance stays registered during breathing and hopping.
pub struct PoseMap {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    stretch: f32,
    hop: f32,
    sway: f32,
    ear: f32,
    tail_x: f32,
    tail_y: f32,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl PoseMap {
    pub fn new(mood: usize, frame: usize) -> Self {
        let column = mood % 4;
        let left = column * 1774 / 4;
        let right = (column + 1) * 1774 / 4;
        let phase = TAU * frame as f32 / 16.0;
        let (wave, cross) = phase.sin_cos();
        Self {
            left: left as f32,
            top: if mood < 4 { 0.0 } else { 440.0 },
            width: (right - left) as f32,
            height: if mood < 4 { 440.0 } else { 447.0 },
            stretch: 0.84 + 0.012 * wave,
            hop: (1.0 - cross) * [0.003, 0.012, 0.002, 0.002, 0.040, 0.012, 0.004, 0.001][mood],
            sway: wave * [0.009, 0.018, 0.010, 0.008, 0.033, 0.008, 0.019, 0.012][mood],
            ear: (phase + 0.6).sin() * 0.16,
            tail_x: (phase + 0.9).sin() * 0.032,
            tail_y: cross * 0.020,
        }
    }

    pub fn source(&self, x: f32, y: f32) -> (f32, f32) {
        let v = (y - 0.94 + self.hop) / self.stretch + 1.0;
        let mut u = (x - 0.5) / 0.88 + 0.5 - smooth((0.95 - v) / 0.73) * self.sway;
        u -= smooth((0.32 - v) / 0.32) * (u - 0.48) * self.ear;
        let tail =
            smooth((u - 0.62) / 0.23) * smooth((v - 0.41) / 0.17) * smooth((0.99 - v) / 0.16);
        (
            self.left + self.width * (u - tail * self.tail_x),
            self.top + self.height * (v - tail * self.tail_y),
        )
    }
}
