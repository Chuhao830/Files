//! What a tile's icon looks like: the old request (three times the box, brought down here) beside the new one (the box's pixels,
//! drawn as the shell drew it), for the same files, at the same size, on the same white tile — and the darkness of the lines in each.
//!
//! Run on Windows: `cargo run --release -p rf-win --example icon_shot`. Writes `icon_shot.png` beside the working directory and
//! prints, per type, the darkest pixel of each of the two: a page's rules that come out at 225 of 255 are what "the icons look
//! washed out" was, and 128 is what Explorer's show.

use rf_win::thumbs::{Bgra, Kind, get_image, has_provider};

/// The box a card's icon has, in screen pixels, at 100 %: 44 px (Settings' card layout).
const BOX: u32 = 44;
/// The width the tiles are drawn at in the picture, so that 44 px of icon can be looked at.
const ZOOM: u32 = 4;

fn main() {
    // (COM is set up inside `get_image`, as the tiles have it)
    for ext in ["pdf", "docx", "psd", "txt"] {
        println!("{ext:5} thumbnail provider: {}", has_provider(ext));
    }
    let dir = std::env::temp_dir().join("files-icon-shot");
    std::fs::create_dir_all(&dir).unwrap();
    let types = ["txt", "pdf", "zip", "rar", "docx", "exe"];
    let mut rows: Vec<(String, Bgra, Bgra)> = Vec::new();
    for ext in types {
        let path = dir.join(format!("本文档.{ext}"));
        if !path.exists() {
            let _ = std::fs::write(&path, b"");
        }
        // the old way: asked big (three times the box) and brought down to the box with a weighted mean
        let old = get_image(&path, BOX * 3, Kind::Icon).map(|b| shrink(&b, BOX)).unwrap_or_else(|_| blank());
        // the new way: asked at the box's pixels, taken as it comes
        let new = get_image(&path, BOX, Kind::Icon).unwrap_or_else(|_| blank());
        println!(
            "{ext:5} old: darkest {:3}, dark pixels {:4}   new: darkest {:3}, dark pixels {:4}",
            darkest(&old),
            dark_count(&old),
            darkest(&new),
            dark_count(&new)
        );
        rows.push((ext.to_string(), old, new));
    }
    let sheet = sheet(&rows);
    image::save_buffer("icon_shot.png", &sheet.data, sheet.width, sheet.height, image::ColorType::Rgba8).unwrap();
    println!("wrote icon_shot.png ({} x {}): rows = the type, left the old way, right the new", sheet.width, sheet.height);

    // (and every size on its own, so a size an icon has no art for — the shell's stretch of a neighbour — can be seen)
    let dir2 = std::env::temp_dir().join("files-icon-shot");
    let steps = [32u32, 40, 48, 64];
    let mut sizes: Vec<(String, Vec<Bgra>)> = Vec::new();
    for ext in ["txt", "pdf", "zip"] {
        let path = dir2.join(format!("本文档.{ext}"));
        let mut row = Vec::new();
        for step in steps {
            let b = get_image(&path, step, Kind::Icon).unwrap_or_else(|_| blank());
            println!("{ext:4} asked {step:3} -> {} x {}", b.width, b.height);
            row.push(b);
        }
        sizes.push((ext.to_string(), row));
    }
    let grid = grid_of(&sizes, &steps);
    image::save_buffer("icon_steps.png", &grid.data, grid.width, grid.height, image::ColorType::Rgba8).unwrap();
    println!("wrote icon_steps.png ({} x {}): columns = asked 32, 40, 48, 64", grid.width, grid.height);
}

fn blank() -> Bgra {
    Bgra { width: BOX, height: BOX, data: vec![0; (BOX * BOX * 4) as usize] }
}

/// The weighted mean of every source pixel a target pixel stands for (what `fit_to` does), premultiplied so a transparent ground
/// does not darken the edges.
fn shrink(b: &Bgra, size: u32) -> Bgra {
    let (sw, sh) = (b.width.max(1), b.height.max(1));
    let k = (size as f32 / sw.max(sh) as f32).min(1.0);
    let (dw, dh) = (((sw as f32 * k) as u32).max(1), ((sh as f32 * k) as u32).max(1));
    let (ox, oy) = ((size - dw) / 2, (size - dh) / 2);
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..dh {
        for x in 0..dw {
            let (x0, x1) = (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1));
            let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1));
            let (mut r, mut g, mut bl, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for sy in y0..y1.min(sh) {
                for sx in x0..x1.min(sw) {
                    let at = ((sy * sw + sx) * 4) as usize;
                    let sa = b.data[at + 3] as u32;
                    r += b.data[at + 2] as u32 * sa / 255;
                    g += b.data[at + 1] as u32 * sa / 255;
                    bl += b.data[at] as u32 * sa / 255;
                    a += sa;
                    n += 1;
                }
            }
            if n == 0 {
                continue;
            }
            let aa = a / n;
            let at = (((oy + y) * size + ox + x) * 4) as usize;
            if aa > 0 {
                let un = |v: u32| ((v / n) * 255 / aa.max(1)).min(255) as u8;
                out[at] = un(bl);
                out[at + 1] = un(g);
                out[at + 2] = un(r);
            }
            out[at + 3] = aa as u8;
        }
    }
    Bgra { width: size, height: size, data: out }
}

/// The darkest pixel of the icon's opaque part, as the average of its three channels: a page's grey rules are 128 in Explorer's.
fn darkest(b: &Bgra) -> u32 {
    let mut d = 255;
    for p in b.data.chunks_exact(4) {
        if p[3] < 200 {
            continue;
        }
        d = d.min((p[0] as u32 + p[1] as u32 + p[2] as u32) / 3);
    }
    d
}

/// How many pixels are clearly dark: the rules, in other words.
fn dark_count(b: &Bgra) -> u32 {
    b.data
        .chunks_exact(4)
        .filter(|p| p[3] >= 200 && (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3 < 180)
        .count() as u32
}

/// Each type's icon at each asked size, drawn one to one on white: what the shell hands back for sizes an icon may have no art for.
fn grid_of(rows: &[(String, Vec<Bgra>)], steps: &[u32]) -> Bgra {
    let cell = steps.iter().copied().max().unwrap_or(64) + 4;
    let pad = 8 * ZOOM;
    let (w, h) = (pad + cell * steps.len() as u32, pad + (cell + 6) * rows.len() as u32);
    let mut out = vec![255u8; (w * h * 4) as usize];
    for (i, (_, pictures)) in rows.iter().enumerate() {
        for (j, b) in pictures.iter().enumerate() {
            let left = pad + j as u32 * cell;
            let top = pad + i as u32 * (cell + 6);
            for y in 0..b.height.min(cell) {
                for x in 0..b.width.min(cell) {
                    let at = ((y * b.width + x) * 4) as usize;
                    let a = b.data[at + 3] as u32;
                    if a == 0 {
                        continue;
                    }
                    let to = (((top + y) * w + left + x) * 4) as usize;
                    for c in 0..3 {
                        let src = b.data[at + c] as u32;
                        let under = out[to + (2 - c)] as u32;
                        out[to + (2 - c)] = ((src * a + under * (255 - a)) / 255) as u8;
                    }
                }
            }
        }
    }
    Bgra { width: w, height: h, data: out }
}

/// The two versions of every type's icon side by side on white tiles: a column per version, a row per type, `ZOOM` times the size.
fn sheet(rows: &[(String, Bgra, Bgra)]) -> Bgra {
    let tile = BOX * ZOOM;
    let pad = 8 * ZOOM;
    let (w, h) = (pad + tile * 2 + pad * 3, pad + (tile + pad) * rows.len() as u32);
    let mut out = vec![255u8; (w * h * 4) as usize];
    for (i, (_, old, new)) in rows.iter().enumerate() {
        let top = pad + i as u32 * (tile + pad);
        for (j, b) in [old, new].iter().enumerate() {
            let left = pad + j as u32 * (tile + pad);
            let b = if b.width == BOX { (*b).clone() } else { shrink(b, BOX) };
            for y in 0..b.height {
                for x in 0..b.width {
                    let at = ((y * b.width + x) * 4) as usize;
                    let a = b.data[at + 3] as u32;
                    if a == 0 {
                        continue;
                    }
                    for zy in 0..ZOOM {
                        for zx in 0..ZOOM {
                            let tx = left + x * ZOOM + zx;
                            let ty = top + y * ZOOM + zy;
                            let to = ((ty * w + tx) * 4) as usize;
                            for c in 0..3 {
                                // (BGRA in, RGBA out)
                                let src = b.data[at + c] as u32;
                                let under = out[to + (2 - c)] as u32;
                                out[to + (2 - c)] = ((src * a + under * (255 - a)) / 255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
    Bgra { width: w, height: h, data: out }
}