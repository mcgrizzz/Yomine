use std::{
    collections::HashMap,
    fs::File,
    io::{
        BufWriter,
        Write,
    },
    path::{
        Path,
        PathBuf,
    },
    sync::{
        atomic::{
            AtomicBool,
            AtomicUsize,
            Ordering,
        },
        Arc,
        Mutex,
    },
};

use vibrato::Tokenizer;
use wana_kana::{
    ConvertJapanese,
    IsJapaneseStr,
};
use zip::{
    write::SimpleFileOptions,
    ZipWriter,
};

use crate::{
    core::{
        models::SourceFileType,
        utils::NormalizeLongVowel,
        Sentence,
        SourceFile,
        YomineError,
    },
    dictionary::{
        DictionaryIndex,
        JsonFrequency,
        JsonFrequencyData,
    },
    parser,
    tools::analysis::word_counter::WordCounter,
};

#[derive(Debug, Clone)]
pub struct FrequencyAnalysisResult {
    pub frequencies: HashMap<(String, Option<String>), u32>,
    pub total_terms: usize,
    pub unique_terms: usize,
    pub skipped_files: Vec<(String, String)>,
}

pub fn analyze_files(
    file_paths: Vec<PathBuf>,
    tokenizer: &Tokenizer,
    progress_callback: Option<Box<dyn Fn(usize, String, u64) + Send + Sync>>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<FrequencyAnalysisResult, YomineError> {
    let cancelled = || cancel_flag.as_ref().is_some_and(|flag| flag.load(Ordering::Relaxed));
    let next = AtomicUsize::new(0);
    let done = Mutex::new(0);
    let skipped = Mutex::new(Vec::new());

    // One counter per thread, because what it learns about a word serves every later file.
    let counted = rayon::broadcast(|_| {
        let mut worker = tokenizer.new_worker();
        let mut counter = WordCounter::default();
        while !cancelled() {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = file_paths.get(index) else { break };
            let mut message =
                path.file_name().and_then(|n| n.to_str()).unwrap_or("Unknown").to_string();
            match read_sentences(index, path) {
                Ok(sentences) => {
                    for sentence in &sentences {
                        counter.add(&mut worker, &sentence.text);
                    }
                }
                Err(e) => {
                    skipped.lock().unwrap().push((index, message.clone(), e.to_string()));
                    message = format!("⚠ Skipped {message}: {e}");
                }
            }
            if let Some(callback) = &progress_callback {
                let size = std::fs::metadata(path).map_or(0, |m| m.len());
                let mut done = done.lock().unwrap();
                *done += 1;
                callback(*done, message, size);
            }
        }
        counter.finish()
    });
    if cancelled() {
        return Err(YomineError::Custom("Analysis cancelled by user".to_string()));
    }

    let mut frequencies: HashMap<(String, Option<String>), u32> = HashMap::new();
    for ((form, reading), count) in counted.into_iter().flatten() {
        let reading = (!form.as_str().is_kana()).then_some(reading);
        *frequencies.entry((form, reading)).or_default() += count;
    }
    if frequencies.is_empty() {
        return Err(YomineError::Custom("No terms found in any of the files".to_string()));
    }

    let mut skipped = skipped.into_inner().unwrap();
    skipped.sort();
    Ok(FrequencyAnalysisResult {
        total_terms: frequencies.values().map(|&count| count as usize).sum(),
        unique_terms: frequencies.len(),
        frequencies,
        skipped_files: skipped.into_iter().map(|(_, name, error)| (name, error)).collect(),
    })
}

fn read_sentences(index: usize, path: &Path) -> Result<Vec<Sentence>, YomineError> {
    let path = path.to_string_lossy().to_string();
    parser::read(&SourceFile {
        id: index as u32,
        source: None,
        file_type: SourceFileType::from_extension(&path),
        title: path.clone(),
        creator: None,
        original_file: path,
        epub_chapters: None,
        epub_label: None,
    })
}

fn calculate_ranks(counts: &[u32]) -> Vec<u32> {
    let mut ranks = Vec::with_capacity(counts.len());
    let mut current_rank = 1u32;
    let mut prev_count: Option<u32> = None;

    for (idx, &count) in counts.iter().enumerate() {
        let rank_value = if prev_count.is_some() && prev_count.unwrap() == count {
            current_rank
        } else {
            current_rank = (idx + 1) as u32;
            current_rank
        };
        prev_count = Some(count);
        ranks.push(rank_value);
    }

    ranks
}

pub fn export_yomitan_zip(
    result: &FrequencyAnalysisResult,
    dict_name: &str,
    author: Option<&str>,
    url: Option<&str>,
    description: Option<&str>,
    output_path: &Path,
    pretty: bool,
    exclude_hapax: bool,
    revision_prefix: Option<&str>,
) -> Result<(), YomineError> {
    let zip_path = output_path.join(format!("{}.zip", dict_name));
    let file = File::create(&zip_path)
        .map_err(|e| YomineError::Custom(format!("Failed to create ZIP file: {}", e)))?;

    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    const VERSION: &str = env!("CARGO_PKG_VERSION");
    let final_description = match description {
        Some(desc) if !desc.is_empty() => {
            Some(format!("{}\n\nGenerated in Yomine v{}", desc, VERSION))
        }
        _ => Some(format!("Generated in Yomine v{}", VERSION)),
    };

    let date_str = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let revision = match revision_prefix {
        Some(prefix) if !prefix.is_empty() => {
            format!("{}.frequency.{}", prefix, date_str)
        }
        _ => date_str,
    };

    let index = DictionaryIndex {
        title: dict_name.to_string(),
        revision,
        format: Some(3),
        version: None,
        author: author.map(|s| s.to_string()).filter(|s| !s.is_empty()),
        url: url.map(|s| s.to_string()).filter(|s| !s.is_empty()),
        description: final_description,
        frequency_mode: Some("rank-based".to_string()),
    };

    let index_json =
        if pretty { serde_json::to_string_pretty(&index) } else { serde_json::to_string(&index) }
            .map_err(|e| YomineError::Custom(format!("Failed to serialize index: {}", e)))?;

    zip.start_file("index.json", options)
        .map_err(|e| YomineError::Custom(format!("Failed to create index.json: {}", e)))?;
    zip.write_all(index_json.as_bytes())
        .map_err(|e| YomineError::Custom(format!("Failed to write index.json: {}", e)))?;

    let mut filtered_frequencies: Vec<_> = result
        .frequencies
        .iter()
        .filter(|(_, count)| !exclude_hapax || **count > 1)
        .map(|((lemma, reading), count)| ((lemma.clone(), reading.clone()), *count))
        .collect();

    filtered_frequencies.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let counts: Vec<u32> = filtered_frequencies.iter().map(|(_, count)| *count).collect();
    let ranks = calculate_ranks(&counts);

    let mut entries: Vec<(String, String, JsonFrequencyData)> = Vec::new();

    for (((lemma_form, reading), _count), rank_value) in
        filtered_frequencies.iter().zip(ranks.iter())
    {
        let standardized_reading = reading.as_ref().map(|r| {
            if lemma_form.as_str().is_kana() {
                r.clone()
            } else {
                r.to_hiragana().normalize_long_vowel().to_string()
            }
        });

        let data = match standardized_reading {
            Some(r) => JsonFrequencyData::Nested {
                reading: r,
                frequency: JsonFrequency::Number(*rank_value),
            },
            None => JsonFrequencyData::Simple(JsonFrequency::Number(*rank_value)),
        };
        entries.push((lemma_form.clone(), "freq".to_string(), data));
    }

    let term_meta_json = if pretty {
        serde_json::to_string_pretty(&entries)
    } else {
        serde_json::to_string(&entries)
    }
    .map_err(|e| YomineError::Custom(format!("Failed to serialize term meta: {}", e)))?;

    zip.start_file("term_meta_bank_1.json", options).map_err(|e| {
        YomineError::Custom(format!("Failed to create term_meta_bank_1.json: {}", e))
    })?;
    zip.write_all(term_meta_json.as_bytes()).map_err(|e| {
        YomineError::Custom(format!("Failed to write term_meta_bank_1.json: {}", e))
    })?;

    zip.finish().map_err(|e| YomineError::Custom(format!("Failed to finalize ZIP: {}", e)))?;

    Ok(())
}

pub fn export_csv(
    result: &FrequencyAnalysisResult,
    output_path: &Path,
    csv_name: &str,
    exclude_hapax: bool,
) -> Result<(), YomineError> {
    let csv_path = output_path.join(format!("{}.csv", csv_name));

    let mut entries: Vec<_> =
        result.frequencies.iter().filter(|(_, count)| !exclude_hapax || **count > 1).collect();

    entries.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

    let counts: Vec<u32> = entries.iter().map(|(_, count)| **count).collect();
    let ranks = calculate_ranks(&counts);

    let file = File::create(&csv_path)
        .map_err(|e| YomineError::Custom(format!("Failed to create CSV file: {}", e)))?;
    let mut writer = BufWriter::new(file);

    writeln!(writer, "Rank,Term,Reading,Frequency")
        .map_err(|e| YomineError::Custom(format!("Failed to write CSV header: {}", e)))?;

    for (((lemma_form, lemma_reading), count), rank_value) in entries.iter().zip(ranks.iter()) {
        let reading_str = lemma_reading.as_deref().unwrap_or("");
        writeln!(writer, "{},\"{}\",\"{}\",{}", rank_value, lemma_form, reading_str, count)
            .map_err(|e| YomineError::Custom(format!("Failed to write CSV row: {}", e)))?;
    }

    writer.flush().map_err(|e| YomineError::Custom(format!("Failed to flush CSV file: {}", e)))?;

    Ok(())
}
