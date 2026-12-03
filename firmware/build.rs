fn main() {
    check_chip_feature();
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
