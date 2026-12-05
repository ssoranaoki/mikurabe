// 単位2の時点では画面から使っていない（単位3・4で ImageCanvas とウィンドウから使う）ため、
// 使い始めるまでは未使用の警告を止めておく
#[allow(dead_code)]
mod view_state;
mod window;

use adw::prelude::*;
use gtk::glib;

const APP_ID: &str = "io.github.ssoranaoki.Mikurabe";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        window::build(app).present();
    });
    app.run()
}
