//! The Diffwright mark, drawn here so no image files ship with the source: two pages side by
//! side, with the line that differs picked out.

use eframe::egui;

pub fn app_icon(n: u32) -> egui::IconData {
    // (left, top, right, bottom, corner radius, colour) on a 64 x 64 grid, painted in order
    const AMBER: [f32; 3] = [255.0, 178.0, 62.0];
    const PALE: [f32; 3] = [238.0, 241.0, 248.0];
    const MUTED: [f32; 3] = [137.0, 150.0, 186.0];
    const TEAL: [f32; 3] = [64.0, 214.0, 196.0];
    const SHAPES: [(f32, f32, f32, f32, f32, [f32; 3]); 7] = [
        (10.0, 13.0, 29.0, 20.0, 3.5, PALE),
        (10.0, 25.0, 29.0, 39.0, 4.5, AMBER),
        (10.0, 44.0, 29.0, 51.0, 3.5, MUTED),
        (35.0, 13.0, 54.0, 20.0, 3.5, PALE),
        (35.0, 25.0, 54.0, 39.0, 4.5, TEAL),
        (35.0, 44.0, 54.0, 51.0, 3.5, MUTED),
        (27.0, 30.0, 37.0, 34.0, 1.0, AMBER),
    ];
    let n = n as usize;
    let s = n as f32 / 64.0;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            // sample the middle of the pixel; the distance to an edge gives its coverage
            let (fx, fy) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let cover = |l: f32, t: f32, r: f32, b: f32, radius: f32| {
                let dx = ((l + radius) - fx).max(fx - (r - radius));
                let dy = ((t + radius) - fy).max(fy - (b - radius));
                let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
                (0.5 - outside * s).clamp(0.0, 1.0)
            };
            let alpha = cover(0.0, 0.0, 64.0, 64.0, 14.0);
            if alpha == 0.0 {
                continue;
            }
            // deep slate, a little lighter towards the top left
            let k = (fx + fy) / 128.0;
            let mut colour = [44.0 - 22.0 * k, 54.0 - 27.0 * k, 84.0 - 40.0 * k];
            for &(l, t, r, b, radius, paint) in &SHAPES {
                let c = cover(l, t, r, b, radius);
                for (have, want) in colour.iter_mut().zip(paint) {
                    *have += (want - *have) * c;
                }
            }
            let i = (y * n + x) * 4;
            rgba[i..i + 3].copy_from_slice(&colour.map(|v| v.round() as u8));
            rgba[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}
