//! Saving the pages: a PDF, a searchable PDF through Tesseract, or the recognised text.

use crate::image::{Page, Res};
use crate::pdf;
use crate::scan::CHILD;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Pdf,
    Searchable,
    Text,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Text => "txt",
            _ => "pdf",
        }
    }
}

/// Removes the working folder however the export ends.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes `pages` to `to`. `lang` is Tesseract's: "ind", "eng" or "ind+eng". The file only
/// takes its name once it is complete.
pub fn save(pages: &[&Page], to: &Path, kind: Kind, lang: &str) -> Res<()> {
    let dir = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Next to the result rather than in /tmp, which may be memory.
    let work = Work(dir.join(format!(".rscan-{}", std::process::id())));
    fs::create_dir_all(&work.0)?;
    let done = work.0.join(format!("out.{}", kind.extension()));
    if kind == Kind::Pdf {
        let mut pictures = Vec::new();
        for p in pages {
            let (jpeg, w, h) = p.upright()?;
            pictures.push(pdf::Picture {
                jpeg,
                w,
                h,
                gray: p.gray,
                dpi: p.dpi,
            });
        }
        pdf::write(BufWriter::new(File::create(&done)?), &pictures)?;
    } else {
        let mut list = String::new();
        for (i, p) in pages.iter().enumerate() {
            let file = work.0.join(format!("{i:03}.jpg"));
            fs::write(&file, p.upright()?.0)?;
            list.push_str(file.to_str().ok_or("unusable folder name")?);
            list.push('\n');
        }
        let input = work.0.join("pages.txt");
        fs::write(&input, list)?;
        let config = if kind == Kind::Text { "txt" } else { "pdf" };
        let child = Command::new("tesseract")
            .arg(&input)
            .arg(work.0.join("out"))
            .args(["-l", lang, config])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("tesseract: {e}"))?;
        CHILD.store(child.id() as i32, Ordering::SeqCst);
        let out = child.wait_with_output();
        CHILD.store(0, Ordering::SeqCst);
        let out = out?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(err
                .lines()
                .rfind(|l| !l.trim().is_empty())
                .unwrap_or("tesseract failed")
                .into());
        }
    }
    fs::rename(&done, to)?;
    Ok(())
}
