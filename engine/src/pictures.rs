//! Compares pictures by how they look.

use std::path::Path;

/// A picture reduced to what matters for comparing it.
pub struct Look {
    pub width: u32,
    pub height: u32,
    /// Is each point brighter than its right neighbour, and than the one below it?
    marks: u128,
    /// Average colour.
    colour: [u8; 3],
}
impl Look {
    pub fn like(&self, o: &Look) -> bool {
        let shape = |l: &Look| l.width.max(1) as f32 / l.height.max(1) as f32;
        let (a, b) = (shape(self), shape(o));
        (self.marks ^ o.marks).count_ones() <= 9 && (a / b - 1.0).abs() < 0.04 && self.colour.iter().zip(&o.colour).all(|(x, y)| x.abs_diff(*y) < 22)
    }
}

pub fn look(p: &Path) -> Option<Look> {
    let (px, width, height) = small(p, 9)?;
    let grey: Vec<f32> = px.chunks(4).map(|c| c[0] as f32 * 0.3 + c[1] as f32 * 0.59 + c[2] as f32 * 0.11).collect();
    let mut marks = 0u128;
    for y in 0..8 {
        for x in 0..8 {
            marks = marks << 2 | ((grey[y * 9 + x] > grey[y * 9 + x + 1]) as u128) << 1 | (grey[y * 9 + x] > grey[(y + 1) * 9 + x]) as u128;
        }
    }
    // Nearly blank pictures all look alike, so they are not compared.
    let (lo, hi) = grey.iter().fold((255f32, 0f32), |(l, h), g| (l.min(*g), h.max(*g)));
    let mut sum = [0u32; 3];
    px.chunks(4).for_each(|c| (0..3).for_each(|i| sum[i] += c[i] as u32));
    (hi - lo > 14.0).then_some(Look { width, height, marks, colour: sum.map(|s| (s / 81) as u8) })
}

/// The picture squeezed into `n` by `n` points of red, green, blue and one unused byte, and its real size.
#[cfg(target_os = "macos")]
fn small(p: &Path, n: usize) -> Option<(Vec<u8>, u32, u32)> {
    crate::mac::picture(p, n, n).map(|x| (x.pixels, x.width, x.height))
}
#[cfg(not(target_os = "macos"))]
fn small(p: &Path, n: usize) -> Option<(Vec<u8>, u32, u32)> {
    let i = image::open(p).ok()?;
    let (w, h) = (i.width(), i.height());
    Some((i.resize_exact(n as u32, n as u32, image::imageops::FilterType::Triangle).to_rgba8().into_raw(), w, h))
}

/// A small picture for the screen, as a data address.
pub fn thumb(p: &Path, height: u32) -> Option<String> {
    #[cfg(target_os = "macos")]
    let (px, w, h) = crate::mac::thumb(p, height)?;
    #[cfg(not(target_os = "macos"))]
    let (px, w, h) = {
        let i = image::open(p).ok()?;
        let w = (i.width() * height / i.height().max(1)).max(1);
        (i.resize_exact(w, height, image::imageops::FilterType::Triangle).to_rgba8().into_raw(), w, height)
    };
    Some(format!("data:image/bmp;base64,{}", crate::util::base64(&bmp(&px, w, h))))
}

/// The simplest picture format there is, so nothing has to be compressed.
fn bmp(px: &[u8], w: u32, h: u32) -> Vec<u8> {
    let row = (w as usize * 3).div_ceil(4) * 4;
    let size = 54 + row * h as usize;
    let mut o = Vec::with_capacity(size);
    o.extend(b"BM");
    for v in [size as u32, 0, 54, 40, w, h, 1 | 24 << 16, 0, (row * h as usize) as u32, 2835, 2835, 0, 0] {
        o.extend(v.to_le_bytes());
    }
    for y in (0..h as usize).rev() {
        let line = &px[y * w as usize * 4..(y + 1) * w as usize * 4];
        line.chunks(4).for_each(|c| o.extend([c[2], c[1], c[0]]));
        o.resize(o.len() + row - w as usize * 3, 0);
    }
    o
}
