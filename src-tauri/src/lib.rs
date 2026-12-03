mod llm;
mod sim;
mod storage;

use llm::{
    DiscoveryResult, ElderDecisionOutput, LlmConfig, LlmLane, LlmRouter, MutatedTraitOutput,
};
use sim::{
    cognitive::{CognitiveParams, CulturalTrait},
    world::WorldParams,
    SimWorld, StaticMapPayload, TickSnapshot,
};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::Duration;
use storage::{ChronicleEntry, SavedRunSummary, Storage};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub world: Arc<Mutex<SimWorld>>,
    pub running: Arc<AtomicBool>,
    pub tick_ms: Arc<AtomicU64>,
    pub llm: Arc<LlmRouter>,
    pub storage: Arc<Storage>,
}

fn emit_snapshot(app: &AppHandle, state: &AppState) -> TickSnapshot {
    let running = state.running.load(Ordering::Relaxed);
    let tick_ms = state.tick_ms.load(Ordering::Relaxed);
    let snap = state.world.lock().unwrap().snapshot(running, tick_ms);
    let _ = app.emit("sim:tick", &snap);
    snap
}

#[tauri::command]
fn get_snapshot(state: State<AppState>) -> TickSnapshot {
    let running = state.running.load(Ordering::Relaxed);
    let tick_ms = state.tick_ms.load(Ordering::Relaxed);
    state.world.lock().unwrap().snapshot(running, tick_ms)
}

#[tauri::command]
fn get_world_map(state: State<AppState>) -> StaticMapPayload {
    state.world.lock().unwrap().static_map()
}

#[tauri::command]
fn set_running(app: AppHandle, state: State<AppState>, running: bool) -> TickSnapshot {
    state.running.store(running, Ordering::Relaxed);
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn set_speed(app: AppHandle, state: State<AppState>, tick_ms: u64) -> TickSnapshot {
    state.tick_ms.store(tick_ms.clamp(16, 2000), Ordering::Relaxed);
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn step_once(app: AppHandle, state: State<AppState>) -> TickSnapshot {
    state.world.lock().unwrap().step();
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn reset_sim(app: AppHandle, state: State<AppState>, seed: u64) -> TickSnapshot {
    state.running.store(false, Ordering::Relaxed);
    *state.world.lock().unwrap() = SimWorld::new(seed);
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn select_polity(app: AppHandle, state: State<AppState>, polity_id: usize) -> TickSnapshot {
    state.world.lock().unwrap().selected_polity = polity_id;
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn set_world_params(
    app: AppHandle,
    state: State<AppState>,
    params: WorldParams,
) -> TickSnapshot {
    state.world.lock().unwrap().map.params = params;
    emit_snapshot(&app, &state)
}

#[tauri::command]
fn set_cognitive_params(
    app: AppHandle,
    state: State<AppState>,
    params: CognitiveParams,
) -> TickSnapshot {
    state.world.lock().unwrap().set_cognitive_params(params);
    emit_snapshot(&app, &state)
}

/// Triggers a cultural mutation in the selected polity.
/// Uses the local LLM Mutator lane if enabled & configured; otherwise falls back to procedural Rust math.
#[tauri::command]
async fn trigger_mutation(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CulturalTrait, String> {
    let (polity_id, polity_name, dominant_trait, drought) = {
        let w = state.world.lock().unwrap();
        let pid = w.selected_polity;
        let p = &w.map.polities[pid];
        (pid, p.name.clone(), p.dominant_trait.clone(), w.map.drought_index)
    };

    let cfg = state.llm.config.read().await.clone();
    let created = if cfg.mutator.enabled && !cfg.mutator.model.is_empty() {
        let sys = "Return ONLY raw JSON with exact keys: name (string), domain (string), utility_bonus (float -0.5 to 0.5), proto_word (string), description (1 sentence).";
        let usr = format!(
            "Mutate a novel cultural trait in polity '{}' (currently dominated by '{}') under drought index {:.0}%.",
            polity_name,
            dominant_trait,
            drought * 100.0
        );
        match state
            .llm
            .complete_json::<MutatedTraitOutput>(LlmLane::Mutator, sys, &usr)
            .await
        {
            Ok(out) => {
                let mut w = state.world.lock().unwrap();
                let mut rng = w.rng.clone();
                let t = w.cognitive.inject_trait(
                    polity_id,
                    out.name,
                    out.domain,
                    out.utility_bonus,
                    out.proto_word,
                    out.description,
                    &mut rng,
                );
                w.rng = rng;
                let tick = w.tick;
                w.recent_events.push(format!(
                    "[T{}] LLM Mutator created '{}' ({}) in {}",
                    tick, t.name, t.proto_word, polity_name
                ));
                t
            }
            Err(_) => {
                let mut w = state.world.lock().unwrap();
                let mut rng = w.rng.clone();
                let t = w.cognitive.procedural_mutate(polity_id, &mut rng);
                w.rng = rng;
                t
            }
        }
    } else {
        let mut w = state.world.lock().unwrap();
        let mut rng = w.rng.clone();
        let t = w.cognitive.procedural_mutate(polity_id, &mut rng);
        w.rng = rng;
        let tick = w.tick;
        w.recent_events.push(format!(
            "[T{}] Cultural mutation '{}' ({}) emerged in {}",
            tick, t.name, t.proto_word, polity_name
        ));
        t
    };

    emit_snapshot(&app, &state);
    Ok(created)
}

#[tauri::command]
async fn generate_chronicle(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let (seed, tick, prompt) = {
        let w = state.world.lock().unwrap();
        let recent = w
            .recent_events
            .iter()
            .rev()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let p = &w.map.polities[w.selected_polity];
        let prompt = format!(
            "Tick {}. Global pop: {}. Drought: {:.0}%. Focus polity '{}' ({:?}, pop {}, surplus {:.0}%, dominant trait '{}'). Recent events: {}",
            w.tick,
            w.map.total_population(),
            w.map.drought_index * 100.0,
            p.name,
            p.biome,
            p.population,
            p.food_surplus * 100.0,
            p.dominant_trait,
            recent
        );
        (w.seed, w.tick, prompt)
    };

    let text = state
        .llm
        .stream_chronicler(
            &app,
            "You are a field anthropologist writing concise, vivid ethnographic chronicles (3 sentences max) based on simulation telemetry.",
            &prompt,
        )
        .await?;

    let _ = state.storage.save_chronicle(seed, tick, &text);
    Ok(text)
}

#[tauri::command]
async fn get_llm_config(state: State<'_, AppState>) -> Result<LlmConfig, String> {
    Ok(state.llm.config.read().await.clone())
}

#[tauri::command]
async fn update_llm_config(
    state: State<'_, AppState>,
    config: LlmConfig,
) -> Result<LlmConfig, String> {
    *state.llm.config.write().await = config.clone();
    Ok(config)
}

#[tauri::command]
async fn discover_llm_models(state: State<'_, AppState>) -> Result<DiscoveryResult, String> {
    Ok(state.llm.discover().await)
}

#[tauri::command]
async fn test_llm_lane(
    app: AppHandle,
    state: State<'_, AppState>,
    lane: LlmLane,
) -> Result<String, String> {
    match lane {
        LlmLane::Chronicler => {
            state
                .llm
                .stream_chronicler(
                    &app,
                    "You are an anthropologist chronicling a Bronze Age river-valley polity. Write 2 concise sentences.",
                    "A 3-year drought forced the southern granary clans to adopt highland terraced barley.",
                )
                .await
        }
        LlmLane::Mutator => {
            let out: MutatedTraitOutput = state
                .llm
                .complete_json(
                    LlmLane::Mutator,
                    "Return JSON with exact keys: name (string), domain (string), utility_bonus (float -0.5 to 0.5), proto_word (string), description (string).",
                    "Mutate a new cultural trait combining 'Hydraulic Irrigation' and 'Ancestor Veneration' during a severe drought.",
                )
                .await?;
            serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
        }
        LlmLane::Elder => {
            let out: ElderDecisionOutput = state
                .llm
                .complete_json(
                    LlmLane::Elder,
                    "Return JSON with exact keys: action (one of: migrate, trade, fortify, schism, adapt), target_trait (string or null), rationale (1 sentence).",
                    "Food surplus dropped to -18%. Neighboring coastal polity offers salt trade, but traditionalist elders distrust outsiders.",
                )
                .await?;
            serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
fn save_current_run(state: State<AppState>, label: String) -> Result<i64, String> {
    let w = state.world.lock().unwrap();
    state
        .storage
        .save_run(&label, w.seed, w.tick, w.map.total_population())
}

#[tauri::command]
fn list_saved_runs(state: State<AppState>) -> Result<Vec<SavedRunSummary>, String> {
    state.storage.list_runs()
}

#[tauri::command]
fn list_chronicles(state: State<AppState>) -> Result<Vec<ChronicleEntry>, String> {
    state.storage.list_chronicles()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let world = Arc::new(Mutex::new(SimWorld::new(42)));
    let running = Arc::new(AtomicBool::new(false));
    let tick_ms = Arc::new(AtomicU64::new(350));
    let llm = Arc::new(LlmRouter::new());

    let bg_world = Arc::clone(&world);
    let bg_running = Arc::clone(&running);
    let bg_tick_ms = Arc::clone(&tick_ms);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let db_path = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("cultural_sim.db");
            let storage = Arc::new(Storage::open(db_path).expect("failed to init SQLite"));

            app.manage(AppState {
                world: Arc::clone(&world),
                running: Arc::clone(&running),
                tick_ms: Arc::clone(&tick_ms),
                llm: Arc::clone(&llm),
                storage,
            });

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let delay = bg_tick_ms.load(Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(delay)).await;

                    if bg_running.load(Ordering::Relaxed) {
                        let snap = {
                            let mut w = bg_world.lock().unwrap();
                            w.step();
                            w.snapshot(true, delay)
                        };
                        let _ = handle.emit("sim:tick", &snap);
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_world_map,
            set_running,
            set_speed,
            step_once,
            reset_sim,
            select_polity,
            set_world_params,
            set_cognitive_params,
            trigger_mutation,
            generate_chronicle,
            get_llm_config,
            update_llm_config,
            discover_llm_models,
            test_llm_lane,
            save_current_run,
            list_saved_runs,
            list_chronicles
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
