use std::{
    path::PathBuf,
    sync::{
        atomic::Ordering,
        Arc,
        Mutex,
    },
    time::Instant,
};

use tauri::{
    ipc::Channel,
    AppHandle,
    Emitter,
    State,
};
use yomine::tools::analysis::{
    analyzer::{
        analyze_files,
        export_csv,
        export_yomitan_zip,
    },
    calculate_smoothed_time_estimate,
    find_supported_files_recursive,
    CorpusBalancer,
    ExportOptions,
    FrequencyAnalysisResult,
};

use crate::{
    dto::{
        AnalysisPreview,
        AnalysisPreviewEntry,
        AnalysisProgressDto,
    },
    events::{
        names,
        ExportComplete,
    },
    state::AppState,
};

const PREVIEW_LIMIT: usize = 250;

#[tauri::command]
pub fn find_analysis_files(dir: String) -> Vec<String> {
    find_supported_files_recursive(std::path::Path::new(&dir))
        .into_iter()
        .map(|p| p.display().to_string())
        .collect()
}

fn build_preview(result: &FrequencyAnalysisResult) -> AnalysisPreview {
    let mut entries: Vec<AnalysisPreviewEntry> = result
        .frequencies
        .iter()
        .map(|((term, reading), &count)| AnalysisPreviewEntry {
            term: term.clone(),
            reading: reading.clone(),
            frequency: count,
            count,
        })
        .collect();
    entries.sort_by(|a, b| {
        b.frequency
            .cmp(&a.frequency)
            .then_with(|| (&a.term, &a.reading).cmp(&(&b.term, &b.reading)))
    });
    let total = entries.len();
    let bottom = entries[entries.len().saturating_sub(PREVIEW_LIMIT)..].to_vec();
    entries.truncate(PREVIEW_LIMIT);
    AnalysisPreview { entries, bottom, total }
}

#[tauri::command]
pub async fn start_analysis(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    paths: Vec<String>,
    balance_corpus: bool,
    progress: Channel<AnalysisProgressDto>,
) -> Result<AnalysisPreview, String> {
    let (tools, cancel_flag) = {
        let guard = state.lock().unwrap();
        let tools = guard
            .language_tools
            .clone()
            .ok_or_else(|| "Language tools are still loading".to_string())?;
        guard.analysis_cancel.store(false, Ordering::Relaxed);
        (tools, Arc::clone(&guard.analysis_cancel))
    };

    let mut file_paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    file_paths.sort();
    if balance_corpus {
        file_paths = CorpusBalancer::new(file_paths).balance();
    }
    let total_files = file_paths.len();

    let total_bytes: u64 =
        file_paths.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();

    let progress_channel = progress.clone();
    let start_time = Instant::now();
    let bytes_processed = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let prev_estimate = Arc::new(Mutex::new(None::<f32>));

    let callback = {
        let bytes_processed = Arc::clone(&bytes_processed);
        let prev_estimate = Arc::clone(&prev_estimate);
        Box::new(move |current_file: usize, message: String, file_size: u64| {
            let done = bytes_processed.fetch_add(file_size, Ordering::Relaxed) + file_size;
            let elapsed = start_time.elapsed().as_secs_f32();
            let mut prev = prev_estimate.lock().unwrap();
            let eta = calculate_smoothed_time_estimate(done, total_bytes, elapsed, *prev);
            if eta.is_some() {
                *prev = eta;
            }
            let _ = progress_channel.send(AnalysisProgressDto {
                total_files,
                current_file,
                message,
                total_bytes,
                bytes_processed: done,
                eta_secs: eta,
            });
        }) as Box<dyn Fn(usize, String, u64) + Send + Sync>
    };

    let result = tauri::async_runtime::spawn_blocking(move || {
        analyze_files(file_paths, &tools.tokenizer, Some(callback), Some(cancel_flag))
    })
    .await
    .map_err(|e| format!("Analysis task panicked: {e}"))?;

    match result {
        Ok(result) => {
            let preview = build_preview(&result);
            state.lock().unwrap().last_analysis = Some(result);
            let _ = app.emit(names::ANALYSIS_COMPLETE, &preview);
            Ok(preview)
        }
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("cancelled") {
                let _ = app.emit(names::ANALYSIS_CANCELLED, ());
            }
            Err(msg)
        }
    }
}

#[tauri::command]
pub fn cancel_analysis(state: State<'_, Mutex<AppState>>) {
    state.lock().unwrap().analysis_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn export_analysis(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    output_dir: String,
    options: ExportOptions,
) -> Result<String, String> {
    let result = state
        .lock()
        .unwrap()
        .last_analysis
        .clone()
        .ok_or_else(|| "No analysis to export".to_string())?;

    let dir = PathBuf::from(&output_dir);

    let export = tauri::async_runtime::spawn_blocking(move || {
        let mut errors: Vec<String> = Vec::new();

        if options.export_yomitan {
            let opt = |s: &str| if s.is_empty() { None } else { Some(s.to_string()) };
            let author = opt(&options.dict_author);
            let url = opt(&options.dict_url);
            let description = opt(&options.dict_description);
            let revision_prefix = opt(&options.revision_prefix);
            if let Err(e) = export_yomitan_zip(
                &result,
                &options.dict_name,
                author.as_deref(),
                url.as_deref(),
                description.as_deref(),
                &dir,
                options.pretty_json,
                options.exclude_hapax,
                revision_prefix.as_deref(),
            ) {
                errors.push(format!("Yomitan export failed: {e}"));
            }
        }

        if options.export_csv {
            if let Err(e) = export_csv(&result, &dir, &options.dict_name, options.exclude_hapax) {
                errors.push(format!("CSV export failed: {e}"));
            }
        }

        if errors.is_empty() {
            Ok(format!("✓ Export successful to: {}", dir.display()))
        } else {
            Err(errors.join("\n"))
        }
    })
    .await
    .map_err(|e| format!("Export task panicked: {e}"))?;

    let (ok, message) = match &export {
        Ok(msg) => (true, msg.clone()),
        Err(msg) => (false, msg.clone()),
    };
    let _ = app.emit(names::EXPORT_COMPLETE, ExportComplete { ok, message });
    export
}
