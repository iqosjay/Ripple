//! Reuse the same mark in the taskbar, navigation rail and empty states.
pub fn logo(n: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let mut rgba = [0u32; 4];
            for i in 0..4 {
                for j in 0..4 {
                    let px = (x as f32 + (i as f32 + 0.5) / 4.) * 416. / n as f32;
                    let py = (y as f32 + (j as f32 + 0.5) / 4.) * 416. / n as f32;
                    let dx = (px - 208.).abs() - 108.;
                    let dy = (py - 208.).abs() - 108.;
                    if dx.max(0.).hypot(dy.max(0.)) > 100. {
                        continue;
                    }
                    let bubble = ((px - 207.) / 148.75).powi(2) + ((py - 201.5) / 137.5).powi(2)
                        <= 1.
                        || ((75. ..156.).contains(&px)
                            && py > 276.
                            && py < 391. - px * 0.457
                            && px > 210. - py * 0.386);
                    let bars = [
                        (146., 189., 222.5),
                        (209.75, 149., 254.5),
                        (271.75, 182.5, 224.5),
                    ]
                    .iter()
                    .any(|&(x, a, b)| (px - x).hypot(py - py.clamp(a, b)) < 21.25);
                    let c = if bars {
                        [252, 99, 159, 255]
                    } else if bubble {
                        [255; 4]
                    } else {
                        [
                            184 - (py / 42.) as u32,
                            20 - (py / 52.) as u32,
                            64 - (py / 38.) as u32,
                            255,
                        ]
                    };
                    for k in 0..4 {
                        rgba[k] += c[k]
                    }
                }
            }
            data.extend(rgba.map(|v| (v / 16) as u8))
        }
    }
    data
}
