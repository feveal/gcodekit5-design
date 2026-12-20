//! Tests the main window's restored startup sizes.

use super::main_window;
use gtk4::gio;
use gtk4::prelude::*;

#[test]
fn test_main_window_restores_small_saved_sizes_to_1280_by_800() {
    if gtk4::init().is_err() {
        eprintln!("skipping main window size test: no display available");
        return;
    }

    let app = gtk4::Application::builder()
        .application_id("com.gcodekit5.test.window-size")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>)
        .expect("register test application");

    for (width, height) in [(640, 480), (1000, 480), (640, 900), (800, 600)] {
        let (window, _) = main_window(&app, width, height);
        assert_eq!(window.default_size(), (1280, 800));
        window.destroy();
    }

    let (window, _) = main_window(&app, 640, 480);
    window.present();
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while (window.width() == 0 || window.height() == 0) && std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!((window.width(), window.height()), (1280, 800));
    window.destroy();

    let (large, _) = main_window(&app, 1400, 900);
    assert_eq!(large.default_size(), (1400, 900));
    large.destroy();
}
