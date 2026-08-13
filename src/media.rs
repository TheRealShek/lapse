use crate::model::{OUTPUT_FPS, TimelapseSpeed};
use crate::session::Session;
use anyhow::{Context, Result, anyhow, bail};
use gstreamer as gst;
use gstreamer::prelude::*;
use gtk4 as gtk;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct CaptureState {
    pub session: Mutex<Option<Session>>,
    pub last_error: Mutex<Option<String>>,
}

pub struct Camera {
    pipeline: gst::Pipeline,
    preview_valve: gst::Element,
    capture_valve: gst::Element,
    capture_rate: gst::Element,
    bus: gst::Bus,
    state: Arc<CaptureState>,
    paintable: gtk::gdk::Paintable,
}

impl Camera {
    pub fn open() -> Result<Self> {
        gst::init().context("could not initialize GStreamer")?;

        for required in ["v4l2src", "jpegenc", "gtk4paintablesink"] {
            if gst::ElementFactory::find(required).is_none() {
                bail!("required GStreamer element '{required}' is not installed");
            }
        }

        let description = concat!(
            "v4l2src name=camera device=/dev/video0 do-timestamp=true ! ",
            "decodebin ! videoconvert ! videoscale ! ",
            "video/x-raw,width=1920,height=1080,pixel-aspect-ratio=1/1 ! tee name=split ",
            "split. ! queue leaky=downstream max-size-buffers=2 ! ",
            "valve name=preview_valve drop=false ! videoconvert ! ",
            "gtk4paintablesink name=preview_sink sync=false ",
            "split. ! queue leaky=downstream max-size-buffers=2 ! ",
            "valve name=capture_valve drop=true ! videorate drop-only=true ! ",
            "capsfilter name=capture_rate caps=video/x-raw,framerate=1/4 ! ",
            "jpegenc quality=88 ! appsink name=capture_sink emit-signals=true ",
            "max-buffers=1 drop=true sync=false async=false"
        );

        let pipeline = gst::parse::launch(description)
            .context("could not construct the camera pipeline")?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow!("camera pipeline has an unexpected type"))?;

        let preview_valve = element(&pipeline, "preview_valve")?;
        let capture_valve = element(&pipeline, "capture_valve")?;
        let capture_rate = element(&pipeline, "capture_rate")?;
        let preview_sink = element(&pipeline, "preview_sink")?;
        let capture_sink = element(&pipeline, "capture_sink")?;
        let paintable = preview_sink.property::<gtk::gdk::Paintable>("paintable");
        let bus = pipeline
            .bus()
            .context("camera pipeline has no message bus")?;
        let state = Arc::new(CaptureState::default());

        let callback_state = Arc::clone(&state);
        capture_sink.connect("new-sample", false, move |values| {
            let result = (|| -> Result<()> {
                let sink = values[0]
                    .get::<gst::Element>()
                    .context("capture callback has no sink")?;
                let sample = sink.emit_by_name::<gst::Sample>("pull-sample", &[]);
                let buffer = sample.buffer().context("camera frame has no buffer")?;
                let map = buffer
                    .map_readable()
                    .map_err(|_| anyhow!("could not read camera frame"))?;
                let mut guard = callback_state
                    .session
                    .lock()
                    .map_err(|_| anyhow!("capture session lock was poisoned"))?;
                if let Some(session) = guard.as_mut() {
                    session.save_frame(map.as_slice())?;
                }
                Ok(())
            })();

            if let Err(error) = result
                && let Ok(mut last_error) = callback_state.last_error.lock()
            {
                *last_error = Some(format!("{error:#}"));
            }
            Some(gst::FlowReturn::Ok.to_value())
        });

        pipeline
            .set_state(gst::State::Playing)
            .context("could not start the camera")?;

        Ok(Self {
            pipeline,
            preview_valve,
            capture_valve,
            capture_rate,
            bus,
            state,
            paintable,
        })
    }

    pub fn paintable(&self) -> gtk::gdk::Paintable {
        self.paintable.clone()
    }

    pub fn set_speed(&self, speed: TimelapseSpeed) {
        let caps = gst::Caps::builder("video/x-raw")
            .field(
                "framerate",
                gst::Fraction::new(OUTPUT_FPS as i32, speed.multiplier() as i32),
            )
            .build();
        self.capture_rate.set_property("caps", caps);
    }

    pub fn start_capture(&self, session: Session) -> Result<()> {
        let mut guard = self
            .state
            .session
            .lock()
            .map_err(|_| anyhow!("capture session lock was poisoned"))?;
        if guard.is_some() {
            bail!("a recording is already active");
        }
        *guard = Some(session);
        if let Ok(mut error) = self.state.last_error.lock() {
            *error = None;
        }
        self.capture_valve.set_property("drop", false);
        Ok(())
    }

    pub fn stop_capture(&self) -> Result<Session> {
        self.capture_valve.set_property("drop", true);
        let mut guard = self
            .state
            .session
            .lock()
            .map_err(|_| anyhow!("capture session lock was poisoned"))?;
        guard.take().context("no recording is active")
    }

    pub fn set_paused(&self, paused: bool) {
        self.capture_valve.set_property("drop", paused);
    }

    pub fn show_preview(&self, visible: bool) {
        self.preview_valve.set_property("drop", !visible);
    }

    pub fn frame_count(&self) -> u64 {
        self.state
            .session
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(Session::frame_count))
            .unwrap_or(0)
    }

    pub fn take_capture_error(&self) -> Option<String> {
        self.state
            .last_error
            .lock()
            .ok()
            .and_then(|mut error| error.take())
    }

    pub fn take_pipeline_error(&self) -> Option<String> {
        while let Some(message) = self.bus.pop() {
            if let gst::MessageView::Error(error) = message.view() {
                let source = error
                    .src()
                    .map(|source| source.path_string())
                    .unwrap_or_else(|| "camera".into());
                return Some(format!("{source}: {}", error.error()));
            }
        }
        None
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

fn element(pipeline: &gst::Pipeline, name: &str) -> Result<gst::Element> {
    pipeline
        .by_name(name)
        .with_context(|| format!("camera pipeline is missing '{name}'"))
}

pub fn render(mut session: Session) -> Result<Session> {
    if session.frame_count() == 0 {
        bail!("no frames were captured");
    }
    session.begin_render()?;

    let result = render_inner(&session);
    match result {
        Ok(()) => {
            session.complete_render()?;
            Ok(session)
        }
        Err(error) => {
            let _ = session.fail_render();
            Err(error)
        }
    }
}

fn render_inner(session: &Session) -> Result<()> {
    let encoder = ["vah264enc", "x264enc", "openh264enc"]
        .into_iter()
        .find(|name| gst::ElementFactory::find(name).is_some())
        .context("no H.264 GStreamer encoder is installed")?;
    let source = session.frames_dir().join("frame-%08d.jpg");
    let temporary_output = session.root().join("timelapse.mp4.part");
    let final_output = session.root().join("timelapse.mp4");
    let description = format!(
        "multifilesrc location={} start-index=1 stop-index={} caps=image/jpeg,framerate={}/1 ! \
         jpegdec ! videoconvert ! video/x-raw,format=NV12 ! {} ! h264parse ! \
         mp4mux faststart=true ! filesink location={}",
        quote_path(&source),
        session.frame_count(),
        OUTPUT_FPS,
        encoder,
        quote_path(&temporary_output),
    );

    let pipeline = gst::parse::launch(&description)
        .context("could not construct the rendering pipeline")?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow!("rendering pipeline has an unexpected type"))?;
    let bus = pipeline
        .bus()
        .context("rendering pipeline has no message bus")?;
    pipeline
        .set_state(gst::State::Playing)
        .context("could not start video rendering")?;

    let outcome = loop {
        let message = bus
            .timed_pop(gst::ClockTime::NONE)
            .context("rendering pipeline ended without a result")?;
        match message.view() {
            gst::MessageView::Eos(_) => break Ok(()),
            gst::MessageView::Error(error) => {
                break Err(anyhow!("video rendering failed: {}", error.error()));
            }
            _ => {}
        }
    };
    let _ = pipeline.set_state(gst::State::Null);
    outcome?;

    fs::rename(&temporary_output, &final_output).with_context(|| {
        format!(
            "could not finalize rendered video {}",
            final_output.display()
        )
    })?;
    Ok(())
}

fn quote_path(path: &Path) -> String {
    let escaped = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!("\"{escaped}\"")
}
