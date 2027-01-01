//! The picture saved in a `.figcraft` file, checked before macOS is given it to decode.

use std::io::{Read, Seek};

/// Widest or tallest picture shown (pixels). FigCraft saves at most 1024.
const MAX_SIDE: u32 = 4096;

/// A PNG and the size its header gives.
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The saved picture of the file `file`; `None` when it has none that can be shown.
pub fn saved(file: impl Read + Seek) -> Option<Picture> {
    let png = craft_figcraft_format::read_preview_thumbnail(file).ok().flatten()?;
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")?;
    let side = |at: usize| header.get(at..at + 4)?.try_into().ok().map(u32::from_be_bytes).filter(|n| (1..=MAX_SIDE).contains(n));
    let (width, height) = (side(0)?, side(4)?);
    Some(Picture { png, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn file(name: &str, bytes: &[u8]) -> Cursor<Vec<u8>> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
        Cursor::new(z.finish().unwrap().into_inner())
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes()].concat()
    }

    #[test]
    fn only_a_png_of_a_sane_size_is_shown() {
        let p = saved(file("thumbnail.png", &png(462, 1024))).unwrap();
        assert_eq!((p.width, p.height), (462, 1024));
        for (width, height) in [(0, 10), (10, 0), (MAX_SIDE + 1, 10), (10, u32::MAX)] {
            assert!(saved(file("thumbnail.png", &png(width, height))).is_none(), "{width} x {height}");
        }
        assert!(saved(file("thumbnail.png", b"not a picture")).is_none());
        assert!(saved(file("thumbnail.png", &png(1, 1)[..18])).is_none(), "cut short");
        assert!(saved(file("document.json", b"{}")).is_none(), "no picture");
        assert!(saved(Cursor::new(b"not a zip".to_vec())).is_none());
    }
}
