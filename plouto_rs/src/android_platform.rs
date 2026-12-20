//! Platform helpers for Android display-cutout / system-gesture insets and
//! haptic feedback. Desktop builds use zero-inset / no-op implementations so
//! layout and input logic share one cross-platform interface.

/// Safe-area insets in physical pixels (top-down OS window coordinates).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SafeInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl SafeInsets {
    pub const ZERO: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };

    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Sanitizes non-finite or negative values and caps opposing insets so
    /// unexpected platform rects can never collapse the usable viewport.
    pub fn clamped_for(self, view_w: f32, view_h: f32) -> Self {
        let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let mut left = clean(self.left);
        let mut right = clean(self.right);
        let mut top = clean(self.top);
        let mut bottom = clean(self.bottom);

        let max_x = view_w.max(1.0) * 0.35;
        if left + right > max_x && left + right > 0.0 {
            let k = max_x / (left + right);
            left *= k;
            right *= k;
        }
        let max_y = view_h.max(1.0) * 0.35;
        if top + bottom > max_y && top + bottom > 0.0 {
            let k = max_y / (top + bottom);
            top *= k;
            bottom *= k;
        }
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use std::sync::{Once, OnceLock};

    use jni::objects::{JObject, JValue};
    use jni::{JNIEnv, JavaVM};
    use winit::platform::android::activity::AndroidApp;

    use super::SafeInsets;

    static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
    static NDK_CONTEXT_INIT: Once = Once::new();
    static VIBRATOR_OK: OnceLock<bool> = OnceLock::new();

    pub fn init(app: AndroidApp) {
        let vm_ptr = app.vm_as_ptr();
        let activity_ptr = app.activity_as_ptr();
        if !vm_ptr.is_null() && !activity_ptr.is_null() {
            // `android-activity` 0.6 does not initialize `ndk-context`, which `cpal`/`oboe`
            // (used by `rodio`) requires before opening an audio stream.
            NDK_CONTEXT_INIT.call_once(|| unsafe {
                ndk_context::initialize_android_context(vm_ptr.cast(), activity_ptr.cast());
            });
        }
        let _ = ANDROID_APP.set(app);
    }

    fn clear_exc(env: &mut JNIEnv) -> bool {
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            true
        } else {
            false
        }
    }

    fn read_graphics_insets(env: &mut JNIEnv, obj: &JObject) -> Option<SafeInsets> {
        if obj.is_null() {
            return None;
        }
        let left = env.get_field(obj, "left", "I").ok()?.i().ok()? as f32;
        let top = env.get_field(obj, "top", "I").ok()?.i().ok()? as f32;
        let right = env.get_field(obj, "right", "I").ok()?.i().ok()? as f32;
        let bottom = env.get_field(obj, "bottom", "I").ok()?.i().ok()? as f32;
        if clear_exc(env) {
            return None;
        }
        Some(SafeInsets::new(left, top, right, bottom))
    }

    fn max_insets(a: SafeInsets, b: SafeInsets) -> SafeInsets {
        SafeInsets::new(
            a.left.max(b.left),
            a.top.max(b.top),
            a.right.max(b.right),
            a.bottom.max(b.bottom),
        )
    }

    fn query_window_insets(app: &AndroidApp) -> Option<SafeInsets> {
        let vm_ptr = app.vm_as_ptr();
        let activity_ptr = app.activity_as_ptr();
        if vm_ptr.is_null() || activity_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let activity = unsafe { JObject::from_raw(activity_ptr.cast()) };

        let result = (|| -> Option<SafeInsets> {
            let window = env
                .call_method(&activity, "getWindow", "()Landroid/view/Window;", &[])
                .ok()?
                .l()
                .ok()?;
            if clear_exc(&mut env) || window.is_null() {
                return None;
            }
            let decor = env
                .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])
                .ok()?
                .l()
                .ok()?;
            if clear_exc(&mut env) || decor.is_null() {
                return None;
            }
            let root = env
                .call_method(
                    &decor,
                    "getRootWindowInsets",
                    "()Landroid/view/WindowInsets;",
                    &[],
                )
                .ok()?
                .l()
                .ok()?;
            if clear_exc(&mut env) || root.is_null() {
                return None;
            }

            let sdk_int = env
                .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")
                .ok()
                .and_then(|v| v.i().ok())
                .unwrap_or(26);
            clear_exc(&mut env);

            if sdk_int >= 30 {
                let bars = env
                    .call_static_method("android/view/WindowInsets$Type", "systemBars", "()I", &[])
                    .ok()?
                    .i()
                    .ok()?;
                let cutout = env
                    .call_static_method(
                        "android/view/WindowInsets$Type",
                        "displayCutout",
                        "()I",
                        &[],
                    )
                    .ok()?
                    .i()
                    .ok()?;
                let gestures = env
                    .call_static_method(
                        "android/view/WindowInsets$Type",
                        "mandatorySystemGestures",
                        "()I",
                        &[],
                    )
                    .ok()?
                    .i()
                    .ok()?;
                if clear_exc(&mut env) {
                    return None;
                }
                let mask = bars | cutout | gestures;
                let insets = env
                    .call_method(
                        &root,
                        "getInsets",
                        "(I)Landroid/graphics/Insets;",
                        &[JValue::Int(mask)],
                    )
                    .ok()?
                    .l()
                    .ok()?;
                if clear_exc(&mut env) {
                    return None;
                }
                return read_graphics_insets(&mut env, &insets);
            }

            let left = env
                .call_method(&root, "getSystemWindowInsetLeft", "()I", &[])
                .ok()?
                .i()
                .ok()? as f32;
            let top = env
                .call_method(&root, "getSystemWindowInsetTop", "()I", &[])
                .ok()?
                .i()
                .ok()? as f32;
            let right = env
                .call_method(&root, "getSystemWindowInsetRight", "()I", &[])
                .ok()?
                .i()
                .ok()? as f32;
            let bottom = env
                .call_method(&root, "getSystemWindowInsetBottom", "()I", &[])
                .ok()?
                .i()
                .ok()? as f32;
            let mut combined = if clear_exc(&mut env) {
                SafeInsets::ZERO
            } else {
                SafeInsets::new(left, top, right, bottom)
            };

            if sdk_int >= 28 {
                if let Ok(cutout_val) = env.call_method(
                    &root,
                    "getDisplayCutout",
                    "()Landroid/view/DisplayCutout;",
                    &[],
                ) {
                    if let Ok(cutout) = cutout_val.l() {
                        if !clear_exc(&mut env) && !cutout.is_null() {
                            let cl = env
                                .call_method(&cutout, "getSafeInsetLeft", "()I", &[])
                                .ok()
                                .and_then(|v| v.i().ok())
                                .unwrap_or(0) as f32;
                            let ct = env
                                .call_method(&cutout, "getSafeInsetTop", "()I", &[])
                                .ok()
                                .and_then(|v| v.i().ok())
                                .unwrap_or(0) as f32;
                            let cr = env
                                .call_method(&cutout, "getSafeInsetRight", "()I", &[])
                                .ok()
                                .and_then(|v| v.i().ok())
                                .unwrap_or(0) as f32;
                            let cb = env
                                .call_method(&cutout, "getSafeInsetBottom", "()I", &[])
                                .ok()
                                .and_then(|v| v.i().ok())
                                .unwrap_or(0) as f32;
                            if !clear_exc(&mut env) {
                                combined = max_insets(combined, SafeInsets::new(cl, ct, cr, cb));
                            }
                        }
                    }
                }
                clear_exc(&mut env);
            }

            if sdk_int >= 29 {
                if let Ok(gest_val) = env.call_method(
                    &root,
                    "getMandatorySystemGestureInsets",
                    "()Landroid/graphics/Insets;",
                    &[],
                ) {
                    if let Ok(gest) = gest_val.l() {
                        if !clear_exc(&mut env) {
                            if let Some(gi) = read_graphics_insets(&mut env, &gest) {
                                combined = max_insets(combined, gi);
                            }
                        }
                    }
                }
                clear_exc(&mut env);
            }
            Some(combined)
        })();
        clear_exc(&mut env);
        result
    }

    pub fn query_safe_insets(view_w: u32, view_h: u32) -> SafeInsets {
        let Some(app) = ANDROID_APP.get() else {
            return SafeInsets::ZERO;
        };
        let raw = query_window_insets(app).unwrap_or_else(|| {
            let rect = app.content_rect();
            let w = view_w as i32;
            let h = view_h as i32;
            if rect.right > rect.left && rect.bottom > rect.top && w > 0 && h > 0 {
                SafeInsets::new(
                    rect.left.max(0) as f32,
                    rect.top.max(0) as f32,
                    (w - rect.right).max(0) as f32,
                    (h - rect.bottom).max(0) as f32,
                )
            } else {
                SafeInsets::ZERO
            }
        });
        raw.clamped_for(view_w as f32, view_h as f32)
    }

    pub fn vibrate(duration_ms: u32, strength: f32) {
        if duration_ms == 0 || !strength.is_finite() || strength <= 0.01 {
            return;
        }
        if VIBRATOR_OK.get() == Some(&false) {
            return;
        }
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr();
        let activity_ptr = app.activity_as_ptr();
        if vm_ptr.is_null() || activity_ptr.is_null() {
            return;
        }
        let Ok(vm) = (unsafe { JavaVM::from_raw(vm_ptr.cast()) }) else {
            return;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return;
        };
        let activity = unsafe { JObject::from_raw(activity_ptr.cast()) };

        let _ = (|| -> Option<()> {
            let service = env.new_string("vibrator").ok()?;
            let vib = env
                .call_method(
                    &activity,
                    "getSystemService",
                    "(Ljava/lang/String;)Ljava/lang/Object;",
                    &[JValue::Object(&service)],
                )
                .ok()?
                .l()
                .ok()?;
            if clear_exc(&mut env) || vib.is_null() {
                let _ = VIBRATOR_OK.set(false);
                return None;
            }
            let has_vib = env
                .call_method(&vib, "hasVibrator", "()Z", &[])
                .ok()?
                .z()
                .ok()?;
            if clear_exc(&mut env) || !has_vib {
                let _ = VIBRATOR_OK.set(false);
                return None;
            }
            let _ = VIBRATOR_OK.set(true);

            let has_amp = env
                .call_method(&vib, "hasAmplitudeControl", "()Z", &[])
                .ok()
                .and_then(|v| v.z().ok())
                .unwrap_or(false);
            clear_exc(&mut env);
            let amplitude = if has_amp {
                (strength.clamp(0.05, 1.0) * 255.0)
                    .round()
                    .clamp(1.0, 255.0) as i32
            } else {
                // VibrationEffect.DEFAULT_AMPLITUDE
                -1
            };
            let dur = duration_ms.clamp(8, 500) as i64;
            let effect = env
                .call_static_method(
                    "android/os/VibrationEffect",
                    "createOneShot",
                    "(JI)Landroid/os/VibrationEffect;",
                    &[JValue::Long(dur), JValue::Int(amplitude)],
                )
                .ok()?
                .l()
                .ok()?;
            if clear_exc(&mut env) || effect.is_null() {
                return None;
            }
            let _ = env.call_method(
                &vib,
                "vibrate",
                "(Landroid/os/VibrationEffect;)V",
                &[JValue::Object(&effect)],
            );
            clear_exc(&mut env);
            Some(())
        })();
        clear_exc(&mut env);
    }
}

#[cfg(target_os = "android")]
pub use imp::{init, query_safe_insets, vibrate};

#[cfg(not(target_os = "android"))]
pub fn query_safe_insets(_view_w: u32, _view_h: u32) -> SafeInsets {
    SafeInsets::ZERO
}

#[cfg(not(target_os = "android"))]
pub fn vibrate(_duration_ms: u32, _strength: f32) {}

#[cfg(test)]
mod tests {
    use super::SafeInsets;

    #[test]
    fn safe_insets_sanitize_and_cap_opposing_edges() {
        let clamped = SafeInsets::new(f32::NAN, -12.0, 600.0, 600.0).clamped_for(1000.0, 500.0);
        assert_eq!(clamped.left, 0.0);
        assert_eq!(clamped.top, 0.0);
        assert!(clamped.right <= 350.01);
        assert!(clamped.bottom <= 175.01);
    }
}
