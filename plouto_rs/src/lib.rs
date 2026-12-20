pub mod android_platform;
pub mod app;
pub mod assets;
pub mod audio;
pub mod input;
pub mod render;
pub mod save;
pub mod sim;
pub mod ui;

#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = app::run_android_game(app) {
        eprintln!("PLOUTO Android startup failed: {error}");
    }
}
