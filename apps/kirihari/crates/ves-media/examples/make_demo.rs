//! Generates a tiny Kirihari demo project + media for the
//! Indigo creative OS image (and any first-run try-out):
//! a 3-second test-pattern clip with a tone, cut onto V1, plus a
//! colour overlay on V2. Media paths are stored as bare file
//! names, so open the project with the demo folder as the
//! working directory (or re-link the two clips).
//!
//! Usage: cargo run --release -p ves-media --example make_demo -- <dir>

use std::path::PathBuf;
use ves_core::*;
use ves_media::*;

fn generate(tools: &FfmpegTools, args: &[&str], out: &PathBuf) {
    let status = tools
        .ffmpeg_command()
        .args(["-y", "-v", "error"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg spawn");
    assert!(status.success(), "demo media generation failed");
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("kirihari-demo"));
    std::fs::create_dir_all(&dir).expect("create demo dir");
    let tools = find_tools().expect("ffmpeg/ffprobe not found");

    // Main clip: 3s 720p test pattern + 440 Hz tone.
    let a_path = dir.join("demo-main.mp4");
    generate(
        &tools,
        &[
            "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=3",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=3",
            "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest",
        ],
        &a_path,
    );
    // Overlay clip: 2s colour + 880 Hz tone.
    let b_path = dir.join("demo-overlay.mp4");
    generate(
        &tools,
        &[
            "-f", "lavfi", "-i", "color=c=0x2a4d8f:size=640x360:rate=30:duration=2",
            "-f", "lavfi", "-i", "sine=frequency=880:duration=2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-shortest",
        ],
        &b_path,
    );

    let info_a = probe_media(&tools, &a_path).expect("probe main");
    let info_b = probe_media(&tools, &b_path).expect("probe overlay");

    let mut editor = Editor::new(Project::new("Kirihari デモ", 1280, 720, 30.0));
    // Bare file names: portable as long as the project is opened
    // from inside the demo folder.
    let media_a = editor.add_media(
        "demo-main.mp4".to_string(),
        info_a.kind,
        info_a.duration,
        info_a.width,
        info_a.height,
        info_a.fps,
        info_a.has_audio,
    );
    let media_b = editor.add_media(
        "demo-overlay.mp4".to_string(),
        info_b.kind,
        info_b.duration,
        info_b.width,
        info_b.height,
        info_b.fps,
        info_b.has_audio,
    );
    let v1 = editor.project.tracks[0].id;
    let v2 = editor.project.tracks[1].id;
    editor
        .add_clip(
            v1,
            NewClip {
                media_id: media_a,
                timeline_start: 0.0,
                source_in: 0.0,
                duration: 3.0,
            },
        )
        .expect("add main clip");
    let overlay = editor
        .add_clip(
            v2,
            NewClip {
                media_id: media_b,
                timeline_start: 0.5,
                source_in: 0.0,
                duration: 2.0,
            },
        )
        .expect("add overlay clip");
    editor.set_clip_props(v2, overlay, 1.0, 0.6).expect("overlay opacity");

    let project_path = dir.join("demo.kirihari");
    ves_core::io::save_project(&editor.project, &project_path).expect("save project");
    println!("demo project: {}", project_path.display());
}
