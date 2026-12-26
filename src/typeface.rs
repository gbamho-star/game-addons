//! Copies of a font under other names. Newer parts of Windows look a font up only by
//! its name and take the newest version, so a copy called "Segoe UI" wins over the
//! original. All copies share one collection file and one set of letter shapes.
use super::*;
use sha2::Digest;

/// Fonts of Windows itself. Their originals are switched off, so Windows makes
/// bold and italic text from the regular style when a font has none.
pub const WINDOWS: &[&str] = &[
    "Segoe UI",
    "Segoe UI Variable",
    "Segoe UI Variable Text",
    "Segoe UI Variable Display",
    "Segoe UI Variable Small",
];
/// Common in older apps, websites and documents. Fixed-width fonts are missing on
/// purpose, code and terminals would fall apart.
pub const APPS: &[&str] = &[
    "Tahoma",
    "Microsoft Sans Serif",
    "Arial",
    "Verdana",
    "Calibri",
    "Trebuchet MS",
    "Times New Roman",
    "Georgia",
    "Cambria",
];
/// Signatures and variable font data no longer fit once the names change.
const DROPPED: &[&[u8; 4]] = &[
    b"DSIG", b"fvar", b"gvar", b"avar", b"cvar", b"HVAR", b"VVAR", b"MVAR", b"STAT",
];

type Tables<'a> = Vec<([u8; 4], std::borrow::Cow<'a, [u8]>)>;

fn long(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}
fn tables(b: &[u8]) -> Option<Tables<'_>> {
    let count = u16::from_be_bytes(b.get(4..6)?.try_into().ok()?) as usize;
    let mut out = Tables::new();
    for i in 0..count {
        let at = 12 + 16 * i;
        let tag: [u8; 4] = b.get(at..at + 4)?.try_into().ok()?;
        let (from, size) = (long(b, at + 8)?, long(b, at + 12)?);
        let data = b.get(from..from.checked_add(size)?)?;
        if !DROPPED.contains(&&tag) {
            out.push((tag, data.into()));
        }
    }
    out.sort_by_key(|t| t.0);
    Some(out)
}
fn names(family: &str, bold: bool, italic: bool) -> Vec<u8> {
    let style = match (bold, italic) {
        (false, false) => "Regular",
        (true, false) => "Bold",
        (false, true) => "Italic",
        (true, true) => "Bold Italic",
    };
    let full = if style == "Regular" { family.to_owned() } else { format!("{family} {style}") };
    let list = [
        family.to_owned(),
        style.to_owned(),
        format!("Game Addons {full}"),
        full.clone(),
        "Version 99.00".to_owned(),
        full.replace(' ', ""),
    ];
    let (mut head, mut text) = (Vec::new(), Vec::new());
    for v in [0, list.len() as u16, 6 + 12 * list.len() as u16] {
        head.extend(v.to_be_bytes());
    }
    for (i, s) in list.iter().enumerate() {
        let s: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, 0x409, i as u16 + 1, s.len() as u16, text.len() as u16] {
            head.extend(v.to_be_bytes());
        }
        text.extend(s);
    }
    head.extend(text);
    head
}
/// One face: the letters of `font` with a new name, version and weight.
fn face<'a>(font: &'a [u8], family: &str, bold: bool, italic: bool) -> Option<Tables<'a>> {
    let mut list = tables(font)?;
    let find = |list: &Tables, tag: &[u8; 4]| list.iter().position(|t| &t.0 == tag);
    let (head, os2, name) = (find(&list, b"head")?, find(&list, b"OS/2")?, find(&list, b"name")?);
    let h = list[head].1.to_mut();
    h.get_mut(4..8)?.copy_from_slice(&[0, 99, 0, 0]);
    let mac = u16::from(bold) | u16::from(italic) << 1;
    h.get_mut(44..46)?.copy_from_slice(&mac.to_be_bytes());
    let o = list[os2].1.to_mut();
    let weight: u16 = if bold { 700 } else { 400 };
    o.get_mut(4..6)?.copy_from_slice(&weight.to_be_bytes());
    o.get_mut(6..8)?.copy_from_slice(&5u16.to_be_bytes());
    let keep = u16::from_be_bytes(o.get(62..64)?.try_into().ok()?) & 0x80;
    let flags = keep | u16::from(italic) | u16::from(bold) << 5 | u16::from(!bold && !italic) << 6;
    o.get_mut(62..64)?.copy_from_slice(&flags.to_be_bytes());
    list[name].1 = names(family, bold, italic).into();
    Some(list)
}
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}
fn pack(faces: &[(&[u8], Tables)]) -> Option<Vec<u8>> {
    let mut start = 12 + 4 * faces.len();
    let mut out = b"ttcf\0\x01\0\0".to_vec();
    out.extend((faces.len() as u32).to_be_bytes());
    for (_, list) in faces {
        out.extend((start as u32).to_be_bytes());
        start += 12 + 16 * list.len();
    }
    let mut body: Vec<u8> = Vec::new();
    let mut seen: HashMap<Vec<u8>, usize> = HashMap::new();
    for (kind, list) in faces {
        out.extend(*kind);
        let n = list.len() as u16;
        let power = n.ilog2() as u16;
        for v in [n, 16 << power, power, 16 * n - (16 << power)] {
            out.extend(v.to_be_bytes());
        }
        for (tag, data) in list {
            // The same bytes are stored once, that is nearly all of them.
            let at = *seen.entry(sha2::Sha256::digest(data).to_vec()).or_insert_with(|| {
                let at = start + body.len();
                body.extend_from_slice(data);
                body.resize(body.len().next_multiple_of(4), 0);
                at
            });
            out.extend(tag);
            for v in [checksum(data), u32::try_from(at).ok()?, data.len() as u32] {
                out.extend(v.to_be_bytes());
            }
        }
    }
    out.extend(body);
    Some(out)
}
/// A collection that stands in for the fonts of Windows, and of apps when `apps` is on.
/// `fonts` are the styles of one family.
pub fn stand_in(fonts: &[Vec<u8>], family: &str, apps: bool) -> Option<Vec<u8>> {
    let style = |b: &[u8]| {
        let f = ttf_parser::Face::parse(b, 0).ok()?;
        Some((f.is_bold(), f.is_italic()))
    };
    let styles: Vec<_> = fonts.iter().filter_map(|b| Some((style(b)?, b.as_slice()))).collect();
    let exact = |want| styles.iter().find(|s| s.0 == want).map(|s| s.1);
    let regular = exact((false, false)).or(styles.first().map(|s| s.1))?;
    let mut faces = Vec::new();
    for bold in [false, true] {
        for italic in [false, true] {
            let own = exact((bold, italic));
            for name in WINDOWS.iter().filter(|n| **n != family) {
                let font = if bold || italic { own } else { Some(regular) };
                if let Some(font) = font {
                    faces.push((&font[..4], face(font, name, bold, italic)?));
                }
            }
            // The originals of these stay on, so every style needs a copy.
            for name in APPS.iter().filter(|n| apps && **n != family) {
                let font = own.or(exact((bold, false))).unwrap_or(regular);
                faces.push((&font[..4], face(font, name, bold, italic)?));
            }
        }
    }
    let out = pack(&faces)?;
    // Nothing unreadable may end up in the Windows folder.
    (0..faces.len() as u32)
        .all(|i| ttf_parser::Face::parse(&out, i).is_ok_and(|f| f.glyph_index('A').is_some()))
        .then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PIXEL: &[u8] = include_bytes!("../ui/explorer/PixelifySans.ttf");
    fn family(f: &ttf_parser::Face) -> String {
        f.names().into_iter().find(|n| n.name_id == 1).unwrap().to_string().unwrap()
    }
    #[test]
    fn one_file_stands_in_for_every_name() {
        let out = stand_in(&[PIXEL.to_vec()], "Pixelify Sans", true).unwrap();
        let count = ttf_parser::fonts_in_collection(&out).unwrap();
        assert_eq!(count as usize, WINDOWS.len() + 4 * APPS.len());
        // The letters are shared, not stored forty times.
        assert!(out.len() < PIXEL.len() * 2, "{}", out.len());
        let mut seen = vec![];
        for i in 0..count {
            let f = ttf_parser::Face::parse(&out, i).unwrap();
            assert_eq!(f.weight().to_number(), if f.is_bold() { 700 } else { 400 });
            assert!(!f.is_variable());
            let original = ttf_parser::Face::parse(PIXEL, 0).unwrap();
            let (a, b) = (f.glyph_index('g').unwrap(), original.glyph_index('g').unwrap());
            assert_eq!(f.glyph_bounding_box(a), original.glyph_bounding_box(b));
            seen.push((family(&f), f.is_bold(), f.is_italic()));
        }
        assert!(seen.contains(&("Segoe UI Variable Text".into(), false, false)));
        assert!(seen.contains(&("Arial".into(), true, true)));
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), count as usize);
    }
    #[test]
    fn only_windows_and_never_itself() {
        let out = stand_in(&[PIXEL.to_vec()], "Segoe UI", false).unwrap();
        assert_eq!(ttf_parser::fonts_in_collection(&out), Some(WINDOWS.len() as u32 - 1));
        assert!(stand_in(&[b"not a font".to_vec()], "x", true).is_none());
        assert!(stand_in(&[PIXEL[..2000].to_vec()], "x", true).is_none());
        assert!(stand_in(&[], "x", true).is_none());
    }
    /// Writes a copy to QUANT_TEST_TTC, to try it with Windows itself.
    #[test]
    #[ignore]
    fn write_copy() {
        let font = std::env::var_os("QUANT_TEST_FONT").map_or(PIXEL.to_vec(), |p| fs::read(p).unwrap());
        fs::write(std::env::var_os("QUANT_TEST_TTC").unwrap(), stand_in(&[font], "x", true).unwrap()).unwrap();
    }
}
