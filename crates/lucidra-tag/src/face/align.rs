// SPDX-License-Identifier: GPL-3.0-or-later
//! The 5-point alignment to SFace's 112 x 112 template (OpenCV `face_recognize.cpp`): an
//! orientation-preserving similarity (Umeyama without reflection), bilinear, black border.
use lucidra_media::image::Rgba;

/// SFace's template landmarks (112 x 112).
const DST: [[f64; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

/// `[a, -b, tx, b, a, ty]` mapping the landmarks `src` onto the template.
pub fn similarity(src: &[[f32; 2]; 5]) -> [f64; 6] {
    let mean = |f: &dyn Fn(usize) -> f64| (0..5).map(f).sum::<f64>() / 5.0;
    let (smx, smy) = (
        mean(&|i| f64::from(src[i][0])),
        mean(&|i| f64::from(src[i][1])),
    );
    let (dmx, dmy) = (mean(&|i| DST[i][0]), mean(&|i| DST[i][1]));
    let (mut den, mut na, mut nb) = (0.0, 0.0, 0.0);
    for i in 0..5 {
        let (px, py) = (f64::from(src[i][0]) - smx, f64::from(src[i][1]) - smy);
        let (qx, qy) = (DST[i][0] - dmx, DST[i][1] - dmy);
        den += px * px + py * py;
        na += px * qx + py * qy;
        nb += px * qy - py * qx;
    }
    if den <= f64::EPSILON {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    }
    let (a, b) = (na / den, nb / den);
    [
        a,
        -b,
        dmx - (a * smx - b * smy),
        b,
        a,
        dmy - (b * smx + a * smy),
    ]
}

/// The aligned face as `3 x 112 x 112` floats, RGB 0-255, CHW.
pub fn crop_112(img: &Rgba, kps: &[[f32; 2]; 5]) -> Vec<f32> {
    let m = similarity(kps);
    let det = m[0] * m[4] - m[1] * m[3];
    let (i00, i01, i10, i11) = (m[4] / det, -m[1] / det, -m[3] / det, m[0] / det);
    let (w, h) = (img.width as isize, img.height as isize);
    let plane = 112 * 112;
    let mut out = vec![0.0f32; 3 * plane];
    let at = |x: isize, y: isize| -> [f32; 3] {
        if x >= 0 && x < w && y >= 0 && y < h {
            let p = &img.pixels[(y as usize * w as usize + x as usize) * 4..];
            [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]
        } else {
            [0.0; 3]
        }
    };
    for dy in 0..112usize {
        for dx in 0..112usize {
            let (ux, uy) = (dx as f64 - m[2], dy as f64 - m[5]);
            let (sx, sy) = (i00 * ux + i01 * uy, i10 * ux + i11 * uy);
            let (x0, y0) = (sx.floor() as isize, sy.floor() as isize);
            let (fx, fy) = ((sx - x0 as f64) as f32, (sy - y0 as f64) as f32);
            let (p00, p10, p01, p11) = (
                at(x0, y0),
                at(x0 + 1, y0),
                at(x0, y0 + 1),
                at(x0 + 1, y0 + 1),
            );
            for c in 0..3 {
                let v = p00[c] * (1.0 - fx) * (1.0 - fy)
                    + p10[c] * fx * (1.0 - fy)
                    + p01[c] * (1.0 - fx) * fy
                    + p11[c] * fx * fy;
                out[c * plane + dy * 112 + dx] = v.round().clamp(0.0, 255.0);
            }
        }
    }
    out
}
