//! The window.

use crate::config::{Config, DPI, LANGS};
use crate::export::{self, Kind};
use crate::image::{Page, Raster};
use crate::x::{Res, X};
use crate::{icon, scan};
use ruztpi_dialog::{Answer, FileDialog, MessageBox, Outcome};
use ruztpi_text::{fill, t, Catalog};
use ruztpi_ui::draw::{button, Canvas, Fonts, Rect, DARK, FACE, HILITE, LIGHT, SHADOW};
use ruztpi_ui::{Chrome, Hit, Layout, State};
use std::net::Ipv4Addr;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask, KeyPressEvent, Mapping};
use x11rb::protocol::Event;

static TEXT: Catalog = Catalog::new(&[
    ("id", include_str!("../lang/id.txt")),
    ("en", include_str!("../lang/en.txt")),
]);

const W: i32 = 720;
const H: i32 = 500;
const PREVIEW: Rect = Rect {
    x: 184,
    y: 52,
    w: 424,
    h: 422,
};
const LIST: Rect = Rect {
    x: 616,
    y: 52,
    w: 96,
    h: 422,
};
const THUMB_H: i32 = 104;
const SHOWN: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    Scan,
    Pdf,
    Searchable,
    Text,
    Left,
    Right,
    Up,
    Down,
    Delete,
    Clear,
    Find,
    Address,
    Gray(bool),
    Dpi(usize),
    Lang(usize),
    About,
    Quit,
}

const fn item(
    cmd: Cmd,
    id: &'static str,
    en: &'static str,
    key: &'static str,
) -> ruztpi_ui::Item<Cmd> {
    Some((cmd, id, en, key))
}

static LAYOUT: Layout<Cmd> = Layout {
    menus: &[
        (
            "&Berkas",
            "&File",
            &[
                item(Cmd::Scan, "&Pindai halaman", "&Scan page", "F5"),
                None,
                item(Cmd::Pdf, "&Simpan PDF...", "&Save PDF...", "Ctrl+S"),
                item(
                    Cmd::Searchable,
                    "Simpan PDF + &teks (OCR)...",
                    "Save PDF + &text (OCR)...",
                    "Ctrl+O",
                ),
                item(
                    Cmd::Text,
                    "Simpan te&ks saja (OCR)...",
                    "Save te&xt only (OCR)...",
                    "Ctrl+T",
                ),
                None,
                item(Cmd::Quit, "&Keluar", "&Quit", "Ctrl+Q"),
            ],
        ),
        (
            "&Halaman",
            "&Page",
            &[
                item(Cmd::Left, "Putar ke &kiri", "Rotate &left", "Ctrl+L"),
                item(Cmd::Right, "Putar ke ka&nan", "Rotate &right", "Ctrl+R"),
                None,
                item(Cmd::Up, "&Naikkan", "Move &up", "Ctrl+Up"),
                item(Cmd::Down, "&Turunkan", "Move &down", "Ctrl+Down"),
                None,
                item(Cmd::Delete, "&Hapus halaman", "&Delete page", "Del"),
                item(Cmd::Clear, "Hapus &semua", "Delete &all", ""),
            ],
        ),
        (
            "&Pemindai",
            "&Scanner",
            &[
                item(Cmd::Find, "&Cari pemindai", "&Find scanner", "F3"),
                item(Cmd::Address, "&Alamat...", "&Address...", ""),
            ],
        ),
        (
            "&Bantuan",
            "&Help",
            &[item(Cmd::About, "&Tentang", "&About", "F1")],
        ),
    ],
    tools: &[
        Some(Cmd::Scan),
        Some(Cmd::Pdf),
        Some(Cmd::Searchable),
        None,
        Some(Cmd::Left),
        Some(Cmd::Right),
        Some(Cmd::Delete),
    ],
    icon: |c| match c {
        Cmd::Scan => &icon::SCAN,
        Cmd::Pdf => &icon::SAVE,
        Cmd::Searchable => &icon::OCR,
        Cmd::Left => &ruztpi_icons::ROTATE_LEFT,
        Cmd::Right => &ruztpi_icons::ROTATE_RIGHT,
        _ => &icon::DELETE,
    },
    color: ruztpi_icons::color,
    hint: |c| {
        TEXT.t(match c {
            Cmd::Scan => "cmd.scan",
            Cmd::Pdf => "cmd.pdf",
            Cmd::Searchable => "cmd.searchable",
            Cmd::Text => "cmd.text",
            Cmd::Left => "cmd.left",
            Cmd::Right => "cmd.right",
            Cmd::Up => "cmd.up",
            Cmd::Down => "cmd.down",
            Cmd::Delete => "cmd.delete",
            Cmd::Clear => "cmd.clear",
            Cmd::Find => "cmd.find",
            Cmd::Address => "cmd.address",
            _ => "status.ready",
        })
    },
    fields: &[100],
};

/// What a working thread reports back.
enum Msg {
    Progress(u8),
    Scanned(Result<Box<Page>, String>),
    Found(Vec<Ipv4Addr>),
    Saved(Result<PathBuf, String>),
}

#[derive(PartialEq)]
enum Busy {
    No,
    Scanning(u8),
    Finding,
    Saving(Kind),
}

/// The box over the window.
enum Over {
    None,
    Save(Box<FileDialog>, Kind),
    Message(Box<MessageBox>, Ask),
    Address(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Nothing,
    Quit,
    Clear,
}

struct App {
    config: Config,
    pages: Vec<Arc<Page>>,
    current: usize,
    top: usize,
    unsaved: bool,
    busy: Busy,
    cancelled: bool,
    note: String,
    over: Over,
    chrome: Chrome<Cmd>,
    fonts: Fonts,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    quit: bool,
}

struct Flags {
    idle: bool,
    pages: usize,
    current: usize,
}

impl State<Cmd> for Flags {
    fn enabled(&self, c: Cmd) -> bool {
        match c {
            Cmd::About | Cmd::Quit => true,
            Cmd::Scan | Cmd::Find | Cmd::Address | Cmd::Gray(_) | Cmd::Dpi(_) | Cmd::Lang(_) => {
                self.idle
            }
            Cmd::Up => self.idle && self.current > 0,
            Cmd::Down => self.idle && self.current + 1 < self.pages,
            _ => self.idle && self.pages > 0,
        }
    }
    fn checked(&self, _: Cmd) -> bool {
        false
    }
    fn toolbar(&self) -> bool {
        true
    }
    fn status_bar(&self) -> bool {
        true
    }
}

/// The buttons of the left column.
fn side() -> [(Cmd, Rect); 13] {
    let b = |x, y, w| Rect::new(x, y, w, 24);
    [
        (Cmd::Address, b(8, 70, 114)),
        (Cmd::Find, b(124, 70, 52)),
        (Cmd::Gray(true), b(8, 118, 84)),
        (Cmd::Gray(false), b(92, 118, 84)),
        (Cmd::Dpi(0), b(8, 166, 56)),
        (Cmd::Dpi(1), b(64, 166, 56)),
        (Cmd::Dpi(2), b(120, 166, 56)),
        (Cmd::Lang(0), b(8, 214, 168)),
        (Cmd::Lang(1), b(8, 238, 168)),
        (Cmd::Lang(2), b(8, 262, 168)),
        (Cmd::Scan, Rect::new(8, 312, 168, 40)),
        (Cmd::Pdf, b(8, 364, 168)),
        (Cmd::Searchable, b(8, 392, 168)),
    ]
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

fn documents() -> PathBuf {
    let dir = home().join("Documents");
    if dir.is_dir() {
        dir
    } else {
        home()
    }
}

/// "pindaian.pdf", or "pindaian-2.pdf" and so on while the name is taken.
fn free_name(dir: &std::path::Path, extension: &str) -> String {
    let stem = if ruztpi_text::lang() == "en" {
        "scan"
    } else {
        "pindaian"
    };
    let name = |n: u32| {
        if n == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}-{n}.{extension}")
        }
    };
    (1..)
        .map(name)
        .find(|n| !dir.join(n).exists())
        .unwrap_or_else(|| name(1))
}

impl App {
    fn new(mut fonts: Fonts) -> Self {
        let mut config = Config::load();
        // The printer that was set up for printing is very likely the scanner too.
        if config.ip.is_none() {
            config.ip = scan::printer_address();
        }
        let (tx, rx) = channel();
        App {
            chrome: Chrome::new(&LAYOUT, &mut fonts),
            config,
            pages: Vec::new(),
            current: 0,
            top: 0,
            unsaved: false,
            busy: Busy::No,
            cancelled: false,
            note: String::new(),
            over: Over::None,
            fonts,
            tx,
            rx,
            quit: false,
        }
    }

    fn flags(&self) -> Flags {
        Flags {
            idle: self.busy == Busy::No,
            pages: self.pages.len(),
            current: self.current,
        }
    }

    fn tell(&mut self, text: &str) {
        self.over = Over::Message(
            Box::new(MessageBox::message(TEXT.t("error.title"), text)),
            Ask::Nothing,
        );
    }

    fn run(&mut self, cmd: Cmd) {
        if !self.flags().enabled(cmd) {
            return;
        }
        match cmd {
            Cmd::Scan => self.scan(),
            Cmd::Pdf => self.save_as(Kind::Pdf),
            Cmd::Searchable => self.save_as(Kind::Searchable),
            Cmd::Text => self.save_as(Kind::Text),
            Cmd::Left => self.turn(false),
            Cmd::Right => self.turn(true),
            Cmd::Up => {
                self.pages.swap(self.current, self.current - 1);
                self.unsaved = true;
                self.select(self.current - 1);
            }
            Cmd::Down => {
                self.pages.swap(self.current, self.current + 1);
                self.unsaved = true;
                self.select(self.current + 1);
            }
            Cmd::Delete => {
                self.pages.remove(self.current);
                self.unsaved = !self.pages.is_empty();
                self.select(self.current);
            }
            Cmd::Clear if self.unsaved => self.confirm(Ask::Clear),
            Cmd::Clear => self.clear(),
            Cmd::Find => self.find(),
            Cmd::Address => {
                self.over = Over::Address(self.config.ip.map(|i| i.to_string()).unwrap_or_default())
            }
            Cmd::Gray(g) => self.set(|c| c.gray = g),
            Cmd::Dpi(i) => self.set(|c| c.dpi = DPI[i]),
            Cmd::Lang(i) => self.set(|c| c.lang = LANGS[i]),
            Cmd::About => {
                let title = fill(t("help.about"), &["Ruztpi Scanner"]);
                let version = format!("Ruztpi Scanner {}", env!("CARGO_PKG_VERSION"));
                let lines = [version.as_str(), TEXT.t("about.text")];
                let about = MessageBox::about(&title, &lines, &icon::net_wm_icon());
                self.over = Over::Message(Box::new(about), Ask::Nothing);
            }
            Cmd::Quit if self.unsaved => self.confirm(Ask::Quit),
            Cmd::Quit => self.quit = true,
        }
    }

    fn confirm(&mut self, ask: Ask) {
        let question = MessageBox::confirm(TEXT.t("quit.title"), TEXT.t("quit.text"));
        self.over = Over::Message(Box::new(question), ask);
    }

    fn clear(&mut self) {
        self.pages.clear();
        self.unsaved = false;
        self.select(0);
    }

    fn set(&mut self, change: impl FnOnce(&mut Config)) {
        change(&mut self.config);
        self.config.save();
    }

    fn select(&mut self, i: usize) {
        self.current = i.min(self.pages.len().saturating_sub(1));
        self.top = self
            .top
            .min(self.current)
            .max((self.current + 1).saturating_sub(SHOWN));
    }

    fn turn(&mut self, clockwise: bool) {
        // No thread holds the pages while the commands are enabled.
        if let Some(page) = self.pages.get_mut(self.current).and_then(Arc::get_mut) {
            page.turn(clockwise);
            self.unsaved = true;
        }
    }

    fn scan(&mut self) {
        self.busy = Busy::Scanning(0);
        self.cancelled = false;
        self.note.clear();
        let (tx, c) = (self.tx.clone(), self.config.clone());
        std::thread::spawn(move || {
            let result = (|| {
                let dir = scan::config_dir();
                scan::configure(&dir, c.ip)?;
                let device = scan::device(&dir).map_err(|e| {
                    if e.to_string() == "no scanner" {
                        TEXT.t("error.noscanner").into()
                    } else {
                        e
                    }
                })?;
                let progress = tx.clone();
                let raster: Raster = scan::page(&dir, &device, c.gray, c.dpi, &mut |p| {
                    let _ = progress.send(Msg::Progress(p));
                })?;
                Page::new(&raster, c.dpi)
            })();
            let _ = tx.send(Msg::Scanned(
                result.map(Box::new).map_err(|e| e.to_string()),
            ));
        });
    }

    fn find(&mut self) {
        self.busy = Busy::Finding;
        self.cancelled = false;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Found(scan::search(scan::PORT)));
        });
    }

    fn save_as(&mut self, kind: Kind) {
        let dir = documents();
        let name = free_name(&dir, kind.extension());
        let dialog = FileDialog::save(&dir, &name).extensions(&[kind.extension()]);
        self.over = Over::Save(Box::new(dialog), kind);
    }

    fn save(&mut self, to: PathBuf, kind: Kind) {
        self.busy = Busy::Saving(kind);
        self.cancelled = false;
        let (tx, pages, lang) = (self.tx.clone(), self.pages.clone(), self.config.lang);
        std::thread::spawn(move || {
            let refs: Vec<&Page> = pages.iter().map(Arc::as_ref).collect();
            let result = export::save(&refs, &to, kind, lang);
            drop(refs);
            // Give the pages back before saying so, or they could not be turned.
            drop(pages);
            let _ = tx.send(Msg::Saved(result.map(|()| to).map_err(|e| e.to_string())));
        });
    }

    fn cancel(&mut self) {
        if matches!(self.busy, Busy::Scanning(_) | Busy::Saving(_)) {
            self.cancelled = true;
            scan::stop();
        }
    }

    fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Progress(p) => {
                    if matches!(self.busy, Busy::Scanning(_)) {
                        self.busy = Busy::Scanning(p);
                    }
                    continue;
                }
                Msg::Scanned(Ok(page)) if !self.cancelled => {
                    self.pages.push(Arc::new(*page));
                    self.unsaved = true;
                    self.select(self.pages.len() - 1);
                }
                Msg::Saved(Ok(path)) => {
                    self.unsaved = false;
                    let shown = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.note = fill(TEXT.t("status.saved"), &[&shown]);
                }
                Msg::Scanned(Err(e)) | Msg::Saved(Err(e)) if !self.cancelled => self.tell(&e),
                Msg::Found(found) => match found.first() {
                    Some(&ip) => {
                        self.set(|c| c.ip = Some(ip));
                        self.note = ip.to_string();
                    }
                    None => self.tell(TEXT.t("found.none")),
                },
                _ => {}
            }
            if std::mem::take(&mut self.cancelled) {
                self.note = TEXT.t("status.cancelled").to_string();
            }
            self.busy = Busy::No;
        }
    }

    fn address_entered(&mut self, text: &str) {
        match text.trim() {
            "" => self.set(|c| c.ip = None),
            other => match other.parse() {
                Ok(ip) => self.set(|c| c.ip = Some(ip)),
                Err(_) => self.tell(TEXT.t("error.address")),
            },
        }
    }

    /// Where the box over the window is.
    fn over_rect(&mut self) -> Rect {
        let (w, h) = match &mut self.over {
            Over::None => (0, 0),
            Over::Save(..) => (ruztpi_dialog::WIDTH, ruztpi_dialog::HEIGHT),
            Over::Message(m, _) => m.size(),
            Over::Address(_) => (340, 90),
        };
        Rect::new((W - w) / 2, (H - h) / 2, w, h)
    }

    fn saved(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Cancel => self.over = Over::None,
            Outcome::Accept(path) => {
                if let Over::Save(_, kind) = std::mem::replace(&mut self.over, Over::None) {
                    self.save(path, kind);
                }
            }
        }
    }

    fn answered(&mut self, answer: Option<Answer>) {
        let Some(answer) = answer else { return };
        let Over::Message(_, ask) = std::mem::replace(&mut self.over, Over::None) else {
            return;
        };
        if answer == Answer::Yes {
            match ask {
                Ask::Quit => self.quit = true,
                Ask::Clear => self.clear(),
                Ask::Nothing => {}
            }
        }
    }

    fn key(&mut self, sym: u32, ctrl: bool, shift: bool, alt: bool) {
        match &mut self.over {
            Over::Save(d, _) => {
                let outcome = d.key_with(sym, ctrl || alt, shift);
                return self.saved(outcome);
            }
            Over::Message(m, _) => {
                let answer = m.key(sym);
                return self.answered(answer);
            }
            Over::Address(text) => {
                match sym {
                    0xff1b => self.over = Over::None,
                    0xff08 => {
                        text.pop();
                    }
                    0xff0d => {
                        let text = std::mem::take(text);
                        self.over = Over::None;
                        self.address_entered(&text);
                    }
                    0x2e | 0x30..=0x39 if text.len() < 15 => text.push(sym as u8 as char),
                    _ => {}
                }
                return;
            }
            Over::None => {}
        }
        let flags = self.flags();
        match self.chrome.key(&flags, sym, alt) {
            Hit::Run(cmd) => return self.run(cmd),
            Hit::Used => return,
            Hit::Outside => {}
        }
        match (sym, ctrl) {
            (0xff1b, _) => self.cancel(),
            (0xffbe, _) => self.run(Cmd::About),
            (0xffc0, _) => self.run(Cmd::Find),
            (0xffc2, _) => self.run(Cmd::Scan),
            (0x73, true) => self.run(Cmd::Pdf),
            (0x6f, true) => self.run(Cmd::Searchable),
            (0x74, true) => self.run(Cmd::Text),
            (0x6c, true) => self.run(Cmd::Left),
            (0x72, true) => self.run(Cmd::Right),
            (0x71, true) => self.run(Cmd::Quit),
            (0xff52, true) => self.run(Cmd::Up),
            (0xff54, true) => self.run(Cmd::Down),
            (0xff52 | 0xff51, false) => self.select(self.current.saturating_sub(1)),
            (0xff54 | 0xff53, false) => self.select(self.current + 1),
            (0xffff, _) => self.run(Cmd::Delete),
            _ => {}
        }
    }

    fn press(&mut self, x: i32, y: i32, double: bool, ctrl: bool, shift: bool) {
        let r = self.over_rect();
        match &mut self.over {
            Over::Save(d, _) => {
                let outcome = d.press_with(x - r.x, y - r.y, double, ctrl, shift);
                return self.saved(outcome);
            }
            Over::Message(m, _) => return m.press(x - r.x, y - r.y),
            Over::Address(_) => return,
            Over::None => {}
        }
        let flags = self.flags();
        if self.chrome.press(&mut self.fonts, &flags, W, x, y) != Hit::Outside {
            return;
        }
        if let Some(&(cmd, _)) = side().iter().find(|b| b.1.contains(x, y)) {
            self.run(cmd);
        } else if LIST.contains(x, y) {
            let i = self.top + ((y - LIST.y - 2) / THUMB_H).max(0) as usize;
            if i < self.pages.len() {
                self.select(i);
            }
        }
    }

    fn release(&mut self, x: i32, y: i32) {
        let r = self.over_rect();
        match &mut self.over {
            Over::Save(d, _) => {
                let outcome = d.release(x - r.x, y - r.y);
                return self.saved(outcome);
            }
            Over::Message(m, _) => {
                let answer = m.release(x - r.x, y - r.y);
                return self.answered(answer);
            }
            Over::Address(_) => return,
            Over::None => {}
        }
        let flags = self.flags();
        if let Hit::Run(cmd) = self.chrome.release(&mut self.fonts, &flags, W, x, y) {
            self.run(cmd);
        }
    }

    fn motion(&mut self, x: i32, y: i32) {
        let r = self.over_rect();
        match &mut self.over {
            Over::Save(d, _) => d.motion(x - r.x, y - r.y),
            Over::None => {
                let flags = self.flags();
                self.chrome.motion(&mut self.fonts, &flags, W, x, y);
            }
            _ => {}
        }
    }

    fn wheel(&mut self, down: bool) {
        match &mut self.over {
            Over::Save(d, _) => d.wheel(down),
            Over::None => {
                let to = if down {
                    self.current + 1
                } else {
                    self.current.saturating_sub(1)
                };
                self.select(to);
            }
            _ => {}
        }
    }

    fn status(&self) -> String {
        match self.busy {
            Busy::Scanning(p) => fill(TEXT.t("status.scanning"), &[&p.to_string()]),
            Busy::Finding => TEXT.t("status.finding").to_string(),
            Busy::Saving(Kind::Pdf) => TEXT.t("status.saving").to_string(),
            Busy::Saving(_) => fill(TEXT.t("status.ocr"), &[&self.pages.len().to_string()]),
            Busy::No if !self.note.is_empty() => self.note.clone(),
            Busy::No => TEXT.t("status.ready").to_string(),
        }
    }

    fn draw(&mut self, c: &mut Canvas) {
        c.fill(Rect::new(0, 0, W, H), FACE);
        let flags = self.flags();
        let f = &mut self.fonts;
        for (label, y) in [
            ("side.scanner", 53),
            ("side.mode", 101),
            ("side.dpi", 149),
            ("side.ocr", 197),
        ] {
            f.text(c, 8, y, TEXT.t(label), DARK);
        }
        for (cmd, r) in side() {
            let ip = self
                .config
                .ip
                .map_or_else(|| TEXT.t("side.auto").to_string(), |i| i.to_string());
            let (text, down) = match cmd {
                Cmd::Address => (ip, false),
                Cmd::Find => (TEXT.t("side.find").to_string(), false),
                Cmd::Gray(g) => (
                    TEXT.t(if g { "side.gray" } else { "side.color" })
                        .to_string(),
                    self.config.gray == g,
                ),
                Cmd::Dpi(i) => (DPI[i].to_string(), self.config.dpi == DPI[i]),
                Cmd::Lang(i) => {
                    let name = TEXT.t(["side.ind", "side.eng", "side.both"][i]);
                    (name.to_string(), self.config.lang == LANGS[i])
                }
                Cmd::Scan => (TEXT.t("cmd.scan").to_string(), false),
                Cmd::Pdf => (TEXT.t("cmd.pdf").to_string(), false),
                _ => (TEXT.t("cmd.searchable").to_string(), false),
            };
            button(c, f, r, &text, down);
            if !flags.enabled(cmd) {
                // Greyed: the caption again in the shadow colour.
                let x = r.x + (r.w - f.width(&text)) / 2;
                f.text(c, x, r.y + (r.h - 14) / 2, &text, SHADOW);
            }
        }

        c.field(PREVIEW, SHADOW);
        match self.pages.get(self.current) {
            Some(p) => picture(
                c,
                &p.preview,
                Rect::new(PREVIEW.x + 6, PREVIEW.y + 6, PREVIEW.w - 12, PREVIEW.h - 12),
            ),
            None => {
                for (i, line) in f.wrap(TEXT.t("empty"), PREVIEW.w - 40).iter().enumerate() {
                    let x = PREVIEW.x + (PREVIEW.w - f.width(line)) / 2;
                    f.text(c, x, PREVIEW.y + 180 + i as i32 * 18, line, LIGHT);
                }
            }
        }

        c.field(LIST, LIGHT);
        for (row, (i, p)) in self
            .pages
            .iter()
            .enumerate()
            .skip(self.top)
            .take(SHOWN)
            .enumerate()
        {
            let r = Rect::new(
                LIST.x + 3,
                LIST.y + 3 + row as i32 * THUMB_H,
                LIST.w - 6,
                THUMB_H - 2,
            );
            let on = i == self.current;
            if on {
                c.fill(r, HILITE);
            }
            picture(
                c,
                &p.preview,
                Rect::new(r.x + 4, r.y + 3, r.w - 8, r.h - 20),
            );
            let n = (i + 1).to_string();
            let width = f.width(&n);
            f.text(
                c,
                r.x + (r.w - width) / 2,
                r.y + r.h - 16,
                &n,
                if on { LIGHT } else { DARK },
            );
        }

        let count = fill(TEXT.t("status.pages"), &[&self.pages.len().to_string()]);
        let status = self.status();
        self.chrome
            .draw(c, &mut self.fonts, &flags, &[&status, &count]);
        self.draw_over(c);
    }

    fn draw_over(&mut self, c: &mut Canvas) {
        let r = self.over_rect();
        match &mut self.over {
            Over::None => return,
            Over::Save(d, _) => c.blit(r, d.render()),
            Over::Message(m, _) => c.blit(r, m.render()),
            Over::Address(text) => {
                c.fill(r, FACE);
                self.fonts
                    .text(c, r.x + 12, r.y + 14, TEXT.t("address.title"), DARK);
                let field = Rect::new(r.x + 12, r.y + 42, r.w - 24, 24);
                c.field(field, LIGHT);
                self.fonts
                    .text(c, field.x + 6, field.y + 5, &format!("{text}|"), DARK);
            }
        }
        // A frame, so the box stands out from what is behind it.
        c.raised(Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4));
    }
}

/// Draws `picture` as large as fits in `area`, in the middle of it.
fn picture(c: &mut Canvas, picture: &Raster, area: Rect) {
    if area.w <= 0 || area.h <= 0 || picture.w == 0 || picture.h == 0 {
        return;
    }
    let (pw, ph) = (picture.w as i32, picture.h as i32);
    let (w, h) = if area.w * ph <= area.h * pw {
        (area.w, (area.w * ph / pw).max(1))
    } else {
        ((area.h * pw / ph).max(1), area.h)
    };
    let (x0, y0) = (area.x + (area.w - w) / 2, area.y + (area.h - h) / 2);
    for y in 0..h {
        let sy = (y * ph / h) as usize;
        for x in 0..w {
            c.set(x0 + x, y0 + y, picture.rgb((x * pw / w) as usize, sy));
        }
    }
}

/// The plain and shifted symbols of the keys.
struct Keys {
    first: u8,
    symbols: Vec<[u32; 2]>,
}

impl Keys {
    fn load(x: &X) -> Res<Self> {
        let setup = x.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let map = x.conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let symbols = map
            .keysyms
            .chunks(usize::from(map.keysyms_per_keycode).max(1))
            .map(|c| [c[0], c.get(1).copied().filter(|&s| s != 0).unwrap_or(c[0])])
            .collect();
        Ok(Keys {
            first: min,
            symbols,
        })
    }

    fn symbol(&self, e: &KeyPressEvent) -> u32 {
        let has = |m: KeyButMask| u16::from(e.state) & u16::from(m) != 0;
        let index = usize::from(e.detail.saturating_sub(self.first));
        let [plain, shifted] = self.symbols.get(index).copied().unwrap_or([0, 0]);
        let keypad = (0xff80..=0xffbd).contains(&plain);
        let shift = has(KeyButMask::SHIFT) != (keypad && has(KeyButMask::MOD2));
        match if shift { shifted } else { plain } {
            0xff8d => 0xff0d,
            s @ 0xff96..=0xff99 => s - 0xff96 + 0xff51,
            s @ 0xffaa..=0xffb9 => s - 0xff80,
            s => s,
        }
    }
}

/// Sleeps until the server has something to say, or for `ms` milliseconds.
fn wait(x: &X, ms: i32) {
    let mut fd = libc::pollfd {
        fd: x.conn.stream().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one valid pollfd; an interrupted call only means another turn of the loop.
    unsafe { libc::poll(&mut fd, 1, ms) };
}

pub fn run() -> Res<()> {
    let x = X::open()?;
    let mut app = App::new(Fonts::load());
    let win = x.window((W, H), "Ruztpi Scanner", &icon::net_wm_icon())?;
    let mut keys = Keys::load(&x)?;
    let mut canvas = Canvas::new(W, H);
    let mut shown: Option<Canvas> = None;
    let whole = Rect::new(0, 0, W, H);
    let mut clicked = 0;
    while !app.quit {
        app.draw(&mut canvas);
        let changed = shown
            .as_ref()
            .map_or(Some(whole), |old| canvas.changed(old));
        if let Some(r) = changed {
            x.put(win, &canvas, r)?;
            shown = Some(canvas.clone());
        }
        x.conn.flush()?;
        let mut event = x.conn.poll_for_event()?;
        if event.is_none() {
            let repeating = match &mut app.over {
                Over::Save(d, _) => d.repeat(),
                _ => false,
            };
            let pause = if repeating {
                60
            } else if app.busy == Busy::No {
                -1
            } else {
                100
            };
            wait(&x, pause);
            event = x.conn.poll_for_event()?;
        }
        while let Some(ev) = event {
            match ev {
                Event::Expose(e) if e.count == 0 => shown = None,
                Event::MappingNotify(e) if e.request != Mapping::POINTER => keys = Keys::load(&x)?,
                Event::ClientMessage(e) if e.data.as_data32()[0] == x.a.WM_DELETE_WINDOW => {
                    app.over = Over::None;
                    if app.unsaved {
                        app.confirm(Ask::Quit);
                    } else {
                        app.quit = true;
                    }
                }
                Event::KeyPress(e) => {
                    let has = |m: KeyButMask| u16::from(e.state) & u16::from(m) != 0;
                    let (ctrl, shift) = (has(KeyButMask::CONTROL), has(KeyButMask::SHIFT));
                    app.key(keys.symbol(&e), ctrl, shift, has(KeyButMask::MOD1));
                }
                Event::ButtonPress(e) => {
                    let has = |m: KeyButMask| u16::from(e.state) & u16::from(m) != 0;
                    match e.detail {
                        1 => {
                            let double = e.time.wrapping_sub(clicked) < 400;
                            clicked = e.time;
                            let (px, py) = (i32::from(e.event_x), i32::from(e.event_y));
                            app.press(
                                px,
                                py,
                                double,
                                has(KeyButMask::CONTROL),
                                has(KeyButMask::SHIFT),
                            );
                        }
                        4 | 5 => app.wheel(e.detail == 5),
                        _ => {}
                    }
                }
                Event::ButtonRelease(e) if e.detail == 1 => {
                    app.release(i32::from(e.event_x), i32::from(e.event_y));
                }
                Event::MotionNotify(e) => app.motion(i32::from(e.event_x), i32::from(e.event_y)),
                _ => {}
            }
            event = x.conn.poll_for_event()?;
        }
        app.receive();
    }
    scan::stop();
    Ok(())
}
