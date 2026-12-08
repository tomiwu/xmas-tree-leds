//! Turn scan videos into a choinka-map file, a preview picture and a report.
//!
//! The tool runs on a laptop. It decodes the videos with `ffmpeg` and uses `tree-mapping`
//! for the map. The map file is the file that the phone page imports.

mod args;
mod decode;
mod output;
mod pipeline;
mod scan;

use std::process::ExitCode;

use args::{Args, ViewArg};
use clap::Parser;
use pipeline::ViewScan;

/// Scan one video. An error names the video.
fn scan_view(args: &Args, view: &ViewArg) -> Result<ViewScan, String> {
    decode::read_video(&view.path)
        .and_then(|(scanner, size)| {
            let blobs = scanner.finish(args.pixels, args.slot_ms);
            blobs.map(|blobs| ViewScan {
                angle_deg: view.angle_deg,
                size,
                blobs,
            })
        })
        .map_err(|e| format!("{}: {e}", view.path.display()))
}

fn run(args: &Args) -> Result<String, String> {
    let scans = args
        .views
        .iter()
        .map(|v| scan_view(args, v))
        .collect::<Result<Vec<_>, _>>();
    scans
        .and_then(|scans| pipeline::map_scans(args, &scans))
        .and_then(|mapping| output::write_all(args, &mapping))
}

fn main() -> ExitCode {
    Args::parse()
        .validate()
        .and_then(|args| run(&args))
        .map(|text| print!("{text}"))
        .map_or_else(
            |message| {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        )
}
