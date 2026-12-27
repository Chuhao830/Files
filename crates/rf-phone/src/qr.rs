//! A small QR Code encoder (byte mode, error correction L, versions 4 and 5) for the pairing address shown on the PC.
//! Those versions hold 78 and 106 bytes, more than enough for `http://192.168.x.x:port/?code=123456`. No dependencies.

/// Returns the QR modules (row by row, `true` = dark) for `text`. Panics when the text does not fit version 5-L (106 bytes).
pub fn qr_matrix(text: &str) -> Vec<Vec<bool>> {
    let data = text.as_bytes();
    let (version, size, data_codes, ecc_codes) = if data.len() <= 78 { (4usize, 33usize, 80usize, 20usize) } else { (5usize, 37usize, 108usize, 26usize) };
    assert!(data.len() <= data_codes - 2, "qr text too long: {} bytes", data.len());

    // --- data codewords: mode 0100, 8-bit length, bytes, terminator, pads
    let mut bits: Vec<bool> = Vec::with_capacity(data_codes * 8);
    push_bits(&mut bits, 0b0100, 4);
    push_bits(&mut bits, data.len() as u32, 8);
    for &b in data {
        push_bits(&mut bits, b as u32, 8);
    }
    let cap = data_codes * 8;
    for _ in 0..(4.min(cap - bits.len())) {
        bits.push(false);
    }
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut codewords: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0u8, |a, &b| (a << 1) | b as u8)).collect();
    let mut pad = 0xECu8;
    while codewords.len() < data_codes {
        codewords.push(pad);
        pad ^= 0xEC ^ 0x11;
    }

    // --- Reed-Solomon remainder (one block for versions 4-L and 5-L)
    let mut gen_poly = vec![1u8];
    let mut power = 1u8;
    for _ in 0..ecc_codes {
        gen_poly = poly_mul(&gen_poly, &[1, power]);
        power = gf_mul(power, 2);
    }
    let mut rem = vec![0u8; ecc_codes];
    for &cw in &codewords {
        let factor = cw ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for (i, &g) in gen_poly.iter().skip(1).enumerate() {
            rem[i] ^= gf_mul(g, factor);
        }
    }
    codewords.extend_from_slice(&rem);

    // --- function patterns, and which modules are reserved for them
    let mut m = vec![vec![false; size]; size];
    let mut func = vec![vec![false; size]; size];
    let mut set_func = |m: &mut Vec<Vec<bool>>, func: &mut Vec<Vec<bool>>, x: usize, y: usize, dark: bool| {
        m[y][x] = dark;
        func[y][x] = true;
    };
    // finders + separators
    for &(cx, cy) in &[(3isize, 3isize), (size as isize - 4, 3), (3, size as isize - 4)] {
        for dy in -4..=4 {
            for dx in -4..=4 {
                let x = cx + dx;
                let y = cy + dy;
                if x < 0 || y < 0 || x >= size as isize || y >= size as isize {
                    continue;
                }
                let dist = dx.abs().max(dy.abs());
                set_func(&mut m, &mut func, x as usize, y as usize, dist != 2 && dist != 4);
            }
        }
    }
    // timing
    for i in 0..size {
        if !func[6][i] {
            set_func(&mut m, &mut func, i, 6, i % 2 == 0);
        }
        if !func[i][6] {
            set_func(&mut m, &mut func, 6, i, i % 2 == 0);
        }
    }
    // alignment pattern (bottom-right)
    let ac = size - 7;
    for dy in -2isize..=2 {
        for dx in -2isize..=2 {
            let x = (ac as isize + dx) as usize;
            let y = (ac as isize + dy) as usize;
            if !func[y][x] {
                set_func(&mut m, &mut func, x, y, dx.abs().max(dy.abs()) != 1);
            }
        }
    }
    // format info areas and dark module (reserved now; bits drawn later)
    let mut reserve = |func: &mut Vec<Vec<bool>>, x: usize, y: usize| {
        func[y][x] = true;
    };
    for i in 0..6 {
        reserve(&mut func, 8, i);
    }
    reserve(&mut func, 8, 7);
    reserve(&mut func, 8, 8);
    reserve(&mut func, 7, 8);
    for i in 9..15 {
        reserve(&mut func, 14 - i, 8);
    }
    for i in 0..8 {
        reserve(&mut func, size - 1 - i, 8);
    }
    for i in 8..15 {
        reserve(&mut func, 8, size - 15 + i);
    }
    set_func(&mut m, &mut func, 8, size - 8, true);

    // --- data bits in zigzag order, unmasked for now
    let mut stream: Vec<bool> = Vec::new();
    for &cw in &codewords {
        push_bits(&mut stream, cw as u32, 8);
    }
    let mut idx = 0usize;
    let mut right = size as isize - 1;
    let mut upward = true;
    while right >= 1 {
        if right == 6 {
            right -= 1;
        }
        for vert in 0..size {
            let y = if upward { size - 1 - vert } else { vert };
            for j in 0..2 {
                let x = (right - j) as usize;
                if !func[y][x] {
                    m[y][x] = stream.get(idx).copied().unwrap_or(false);
                    idx += 1;
                }
            }
        }
        upward = !upward;
        right -= 2;
    }

    // --- pick the mask with the lowest penalty
    let mut best: Option<(i32, Vec<Vec<bool>>, u8)> = None;
    for mask in 0..8u8 {
        let mut cand = m.clone();
        for y in 0..size {
            for x in 0..size {
                if !func[y][x] && mask_bit(mask, y, x) {
                    cand[y][x] = !cand[y][x];
                }
            }
        }
        draw_format(&mut cand, size, mask);
        let p = penalty(&cand);
        if best.as_ref().is_none_or(|(bp, _, _)| p < *bp) {
            best = Some((p, cand, mask));
        }
    }
    let (_, out, _mask) = best.unwrap();
    let _ = version;
    out
}

fn push_bits(v: &mut Vec<bool>, val: u32, n: usize) {
    for i in (0..n).rev() {
        v.push((val >> i) & 1 != 0);
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 {
            p ^= a;
        }
        let hi = a & 0x80 != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    p
}

fn poly_mul(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            out[i + j] ^= gf_mul(x, y);
        }
    }
    out
}

fn mask_bit(mask: u8, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c) % 2 == 0,
        1 => r % 2 == 0,
        2 => c % 3 == 0,
        3 => (r + c) % 3 == 0,
        4 => (r / 2 + c / 3) % 2 == 0,
        5 => (r * c) % 2 + (r * c) % 3 == 0,
        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
        7 => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
        _ => false,
    }
}

fn draw_format(m: &mut [Vec<bool>], size: usize, mask: u8) {
    // ECC L has format bits 01
    let data = (0b01u32 << 3) | mask as u32;
    let mut bits = data;
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    bits = ((bits << 10) | (rem & 0x3FF)) ^ 0x5412;
    let bit = |i: usize| (bits >> i) & 1 != 0;
    let mut set = |x: usize, y: usize, dark: bool| m[y][x] = dark;
    for i in 0..6 {
        set(8, i, bit(i));
    }
    set(8, 7, bit(6));
    set(8, 8, bit(7));
    set(7, 8, bit(8));
    for i in 9..15 {
        set(14 - i, 8, bit(i));
    }
    for i in 0..8 {
        set(size - 1 - i, 8, bit(i));
    }
    for i in 8..15 {
        set(8, size - 15 + i, bit(i));
    }
    set(8, size - 8, true);
}

fn penalty(m: &[Vec<bool>]) -> i32 {
    let n = m.len();
    let mut p = 0i32;
    // runs of 5+ in rows and columns
    for rows in [true, false] {
        for a in 0..n {
            let mut run = 1;
            let mut last = if rows { m[a][0] } else { m[0][a] };
            for b in 1..n {
                let cur = if rows { m[a][b] } else { m[b][a] };
                if cur == last {
                    run += 1;
                } else {
                    if run >= 5 {
                        p += run - 2;
                    }
                    run = 1;
                    last = cur;
                }
            }
            if run >= 5 {
                p += run - 2;
            }
        }
    }
    // 2x2 blocks
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let c = m[y][x];
            if m[y][x + 1] == c && m[y + 1][x] == c && m[y + 1][x + 1] == c {
                p += 3;
            }
        }
    }
    // finder-like patterns in rows and columns
    let pat1 = [true, false, true, true, true, false, true, false, false, false, false];
    let pat2 = [false, false, false, false, true, false, true, true, true, false, true];
    for rows in [true, false] {
        for a in 0..n {
            for b in 0..n.saturating_sub(10) {
                let mut ok1 = true;
                let mut ok2 = true;
                for k in 0..11 {
                    let v = if rows { m[a][b + k] } else { m[b + k][a] };
                    ok1 &= v == pat1[k];
                    ok2 &= v == pat2[k];
                }
                if ok1 || ok2 {
                    p += 40;
                }
            }
        }
    }
    // dark balance
    let dark: i32 = m.iter().map(|r| r.iter().filter(|&&b| b).count() as i32).sum();
    let total = (n * n) as i32;
    let k = ((dark * 20 - total * 10).abs() + total - 1) / total;
    p += k * 10;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_has_expected_size_and_finders() {
        let m = qr_matrix("http://192.168.1.20:51234/?code=123456");
        // dump a scaled image for an external decoder check when requested
        if std::env::var_os("QR_DUMP").is_some() {
            let n = m.len();
            let s = 8usize;
            let mut out = format!("P2\n{} {}\n255\n", (n + 8) * s, (n + 8) * s);
            for y in 0..(n + 8) * s {
                for x in 0..(n + 8) * s {
                    let (qx, qy) = (x / s, y / s);
                    let dark = qx >= 4 && qy >= 4 && qx < n + 4 && qy < n + 4 && m[qy - 4][qx - 4];
                    out.push_str(if dark { "0 " } else { "255 " });
                }
                out.push('\n');
            }
            std::fs::write("/tmp/qr_test.pgm", out).unwrap();
        }
        assert_eq!(m.len(), 33);
        assert!(m[0][0] && m[0][6] && m[6][0] && m[0][1]);
        assert!(!m[7][7]);
    }

    #[test]
    fn qr_handles_version5_length() {
        let text = format!("http://192.168.100.200:60000/?code=123456&extra={}", "x".repeat(40));
        let m = qr_matrix(&text);
        if std::env::var_os("QR_DUMP").is_some() {
            let n = m.len();
            let s = 8usize;
            let mut out = format!("P2\n{} {}\n255\n", (n + 8) * s, (n + 8) * s);
            for y in 0..(n + 8) * s {
                for x in 0..(n + 8) * s {
                    let (qx, qy) = (x / s, y / s);
                    let dark = qx >= 4 && qy >= 4 && qx < n + 4 && qy < n + 4 && m[qy - 4][qx - 4];
                    out.push_str(if dark { "0 " } else { "255 " });
                }
                out.push('\n');
            }
            std::fs::write("/tmp/qr_test5.pgm", out).unwrap();
        }
        assert_eq!(m.len(), 37);
    }
}