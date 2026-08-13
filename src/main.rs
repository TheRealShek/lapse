mod media;
mod model;
mod session;
mod ui;

use gtk4::prelude::*;

fn main() -> gtk4::glib::ExitCode {
    let app = gtk4::Application::builder()
        .application_id("dev.abhishek.Lapse")
        .build();

    app.connect_activate(ui::build);
    app.run()
}
