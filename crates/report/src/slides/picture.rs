//! A screenshot, as far as a slide needs to know it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub(super) bytes: Vec<u8>,
    pub(super) is_png: bool,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Picture {
    /// `None` for anything but PNG and JPEG: not every PowerPoint shows WebP.
    pub fn read(bytes: Vec<u8>) -> Option<Self> {
        let (is_png, (width, height)) = match png(&bytes) {
            Some(size) => (true, size),
            None => (false, jpeg(&bytes)?),
        };
        (width > 0 && height > 0).then_some(Self {
            bytes,
            is_png,
            width,
            height,
        })
    }
}

fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let rest = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let side = |at: usize| Some(u32::from_be_bytes(rest.get(at..at + 4)?.try_into().ok()?));
    (rest.get(4..8)? == b"IHDR").then_some(())?;
    Some((side(8)?, side(12)?))
}

fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    loop {
        let [0xff, kind, tail @ ..] = rest else {
            return None;
        };
        // Any number of them can fill the space before a part.
        if *kind == 0xff {
            rest = rest.get(1..)?;
            continue;
        }
        let two = |at: usize| Some(u16::from_be_bytes(tail.get(at..at + 2)?.try_into().ok()?));
        // The start of the frame has the size. C4, C8 and CC mean something else.
        if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            return Some((two(5)?.into(), two(3)?.into()));
        }
        rest = tail.get(usize::from(two(0)?)..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::Picture;

    #[test]
    fn the_size_of_a_picture_is_read_from_its_start() {
        let png = [
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(),
            &640_u32.to_be_bytes(),
            &480_u32.to_be_bytes(),
        ];
        let read = Picture::read(png.concat()).unwrap();
        assert_eq!((read.is_png, read.width, read.height), (true, 640, 480));

        let jpeg = [
            [0xff, 0xd8].as_slice(),
            &[0xff, 0xe0, 0, 4, 1, 2],
            &[0xff, 0xc2, 0, 11, 8, 1, 0, 2, 0, 1, 0, 0, 0],
        ];
        let read = Picture::read(jpeg.concat()).unwrap();
        assert_eq!((read.is_png, read.width, read.height), (false, 512, 256));

        for other in [
            b"RIFF\0\0\0\0WEBP".to_vec(),
            Vec::new(),
            vec![0xff, 0xd8, 0xff],
        ] {
            assert_eq!(Picture::read(other), None);
        }
    }
}
