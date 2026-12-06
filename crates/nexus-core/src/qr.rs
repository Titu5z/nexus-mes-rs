//! Tiszta Rust, külső függőség és internet nélküli ISO/IEC 18004 QR-kód generátor
//! (Byte mód, ECC-L, 1..4 verzió: 21x21-től 33x33 modulig, max 78 UTF-8 bájt).

#[derive(Clone, Debug)]
pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    pub fn get(&self, row: usize, col: usize) -> bool {
        self.modules[row * self.size + col]
    }
}

struct VersionSpec {
    version: usize,
    size: usize,
    ec_codewords: usize,
    data_codewords: usize,
    align_pos: Option<usize>,
}

const VERSIONS: [VersionSpec; 4] = [
    VersionSpec { version: 1, size: 21, ec_codewords: 7, data_codewords: 19, align_pos: None },
    VersionSpec { version: 2, size: 25, ec_codewords: 10, data_codewords: 34, align_pos: Some(18) },
    VersionSpec { version: 3, size: 29, ec_codewords: 15, data_codewords: 55, align_pos: Some(22) },
    VersionSpec { version: 4, size: 33, ec_codewords: 20, data_codewords: 80, align_pos: Some(26) },
];

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    res
}

fn rs_generator_poly(degree: usize) -> Vec<u8> {
    let mut poly = vec![1u8];
    let mut root = 1u8;
    for _ in 0..degree {
        let mut next = vec![0u8; poly.len() + 1];
        for (i, &c) in poly.iter().enumerate() {
            next[i] ^= c;
            next[i + 1] ^= gf_mul(c, root);
        }
        poly = next;
        root = gf_mul(root, 2);
    }
    poly
}

fn rs_remainder(data: &[u8], ec_len: usize) -> Vec<u8> {
    let gen = rs_generator_poly(ec_len);
    let mut buf = vec![0u8; ec_len];
    for &b in data {
        let factor = b ^ buf[0];
        buf.rotate_left(1);
        buf[ec_len - 1] = 0;
        for j in 0..ec_len {
            buf[j] ^= gf_mul(gen[j + 1], factor);
        }
    }
    buf
}

fn encode_byte_data(bytes: &[u8], data_codewords: usize) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::with_capacity(data_codewords * 8);
    let push_bits = |val: usize, len: usize, out: &mut Vec<bool>| {
        for i in (0..len).rev() {
            out.push(((val >> i) & 1) != 0);
        }
    };
    // Byte mode indicator = 0100
    push_bits(0b0100, 4, &mut bits);
    // Character count (8 bits for versions 1..9)
    push_bits(bytes.len(), 8, &mut bits);
    for &b in bytes {
        push_bits(b as usize, 8, &mut bits);
    }
    // Terminator (up to 4 zero bits)
    let rem = (data_codewords * 8).saturating_sub(bits.len());
    for _ in 0..rem.min(4) {
        bits.push(false);
    }
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut codewords = Vec::with_capacity(data_codewords);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for &bit in chunk {
            v = (v << 1) | if bit { 1 } else { 0 };
        }
        codewords.push(v);
    }
    let mut pad_idx = 0;
    while codewords.len() < data_codewords {
        codewords.push(if pad_idx % 2 == 0 { 0xEC } else { 0x11 });
        pad_idx += 1;
    }
    codewords
}

fn place_finder(modules: &mut [bool], is_func: &mut [bool], size: usize, r0: usize, c0: usize) {
    for dr in -1isize..=7 {
        for dc in -1isize..=7 {
            let rr = r0 as isize + dr;
            let cc = c0 as isize + dc;
            if rr >= 0 && rr < size as isize && cc >= 0 && cc < size as isize {
                let idx = rr as usize * size + cc as usize;
                let dark = dr >= 0
                    && dr <= 6
                    && dc >= 0
                    && dc <= 6
                    && (dr == 0 || dr == 6 || dc == 0 || dc == 6 || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
                modules[idx] = dark;
                is_func[idx] = true;
            }
        }
    }
}

fn place_alignment(modules: &mut [bool], is_func: &mut [bool], size: usize, cr: usize, cc: usize) {
    for dr in -2isize..=2 {
        for dc in -2isize..=2 {
            let r = (cr as isize + dr) as usize;
            let c = (cc as isize + dc) as usize;
            let idx = r * size + c;
            let dark = dr.abs() == 2 || dc.abs() == 2 || (dr == 0 && dc == 0);
            modules[idx] = dark;
            is_func[idx] = true;
        }
    }
}

fn draw_format_bits(modules: &mut [bool], is_func: &mut [bool], size: usize, mask: usize) {
    // ECC Level L = 01
    let data = (0b01 << 3) | (mask & 7);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ (((rem >> 9) & 1) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;

    for i in 0..15 {
        let dark = ((bits >> i) & 1) != 0;
        // First copy (top-left)
        let (r1, c1) = if i < 6 {
            (8, i)
        } else if i < 8 {
            (8, i + 1)
        } else if i == 8 {
            (7, 8)
        } else {
            (14 - i, 8)
        };
        modules[r1 * size + c1] = dark;
        is_func[r1 * size + c1] = true;

        // Second copy (bottom-left & top-right)
        let (r2, c2) = if i < 8 {
            (size - 1 - i, 8)
        } else {
            (8, size - 15 + i)
        };
        modules[r2 * size + c2] = dark;
        is_func[r2 * size + c2] = true;
    }
}

fn penalty_score(modules: &[bool], size: usize) -> usize {
    let mut penalty = 0usize;
    for r in 0..size {
        let mut run_len = 1;
        let mut prev = modules[r * size];
        for c in 1..size {
            let cur = modules[r * size + c];
            if cur == prev {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                prev = cur;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }
    for c in 0..size {
        let mut run_len = 1;
        let mut prev = modules[c];
        for r in 1..size {
            let cur = modules[r * size + c];
            if cur == prev {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                prev = cur;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }
    penalty
}

/// Szabványos QR-kód mátrix generálása (max 78 bájt).
pub fn encode_qr(text: &str) -> Result<QrMatrix, String> {
    let bytes = text.as_bytes();
    let spec = VERSIONS
        .iter()
        .find(|v| bytes.len() + 2 <= v.data_codewords)
        .ok_or_else(|| format!("QR tartalom túl hosszú ({} bájt, max 78)", bytes.len()))?;

    let size = spec.size;
    let data = encode_byte_data(bytes, spec.data_codewords);
    let ec = rs_remainder(&data, spec.ec_codewords);
    let mut all_cw = data;
    all_cw.extend_from_slice(&ec);

    let mut modules = vec![false; size * size];
    let mut is_func = vec![false; size * size];

    place_finder(&mut modules, &mut is_func, size, 0, 0);
    place_finder(&mut modules, &mut is_func, size, 0, size - 7);
    place_finder(&mut modules, &mut is_func, size, size - 7, 0);

    // Timing patterns
    for i in 8..(size - 8) {
        let dark = i % 2 == 0;
        modules[6 * size + i] = dark;
        is_func[6 * size + i] = true;
        modules[i * size + 6] = dark;
        is_func[i * size + 6] = true;
    }

    if let Some(ap) = spec.align_pos {
        place_alignment(&mut modules, &mut is_func, size, ap, ap);
    }

    // Dark module
    modules[(4 * spec.version + 9) * size + 8] = true;
    is_func[(4 * spec.version + 9) * size + 8] = true;

    // Reserve format info areas before zigzag data placement
    draw_format_bits(&mut modules, &mut is_func, size, 0);

    // Zigzag place all_cw bits
    let mut bit_idx = 0usize;
    let total_bits = all_cw.len() * 8;
    let mut col = (size - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..size {
            let row = if upward { size - 1 - step } else { step };
            for dc in 0..2 {
                let c = (col - dc) as usize;
                let idx = row * size + c;
                if !is_func[idx] {
                    let bit = if bit_idx < total_bits {
                        ((all_cw[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    modules[idx] = bit;
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        col -= 2;
    }

    // Choose lowest-penalty mask
    let mut best_mask = 0;
    let mut best_pen = usize::MAX;
    let mut best_modules = modules.clone();

    for mask in 0..8 {
        let mut cand = modules.clone();
        for r in 0..size {
            for c in 0..size {
                if !is_func[r * size + c] {
                    let invert = match mask {
                        0 => (r + c) % 2 == 0,
                        1 => r % 2 == 0,
                        2 => c % 3 == 0,
                        3 => (r + c) % 3 == 0,
                        4 => ((r / 2) + (c / 3)) % 2 == 0,
                        5 => ((r * c) % 2) + ((r * c) % 3) == 0,
                        6 => (((r * c) % 2) + ((r * c) % 3)) % 2 == 0,
                        7 => (((r + c) % 2) + ((r * c) % 3)) % 2 == 0,
                        _ => false,
                    };
                    if invert {
                        cand[r * size + c] = !cand[r * size + c];
                    }
                }
            }
        }
        let mut dummy_func = is_func.clone();
        draw_format_bits(&mut cand, &mut dummy_func, size, mask);
        let pen = penalty_score(&cand, size);
        if pen < best_pen {
            best_pen = pen;
            best_mask = mask;
            best_modules = cand;
        }
    }
    let _ = best_mask;

    Ok(QrMatrix {
        size,
        modules: best_modules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_encodes_login_payload_with_valid_finders() {
        let mat = encode_qr("MESQR:kg-78:9F4C2A1B7E8D0312").unwrap();
        assert_eq!(mat.size, 25); // Version 2 (28 bytes + 2 header bytes = 30 <= 34)
        // Top-left finder corner
        assert!(mat.get(0, 0));
        assert!(mat.get(3, 3));
        assert!(!mat.get(1, 1));
        // Top-right finder corner
        assert!(mat.get(0, mat.size - 1));
        // Bottom-left finder corner
        assert!(mat.get(mat.size - 1, 0));
    }

    #[test]
    fn qr_rejects_oversized_payload() {
        let long_str = "A".repeat(90);
        assert!(encode_qr(&long_str).is_err());
    }
}
