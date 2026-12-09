//! Network throttling: slow every app's connection down to a worse network.
//!
//! The shaping itself is dummynet, the kernel traffic shaper behind Apple's
//! Network Link Conditioner, driven by a root-owned helper script that
//! `install.sh` allows password-free through a sudoers rule. The binary can't
//! be that helper: it lives in `~/.local/bin`, which the user can write to, so
//! letting sudo run it would hand root to anything that can replace it.
//!
//! The helper writes the active settings to a state file in `/var/run`, which
//! is world-readable and cleared on boot, so reading the state needs no
//! privileges and costs one small file read per refresh.

use std::fmt::Write as _;
use std::io::IsTerminal;
use std::process::Command;

pub const HELPER: &str = "/usr/local/libexec/data-usage-throttle";
const STATE: &str = "/var/run/data-usage-throttle.state";

/// Bandwidth in Kbit/s (0 = unlimited), added round-trip latency in ms, and
/// packet loss in percent, applied in each direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub down: u32,
    pub up: u32,
    pub latency: u32,
    pub loss: f64,
}

impl Shape {
    const NONE: Shape = Shape {
        down: 0,
        up: 0,
        latency: 0,
        loss: 0.0,
    };

    /// `↓780K ↑330K +200ms`, plus the loss when there is any.
    pub fn summary(&self) -> String {
        let mut s = format!(
            "↓{} ↑{} +{}ms",
            short_rate(self.down),
            short_rate(self.up),
            self.latency
        );
        if self.loss > 0.0 {
            let _ = write!(s, " {}% loss", pct(self.loss));
        }
        s
    }
}

pub struct Preset {
    pub key: &'static str,
    pub title: &'static str,
    pub shape: Shape,
}

const fn preset(
    key: &'static str,
    title: &'static str,
    down: u32,
    up: u32,
    latency: u32,
    loss: f64,
) -> Preset {
    Preset {
        key,
        title,
        shape: Shape {
            down,
            up,
            latency,
            loss,
        },
    }
}

/// Modelled on Network Link Conditioner's built-in profiles.
pub const PRESETS: [Preset; 7] = [
    preset("edge", "Edge", 240, 200, 840, 0.0),
    preset("3g", "3G", 780, 330, 200, 0.0),
    preset("lte", "LTE", 50_000, 10_000, 100, 0.0),
    preset("dsl", "DSL", 2_000, 256, 10, 0.0),
    preset("wifi", "Wi-Fi", 40_000, 33_000, 2, 0.0),
    preset("bad", "Very bad network", 1_000, 1_000, 1_000, 10.0),
    preset("offline", "Offline", 0, 0, 0, 100.0),
];

fn find_preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// Throttling as it is right now.
pub struct Active {
    /// A preset key, or `custom`.
    pub label: String,
    pub shape: Shape,
    /// Unix time it was turned on.
    pub since: i64,
}

impl Active {
    pub fn title(&self) -> &str {
        find_preset(&self.label).map_or("Custom", |p| p.title)
    }
}

/// Whether the privileged helper is installed. Without it nothing can be
/// throttled, and the menu says how to fix that instead of offering presets.
pub fn available() -> bool {
    std::path::Path::new(HELPER).exists()
}

/// The active throttle, if any.
pub fn current() -> Option<Active> {
    let text = std::fs::read_to_string(STATE).ok()?;
    let active = parse_state(&text)?;
    // dummynet doesn't survive a reboot; a state file older than the boot is
    // stale. /var/run is normally cleared on boot anyway.
    match boot_time() {
        Some(boot) if active.since < boot => None,
        _ => Some(active),
    }
}

fn parse_state(text: &str) -> Option<Active> {
    let (mut label, mut shape, mut since) = (None, Shape::NONE, 0);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "label" => label = Some(v.to_string()),
            "down" => shape.down = v.parse().ok()?,
            "up" => shape.up = v.parse().ok()?,
            "latency" => shape.latency = v.parse().ok()?,
            "loss" => shape.loss = v.parse().ok()?,
            "since" => since = v.parse().ok()?,
            _ => {}
        }
    }
    Some(Active {
        label: label.filter(|l| !l.is_empty())?,
        shape,
        since,
    })
}

fn boot_time() -> Option<i64> {
    let mut tv = libc::timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut len = std::mem::size_of::<libc::timeval>();
    // SAFETY: `tv` and `len` describe a buffer of exactly the size sysctl
    // writes for kern.boottime.
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.boottime".as_ptr(),
            (&raw mut tv).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0).then_some(tv.tv_sec)
}

// --- parsing -----------------------------------------------------------------

/// `2M`, `512K`, `1.5M`, `100kbit`, `10Mbps` → Kbit/s. A bare number is Mbit/s.
/// `0`, `none` and `unlimited` are 0, which dummynet reads as unlimited.
fn parse_rate(s: &str) -> Option<u32> {
    let v = s.to_ascii_lowercase();
    if matches!(v.as_str(), "0" | "none" | "unlimited") {
        return Some(0);
    }
    let v = v.trim_end_matches("/s").trim_end_matches("ps");
    let v = v.trim_end_matches("bit").trim_end_matches('b');
    let (num, mult) = match v.chars().last()? {
        'k' => (&v[..v.len() - 1], 1.0),
        'm' => (&v[..v.len() - 1], 1e3),
        'g' => (&v[..v.len() - 1], 1e6),
        _ => (v, 1e3),
    };
    let n: f64 = num
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n > 0.0)?;
    let k = (n * mult).round().max(1.0);
    (k <= 100_000_000.0).then_some(k as u32)
}

/// `200`, `200ms`, `1.5s` → ms.
fn parse_ms(s: &str) -> Option<u32> {
    let v = s.to_ascii_lowercase();
    let ms = if let Some(n) = v.strip_suffix("ms") {
        n.parse::<f64>().ok()?
    } else if let Some(n) = v.strip_suffix('s') {
        n.parse::<f64>().ok()? * 1000.0
    } else {
        v.parse::<f64>().ok()?
    };
    (ms.is_finite() && (0.0..=60_000.0).contains(&ms)).then_some(ms.round() as u32)
}

/// `5`, `5%`, `0.5` → percent, rounded to two decimals as the helper expects.
fn parse_pct(s: &str) -> Option<f64> {
    let p: f64 = s.trim_end_matches('%').parse().ok()?;
    (p.is_finite() && (0.0..=100.0).contains(&p)).then_some((p * 100.0).round() / 100.0)
}

// --- formatting --------------------------------------------------------------

/// `780K`, `1.5M`, `∞`.
fn short_rate(kbit: u32) -> String {
    match kbit {
        0 => "∞".into(),
        k if k >= 1000 => format!("{}M", trim(k as f64 / 1000.0)),
        k => format!("{k}K"),
    }
}

/// `780 Kbit/s`, `1.5 Mbit/s`, `unlimited`.
fn long_rate(kbit: u32) -> String {
    match kbit {
        0 => "unlimited".into(),
        k if k >= 1000 => format!("{} Mbit/s", trim(k as f64 / 1000.0)),
        k => format!("{k} Kbit/s"),
    }
}

fn pct(p: f64) -> String {
    let s = format!("{p:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn trim(x: f64) -> String {
    let s = format!("{x:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

// --- actions -----------------------------------------------------------------

fn run_helper(args: &[&str]) -> Result<(), String> {
    if !available() {
        return Err(format!(
            "the throttle helper isn't installed at {HELPER}; run install.sh"
        ));
    }
    let mut cmd = Command::new("/usr/bin/sudo");
    // From the menu there's no terminal to type a password into, so fail
    // fast instead of hanging; in a terminal, let sudo ask if it must.
    if !std::io::stdin().is_terminal() {
        cmd.arg("-n");
    }
    let out = cmd
        .arg(HELPER)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run sudo: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let err = err.trim();
    Err(if err.contains("password") {
        "sudo wants a password: the sudoers rule is missing; run install.sh".into()
    } else if err.is_empty() {
        "the throttle helper failed".into()
    } else {
        err.trim_start_matches("data-usage-throttle: ").to_string()
    })
}

fn apply(label: &str, s: Shape) -> Result<(), String> {
    run_helper(&[
        "apply",
        label,
        &s.down.to_string(),
        &s.up.to_string(),
        &s.latency.to_string(),
        &pct(s.loss),
    ])?;
    if label == "custom" {
        save_custom(s)
            .map_err(|e| format!("Throttling was applied, but could not be remembered: {e}"))?;
    }
    Ok(())
}

pub fn editor_values(s: Shape) -> String {
    format!("{}\t{}\t{}\t{}", s.down, s.up, s.latency, pct(s.loss))
}

fn parse_editor_values(input: &str) -> Result<Shape, String> {
    let fields: Vec<_> = input
        .trim_end_matches('\n')
        .split('\t')
        .map(str::trim)
        .collect();
    if fields.len() != 4 {
        return Err("Expected four throttle settings.".into());
    }
    let integer = |index: usize, name: &str, max: u32| -> Result<u32, String> {
        fields[index]
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= max)
            .ok_or_else(|| format!("{name} must be a whole number between 0 and {max}."))
    };
    let shape = Shape {
        down: integer(0, "Download (Kbit/s)", 100_000_000)?,
        up: integer(1, "Upload (Kbit/s)", 100_000_000)?,
        latency: integer(2, "Added latency (ms)", 60_000)?,
        loss: parse_pct(fields[3]).ok_or("Packet loss must be between 0 and 100%.")?,
    };
    if shape == Shape::NONE {
        return Err("Set at least one limit, or use Stop throttling in the menu.".into());
    }
    Ok(shape)
}

pub fn saved_custom() -> Option<Shape> {
    let text =
        std::fs::read_to_string(crate::store::data_dir().join("throttle-custom.tsv")).ok()?;
    parse_editor_values(&text).ok()
}

fn save_custom(shape: Shape) -> std::io::Result<()> {
    save_custom_at(&crate::store::data_dir(), shape)
}

fn save_custom_at(dir: &std::path::Path, shape: Shape) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".throttle-custom-{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(editor_values(shape).as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temp, dir.join("throttle-custom.tsv"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

pub fn editor_initial() -> Shape {
    current()
        .map(|a| a.shape)
        .or_else(saved_custom)
        .unwrap_or(Shape {
            down: 500,
            up: 500,
            latency: 0,
            loss: 0.0,
        })
}

pub fn apply_editor_values(input: &str) -> Result<(), String> {
    apply("custom", parse_editor_form(input)?)?;
    refresh_swiftbar();
    Ok(())
}

/// The editor accepts explicit bit/byte units; the helper and saved shape
/// always use whole Kbit/s. Reject unrepresentable limits instead of silently
/// turning a small positive speed into unlimited.
fn parse_editor_form(input: &str) -> Result<Shape, String> {
    let fields: Vec<_> = input.split('\t').map(str::trim).collect();
    if fields.len() != 6 {
        return Err("Expected four settings and two speed units.".into());
    }
    let speed = |value: &str, unit: &str| -> Result<u32, String> {
        let multiplier = match unit {
            "Kbit/s" => 1.0,
            "Mbit/s" => 1000.0,
            "KB/s" => 8.0,
            "MB/s" => 8000.0,
            _ => return Err("Choose a supported speed unit.".into()),
        };
        let rate = value.parse::<f64>().map_err(|_| "Enter a numeric speed.")? * multiplier;
        if !rate.is_finite() || !(0.0..=100_000_000.0).contains(&rate) {
            return Err("Speed must be between 0 and 100,000 Mbit/s.".into());
        }
        if (rate - rate.round()).abs() > 0.000001 {
            return Err("Speed must be a multiple of 1 Kbit/s (0.125 KB/s).".into());
        }
        Ok(rate.round() as u32)
    };
    parse_editor_values(&format!(
        "{}\t{}\t{}\t{}",
        speed(fields[0], fields[1])?,
        speed(fields[2], fields[3])?,
        fields[4],
        fields[5]
    ))
}

fn off() -> Result<(), String> {
    run_helper(&["off"])
}

// --- command line ------------------------------------------------------------

const USAGE: &str = "\
usage: data-usage throttle                      show the current state
       data-usage throttle <preset> [options]   apply a preset
       data-usage throttle custom <options>     apply your own numbers
       data-usage throttle edit                 open the custom settings editor
       data-usage throttle last                 reapply your last custom settings
       data-usage throttle off
       data-usage throttle presets

options (override the preset; anything unset is unlimited):
  --down RATE      download limit: 2M, 512K, 1.5M (a bare number is Mbit/s)
  --up RATE        upload limit
  --latency TIME   added round-trip latency: 200, 200ms, 1s
  --loss PCT       packet loss in each direction: 5, 0.5%";

pub fn cli(args: &[String]) {
    let result = match args.first().map(String::as_str) {
        None | Some("status") => {
            print_status();
            return;
        }
        Some("presets") => {
            for p in &PRESETS {
                println!("  {:<8} {:<17} {}", p.key, p.title, p.shape.summary());
            }
            return;
        }
        Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            return;
        }
        Some("off") => off(),
        Some("edit") => {
            if let Err(e) = crate::throttle_editor::open() {
                eprintln!("data-usage throttle: {e}");
                notify("Throttle editor", &e);
                std::process::exit(1);
            }
            return;
        }
        Some("last") => saved_custom()
            .ok_or_else(|| "No custom settings saved yet.".to_string())
            .and_then(|s| apply("custom", s)),
        Some(first) => match parse_request(first, &args[1..]) {
            Ok((label, shape)) => apply(&label, shape),
            Err(e) => {
                eprintln!("data-usage throttle: {e}\n\n{USAGE}");
                std::process::exit(2);
            }
        },
    };

    if let Err(e) = result {
        eprintln!("data-usage throttle: {e}");
        // Run from the menu, stderr goes nowhere; say it where it's seen.
        if !std::io::stdout().is_terminal() {
            notify("Throttling failed", &e);
        }
        std::process::exit(1);
    }
    if std::io::stdout().is_terminal() {
        refresh_swiftbar();
        print_status();
    }
}

/// `<preset|custom> [--down R] [--up R] [--latency T] [--loss P]`.
fn parse_request(first: &str, rest: &[String]) -> Result<(String, Shape), String> {
    let (mut label, mut shape) = match first {
        "custom" | "on" => ("custom".to_string(), Shape::NONE),
        key => match find_preset(key) {
            Some(p) => (p.key.to_string(), p.shape),
            None => return Err(format!("unknown preset '{key}'")),
        },
    };
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let val = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: '{val}'");
        match flag.as_str() {
            "--down" | "-d" => shape.down = parse_rate(val).ok_or_else(bad)?,
            "--up" | "-u" => shape.up = parse_rate(val).ok_or_else(bad)?,
            "--latency" | "-l" => shape.latency = parse_ms(val).ok_or_else(bad)?,
            "--loss" | "-p" => shape.loss = parse_pct(val).ok_or_else(bad)?,
            _ => return Err(format!("unknown option '{flag}'")),
        }
        // A preset with an override is no longer that preset.
        label = "custom".into();
    }
    if shape == Shape::NONE {
        return Err("nothing to throttle: give a preset or at least one option".into());
    }
    Ok((label, shape))
}

fn print_status() {
    let Some(a) = current() else {
        println!("throttling: off");
        return;
    };
    println!("throttling: {}", a.title());
    println!("  down     {}", long_rate(a.shape.down));
    println!("  up       {}", long_rate(a.shape.up));
    println!("  latency  +{} ms round trip", a.shape.latency);
    println!("  loss     {}%", pct(a.shape.loss));
    if let Some(t) = chrono::DateTime::from_timestamp(a.since, 0) {
        let t = t.with_timezone(&chrono::Local);
        println!("  since    {}", t.format("%H:%M"));
    }
}

/// Redraw the menu bar now rather than at the next refresh. Menu items
/// already refresh on click, so this is for changes made in a terminal.
fn refresh_swiftbar() {
    let _ = Command::new("/usr/bin/open")
        .args(["-g", "swiftbar://refreshplugin?name=Data%20Usage"])
        .status();
}

fn notify(title: &str, body: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        esc(body),
        esc(title)
    );
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_converts_bit_and_byte_units_without_losing_limits() {
        for (value, unit) in [
            ("4000", "Kbit/s"),
            ("4", "Mbit/s"),
            ("500", "KB/s"),
            ("0.5", "MB/s"),
        ] {
            let shape = parse_editor_form(&format!("{value}\t{unit}\t0.5\tMB/s\t0\t0")).unwrap();
            assert_eq!(
                (shape.down, shape.up, shape.latency, shape.loss),
                (4000, 4000, 0, 0.0)
            );
        }
        assert_eq!(
            parse_editor_form("0.125\tKB/s\t0\tMbit/s\t0\t0")
                .unwrap()
                .down,
            1
        );
        for input in [
            "0.01\tKB/s\t1\tKB/s\t0\t0",
            "NaN\tKB/s\t1\tKB/s\t0\t0",
            "-1\tKB/s\t1\tKB/s\t0\t0",
            "100001\tMbit/s\t1\tKB/s\t0\t0",
            "1\tKiB/s\t1\tKB/s\t0\t0",
            "0\tKB/s\t0\tKB/s\t0\t0",
            "1\tKB/s",
        ] {
            assert!(parse_editor_form(input).is_err(), "accepted {input:?}");
        }
    }

    #[test]
    fn editor_uses_kilobits_and_accepts_zero_latency() {
        let s = parse_editor_values("500\t500\t0\t0").unwrap();
        assert_eq!(
            s,
            Shape {
                down: 500,
                up: 500,
                latency: 0,
                loss: 0.0
            }
        );
        assert_eq!(parse_editor_values("0\t500\t0\t0").unwrap().down, 0);
        assert_eq!(
            parse_editor_values(" 500 \t500\t0\t0.125%").unwrap().loss,
            0.13
        );
        for invalid in [
            "0\t0\t0\t0",
            "500\t500\t0",
            "500K\t500\t0\t0",
            "-1\t500\t0\t0",
            "100000001\t500\t0\t0",
            "500\t500\t60001\t0",
            "500\t500\t0\tNaN",
            "500\t500\t0\t101",
            "\t500\t0\t0",
        ] {
            assert!(
                parse_editor_values(invalid).is_err(),
                "accepted {invalid:?}"
            );
        }
    }

    #[test]
    fn saved_custom_round_trips_and_replaces_atomically() {
        let dir = std::env::temp_dir().join(format!(
            "data-usage-custom-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("throttle-custom.tsv");
        for shape in [
            PRESETS[1].shape,
            Shape {
                down: 500,
                up: 500,
                latency: 0,
                loss: 0.25,
            },
        ] {
            save_custom_at(&dir, shape).unwrap();
            assert_eq!(
                parse_editor_values(&std::fs::read_to_string(&path).unwrap()).unwrap(),
                shape
            );
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rates() {
        assert_eq!(parse_rate("2M"), Some(2000));
        assert_eq!(parse_rate("512K"), Some(512));
        assert_eq!(parse_rate("1.5M"), Some(1500));
        assert_eq!(parse_rate("2"), Some(2000));
        assert_eq!(parse_rate("100kbit"), Some(100));
        assert_eq!(parse_rate("10Mbps"), Some(10_000));
        assert_eq!(parse_rate("1G"), Some(1_000_000));
        assert_eq!(parse_rate("unlimited"), Some(0));
        assert_eq!(parse_rate("0.0001k"), Some(1));
        assert_eq!(parse_rate("2X"), None);
        assert_eq!(parse_rate("-1M"), None);
        assert_eq!(parse_rate("nan"), None);
        assert_eq!(parse_rate(""), None);
    }

    #[test]
    fn latency_and_loss() {
        assert_eq!(parse_ms("200"), Some(200));
        assert_eq!(parse_ms("200ms"), Some(200));
        assert_eq!(parse_ms("1.5s"), Some(1500));
        assert_eq!(parse_ms("x"), None);
        assert_eq!(parse_ms("61s"), None);
        assert_eq!(parse_pct("5%"), Some(5.0));
        assert_eq!(parse_pct("0.125"), Some(0.13));
        assert_eq!(parse_pct("101"), None);
        assert_eq!(pct(10.0), "10");
        assert_eq!(pct(0.5), "0.5");
    }

    #[test]
    fn formatting() {
        assert_eq!(short_rate(0), "∞");
        assert_eq!(short_rate(780), "780K");
        assert_eq!(short_rate(1500), "1.5M");
        assert_eq!(short_rate(50_000), "50M");
        assert_eq!(long_rate(2000), "2 Mbit/s");
        assert_eq!(PRESETS[5].shape.summary(), "↓1M ↑1M +1000ms 10% loss");
    }

    #[test]
    fn requests() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (label, s) = parse_request("3g", &[]).unwrap();
        assert_eq!((label.as_str(), s), ("3g", PRESETS[1].shape));
        let (label, s) = parse_request("lte", &args(&["--loss", "2"])).unwrap();
        assert_eq!((label.as_str(), s.loss, s.down), ("custom", 2.0, 50_000));
        let (_, s) = parse_request("custom", &args(&["--down", "1M"])).unwrap();
        assert_eq!((s.down, s.up), (1000, 0));
        assert!(parse_request("custom", &[]).is_err());
        assert!(parse_request("nope", &[]).is_err());
        assert!(parse_request("3g", &args(&["--down"])).is_err());
    }

    #[test]
    fn state_file() {
        let a = parse_state("label=3g\ndown=780\nup=330\nlatency=200\nloss=0\nsince=1765000000\n")
            .unwrap();
        assert_eq!(a.title(), "3G");
        assert_eq!(a.shape, PRESETS[1].shape);
        assert_eq!(a.since, 1_765_000_000);
        assert_eq!(
            parse_state("label=x\nloss=0.5\n").unwrap().title(),
            "Custom"
        );
        assert!(parse_state("").is_none());
        assert!(parse_state("label=3g\ndown=lots\n").is_none());
    }
}
