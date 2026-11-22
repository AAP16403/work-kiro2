pub mod app;
pub mod assets;
#[cfg(not(target_os = "android"))]
pub mod audio;
#[cfg(target_os = "android")]
#[path = "audio/silent.rs"]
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
