fn main() {
    check_chip_feature();
    emit_hotspot_password();
    compress_page();
    embuild::espidf::sysenv::output();
}

/// Stop the build when the chip feature does not match the target.
/// Enable exactly one of the features `esp32` and `esp32s3`.
fn check_chip_feature() {
    let esp32 = std::env::var_os("CARGO_FEATURE_ESP32").is_some();
    let esp32s3 = std::env::var_os("CARGO_FEATURE_ESP32S3").is_some();
    let chip = match (esp32, esp32s3) {
        (true, false) => "esp32",
        (false, true) => "esp32s3",
        _ => panic!(
            "enable exactly one chip feature: `esp32` or `esp32s3` \
             (use `--no-default-features --features esp32s3` for the ESP32-S3)"
        ),
    };
    let target = std::env::var("TARGET").unwrap_or_default();
    let expected = format!("xtensa-{chip}-espidf");
    assert!(
        target == expected,
        "feature `{chip}` needs target `{expected}`, but the target is `{target}`"
    );
}

const PASSWORD_KEY: &str = "CHOINKA_HOTSPOT_PASSWORD";
/// Used when neither the environment nor `.env` has a password. It is public: set a real one.
const PLACEHOLDER_PASSWORD: &str = "change-me-8-chars-min";

/// Pass the default hotspot password to the firmware as `CHOINKA_DEFAULT_HOTSPOT_PASSWORD`.
/// The source is the environment, then `../.env`. The `.env` file is not in the repository.
fn emit_hotspot_password() {
    println!("cargo:rerun-if-changed=../.env");
    println!("cargo:rerun-if-env-changed={PASSWORD_KEY}");
    let password = std::env::var(PASSWORD_KEY)
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| dotenv_value(&std::fs::read_to_string("../.env").unwrap_or_default()));
    let password = password.unwrap_or_else(|| {
        println!("cargo:warning={PASSWORD_KEY} is not set: the hotspot uses the public placeholder password");
        PLACEHOLDER_PASSWORD.to_string()
    });
    assert!(
        (8..=63).contains(&password.len()),
        "{PASSWORD_KEY} must have 8 to 63 bytes (WPA2)"
    );
    println!("cargo:rustc-env=CHOINKA_DEFAULT_HOTSPOT_PASSWORD={password}");
}

/// Return the value of `PASSWORD_KEY` in the text of a `.env` file.
fn dotenv_value(content: &str) -> Option<String> {
    content
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix(PASSWORD_KEY)?;
            rest.trim_start().strip_prefix('=')
        })
        .map(|value| value.trim().trim_matches('"').to_string())
        .find(|value| !value.is_empty())
}

/// The files of the control page. `src/http.rs` embeds the gzip copies.
const PAGE_FILES: [&str; 3] = ["index.html", "app.css", "app.js"];

/// Compress the page files with `gzip` into `OUT_DIR` as `<name>.gz`.
/// The build stops when `gzip` is missing or fails.
fn compress_page() {
    let out_dir =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    for name in PAGE_FILES {
        let source = format!("../web/{name}");
        println!("cargo:rerun-if-changed={source}");
        let output = std::process::Command::new("gzip")
            .args(["-9", "-n", "-c", &source])
            .output()
            .expect("the tool `gzip` must be installed");
        assert!(output.status.success(), "gzip failed on {source}");
        std::fs::write(out_dir.join(format!("{name}.gz")), output.stdout)
            .expect("OUT_DIR is writable");
    }
}
