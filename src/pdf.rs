//! A PDF with one JPEG picture per page. Searchable PDFs are written by Tesseract instead.

use std::io::{self, Write};

pub struct Picture {
    pub jpeg: Vec<u8>,
    pub w: usize,
    pub h: usize,
    pub gray: bool,
    pub dpi: u16,
}

struct Counter<W>(W, usize);

impl<W: Write> Write for Counter<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.0.write(b)?;
        self.1 += n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Objects: 1 catalog, 2 page tree, then page, content and picture for every page.
pub fn write(out: impl Write, pages: &[Picture]) -> io::Result<()> {
    let mut f = Counter(out, 0);
    let mut at = Vec::new();
    f.write_all(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")?;
    at.push(f.1);
    f.write_all(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;
    at.push(f.1);
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    write!(
        f,
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids.join(" "),
        pages.len()
    )?;
    for (i, p) in pages.iter().enumerate() {
        let id = 3 + i * 3;
        let pt = |px: usize| px as f64 * 72.0 / f64::from(p.dpi);
        let (w, h) = (pt(p.w), pt(p.h));
        at.push(f.1);
        write!(
            f,
            "{id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Contents {} 0 R \
             /Resources << /XObject << /P {} 0 R >> >> >>\nendobj\n",
            id + 1,
            id + 2
        )?;
        let draw = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /P Do Q\n");
        at.push(f.1);
        write!(
            f,
            "{} 0 obj\n<< /Length {} >>\nstream\n{draw}endstream\nendobj\n",
            id + 1,
            draw.len()
        )?;
        at.push(f.1);
        let space = if p.gray { "DeviceGray" } else { "DeviceRGB" };
        write!(
            f,
            "{} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{space} \
             /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            id + 2,
            p.w,
            p.h,
            p.jpeg.len()
        )?;
        f.write_all(&p.jpeg)?;
        f.write_all(b"\nendstream\nendobj\n")?;
    }
    let xref = f.1;
    write!(f, "xref\n0 {}\n0000000000 65535 f \n", at.len() + 1)?;
    for o in &at {
        writeln!(f, "{o:010} 00000 n ")?;
    }
    write!(
        f,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        at.len() + 1
    )?;
    f.flush()
}

#[cfg(test)]
mod tests {
    #[test]
    fn offsets_point_at_objects() {
        let p = || super::Picture {
            jpeg: vec![0xff, 0xd8, 0xff, 0xd9],
            w: 1654,
            h: 2339,
            gray: true,
            dpi: 200,
        };
        let mut out = Vec::new();
        super::write(&mut out, &[p(), p()]).unwrap();
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("/Count 2") && text.contains("/MediaBox [0 0 595.44 842.04]"));
        let table = &out[out.windows(5).position(|w| w == b"xref\n").unwrap()..];
        let lines = String::from_utf8_lossy(table).into_owned();
        for (i, line) in lines.lines().skip(3).take(8).enumerate() {
            let o: usize = line[..10].parse().unwrap();
            assert!(
                out[o..].starts_with(format!("{} 0 obj", i + 1).as_bytes()),
                "object {}",
                i + 1
            );
        }
    }
}
