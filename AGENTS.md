# Lapse contributor instructions

Lapse is a lightweight, local-only Linux application that captures occasional
webcam frames and renders them into a timelapse. It is written in Rust and uses
GTK 4 for the interface and GStreamer for capture, preview, and H.264 output.

## Commands

| Action | Command |
| --- | --- |
| Run in development | `cargo run` |
| Build optimized binary | `cargo build --release` |
| Check formatting | `cargo fmt -- --check` |
| Run lints | `cargo clippy --all-targets -- -D warnings` |
| Run tests | `cargo test` |

Run formatting, Clippy, and tests before finishing a code change. For camera or
rendering changes, also perform a real-device smoke test when `/dev/video0` is
available. Never retain smoke-test camera frames outside the requested output
directory.

## Architecture

- `src/ui.rs` owns GTK widgets and the user-visible recording state.
- `src/media.rs` owns GStreamer pipelines and camera/rendering integration.
- `src/session.rs` owns durable frames, manifests, and interrupted-session
  recovery.
- `src/model.rs` owns timelapse calculations and display formatting.

Keep these responsibilities separate. In particular, do not perform blocking
rendering work on GTK's main thread.

## Product invariants

- Lapse remains local-only: do not add telemetry, uploads, or network access.
- Do not request or record microphone audio.
- Preview/Face Light switching must not restart or interrupt capture.
- Keep capture queues bounded so multi-hour sessions cannot grow memory without
  limit.
- Write frames and manifests atomically. Preserve source frames until an output
  MP4 has been successfully finalized.
- A 120× timelapse at 30 FPS captures one frame every four seconds; keep speed,
  interval, and displayed output estimates consistent.
- Keep the default output under `~/Videos/Lapse`. `LAPSE_OUTPUT_DIR` exists for
  isolated tests and development.

## Current platform scope

The MVP targets Fedora/GNOME and opens `/dev/video0` through V4L2. It expects
GTK 4 and the GStreamer GTK, V4L2, JPEG, MP4, and H.264 plugins documented in
`README.md`. Camera selection and Flatpak/PipeWire portal support are future
work; do not broaden platform scope incidentally.

## Rust guidelines

- Use explicit, contextual errors for filesystem and multimedia failures.
- Avoid panics in runtime camera, storage, and rendering paths.
- Follow existing GTK/GStreamer ownership and threading patterns.
- Add focused unit tests for deterministic calculations and session behavior.
- Avoid new dependencies unless the platform libraries or standard library do
  not provide a clear solution.

Last verified on Fedora 44: 2026-08-13.
