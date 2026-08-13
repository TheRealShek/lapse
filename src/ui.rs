use crate::media::{self, Camera};
use crate::model::{TimelapseSpeed, format_clock};
use crate::session::Session;
use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct RecordingState {
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    showing_preview: bool,
}

impl RecordingState {
    fn elapsed(&self) -> Duration {
        let end = self.paused_at.unwrap_or_else(Instant::now);
        end.duration_since(self.started)
            .saturating_sub(self.paused_total)
    }

    fn toggle_paused(&mut self) -> bool {
        if let Some(paused_at) = self.paused_at.take() {
            self.paused_total += paused_at.elapsed();
            false
        } else {
            self.paused_at = Some(Instant::now());
            true
        }
    }
}

pub fn build(app: &gtk::Application) {
    install_styles();

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Lapse")
        .default_width(1_080)
        .default_height(760)
        .build();
    let camera = match Camera::open() {
        Ok(camera) => Rc::new(camera),
        Err(error) => {
            show_startup_error(&window, &error);
            window.present();
            return;
        }
    };

    let main_stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(180)
        .build();

    let setup = gtk::Box::new(gtk::Orientation::Vertical, 18);
    setup.set_margin_top(24);
    setup.set_margin_bottom(24);
    setup.set_margin_start(24);
    setup.set_margin_end(24);

    let heading = gtk::Label::new(Some("A quiet timelapse of your work"));
    heading.add_css_class("title-1");
    heading.set_halign(gtk::Align::Start);
    setup.append(&heading);

    let setup_preview = gtk::Picture::for_paintable(&camera.paintable());
    setup_preview.set_hexpand(true);
    setup_preview.set_vexpand(true);
    setup_preview.set_can_shrink(true);
    setup_preview.add_css_class("camera-preview");
    setup.append(&setup_preview);

    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    controls.set_halign(gtk::Align::Center);

    let speed_label = gtk::Label::new(Some("Timelapse speed"));
    let speed = gtk::DropDown::from_strings(&[
        TimelapseSpeed::Detailed30x.label(),
        TimelapseSpeed::Smooth60x.label(),
        TimelapseSpeed::Recommended120x.label(),
        TimelapseSpeed::Compact240x.label(),
    ]);
    speed.set_selected(2);
    let estimate = gtk::Label::new(Some("1 hour → 30 seconds • one frame every 4 seconds"));
    estimate.add_css_class("dim-label");
    let setup_error = gtk::Label::new(None);
    setup_error.add_css_class("error");
    let recovery = Rc::new(RefCell::new(
        Session::recover_latest(&output_base()).ok().flatten(),
    ));
    let recover_previous = gtk::Button::with_label("Finish previous recording");
    recover_previous.set_halign(gtk::Align::Start);
    recover_previous.set_visible(recovery.borrow().is_some());
    let start = gtk::Button::with_label("Start recording");
    start.add_css_class("suggested-action");
    start.add_css_class("pill");

    controls.append(&speed_label);
    controls.append(&speed);
    controls.append(&estimate);
    controls.append(&start);
    setup.append(&controls);
    setup.append(&setup_error);
    setup.append(&recover_previous);

    main_stack.add_named(&setup, Some("setup"));

    let recording = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let view_stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .hexpand(true)
        .vexpand(true)
        .build();
    let recording_preview = gtk::Picture::for_paintable(&camera.paintable());
    recording_preview.set_can_shrink(true);
    recording_preview.add_css_class("recording-preview");
    view_stack.add_named(&recording_preview, Some("preview"));

    let light = gtk::Box::new(gtk::Orientation::Vertical, 0);
    light.set_hexpand(true);
    light.set_vexpand(true);
    light.add_css_class("light-neutral");
    let light_message = gtk::Label::new(Some("●  Recording"));
    light_message.set_halign(gtk::Align::Center);
    light_message.set_valign(gtk::Align::Center);
    light_message.set_vexpand(true);
    light_message.add_css_class("light-indicator");
    light.append(&light_message);
    view_stack.add_named(&light, Some("light"));
    view_stack.set_visible_child_name("light");
    recording.append(&view_stack);

    let recording_controls = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    recording_controls.set_margin_top(12);
    recording_controls.set_margin_bottom(12);
    recording_controls.set_margin_start(18);
    recording_controls.set_margin_end(18);
    recording_controls.set_halign(gtk::Align::Center);

    let status = gtk::Label::new(Some("● REC  00:00  •  Output 00:00  •  0 frames"));
    status.add_css_class("recording-status");
    let recording_warning = gtk::Label::new(None);
    recording_warning.add_css_class("error");
    let toggle_view = gtk::Button::with_label("Show preview");
    let colour = gtk::DropDown::from_strings(&["Warm light", "Neutral light", "Cool light"]);
    colour.set_selected(1);
    let pause = gtk::Button::with_label("Pause");
    let fullscreen = gtk::Button::with_label("Fullscreen");
    let stop = gtk::Button::with_label("Stop");
    stop.add_css_class("destructive-action");

    recording_controls.append(&status);
    recording_controls.append(&toggle_view);
    recording_controls.append(&colour);
    recording_controls.append(&pause);
    recording_controls.append(&fullscreen);
    recording_controls.append(&stop);
    recording.append(&recording_controls);
    recording.append(&recording_warning);
    main_stack.add_named(&recording, Some("recording"));

    let result_page = gtk::Box::new(gtk::Orientation::Vertical, 18);
    result_page.set_halign(gtk::Align::Center);
    result_page.set_valign(gtk::Align::Center);
    let result_title = gtk::Label::new(Some("Rendering your timelapse…"));
    result_title.add_css_class("title-1");
    let spinner = gtk::Spinner::new();
    spinner.set_spinning(true);
    spinner.set_size_request(48, 48);
    let result_detail = gtk::Label::new(Some(
        "Source frames remain safe until the video is complete.",
    ));
    result_detail.add_css_class("dim-label");
    let record_another = gtk::Button::with_label("Record another");
    record_another.add_css_class("suggested-action");
    record_another.set_visible(false);
    result_page.append(&result_title);
    result_page.append(&spinner);
    result_page.append(&result_detail);
    result_page.append(&record_another);
    main_stack.add_named(&result_page, Some("result"));

    window.set_child(Some(&main_stack));
    let state: Rc<RefCell<Option<RecordingState>>> = Rc::new(RefCell::new(None));

    speed.connect_selected_notify({
        let estimate = estimate.clone();
        move |dropdown| {
            let selected = TimelapseSpeed::from_index(dropdown.selected());
            let output = selected.output_duration(Duration::from_secs(3_600));
            estimate.set_text(&format!(
                "1 hour → {} • one frame every {} seconds",
                format_clock(output),
                selected.frame_interval().as_secs()
            ));
        }
    });

    start.connect_clicked({
        let camera = Rc::clone(&camera);
        let main_stack = main_stack.clone();
        let speed = speed.clone();
        let state = Rc::clone(&state);
        let setup_error = setup_error.clone();
        move |_| {
            let selected = TimelapseSpeed::from_index(speed.selected());
            let base = output_base();
            let result = Session::create(&base, selected).and_then(|session| {
                camera.set_speed(selected);
                camera.start_capture(session)
            });
            match result {
                Ok(()) => {
                    camera.show_preview(false);
                    *state.borrow_mut() = Some(RecordingState {
                        started: Instant::now(),
                        paused_at: None,
                        paused_total: Duration::ZERO,
                        showing_preview: false,
                    });
                    setup_error.set_text("");
                    main_stack.set_visible_child_name("recording");
                }
                Err(error) => setup_error.set_text(&format!("Could not start: {error:#}")),
            }
        }
    });

    toggle_view.connect_clicked({
        let camera = Rc::clone(&camera);
        let view_stack = view_stack.clone();
        let state = Rc::clone(&state);
        move |button| {
            let mut state = state.borrow_mut();
            let Some(recording) = state.as_mut() else {
                return;
            };
            recording.showing_preview = !recording.showing_preview;
            camera.show_preview(recording.showing_preview);
            if recording.showing_preview {
                view_stack.set_visible_child_name("preview");
                button.set_label("Show face light");
            } else {
                view_stack.set_visible_child_name("light");
                button.set_label("Show preview");
            }
        }
    });

    colour.connect_selected_notify({
        let light = light.clone();
        move |dropdown| {
            for class in ["light-warm", "light-neutral", "light-cool"] {
                light.remove_css_class(class);
            }
            light.add_css_class(match dropdown.selected() {
                0 => "light-warm",
                2 => "light-cool",
                _ => "light-neutral",
            });
        }
    });

    pause.connect_clicked({
        let camera = Rc::clone(&camera);
        let state = Rc::clone(&state);
        move |button| {
            let mut state = state.borrow_mut();
            let Some(recording) = state.as_mut() else {
                return;
            };
            let paused = recording.toggle_paused();
            camera.set_paused(paused);
            button.set_label(if paused { "Resume" } else { "Pause" });
        }
    });

    fullscreen.connect_clicked({
        let window = window.clone();
        move |button| {
            if window.is_fullscreen() {
                window.unfullscreen();
                button.set_label("Fullscreen");
            } else {
                window.fullscreen();
                button.set_label("Exit fullscreen");
            }
        }
    });

    recover_previous.connect_clicked({
        let camera = Rc::clone(&camera);
        let recovery = Rc::clone(&recovery);
        let main_stack = main_stack.clone();
        let result_title = result_title.clone();
        let result_detail = result_detail.clone();
        let spinner = spinner.clone();
        let record_another = record_another.clone();
        move |_| {
            let Some(session) = recovery.borrow_mut().take() else {
                return;
            };
            camera.show_preview(false);
            render_session(
                session,
                &main_stack,
                &result_title,
                &result_detail,
                &spinner,
                &record_another,
            );
        }
    });

    stop.connect_clicked({
        let camera = Rc::clone(&camera);
        let main_stack = main_stack.clone();
        let state = Rc::clone(&state);
        let result_title = result_title.clone();
        let result_detail = result_detail.clone();
        let spinner = spinner.clone();
        let record_another = record_another.clone();
        let window = window.clone();
        move |_| {
            camera.show_preview(false);
            window.unfullscreen();
            state.borrow_mut().take();
            let session = match camera.stop_capture() {
                Ok(session) => session,
                Err(error) => {
                    main_stack.set_visible_child_name("result");
                    show_render_failure(
                        &result_title,
                        &result_detail,
                        &spinner,
                        &error.to_string(),
                    );
                    return;
                }
            };
            render_session(
                session,
                &main_stack,
                &result_title,
                &result_detail,
                &spinner,
                &record_another,
            );
        }
    });

    record_another.connect_clicked({
        let camera = Rc::clone(&camera);
        let main_stack = main_stack.clone();
        let record_another = record_another.clone();
        move |_| {
            record_another.set_visible(false);
            camera.show_preview(true);
            main_stack.set_visible_child_name("setup");
        }
    });

    glib::timeout_add_local(Duration::from_millis(250), {
        let camera = Rc::clone(&camera);
        let state = Rc::clone(&state);
        let status = status.clone();
        let setup_error = setup_error.clone();
        let recording_warning = recording_warning.clone();
        move || {
            if let Some(recording) = state.borrow().as_ref() {
                let frames = camera.frame_count();
                let output = Duration::from_secs_f64(frames as f64 / 30.0);
                let paused = if recording.paused_at.is_some() {
                    "  •  PAUSED"
                } else {
                    ""
                };
                status.set_text(&format!(
                    "● REC  {}  •  Output {}  •  {} frames{}",
                    format_clock(recording.elapsed()),
                    format_clock(output),
                    frames,
                    paused
                ));
            }
            if let Some(error) = camera
                .take_capture_error()
                .or_else(|| camera.take_pipeline_error())
            {
                if state.borrow().is_some() {
                    recording_warning.set_text(&format!("Recording warning: {error}"));
                } else {
                    setup_error.set_text(&format!("Camera error: {error}"));
                }
            }
            glib::ControlFlow::Continue
        }
    });

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let start = start.clone();
        let stop = stop.clone();
        let toggle_view = toggle_view.clone();
        let fullscreen = fullscreen.clone();
        let state = Rc::clone(&state);
        move |_, key, _, modifiers| {
            let recording = state.borrow().is_some();
            if key == gdk::Key::r && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                if !recording {
                    start.emit_clicked();
                }
                glib::Propagation::Stop
            } else if key == gdk::Key::s && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                if recording {
                    stop.emit_clicked();
                }
                glib::Propagation::Stop
            } else if key == gdk::Key::space && recording {
                toggle_view.emit_clicked();
                glib::Propagation::Stop
            } else if key == gdk::Key::F11 && recording {
                fullscreen.emit_clicked();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    });
    window.add_controller(keys);

    window.present();
}

fn install_styles() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        ".camera-preview, .recording-preview { background: #111318; border-radius: 12px; }\n\
         .light-warm { background: #ffd6a1; }\n\
         .light-neutral { background: #fff8e8; }\n\
         .light-cool { background: #e8f2ff; }\n\
         .light-indicator { color: rgba(70, 45, 30, 0.62); font-size: 16px; }\n\
         .recording-status { font-variant-numeric: tabular-nums; }",
    );
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("a graphical display is required"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn output_base() -> PathBuf {
    if let Some(path) = std::env::var_os("LAPSE_OUTPUT_DIR") {
        return PathBuf::from(path);
    }
    dirs::video_dir()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Lapse")
}

fn render_session(
    session: Session,
    main_stack: &gtk::Stack,
    result_title: &gtk::Label,
    result_detail: &gtk::Label,
    spinner: &gtk::Spinner,
    record_another: &gtk::Button,
) {
    main_stack.set_visible_child_name("result");
    result_title.set_text("Rendering your timelapse…");
    result_detail.set_text("Source frames remain safe until the video is complete.");
    spinner.set_spinning(true);
    spinner.set_visible(true);
    record_another.set_visible(false);

    let render_result: Arc<Mutex<Option<Result<PathBuf, String>>>> = Arc::new(Mutex::new(None));
    let worker_result = Arc::clone(&render_result);
    std::thread::spawn(move || {
        let result = media::render(session)
            .map(|session| session.root().to_path_buf())
            .map_err(|error| format!("{error:#}"));
        if let Ok(mut slot) = worker_result.lock() {
            *slot = Some(result);
        }
    });

    glib::timeout_add_local(Duration::from_millis(150), {
        let render_result = Arc::clone(&render_result);
        let result_title = result_title.clone();
        let result_detail = result_detail.clone();
        let spinner = spinner.clone();
        let record_another = record_another.clone();
        move || {
            let result = render_result
                .lock()
                .ok()
                .and_then(|mut result| result.take());
            match result {
                None => glib::ControlFlow::Continue,
                Some(Ok(path)) => {
                    spinner.set_spinning(false);
                    spinner.set_visible(false);
                    result_title.set_text("Timelapse complete");
                    result_detail.set_text(&format!(
                        "Saved to {}",
                        path.join("timelapse.mp4").display()
                    ));
                    record_another.set_visible(true);
                    glib::ControlFlow::Break
                }
                Some(Err(error)) => {
                    show_render_failure(&result_title, &result_detail, &spinner, &error);
                    glib::ControlFlow::Break
                }
            }
        }
    });
}

fn show_startup_error(window: &gtk::ApplicationWindow, error: &anyhow::Error) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_halign(gtk::Align::Center);
    page.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some("Could not open the camera"));
    title.add_css_class("title-1");
    let detail = gtk::Label::new(Some(&format!("{error:#}")));
    detail.set_wrap(true);
    detail.set_max_width_chars(70);
    page.append(&title);
    page.append(&detail);
    window.set_child(Some(&page));
}

fn show_render_failure(
    title: &gtk::Label,
    detail: &gtk::Label,
    spinner: &gtk::Spinner,
    error: &str,
) {
    spinner.set_spinning(false);
    spinner.set_visible(false);
    title.set_text("Could not render the timelapse");
    detail.set_text(&format!(
        "{error}\n\nThe source photographs have been preserved so rendering can be retried."
    ));
}
