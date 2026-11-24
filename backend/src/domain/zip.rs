//! A minimal zip writer: stored entries (no compression), enough for a few CSV
//! files that every spreadsheet and file manager opens. Saves a dependency.

/// CRC-32 (IEEE), as zip uses.
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *e = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| {
        t[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// MS-DOS date and time fields, from a local date and time.
fn dos_time(dt: jiff::civil::DateTime) -> (u16, u16) {
    let time = ((dt.hour() as u16) << 11) | ((dt.minute() as u16) << 5) | (dt.second() as u16 / 2);
    let date = (((dt.year() - 1980).clamp(0, 127) as u16) << 9)
        | ((dt.month() as u16) << 5)
        | dt.day() as u16;
    (time, date)
}

/// Build a zip of `(name, bytes)` files. Names are ASCII; each file is under 4 GB.
pub fn zip(files: &[(String, Vec<u8>)], modified: jiff::civil::DateTime) -> Vec<u8> {
    let (time, date) = dos_time(modified);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // needed: 2.0
            h.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
            h.extend_from_slice(&0u16.to_le_bytes()); // stored
            h.extend_from_slice(&time.to_le_bytes());
            h.extend_from_slice(&date.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&size.to_le_bytes());
            h.extend_from_slice(&size.to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
                h.extend_from_slice(&0o100644u32.wrapping_shl(16).to_le_bytes()); // external: a regular file, 644
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend_from_slice(&header(0x0403_4b50, false));
        out.extend_from_slice(data);
        central.extend_from_slice(&header(0x0201_4b50, true));
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]); // disk numbers
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn crc_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    /// Read the archive back the way an unzip tool does: from the central directory.
    #[test]
    fn the_archive_reads_back() {
        let files = vec![
            ("a.csv".to_string(), b"x,y\n1,2\n".to_vec()),
            ("b.csv".to_string(), "name\nZo\u{eb}\n".as_bytes().to_vec()),
        ];
        let z = zip(&files, jiff::civil::date(2026, 11, 24).at(15, 4, 6, 0));
        let u16_at = |i: usize| u16::from_le_bytes([z[i], z[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes([z[i], z[i + 1], z[i + 2], z[i + 3]]);
        let eocd = z.len() - 22;
        assert_eq!(u32_at(eocd), 0x0605_4b50);
        assert_eq!(u16_at(eocd + 10), 2);
        let mut p = u32_at(eocd + 16) as usize;
        for (name, data) in &files {
            assert_eq!(u32_at(p), 0x0201_4b50);
            let (crc, size, nlen, off) = (
                u32_at(p + 16),
                u32_at(p + 20) as usize,
                u16_at(p + 28),
                u32_at(p + 42) as usize,
            );
            assert_eq!(&z[p + 46..p + 46 + nlen], name.as_bytes());
            assert_eq!(u32_at(off), 0x0403_4b50);
            let start = off + 30 + u16_at(off + 26) + u16_at(off + 28);
            assert_eq!(&z[start..start + size], data.as_slice());
            assert_eq!(crc, crc32(data));
            p += 46 + nlen;
        }
        // 15:04:06 on 2026-11-24.
        assert_eq!(u16_at(10), (15 << 11) | (4 << 5) | 3);
        assert_eq!(u16_at(12), (46 << 9) | (11 << 5) | 24);
    }
}
