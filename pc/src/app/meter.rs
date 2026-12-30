use super::home::speed;
pub type Rates = (u64, u64);
pub fn tip((down, up): Rates) -> String {
    format!(
        "EROID VPN · ↓ {}   ↑ {}",
        speed(Some(down)),
        speed(Some(up))
    )
}
fn compact(bytes: u64) -> String {
    let (value, unit) = if bytes >= 1024 * 1024 * 1024 {
        (bytes as f64 / 1073741824., 'G')
    } else if bytes >= 1024 * 1024 {
        (bytes as f64 / 1048576., 'M')
    } else if bytes >= 1024 {
        (bytes as f64 / 1024., 'K')
    } else {
        return bytes.min(999).to_string();
    };
    if value < 9.95 {
        format!("{value:.1}{unit}")
    } else {
        format!("{:.0}{unit}", value.min(999.))
    }
}
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 2, 2, 2],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        '.' => [0, 0, 0, 0, 2],
        'M' => [5, 7, 7, 5, 5],
        'G' => [7, 4, 5, 5, 7],
        'K' => [5, 5, 6, 5, 5],
        _ => [0; 5],
    }
}
// 16 logical pixels so the digits survive Windows notification area scaling.
pub fn paint(pixels: &mut [u8], (down, up): Rates) {
    for px in pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&[33, 18, 8, 255]);
    }
    for (y0, label, color) in [
        (2, compact(down), [136, 255, 190, 255]),
        (9, compact(up), [255, 218, 122, 255]),
    ] {
        let mut x0 = (17 - label.len() * 4) / 2;
        for c in label.chars() {
            for (row, bits) in glyph(c).iter().enumerate() {
                for col in 0..3 {
                    if bits & (4 >> col) == 0 {
                        continue;
                    }
                    for dx in 0..2 {
                        for dy in 0..2 {
                            let i = 4 * ((31 - 2 * (y0 + row) - dy) * 32 + 2 * (x0 + col) + dx);
                            pixels[i..i + 4].copy_from_slice(&color);
                        }
                    }
                }
            }
            x0 += 4;
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn speed_labels_fit() {
        for n in [0, 1, 999, 1023, 1024, 10240, 1048576, 999999999, u64::MAX] {
            assert!(super::compact(n).len() <= 4);
            super::paint(&mut [0; 4096], (n, n));
        }
    }
}
