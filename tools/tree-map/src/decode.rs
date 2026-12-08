//! Read a video with `ffprobe` and `ffmpeg`. The tool does not link ffmpeg.

use std::ffi::OsStr;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use serde_json::Value;
use tree_mapping::fit_size;

use crate::scan::Scanner;

fn tool_error(tool: &str, error: &std::io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => format!("{tool} was not found. Install it: brew install ffmpeg"),
        _ => format!("cannot run {tool}: {error}"),
    }
}

/// Run a tool and return its standard output.
fn run(tool: &str, args: &[&OsStr]) -> Result<Vec<u8>, String> {
    let output = Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| tool_error(tool, &e))?;
    if !output.status.success() {
        return Err(format!(
            "{tool} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(output.stdout)
}

/// Return the rotation of the video. The display matrix can be any entry of the side data.
fn rotation(stream: &Value) -> i64 {
    let mut side_data = stream["side_data_list"].as_array().into_iter().flatten();
    side_data
        .find_map(|entry| entry["rotation"].as_i64())
        .or_else(|| stream["tags"]["rotate"].as_str()?.parse().ok())
        .unwrap_or(0)
}

fn side(stream: &Value, key: &str) -> Option<u32> {
    u32::try_from(stream[key].as_u64()?).ok()
}

/// Return the displayed width and height from the JSON of `ffprobe`. A rotation of 90
/// or 270 degrees swaps the sides, because `ffmpeg` turns the frames upright.
fn parse_probe(text: &str) -> Result<(u32, u32), String> {
    let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let stream = &json["streams"][0];
    let (w, h) = side(stream, "width")
        .zip(side(stream, "height"))
        .ok_or("the file has no video stream")?;
    Ok(if rotation(stream).abs() % 180 == 90 {
        (h, w)
    } else {
        (w, h)
    })
}

/// Return the time in the first field of one CSV line. Some versions of `ffprobe` add
/// empty fields after the time when a frame has side data.
fn parse_time(line: &str) -> Result<f64, String> {
    let field = line.split(',').next().unwrap_or_default().trim();
    field.parse().map_err(|_| format!("bad frame time: {line}"))
}

/// Return the presentation times from the lines of `ffprobe`, one for each frame.
fn parse_times(text: &str) -> Result<Vec<f64>, String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_time)
        .collect()
}

/// Make the argument list of `ffprobe`: the fixed words, then the video path.
fn probe_args<'a>(fixed: &'a [&'a str], path: &'a Path) -> Vec<&'a OsStr> {
    let words = PROBE_HEAD.iter().chain(fixed).map(OsStr::new);
    words.chain([path.as_os_str()]).collect()
}

const PROBE_HEAD: [&str; 5] = ["-v", "error", "-select_streams", "v:0", "-show_entries"];
const SIZE_ENTRIES: [&str; 3] = [
    "stream=width,height:stream_side_data=rotation:stream_tags=rotate",
    "-of",
    "json",
];
const TIME_ENTRIES: [&str; 3] = ["frame=best_effort_timestamp_time", "-of", "csv=p=0"];

fn probe_size(path: &Path) -> Result<(usize, usize), String> {
    run("ffprobe", &probe_args(&SIZE_ENTRIES, path))
        .and_then(|out| parse_probe(&String::from_utf8_lossy(&out)))
        .map(|(w, h)| fit_size(w, h))
        .map(|(w, h)| (w as usize, h as usize))
}

fn frame_times(path: &Path) -> Result<Vec<f64>, String> {
    run("ffprobe", &probe_args(&TIME_ENTRIES, path))
        .and_then(|out| parse_times(&String::from_utf8_lossy(&out)))
}

/// Give each frame to `sink` with its time. Stop at the end of the data.
fn read_frames(
    mut input: impl Read,
    size: (usize, usize),
    times: &[f64],
    mut sink: impl FnMut(f64, &[u8]),
) {
    let mut buffer = vec![0u8; size.0 * size.1];
    for &time in times {
        if input.read_exact(&mut buffer).is_err() {
            break;
        }
        sink(time, &buffer);
    }
}

/// Start `ffmpeg`. It writes the frames as gray bytes in the scaled size, one for each
/// decoded frame. It reads the same stream as `ffprobe` (the first video stream). Its
/// error text goes to the standard error of `tree-map`.
fn spawn_frames(path: &Path, size: (usize, usize)) -> Result<Child, String> {
    let scale = format!("scale={}:{}", size.0, size.1);
    Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-fps_mode", "passthrough", "-vf", &scale])
        .args(["-pix_fmt", "gray", "-f", "rawvideo", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| tool_error("ffmpeg", &e))
}

/// Give the frames of a running decoder to a new scanner. Read all the output, so that the
/// decoder can stop normally, then refuse the result if the decoder failed.
fn scan_child(mut child: Child, size: (usize, usize), times: &[f64]) -> Result<Scanner, String> {
    let mut out = child.stdout.take().ok_or("the decoder has no output")?;
    let mut scanner = Scanner::new(size);
    read_frames(&mut out, size, times, |t, gray| scanner.push(t, gray));
    std::io::copy(&mut out, &mut std::io::sink()).ok();
    let ok = child.wait().is_ok_and(|status| status.success());
    ok.then_some(scanner)
        .ok_or_else(|| "ffmpeg could not decode the video".to_string())
}

fn fill_scanner(path: &Path, size: (usize, usize), times: &[f64]) -> Result<Scanner, String> {
    spawn_frames(path, size).and_then(|child| scan_child(child, size, times))
}

/// Read a video file. Return the scanner and the size of its frames.
pub fn read_video(path: &Path) -> Result<(Scanner, (usize, usize)), String> {
    probe_size(path).and_then(|size| {
        frame_times(path)
            .and_then(|times| fill_scanner(path, size, &times))
            .map(|scanner| (scanner, size))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_probe_gives_the_size() {
        let json = r#"{"streams":[{"width":1920,"height":1080}]}"#;
        assert_eq!(parse_probe(json), Ok((1920, 1080)));
    }

    #[test]
    fn a_rotation_swaps_the_sides() {
        let side_data =
            r#"{"streams":[{"width":1920,"height":1080,"side_data_list":[{"rotation":-90}]}]}"#;
        assert_eq!(parse_probe(side_data), Ok((1080, 1920)));
        let tag = r#"{"streams":[{"width":1920,"height":1080,"tags":{"rotate":"270"}}]}"#;
        assert_eq!(parse_probe(tag), Ok((1080, 1920)));
        let flip = r#"{"streams":[{"width":1920,"height":1080,"tags":{"rotate":"180"}}]}"#;
        assert_eq!(parse_probe(flip), Ok((1920, 1080)));
        let second = r#"{"streams":[{"width":1920,"height":1080,
            "side_data_list":[{"side_data_type":"other"},{"rotation":90}]}]}"#;
        assert_eq!(parse_probe(second), Ok((1080, 1920)));
    }

    #[test]
    fn a_bad_probe_gives_a_text() {
        assert!(parse_probe("not json").is_err());
        assert!(
            parse_probe(r#"{"streams":[]}"#)
                .unwrap_err()
                .contains("no video stream")
        );
    }

    #[test]
    fn the_times_are_read_line_by_line() {
        assert_eq!(
            parse_times("0.000000\n0.033333\n\n"),
            Ok(vec![0.0, 0.033333])
        );
        assert!(parse_times("0.0\nN/A\n").unwrap_err().contains("N/A"));
        assert_eq!(parse_times("0.5,\n1.5,,\n"), Ok(vec![0.5, 1.5]));
    }

    #[test]
    fn a_missing_tool_gives_the_install_hint() {
        let error = run("tree-map-no-such-tool", &[]).unwrap_err();
        assert!(error.contains("brew install ffmpeg"), "{error}");
        let other = std::io::Error::other("boom");
        assert!(tool_error("ffmpeg", &other).contains("boom"));
    }

    #[test]
    fn a_tool_gives_its_output_or_its_failure() {
        assert_eq!(run("echo", &[OsStr::new("hi")]).unwrap(), b"hi\n");
        assert!(run("false", &[]).unwrap_err().contains("false failed"));
    }

    #[test]
    fn frames_are_read_until_the_data_ends() {
        let data = [1u8, 1, 2, 2, 3];
        let mut seen = Vec::new();
        read_frames(&data[..], (2, 1), &[0.5, 1.5, 2.5], |t, f| {
            seen.push((t, f.to_vec()))
        });
        assert_eq!(seen, vec![(0.5, vec![1, 1]), (1.5, vec![2, 2])]);
    }

    #[test]
    fn frames_are_read_only_for_the_given_times() {
        let mut count = 0;
        read_frames(&[0u8; 8][..], (2, 1), &[0.0], |_, _| count += 1);
        assert_eq!(count, 1);
    }

    fn shell(script: &str) -> Child {
        Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }

    #[test]
    fn the_frames_of_a_decoder_go_to_the_scanner() {
        let scanner = scan_child(shell("printf abcdef"), (2, 1), &[0.0, 0.1]).unwrap();
        assert_eq!(scanner.frame_count(), 2);
    }

    #[test]
    fn more_frames_than_times_do_not_block_the_decoder() {
        let child = shell("head -c 200000 /dev/zero");
        assert_eq!(scan_child(child, (2, 1), &[0.0]).unwrap().frame_count(), 1);
    }

    #[test]
    fn a_failed_decoder_gives_a_text() {
        let error = scan_child(shell("printf ab; exit 1"), (2, 1), &[0.0])
            .err()
            .unwrap();
        assert!(error.contains("could not decode"), "{error}");
        let mut no_output = Command::new("true").spawn().unwrap();
        no_output.stdout = None;
        assert!(scan_child(no_output, (2, 1), &[]).is_err());
    }
}
