// comfy・meta は examples/meta.rs からも読み込む
mod board;
mod comfy;
mod gallery;
mod image_canvas;
mod info_panel;
mod info_text;
mod input;
mod layout;
mod mark_book;
mod marks;
mod marks_ui;
mod meta;
mod shortcuts;
mod source;
mod starred;
mod starred_ui;
mod style;
mod sync;
mod thumbnails;
mod view_state;
mod viewer;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};

const APP_ID: &str = "io.github.ssoranaoki.Mikurabe";

fn main() -> glib::ExitCode {
    // HANDLES_OPEN: 引数にファイルがあれば open、無ければ activate のどちらか一方だけが呼ばれる
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(|_| style::load_css());
    app.connect_activate(|app| {
        window::build(app, &[]).present();
    });
    app.connect_open(|app, files, _hint| {
        window::build(app, files).present();
    });
    app.run()
}
