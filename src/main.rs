// comfy・meta は v0.2 単位2（情報欄）から使う。それまでは未使用
#[allow(dead_code)]
mod comfy;
mod gallery;
mod image_canvas;
mod input;
mod layout;
#[allow(dead_code)]
mod meta;
mod source;
mod sync;
mod thumbnails;
mod view_state;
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
    app.connect_startup(|_| window::load_css());
    app.connect_activate(|app| {
        window::build(app, &[]).present();
    });
    app.connect_open(|app, files, _hint| {
        window::build(app, files).present();
    });
    app.run()
}
