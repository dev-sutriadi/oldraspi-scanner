//! Talking to the scanner through SANE's `scanimage`, with our own configuration folder so
//! that no file in /etc has to be edited.

use crate::image::{Raster, Res};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

/// The port of Epson's scan protocol.
pub const PORT: u16 = 1865;

/// The program running now, so it can be stopped.
pub static CHILD: AtomicI32 = AtomicI32::new(0);

pub fn stop() {
    let pid = CHILD.load(Ordering::SeqCst);
    if pid > 0 {
        // SAFETY: only signals our own child, which is cleared once it has been waited for.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

/// Writes the SANE files that point the drivers at the scanner.
pub fn configure(dir: &Path, ip: Option<Ipv4Addr>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("dll.conf"), "epsonds\nairscan\n")?;
    let (eps, air) = match ip {
        Some(ip) => (
            format!("net {ip}\n"),
            // Only used when WSD scanning has been switched on in the printer.
            format!("[devices]\n\"Scanner WSD {ip}\" = http://{ip}/WSD/SCAN, WSD\n[options]\ndiscovery = disable\n"),
        ),
        None => ("usb\nnet autodiscovery\n".to_string(), "[options]\ndiscovery = enable\n".to_string()),
    };
    std::fs::write(dir.join("epsonds.conf"), eps)?;
    std::fs::write(dir.join("airscan.conf"), air)
}

fn scanimage(config: &Path) -> Command {
    let mut c = Command::new("scanimage");
    c.env("SANE_CONFIG_DIR", config)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

/// The first scanner SANE finds, Epson's own driver before the others.
pub fn device(config: &Path) -> Res<String> {
    let out = run(scanimage(config).args(["-f", "%d%n"]), &mut |_| {})?;
    let list = String::from_utf8_lossy(&out);
    let mut names: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
    names.sort_by_key(|n| !n.starts_with("epsonds:"));
    names
        .first()
        .map(|s| s.to_string())
        .ok_or_else(|| "no scanner".into())
}

/// Scans an A4 sheet. `progress` is told the percentage.
pub fn page(
    config: &Path,
    device: &str,
    gray: bool,
    dpi: u16,
    progress: &mut dyn FnMut(u8),
) -> Res<Raster> {
    let mut c = scanimage(config);
    c.args(["-d", device, "--format=pnm", "--progress"])
        .args(["--mode", if gray { "Gray" } else { "Color" }])
        .args(["--resolution", &dpi.to_string()])
        .args(["-x", "210", "-y", "297"]);
    Raster::from_pnm(&run(&mut c, progress)?)
}

/// "Progress: 42.5%" as scanimage prints it.
fn percent(line: &str) -> Option<u8> {
    let n = line
        .trim()
        .strip_prefix("Progress:")?
        .trim()
        .strip_suffix('%')?;
    Some(n.parse::<f32>().ok()?.clamp(0.0, 100.0) as u8)
}

/// Runs a command to the end, returning its standard output or the last line of its errors.
fn run(c: &mut Command, progress: &mut dyn FnMut(u8)) -> Res<Vec<u8>> {
    let mut child = c.spawn().map_err(|e| format!("scanimage: {e}"))?;
    CHILD.store(child.id() as i32, Ordering::SeqCst);
    let mut out = child.stdout.take().ok_or("no output")?;
    let mut err = child.stderr.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        out.read_to_end(&mut data).map(|_| data)
    });
    let (mut line, mut last, mut buf) = (Vec::new(), String::new(), [0; 256]);
    loop {
        let n = err.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            // Progress lines end in a carriage return.
            if b != b'\r' && b != b'\n' {
                line.push(b);
                continue;
            }
            let text = String::from_utf8_lossy(&line).into_owned();
            match percent(&text) {
                Some(p) => progress(p),
                None if !text.trim().is_empty() => last = text,
                None => {}
            }
            line.clear();
        }
    }
    CHILD.store(0, Ordering::SeqCst);
    let status = child.wait()?;
    let data = reader.join().map_err(|_| "reading failed")??;
    if status.success() {
        Ok(data)
    } else {
        Err(if last.is_empty() {
            "scanimage failed".into()
        } else {
            last.into()
        })
    }
}

/// The address of the printer that CUPS was set up with, from `lpstat -v`.
pub fn printer_address() -> Option<Ipv4Addr> {
    let out = Command::new("lpstat")
        .arg("-v")
        .env("LC_ALL", "C")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    address_in(&String::from_utf8_lossy(&out.stdout))
}

fn address_in(text: &str) -> Option<Ipv4Addr> {
    text.split("://")
        .skip(1)
        .find_map(|rest| rest.split(['/', ':', ' ', '\n', '?']).next()?.parse().ok())
}

/// Asks every address of the local network whether it speaks the scan protocol. Broadcasts
/// do not get through on every home network, so each one is tried.
pub fn search(port: u16) -> Vec<Ipv4Addr> {
    let Some(own) = own_address() else {
        return Vec::new();
    };
    let [a, b, c, _] = own.octets();
    let threads: Vec<_> = (0..8u16)
        .map(|k| {
            std::thread::spawn(move || {
                (1..255u16)
                    .filter(|h| h % 8 == k)
                    .map(|h| Ipv4Addr::new(a, b, c, h as u8))
                    .filter(|&ip| {
                        let to = SocketAddr::new(IpAddr::V4(ip), port);
                        TcpStream::connect_timeout(&to, Duration::from_millis(300)).is_ok()
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut found: Vec<_> = threads
        .into_iter()
        .filter_map(|t| t.join().ok())
        .flatten()
        .collect();
    found.sort_unstable();
    found
}

/// The address this computer uses on the network. Nothing is sent.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

/// Where the SANE files are written.
pub fn config_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into());
    PathBuf::from(home).join(".cache/rscan/sane")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_and_addresses() {
        assert_eq!(percent("Progress: 42.5%"), Some(42));
        assert_eq!(percent("scanimage: open failed"), None);
        let lpstat = "device for PDF: cups-pdf:/\ndevice for L3250: socket://192.168.1.23:9100\n";
        assert_eq!(address_in(lpstat), Some(Ipv4Addr::new(192, 168, 1, 23)));
        assert_eq!(
            address_in("device for X: ipp://epson.local/ipp/print"),
            None
        );
    }
}
