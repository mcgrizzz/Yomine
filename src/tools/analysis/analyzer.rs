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
            Ordering,
        },
        Arc,
    },
};

use rayon::prelude::*;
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
        utils::NormalizeLongVowel,
        LanguageTools,
        SourceFile,
        Term,
        YomineError,
    },
    dictionary::{
        frequency_manager::FrequencyManager,
        DictionaryIndex,
        JsonFrequency,
        JsonFrequencyData,
    },
    parser,
    segmentation::{
        tokenizer::{
            deinflect_surface,
            extract_words_for_frequency,
        },
        word::POS,
    },
};

#[derive(Debug, Clone)]
pub struct FrequencyAnalysisResult {
    pub frequencies: HashMap<(String, Option<String>), u32>,
    pub total_terms: usize,
    pub unique_terms: usize,
    pub skipped_files: Vec<(String, String)>,
}

fn should_exclude_token(lemma_form: &str) -> bool {
    if lemma_form.trim().is_empty() {
        return true;
    }

    if !lemma_form.is_japanese() {
        return true;
    }

    const EXCLUDED_TOKENS: &[&str] = &[
        "。", "｡", "、", "！", "？", "‼", "⁉", "・", "･", "…", "～", "〜", "ー", "「", "」", "『",
        "』", "【", "】", "（", "）", "｟", "｠", "《", "》", "(", ")", "[", "]", "{", "}", ",",
        ".", "!", "?", ";", ":", "\"", "'", "`", "´", "“", "”", "-", "–", "—", "―", "_", "＿", "/",
        "\\", "|", "｜", "*", "＊", "※", "☆", "★", "♪", "♬", "♫", "♩", "→", "←", "↑", "↓", "➡",
        "⇒", "○", "●", "◯", "◎", "□", "■", "◆", "◇", "△", "▲", "▽", "▼", "　", "＃", "#", "&",
        "＆", "@", "＠", "+", "＋", "=", "＝", "<", ">", "＜", "＞", "≪", "≫", "%", "％", "$",
        "￥", "¥", "°", "℃", "℉", "〒", "§",
    ];

    EXCLUDED_TOKENS.contains(&lemma_form)
}

// Identical spellings and readings can have different lemmas in different contexts.
type SurfaceCounts = HashMap<(String, String, POS), u32>;

fn count_file(counts: &mut SurfaceCounts, file_terms: Vec<Term>) -> usize {
    let mut total_terms = 0;
    for term in file_terms {
        if should_exclude_token(&term.surface_form) {
            continue;
        }

        if matches!(term.part_of_speech, POS::Onomatopoeia | POS::Number) {
            continue;
        }

        total_terms += 1;

        let pos = term.part_of_speech;
        if !term.full_segment.is_empty() && term.full_segment != term.surface_form {
            *counts.entry((term.full_segment, term.full_segment_reading, pos)).or_default() += 1;
        }
        *counts.entry((term.surface_form, term.surface_reading, pos)).or_default() += 1;
    }
    total_terms
}

fn deinflect_counts(
    counts: SurfaceCounts,
    manager: &FrequencyManager,
) -> Vec<((String, String), u32)> {
    counts
        .into_par_iter()
        .map(|((form, reading, pos), count)| {
            let lemma = if form.as_str().is_japanese() {
                deinflect_surface(&form, &reading, pos, manager)
            } else {
                (form, reading)
            };
            (lemma, count)
        })
        .collect()
}

pub fn analyze_files(
    file_paths: Vec<PathBuf>,
    language_tools: &LanguageTools,
    progress_callback: Option<Box<dyn Fn(usize, String, u64) + Send + Sync>>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<FrequencyAnalysisResult, YomineError> {
    let total_files = file_paths.len();
    let mut counts = SurfaceCounts::new();
    let mut total_terms = 0;
    let mut skipped_files: Vec<(String, String)> = Vec::new();

    for (idx, file_path) in file_paths.iter().enumerate() {
        if let Some(ref flag) = cancel_flag {
            if flag.load(Ordering::Relaxed) {
                return Err(YomineError::Custom("Analysis cancelled by user".to_string()));
            }
        }

        let file_path_str = file_path.to_string_lossy().to_string();
        let file_name =
            file_path.file_name().and_then(|n| n.to_str()).unwrap_or("Unknown").to_string();

        let file_size = std::fs::metadata(file_path).ok().map(|m| m.len()).unwrap_or(0);

        if let Some(ref callback) = progress_callback {
            callback(idx + 1, file_name.clone(), file_size);
        }

        let source_file = SourceFile {
            id: idx as u32,
            source: None,
            file_type: crate::core::models::SourceFileType::from_extension(&file_path_str),
            title: file_name.clone(),
            creator: None,
            original_file: file_path_str,
            epub_chapters: None,
            epub_label: None,
        };

        let mut sentences = match parser::read(&source_file) {
            Ok(s) => s,
            Err(e) => {
                skipped_files.push((file_name.clone(), e.to_string()));
                if let Some(ref callback) = progress_callback {
                    callback(idx + 1, format!("⚠ Skipped {}: {}", file_name, e), 0);
                }
                continue;
            }
        };

        if sentences.is_empty() {
            continue;
        }

        let file_terms = extract_words_for_frequency(
            &language_tools.tokenizer,
            &mut sentences,
            &language_tools.frequency_manager,
            None,
        );

        total_terms += count_file(&mut counts, file_terms);
    }

    if counts.is_empty() {
        return Err(YomineError::Custom("No terms found in any of the files".to_string()));
    }

    if let Some(ref flag) = cancel_flag {
        if flag.load(Ordering::Relaxed) {
            return Err(YomineError::Custom("Analysis cancelled by user".to_string()));
        }
    }

    if let Some(ref callback) = progress_callback {
        callback(total_files, format!("Deinflecting {} unique surface forms...", counts.len()), 0);
    }

    let lemmas = deinflect_counts(counts, &language_tools.frequency_manager);

    if let Some(ref callback) = progress_callback {
        callback(total_files, "Merging counts by deinflected forms...".to_string(), 0);
    }

    let mut frequencies: HashMap<(String, Option<String>), u32> = HashMap::new();

    for ((lemma_form, lemma_reading), count) in lemmas {
        let reading = if lemma_form.as_str().is_kana() { None } else { Some(lemma_reading) };

        let key = (lemma_form, reading);
        *frequencies.entry(key).or_insert(0) += count;
    }

    let unique_terms_count = frequencies.len();

    Ok(FrequencyAnalysisResult {
        frequencies,
        total_terms,
        unique_terms: unique_terms_count,
        skipped_files,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::{
        frequency_dict::FrequencyDictionary,
        TermMetaBankV3,
    };

    #[test]
    fn file_order_does_not_change_counts_by_part_of_speech() {
        let phrase = |pos| {
            let mut term = Term::from_slice(&[]);
            term.surface_form = "星んだ".into();
            term.surface_reading = "ほしんだ".into();
            term.full_segment = "月星んだ".into();
            term.full_segment_reading = "つきほしんだ".into();
            term.part_of_speech = pos;
            term
        };
        let manager = FrequencyManager::from_dictionaries(vec![FrequencyDictionary::new(
            "test".into(),
            "1".into(),
            [("星む", "ほしむ"), ("月星む", "つきほしむ")]
                .into_iter()
                .map(|(term, reading)| TermMetaBankV3 {
                    term: term.into(),
                    data_type: "freq".into(),
                    data: Some(JsonFrequencyData::Nested {
                        reading: reading.into(),
                        frequency: JsonFrequency::Number(1),
                    }),
                })
                .collect(),
        )]);
        let verbs = vec![phrase(POS::Verb), phrase(POS::Verb)];
        let name = vec![phrase(POS::ProperNoun)];
        for files in [[verbs.clone(), name.clone()], [name, verbs]] {
            let mut counts = SurfaceCounts::new();
            let total: usize = files.into_iter().map(|file| count_file(&mut counts, file)).sum();
            assert_eq!(total, 3);
            let mut lemmas = deinflect_counts(counts, &manager);
            lemmas.sort();
            let mut expected = vec![
                (("星む".into(), "ほしむ".into()), 2),
                (("星んだ".into(), "ほしんだ".into()), 1),
                (("月星む".into(), "つきほしむ".into()), 2),
                (("月星んだ".into(), "つきほしんだ".into()), 1),
            ];
            expected.sort();
            assert_eq!(lemmas, expected);
        }
    }
}
