# Lapse

Lapse is a lightweight, local timelapse camera for focused work sessions. It
captures an occasional JPEG from the laptop camera and renders those frames into
an H.264 MP4 when the session ends. It never records audio or sends data over
the network.

The default `120×` speed captures one frame every four seconds. One hour of
work therefore produces about 30 seconds of video at 30 FPS.

## Current MVP

- 1080p capture from `/dev/video0`
- 30×, 60×, 120×, and 240× speeds with an output-duration estimate
- live camera and warm, neutral, or cool face-light views
- instant Preview/Face Light switching while recording (`Space`)
- pause/resume, elapsed time, frame count, and estimated output duration
- optional fullscreen face light (`F11`)
- atomic frame and session metadata writes
- interrupted-session recovery on the next launch
- hardware H.264 rendering when VA-API is available, with software fallbacks
- source-frame retention when rendering fails

Sessions are stored under `~/Videos/Lapse/<timestamp>/`. A completed session
contains `timelapse.mp4`, the source JPEGs, and `session.json`.

## Fedora setup

Install the native build and runtime dependencies:

```sh
sudo dnf install \
  gtk4-devel \
  gstreamer1-devel \
  gstreamer1-plugin-gtk4 \
  gstreamer1-plugins-base \
  gstreamer1-plugins-good \
  gstreamer1-plugins-bad-free
```

Then run the application:

```sh
cargo run --release
```

The camera starts for the setup preview. Select a speed and press **Start
recording**. During recording, use the buttons or these shortcuts:

| Key | Action |
| --- | --- |
| `Ctrl+R` | Start recording |
| `Ctrl+S` | Stop and render |
| `Space` | Toggle live preview and face light |
| `F11` | Toggle fullscreen |

Stopping a session renders the video in the background. Frames are not removed
automatically.

## Development

```sh
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Lapse currently targets Fedora/GNOME on Linux and uses the first V4L2 camera.
Camera selection, Flatpak camera-portal access, in-app light intensity, and
automatic source-frame cleanup are intentionally deferred until the core flow
has been exercised in normal use.

For development and isolated smoke tests, `LAPSE_OUTPUT_DIR` overrides the
default `~/Videos/Lapse` directory.
