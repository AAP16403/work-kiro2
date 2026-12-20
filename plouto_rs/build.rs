fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // `oboe-sys` 0.6.1 leaves the C++ standard/ABI libraries unlinked on Android,
        // causing NativeActivity `dlopen` to fail on missing `__cxa_pure_virtual` symbols.
        // Pass link args directly to the NDK clang linker so rustc doesn't require an extra `-L`.
        println!("cargo:rustc-cdylib-link-arg=-lc++_static");
        println!("cargo:rustc-cdylib-link-arg=-lc++abi");
    }
}
