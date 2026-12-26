//! What is remembered between runs: `~/.config/rscan/config`, `key=value` lines.

use std::net::Ipv4Addr;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Clone)]
pub struct Config {
    pub ip: Option<Ipv4Addr>,
    pub gray: bool,
    pub dpi: u16,
    /// Tesseract's name of the document's language.
    pub lang: &'static str,
}

pub const DPI: [u16; 3] = [150, 200, 300];
pub const LANGS: [&str; 3] = ["ind", "eng", "ind+eng"];

impl Default for Config {
    fn default() -> Self {
        Config {
            ip: None,
            gray: true,
            dpi: 200,
            lang: "ind",
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Config::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "ip" => c.ip = value.parse().ok(),
                "gray" => c.gray = value != "0",
                "dpi" => {
                    c.dpi = value
                        .parse()
                        .ok()
                        .filter(|d| DPI.contains(d))
                        .unwrap_or(c.dpi)
                }
                "lang" => c.lang = LANGS.into_iter().find(|&l| l == value).unwrap_or(c.lang),
                _ => {}
            }
        }
        c
    }

    pub fn text(&self) -> String {
        let ip = self.ip.map(|i| i.to_string()).unwrap_or_default();
        format!(
            "ip={ip}\ngray={}\ndpi={}\nlang={}\n",
            u8::from(self.gray),
            self.dpi,
            self.lang
        )
    }

    fn path() -> Option<PathBuf> {
        let var = |k| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let dir = var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?;
        Some(dir.join("rscan/config"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map_or_else(Self::default, |t| Self::parse(&t))
    }

    /// A setting that cannot be kept is not worth an error.
    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = p.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(p, self.text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_saving() {
        let c = Config {
            ip: Some(Ipv4Addr::new(10, 0, 0, 9)),
            gray: false,
            dpi: 300,
            lang: "ind+eng",
        };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse("dpi=9999\nlang=xx"), Config::default());
    }
}
