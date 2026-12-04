//! Host tool that writes QR codes for the hotspot and the control page.
//!
//! It reads `.env` and writes `qr-hotspot.svg`, `qr-page.svg` and `qr-sheet.html`.
//! The files hold the hotspot password. They are in `.gitignore`.

mod render;
mod text;

use std::error::Error;
use std::path::Path;

const USAGE: &str = "usage: qr [--ip]";
const SSID_KEY: &str = "CHOINKA_HOTSPOT_SSID";
const PASSWORD_KEY: &str = "CHOINKA_HOTSPOT_PASSWORD";
/// WPA2 passphrase length in bytes. The firmware `build.rs` uses the same range.
const PASSWORD_LEN: std::ops::RangeInclusive<usize> = 8..=63;

struct Config {
    ssid: String,
    password: String,
}

/// Return true when the user asks for the hotspot IP address in the page code.
fn parse_args(args: &[String]) -> Result<bool, String> {
    match args {
        [] => Ok(false),
        [flag] if flag == "--ip" => Ok(true),
        _ => Err(USAGE.to_string()),
    }
}

fn required(get: &impl Fn(&str) -> Option<String>, key: &str) -> Result<String, String> {
    get(key)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{key} is missing or empty in .env"))
}

fn check_password(password: &str) -> Result<(), String> {
    if !PASSWORD_LEN.contains(&password.len()) {
        return Err(format!("{PASSWORD_KEY} must have 8 to 63 bytes (WPA2)"));
    }
    Ok(())
}

fn read_config(get: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
    let ssid = required(&get, SSID_KEY)?;
    let password = required(&get, PASSWORD_KEY)?;
    check_password(&password)?;
    Ok(Config { ssid, password })
}

/// Make the three output files as (name, content) pairs.
fn render_files(
    config: &Config,
    use_ip: bool,
) -> Result<[(&'static str, String); 3], Box<dyn Error>> {
    let page_url = text::page_text(use_ip);
    let hotspot_svg = render::qr_svg(&text::wifi_text(&config.ssid, &config.password))?;
    let page_svg = render::qr_svg(page_url)?;
    let sheet = render::sheet_html(&config.ssid, page_url, &hotspot_svg, &page_svg);
    Ok([
        ("qr-hotspot.svg", hotspot_svg),
        ("qr-page.svg", page_svg),
        ("qr-sheet.html", sheet),
    ])
}

fn write_files(dir: &Path, files: &[(&str, String)]) -> std::io::Result<()> {
    for (name, content) in files {
        std::fs::write(dir.join(name), content)?;
    }
    Ok(())
}

fn run(config: &Config, use_ip: bool, dir: &Path) -> Result<(), Box<dyn Error>> {
    let files = render_files(config, use_ip)?;
    write_files(dir, &files)?;
    Ok(())
}

fn execute(
    args: &[String],
    get: impl Fn(&str) -> Option<String>,
    dir: &Path,
) -> Result<(), Box<dyn Error>> {
    let use_ip = parse_args(args)?;
    let config = read_config(get)?;
    run(&config, use_ip, dir)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    dotenvy::dotenv().ok();
    let get = |key: &str| std::env::var(key).ok();
    if let Err(error) = execute(&args, get, Path::new(".")) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    fn config() -> Config {
        Config {
            ssid: "Choinka".to_string(),
            password: "secret-pass".to_string(),
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("qr-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn args_default_to_name_url() {
        assert_eq!(parse_args(&[]), Ok(false));
    }

    #[test]
    fn args_accept_ip_option() {
        assert_eq!(parse_args(&strings(&["--ip"])), Ok(true));
    }

    #[test]
    fn args_reject_unknown_option() {
        assert_eq!(parse_args(&strings(&["--x"])), Err(USAGE.to_string()));
        assert_eq!(
            parse_args(&strings(&["--ip", "--ip"])),
            Err(USAGE.to_string())
        );
    }

    #[test]
    fn config_reads_both_keys() {
        let config =
            read_config(env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, "secret-pass")])).unwrap();
        assert_eq!(config.ssid, "Choinka");
        assert_eq!(config.password, "secret-pass");
    }

    #[test]
    fn config_rejects_missing_ssid() {
        let error = read_config(env(&[(PASSWORD_KEY, "secret-pass")]))
            .err()
            .unwrap();
        assert!(error.contains(SSID_KEY));
    }

    #[test]
    fn config_rejects_empty_password() {
        let error = read_config(env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, "")]))
            .err()
            .unwrap();
        assert!(error.contains(PASSWORD_KEY));
    }

    #[test]
    fn config_rejects_short_password() {
        let error = read_config(env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, "short")]))
            .err()
            .unwrap();
        assert!(error.contains("8 to 63 bytes"));
    }

    #[test]
    fn config_rejects_long_password() {
        let long = "x".repeat(64);
        let error = read_config(env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, &long)]))
            .err()
            .unwrap();
        assert!(error.contains("8 to 63 bytes"));
    }

    #[test]
    fn config_accepts_password_length_limits() {
        for len in [8, 63] {
            let password = "x".repeat(len);
            let config = read_config(env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, &password)]));
            assert_eq!(config.unwrap().password, password);
        }
    }

    #[test]
    fn render_makes_three_valid_files() {
        let files = render_files(&config(), false).unwrap();
        let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["qr-hotspot.svg", "qr-page.svg", "qr-sheet.html"]);
        for (_, content) in &files[..2] {
            roxmltree::Document::parse(content).unwrap();
        }
    }

    #[test]
    fn sheet_does_not_show_the_password() {
        let files = render_files(&config(), true).unwrap();
        let sheet = &files[2].1;
        assert!(sheet.contains("Choinka"));
        assert!(sheet.contains("http://192.168.4.1"));
        assert!(!sheet.contains("secret-pass"));
    }

    #[test]
    fn run_writes_the_files() {
        let dir = temp_dir("run");
        run(&config(), false, &dir).unwrap();
        for name in ["qr-hotspot.svg", "qr-page.svg", "qr-sheet.html"] {
            assert!(dir.join(name).is_file(), "{name} is missing");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn run_fails_when_the_directory_is_missing() {
        let dir = temp_dir("missing").join("none");
        assert!(run(&config(), false, &dir).is_err());
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn execute_writes_files_with_the_ip_option() {
        let dir = temp_dir("execute");
        let get = env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, "secret-pass")]);
        execute(&strings(&["--ip"]), get, &dir).unwrap();
        let sheet = std::fs::read_to_string(dir.join("qr-sheet.html")).unwrap();
        assert!(sheet.contains("http://192.168.4.1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn execute_stops_on_bad_arguments() {
        let get = env(&[(SSID_KEY, "Choinka"), (PASSWORD_KEY, "secret-pass")]);
        assert!(execute(&strings(&["--x"]), get, Path::new(".")).is_err());
    }

    #[test]
    fn execute_stops_on_missing_config() {
        assert!(execute(&[], env(&[]), Path::new(".")).is_err());
    }
}
