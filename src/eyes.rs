// Columns trace the inside edges of the illustrated upper and lower lids in
// the original 1774 x 887 pose sheet. Each triple is (x, upper y, lower y).
type Column = (u16, u16, u16);

pub struct Eye {
    lid: &'static [Column],
    center: (f32, f32),
    radius: (f32, f32),
    travel: (f32, f32),
}

const fn eye(
    lid: &'static [Column],
    center: (f32, f32),
    radius: (f32, f32),
    travel: (f32, f32),
) -> Eye {
    Eye {
        lid,
        center,
        radius,
        travel,
    }
}

const CALM: [Eye; 2] = [
    eye(
        &[
            (134, 183, 186),
            (136, 175, 192),
            (141, 168, 198),
            (149, 163, 202),
            (158, 161, 205),
            (165, 161, 205),
            (172, 165, 203),
            (178, 171, 199),
            (181, 180, 192),
            (182, 184, 186),
        ],
        (160., 183.),
        (13., 18.),
        (10., 6.),
    ),
    eye(
        &[
            (231, 182, 188),
            (233, 173, 196),
            (239, 165, 202),
            (247, 161, 205),
            (254, 161, 205),
            (263, 164, 202),
            (271, 169, 198),
            (276, 175, 194),
            (278, 183, 186),
        ],
        (251., 183.),
        (13., 18.),
        (10., 6.),
    ),
];
const ANGRY: [Eye; 2] = [
    eye(
        &[
            (1030, 183, 189),
            (1033, 173, 198),
            (1042, 177, 205),
            (1052, 182, 211),
            (1063, 186, 212),
            (1074, 191, 210),
            (1080, 193, 207),
            (1084, 193, 201),
            (1086, 192, 195),
        ],
        (1062., 190.),
        (13., 18.),
        (10., 5.),
    ),
    eye(
        &[
            (1120, 193, 196),
            (1123, 193, 202),
            (1129, 192, 208),
            (1138, 188, 212),
            (1149, 183, 211),
            (1160, 177, 206),
            (1170, 172, 200),
            (1174, 178, 193),
            (1175, 183, 186),
        ],
        (1142., 190.),
        (13., 18.),
        (10., 5.),
    ),
];
const LOW: [Eye; 2] = [
    eye(
        &[
            (1465, 209, 211),
            (1470, 209, 219),
            (1479, 209, 225),
            (1490, 208, 230),
            (1500, 206, 230),
            (1508, 202, 227),
            (1512, 201, 222),
            (1513, 200, 216),
            (1514, 199, 209),
        ],
        (1495., 213.),
        (13., 16.),
        (10., 4.),
    ),
    eye(
        &[
            (1560, 200, 211),
            (1562, 200, 221),
            (1568, 203, 227),
            (1576, 206, 230),
            (1585, 208, 230),
            (1596, 209, 226),
            (1604, 209, 222),
            (1609, 208, 216),
            (1611, 207, 210),
        ],
        (1578., 213.),
        (13., 16.),
        (10., 4.),
    ),
];
const SHOCK: [Eye; 2] = [
    eye(
        &[
            (585, 605, 613),
            (588, 595, 621),
            (594, 587, 627),
            (602, 582, 631),
            (612, 580, 632),
            (621, 582, 631),
            (628, 587, 627),
            (634, 595, 621),
            (637, 603, 613),
        ],
        (615., 606.),
        (14., 19.),
        (11., 7.),
    ),
    eye(
        &[
            (685, 598, 605),
            (687, 589, 613),
            (693, 581, 619),
            (700, 575, 622),
            (710, 573, 623),
            (720, 575, 622),
            (729, 581, 618),
            (736, 590, 613),
            (739, 600, 606),
        ],
        (706., 598.),
        (14., 19.),
        (11., 7.),
    ),
];
const FEAR: [Eye; 2] = [
    eye(
        &[
            (1026, 608, 615),
            (1030, 599, 622),
            (1036, 592, 630),
            (1045, 586, 635),
            (1055, 583, 637),
            (1065, 584, 636),
            (1073, 588, 633),
            (1078, 596, 627),
            (1080, 604, 619),
        ],
        (1058., 610.),
        (4.5, 4.8),
        (17., 12.),
    ),
    eye(
        &[
            (1122, 603, 618),
            (1125, 594, 626),
            (1131, 586, 633),
            (1140, 582, 636),
            (1150, 582, 636),
            (1161, 586, 634),
            (1170, 592, 629),
            (1175, 600, 622),
            (1177, 609, 615),
        ],
        (1146., 610.),
        (4.5, 4.8),
        (17., 12.),
    ),
];

pub fn eyes(mood: usize) -> &'static [Eye] {
    match mood {
        0 => &CALM,
        2 => &ANGRY,
        3 => &LOW,
        5 => &SHOCK,
        6 => &FEAR,
        _ => &[],
    }
}

impl Eye {
    fn opening(&self, x: f32) -> Option<(f32, f32)> {
        if x < self.lid[0].0 as f32 || x >= self.lid.last()?.0 as f32 {
            return None;
        }
        let i = self.lid.partition_point(|c| c.0 as f32 <= x);
        let (a, b) = (self.lid[i - 1], self.lid[i]);
        let t = (x - a.0 as f32) / (b.0 - a.0) as f32;
        Some((
            a.1 as f32 + t * (b.1 as f32 - a.1 as f32),
            a.2 as f32 + t * (b.2 as f32 - a.2 as f32),
        ))
    }

    #[cfg(test)]
    pub fn near_opening(&self, x: f32, y: f32, margin: f32) -> bool {
        [-margin, 0., margin].iter().any(|dx| {
            self.opening(x + dx)
                .is_some_and(|(top, bottom)| y >= top - margin && y <= bottom + margin)
        })
    }

    // Used by the offline atlas baker.
    #[allow(dead_code)]
    // Paint the stationary ivory eye under the original inked eyelid.
    pub fn white(&self, x: f32, y: f32) -> Option<[u8; 3]> {
        let (top, bottom) = self.opening(x)?;
        if y < top || y > bottom {
            return None;
        }
        let shade = ((y - top) / 8.).clamp(0., 1.);
        Some([
            (231. + 23. * shade) as u8,
            (214. + 29. * shade) as u8,
            (185. + 34. * shade) as u8,
        ])
    }

    // Sample the independently positioned iris, pupil and two catchlights.
    // Coordinates and output color are in source-pose space and RGB order.
    pub fn iris(&self, x: f32, y: f32, gaze: (f32, f32)) -> Option<[f32; 3]> {
        let u = (x - self.center.0 - self.travel.0 * gaze.0) / self.radius.0;
        let v = (y - self.center.1 - self.travel.1 * gaze.1) / self.radius.1;
        let r = u * u + v * v;
        if r > 1. {
            return None;
        }
        let (top, bottom) = self.opening(x)?;
        if y < top || y > bottom {
            return None;
        }
        let amber = ((v - 0.05) * 1.4).clamp(0., 1.);
        let mut rgb = [29. + 122. * amber, 62. + 46. * amber, 64. - 9. * amber];
        if r > 0.80 {
            rgb = [35., 36., 32.];
        }
        if u * u * 1.8 + (v + 0.25).powi(2) * 2.6 < 0.65 {
            rgb = [24., 36., 36.];
        }
        if (u + 0.28).powi(2) + (v + 0.40).powi(2) * 1.7 < 0.068 {
            rgb = [255., 248., 224.];
        }
        if (u - 0.38).powi(2) + (v - 0.45).powi(2) * 1.7 < 0.012 {
            rgb = [234., 208., 151.];
        }
        Some(rgb)
    }
}
