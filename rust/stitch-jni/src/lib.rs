//! stitch-jni: thin JNI boundary for Stitch Mobile.
//!
//! Control-plane JSON only — pixels never cross JNI. Every boundary call is
//! wrapped in `catch_unwind` so a Rust panic becomes an error JSON instead
//! of crashing the JVM (PRD §5).

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring};
use jni::JNIEnv;

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use stitch_core::{analyze, plan::Plan, render, zipextract};

/// Rust-side probe: per-file header metadata (fast, synchronous).
pub mod ffi {
    pub fn native_probe(inputs_json: &str) -> String {
        let paths: Vec<String> = serde_json::from_str(inputs_json).unwrap_or_default();
        let infos = stitch_core::probe::probe_many(&paths);
        serde_json::json!({
            "ok": true,
            "engine": "stitch",
            "version": env!("CARGO_PKG_VERSION"),
            "inputs": infos.len(),
            "infos": infos,
        })
        .to_string()
    }
}

// ---------------------------------------------------------------------------
// Job registry (FR-11: progress + cancel, survives UI recreation)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct JobState {
    state: String,
    progress: f32,
    result: Option<String>,
    error: Option<String>,
}

struct Job {
    state: JobState,
    cancel: Arc<AtomicBool>,
}

type Registry = Mutex<HashMap<u64, Arc<Mutex<Job>>>>;

static JOBS: OnceLock<Registry> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn registry() -> &'static Registry {
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_job(job: &Arc<Mutex<Job>>) -> MutexGuard<'_, Job> {
    job.lock().unwrap_or_else(|e| e.into_inner())
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "ok": false, "error": message }).to_string()
}

/// Start a background job. Returns its id (0 on invalid input).
fn start_job(kind: &str, params: &str) -> u64 {
    if !matches!(kind, "stitch" | "analyze" | "unzip") {
        return 0;
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    let job = Arc::new(Mutex::new(Job {
        state: JobState {
            state: "queued".into(),
            progress: 0.0,
            result: None,
            error: None,
        },
        cancel: cancel.clone(),
    }));
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, job.clone());

    let (kind, params) = (kind.to_string(), params.to_string());
    let runner = job.clone();
    let runner_cancel = cancel.clone();
    thread::spawn(move || {
        {
            let mut g = lock_job(&runner);
            g.state.state = "running".into();
            g.state.progress = 0.01;
        }
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_job(&kind, &params, &runner_cancel, &runner)
        }));
        let mut g = lock_job(&runner);
        match outcome {
            Ok(Ok(result)) => {
                g.state.state = "done".into();
                g.state.progress = 1.0;
                g.state.result = Some(result);
            }
            Ok(Err(err)) => {
                g.state.state = if runner_cancel.load(Ordering::Relaxed) {
                    "cancelled".into()
                } else {
                    "error".into()
                };
                g.state.error = Some(err);
            }
            Err(_) => {
                g.state.state = "error".into();
                g.state.error = Some("native panic".into());
            }
        }
    });
    id
}

fn run_job(
    kind: &str,
    params: &str,
    cancel: &Arc<AtomicBool>,
    job: &Arc<Mutex<Job>>,
) -> Result<String, String> {
    let cfg: serde_json::Value =
        serde_json::from_str(params).map_err(|e| format!("bad job params: {e}"))?;
    match kind {
        "stitch" => {
            let plan_value = cfg
                .get("plan")
                .cloned()
                .ok_or_else(|| "missing plan".to_string())?;
            let plan: Plan =
                serde_json::from_value(plan_value).map_err(|e| format!("bad plan: {e}"))?;
            let out_dir = cfg
                .get("out_dir")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing out_dir".to_string())?;
            let job2 = job.clone();
            let out = render::render_with(&plan, std::path::Path::new(out_dir), cancel, &|p| {
                let mut g = lock_job(&job2);
                g.state.progress = 0.05 + p * 0.9;
            })?;
            Ok(serde_json::to_string(&serde_json::json!({
                "files": out.files.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
                "strip_height": out.strip_height,
                "n_slices": out.n_slices,
            }))
            .unwrap_or_else(|_| "{}".into()))
        }
        "analyze" => {
            let strip = cfg
                .get("strip")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing strip".to_string())?;
            let max_h = cfg
                .get("max_h")
                .and_then(|v| v.as_u64())
                .unwrap_or(10_000) as usize;
            let sensitivity = cfg
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("low");
            let sens = match sensitivity {
                "medium" => analyze::Sensitivity::Medium,
                "high" => analyze::Sensitivity::High,
                _ => analyze::Sensitivity::Low,
            };
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let result = analyze::analyze_strip(strip, max_h, sens)?;
            Ok(serde_json::to_string(&result).unwrap_or_else(|_| "{}".into()))
        }
        "unzip" => {
            let archive = cfg
                .get("archive")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing archive".to_string())?;
            let out_dir = cfg
                .get("out_dir")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing out_dir".to_string())?;
            let report = zipextract::extract_images(archive, out_dir)?;
            Ok(serde_json::to_string(&serde_json::json!({
                "extracted": report.extracted,
                "skipped": report.skipped,
            }))
            .unwrap_or_else(|_| "{}".into()))
        }
        _ => Err("unknown job kind".into()),
    }
}

fn poll_job(id: u64) -> String {
    let jobs = registry().lock().unwrap_or_else(|e| e.into_inner());
    match jobs.get(&id) {
        Some(job) => {
            let g = lock_job(job);
            serde_json::json!({
                "state": g.state.state,
                "progress": g.state.progress,
                "result": g.state.result,
                "error": g.state.error,
            })
            .to_string()
        }
        None => error_json("unknown job id"),
    }
}

fn cancel_job(id: u64) -> bool {
    let jobs = registry().lock().unwrap_or_else(|e| e.into_inner());
    match jobs.get(&id) {
        Some(job) => {
            job.cancel.store(true, Ordering::Relaxed);
            lock_job(job).state.state = "cancelled".into();
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// JNI exports
// ---------------------------------------------------------------------------

fn from_jstring(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
    catch_unwind(AssertUnwindSafe(|| env.get_string(s).map(|v| v.into())))
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn to_jstring(env: &mut JNIEnv<'_>, value: String) -> jstring {
    catch_unwind(AssertUnwindSafe(|| env.new_string(value)))
        .ok()
        .flatten()
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeProbe<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    inputs_json: JString<'local>,
) -> jstring {
    let inputs = from_jstring(&mut env, &inputs_json);
    let result = catch_unwind(AssertUnwindSafe(|| ffi::native_probe(&inputs)))
        .unwrap_or_else(|_| error_json("native panic"));
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeStartJob<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    params_json: JString<'local>,
) -> jlong {
    let kind = from_jstring(&mut env, &kind);
    let params = from_jstring(&mut env, &params_json);
    let result = catch_unwind(AssertUnwindSafe(|| start_job(&kind, &params)))
        .unwrap_or(0) as jlong;
    result
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativePollJob<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| poll_job(id as u64)))
        .unwrap_or_else(|_| error_json("native panic"));
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeCancelJob<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> jboolean {
    catch_unwind(AssertUnwindSafe(|| cancel_job(id as u64)))
        .unwrap_or(false) as jboolean
}
