//! Scanned pages: the PNM that `scanimage` writes, the preview, rotation and JPEG.

use jpeg_encoder::{ColorType, Encoder, PixelDensity, PixelDensityUnit};

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Longest side of the picture kept for the screen.
const PREVIEW: usize = 640;
const QUALITY: u8 = 85;

#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub w: usize,
    pub h: usize,
    /// 1 for grey, 3 for RGB.
    pub channels: usize,
    pub px: Vec<u8>,
}

impl Raster {
    /// Binary PGM (P5) or PPM (P6) with 8 bits per sample.
    pub fn from_pnm(data: &[u8]) -> Res<Self> {
        let mut at = 0;
        let mut token = || -> Res<String> {
            loop {
                match data.get(at) {
                    Some(b'#') => {
                        at += data[at..]
                            .iter()
                            .position(|&b| b == b'\n')
                            .ok_or("short picture")?
                    }
                    Some(b) if b.is_ascii_whitespace() => at += 1,
                    Some(_) => break,
                    None => return Err("short picture".into()),
                }
            }
            let start = at;
            while data.get(at).is_some_and(|b| !b.is_ascii_whitespace()) {
                at += 1;
            }
            Ok(String::from_utf8_lossy(&data[start..at]).into_owned())
        };
        let channels = match token()?.as_str() {
            "P5" => 1,
            "P6" => 3,
            _ => return Err("the scanner sent an unknown picture format".into()),
        };
        let (w, h): (usize, usize) = (token()?.parse()?, token()?.parse()?);
        if token()? != "255" || w == 0 || h == 0 || w > 20_000 || h > 30_000 {
            return Err("the scanner sent an unsupported picture".into());
        }
        // One white space character ends the header.
        let start = at + 1;
        let len = w * h * channels;
        let px = data
            .get(start..start + len)
            .ok_or("the picture from the scanner is incomplete")?
            .to_vec();
        Ok(Raster { w, h, channels, px })
    }

    /// Averages blocks of pixels so the longest side fits the preview.
    pub fn preview(&self) -> Raster {
        let step = self.w.max(self.h).div_ceil(PREVIEW).max(1);
        let (w, h) = ((self.w / step).max(1), (self.h / step).max(1));
        let mut px = Vec::with_capacity(w * h * self.channels);
        for y in 0..h {
            let rows = y * step..((y + 1) * step).min(self.h);
            for x in 0..w {
                let cols = x * step..((x + 1) * step).min(self.w);
                for c in 0..self.channels {
                    let mut sum = 0;
                    for j in rows.clone() {
                        for i in cols.clone() {
                            sum += usize::from(self.px[(j * self.w + i) * self.channels + c]);
                        }
                    }
                    px.push((sum / (rows.len() * cols.len())) as u8);
                }
            }
        }
        Raster {
            w,
            h,
            channels: self.channels,
            px,
        }
    }

    /// A quarter turn clockwise.
    pub fn turned(&self) -> Raster {
        let n = self.channels;
        let (w, h) = (self.h, self.w);
        let mut px = vec![0; self.px.len()];
        for y in 0..h {
            for x in 0..w {
                let from = ((self.h - 1 - x) * self.w + y) * n;
                px[(y * w + x) * n..][..n].copy_from_slice(&self.px[from..from + n]);
            }
        }
        Raster {
            w,
            h,
            channels: n,
            px,
        }
    }

    pub fn jpeg(&self, dpi: u16) -> Res<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = Encoder::new(&mut out, QUALITY);
        enc.set_density(PixelDensity {
            density: (dpi, dpi),
            unit: PixelDensityUnit::Inches,
        });
        let color = if self.channels == 1 {
            ColorType::Luma
        } else {
            ColorType::Rgb
        };
        enc.encode(&self.px, self.w.try_into()?, self.h.try_into()?, color)?;
        Ok(out)
    }

    pub fn from_jpeg(data: &[u8]) -> Res<Self> {
        let mut dec = jpeg_decoder::Decoder::new(data);
        let px = dec.decode()?;
        let info = dec.info().ok_or("bad JPEG")?;
        let (w, h) = (usize::from(info.width), usize::from(info.height));
        Ok(Raster {
            w,
            h,
            channels: px.len() / (w * h),
            px,
        })
    }

    /// The pixel as 0xRRGGBB.
    pub fn rgb(&self, x: usize, y: usize) -> u32 {
        let p = &self.px[(y * self.w + x) * self.channels..];
        if self.channels == 1 {
            u32::from(p[0]) * 0x010101
        } else {
            u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2])
        }
    }
}

/// One scanned page. The full picture is kept compressed; turning it is applied on saving.
#[derive(Clone)]
pub struct Page {
    pub jpeg: Vec<u8>,
    pub preview: Raster,
    pub w: usize,
    pub h: usize,
    pub gray: bool,
    pub dpi: u16,
    /// Quarter turns clockwise, 0 to 3.
    pub turns: u8,
}

impl Page {
    pub fn new(raster: &Raster, dpi: u16) -> Res<Self> {
        Ok(Page {
            jpeg: raster.jpeg(dpi)?,
            preview: raster.preview(),
            w: raster.w,
            h: raster.h,
            gray: raster.channels == 1,
            dpi,
            turns: 0,
        })
    }

    pub fn turn(&mut self, clockwise: bool) {
        let n = if clockwise { 1 } else { 3 };
        for _ in 0..n {
            self.preview = self.preview.turned();
        }
        self.turns = (self.turns + n) % 4;
    }

    /// The JPEG of the page as it is shown, and its size.
    pub fn upright(&self) -> Res<(Vec<u8>, usize, usize)> {
        if self.turns == 0 {
            return Ok((self.jpeg.clone(), self.w, self.h));
        }
        let mut r = Raster::from_jpeg(&self.jpeg)?;
        for _ in 0..self.turns {
            r = r.turned();
        }
        Ok((r.jpeg(self.dpi)?, r.w, r.h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_by_one() -> Raster {
        Raster::from_pnm(b"P5\n# made by SANE\n2 1\n255\n\x0a\x1e").unwrap()
    }

    #[test]
    fn reads_pnm_and_turns_it() {
        let r = two_by_one();
        assert_eq!((r.w, r.h, r.channels), (2, 1, 1));
        let t = r.turned();
        assert_eq!((t.w, t.h, t.px.as_slice()), (1, 2, &[10, 30][..]));
        assert_eq!(t.turned().turned().turned(), r);
        assert!(Raster::from_pnm(b"P6 4 4 255 xx").is_err());
    }

    #[test]
    fn a_page_survives_jpeg_and_turning() {
        let big = Raster {
            w: 1300,
            h: 40,
            channels: 3,
            px: vec![200; 1300 * 40 * 3],
        };
        let mut p = Page::new(&big, 200).unwrap();
        assert!(p.preview.w <= PREVIEW);
        p.turn(true);
        let (jpeg, w, h) = p.upright().unwrap();
        assert_eq!((w, h), (40, 1300));
        let back = Raster::from_jpeg(&jpeg).unwrap();
        assert_eq!((back.w, back.h, back.channels), (40, 1300, 3));
    }
}
