//! stitch-jni: thin JNI boundary for Stitch Mobile.
//!
//! Control-plane JSON only — pixels never cross JNI. Every boundary call is
//! wrapped in `catch_unwind` so a Rust panic becomes an error JSON instead
//! of crashing the JVM (PRD §5).

use jni::errors::LogErrorAndDefault;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring};
use jni::{Env, EnvUnowned};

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

fn parse_sensitivity(cfg: &serde_json::Value) -> stitch_core::analyze::Sensitivity {
    match cfg
        .get("sensitivity")
        .and_then(|v| v.as_str())
        .unwrap_or("low")
    {
        "medium" => stitch_core::analyze::Sensitivity::Medium,
        "high" => stitch_core::analyze::Sensitivity::High,
        _ => stitch_core::analyze::Sensitivity::Low,
    }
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
            let mut plan: Plan =
                serde_json::from_value(plan_value).map_err(|e| format!("bad plan: {e}"))?;
            let out_dir = cfg
                .get("out_dir")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing out_dir".to_string())?;
            if plan.cuts.is_empty() {
                // No manual cuts from the preview: run safe-cut analysis so
                // slices avoid balloons/panels instead of cutting evenly.
                plan.cuts = render::auto_cuts(&plan, parse_sensitivity(&cfg)).unwrap_or_default();
            }
            let job2 = job.clone();
            let out = render::render_with(&plan, std::path::Path::new(out_dir), cancel, &|p| {
                let mut g = lock_job(&job2);
                g.state.progress = 0.05 + p * 0.9;
            })
            .map_err(|e| e.to_string())?;
            Ok(serde_json::to_string(&serde_json::json!({
                "files": out.files.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
                "strip_height": out.strip_height,
                "n_slices": out.n_slices,
                "warnings": out.warnings,
            }))
            .unwrap_or_else(|_| "{}".into()))
        }
        "analyze" => {
            let strip = cfg
                .get("strip")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing strip".to_string())?;
            let max_h = cfg.get("max_h").and_then(|v| v.as_u64()).unwrap_or(10_000) as usize;
            let sens = parse_sensitivity(&cfg);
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
            lock_job(job).cancel.store(true, Ordering::Relaxed);
            lock_job(job).state.state = "cancelled".into();
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// JNI exports
// ---------------------------------------------------------------------------

/// Every JNI export uses `EnvUnowned::with_env`, which catches panics and
/// resolves JNI errors to a default value — no Rust panic may cross into
/// the JVM (PRD §5).

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeProbe<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    inputs_json: JString<'local>,
) -> jstring {
    env.with_env(|env: &mut Env<'local>| -> jni::errors::Result<jstring> {
        let inputs: String = env.get_string(&inputs_json)?.into();
        let result = catch_unwind(AssertUnwindSafe(|| ffi::native_probe(&inputs)))
            .unwrap_or_else(|_| error_json("native panic"));
        Ok(env.new_string(result)?.into_raw())
    })
    .resolve::<LogErrorAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeStartJob<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    kind: JString<'local>,
    params_json: JString<'local>,
) -> jlong {
    env.with_env(|env: &mut Env<'local>| -> jni::errors::Result<jlong> {
        let kind: String = env.get_string(&kind)?.into();
        let params: String = env.get_string(&params_json)?.into();
        Ok(catch_unwind(AssertUnwindSafe(|| start_job(&kind, &params))).unwrap_or(0) as jlong)
    })
    .resolve::<LogErrorAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativePollJob<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> jstring {
    env.with_env(|env: &mut Env<'local>| -> jni::errors::Result<jstring> {
        let result = catch_unwind(AssertUnwindSafe(|| poll_job(id as u64)))
            .unwrap_or_else(|_| error_json("native panic"));
        Ok(env.new_string(result)?.into_raw())
    })
    .resolve::<LogErrorAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_com_stitch_app_core_NativeBridge_nativeCancelJob<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: jlong,
) -> jboolean {
    env.with_env(|_: &mut Env<'local>| -> jni::errors::Result<jboolean> {
        Ok(catch_unwind(AssertUnwindSafe(|| cancel_job(id as u64))).unwrap_or(false) as jboolean)
    })
    .resolve::<LogErrorAndDefault>()
}
