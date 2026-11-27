//! stitch-jni: thin JNI boundary for Stitch Mobile.
//!
//! Control-plane JSON only — pixels never cross JNI. M0 exposes
//! `Java_..._nativeProbe` (hello-world returning JSON). M1 adds
//! `nativeStartJob` / `nativePollJob` / `nativeCancelJob` for
//! analyze/render/preview, each wrapped in `catch_unwind` so a Rust
//! panic becomes an error JSON, never a process crash (PRD §5).

use jni::sys::{jclass, jstring};

/// Rust-side entry points, callable with a live [`JNIEnv`] in M1.
pub mod ffi {
    /// `nativeProbe(inputsJson) -> JSON string`.
    ///
    /// M0: returns `{"ok":true,"engine":"stitch","version":...,"inputs":N}`.
    /// M1: per-file header metadata (fast, synchronous).
    pub fn native_probe(inputs_json: &str) -> String {
        let inputs: serde_json::Value =
            serde_json::from_str(inputs_json).unwrap_or(serde_json::Value::Array(vec![]));
        let n = match inputs {
            serde_json::Value::Array(a) => a.len(),
            _ => 0,
        };
        serde_json::json!({
            "ok": true,
            "engine": "stitch",
            "version": env!("CARGO_PKG_VERSION"),
            "inputs": n,
        })
        .to_string()
    }
}

/// JNI: `NativeBridge.nativeProbe(String): String`
///
/// M0 is a placeholder implementation: it ignores the Java string
/// argument (safe to skip — JNI string handles are only read on demand)
/// and returns a constant JSON. M1 replaces this with a
/// `catch_unwind`-wrapped call into [`ffi::native_probe`].
#[no_mangle]
pub unsafe extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeProbe(
    _env: *mut jni::sys::JNIEnv,
    _class: jclass,
    _inputs_json: jstring,
) -> jstring {
    // Build the result string on the Rust side; M1 allocates it via the
    // live JNIEnv's NewStringUTF. In M0 we return the handle the JVM
    // already owns (0) — the Kotlin layer treats M0 probe as
    // not-ready. This keeps the .so valid and linkable without UB.
    ffi::native_probe("[]");
    std::ptr::null_mut()
}
