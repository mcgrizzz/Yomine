use std::sync::Arc;

use crate::{
    anki::{
        comprehensibility::comp_term,
        AnkiState,
    },
    dictionary::frequency_manager::FrequencyManager,
    jlpt::{
        JlptDatabase,
        JlptLevel,
    },
};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BandStats {
    pub coverage: f32,
    pub comprehension: f32,
    pub total: usize,
}

impl BandStats {
    fn averaged(coverage_sum: f32, comprehension_sum: f32, total: usize) -> Self {
        let (coverage, comprehension) = if total > 0 {
            (coverage_sum / total as f32, comprehension_sum / total as f32)
        } else {
            (0.0, 0.0)
        };
        Self { coverage, comprehension, total }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum KnowledgeMode {
    #[default]
    Coverage,
    Estimate,
}

impl KnowledgeMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Coverage => "Anki Coverage",
            Self::Estimate => "Estimated Knowledge",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Coverage => Self::Estimate,
            Self::Estimate => Self::Coverage,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct KnowledgeSummary {
    pub jlpt: Vec<(JlptLevel, BandStats)>,
    pub frequency: Vec<(String, BandStats)>,
    pub horizon: Option<u32>,
}

const HORIZON_PER_FRONTIER: u32 = 3;

fn mining_horizon(ranks: &[u32], max_rank: u32) -> Option<u32> {
    let covered = |low: u32, high: u32| {
        ranks.iter().filter(|&&r| r > low && r <= high).count() as f32 / (high - low) as f32
    };
    let top = covered(0, 1_000);
    if top == 0.0 {
        return None;
    }
    let mut rank = 1_000;
    while rank < max_rank && covered(rank / 2, rank) >= top / 2.0 {
        rank += rank / 4;
    }
    Some(rank.min(max_rank) * HORIZON_PER_FRONTIER)
}

const FREQUENCY_BANDS: &[(u32, u32, &str)] = &[
    (1, 1_500, "<1.5k"),
    (1_501, 3_000, "<3k"),
    (3_001, 5_000, "<5k"),
    (5_001, 10_000, "<10k"),
    (10_001, 20_000, "<20k"),
];

fn band_for_rank(rank: u32) -> Option<usize> {
    FREQUENCY_BANDS.iter().position(|(lo, hi, _)| rank >= *lo && rank <= *hi)
}

pub fn compute_knowledge_summary(
    anki: &AnkiState,
    frequency_manager: Arc<FrequencyManager>,
) -> KnowledgeSummary {
    let mut summary = KnowledgeSummary::default();

    {
        let db = JlptDatabase::load();
        for level in JlptLevel::ALL {
            let mut coverage_sum = 0.0;
            let mut comprehension_sum = 0.0;
            let mut total = 0;
            for entry in db.entries_for_level(level) {
                let term = if entry.kanji.is_empty() { &entry.kana } else { &entry.kanji };
                let (in_anki, comp) = anki.word_stats(term, &entry.kana, &entry.pos);
                coverage_sum += in_anki as u8 as f32;
                comprehension_sum += comp;
                total += 1;
            }
            summary.jlpt.push((level, BandStats::averaged(coverage_sum, comprehension_sum, total)));
        }
    }

    {
        let max_rank = frequency_manager
            .get_enabled_dictionaries()
            .iter()
            .map(|dict| dict.terms.len() as u32)
            .max()
            .unwrap_or(0);

        let mut coverage_sums = vec![0.0_f32; FREQUENCY_BANDS.len()];
        let mut comprehension_sums = vec![0.0_f32; FREQUENCY_BANDS.len()];
        let mut ranks = Vec::new();
        for vocab in anki.vocab() {
            if let Some(rank) =
                frequency_manager.get_harmonic_frequency_for_pair(&vocab.term, &vocab.reading)
            {
                ranks.push(rank);
                if let Some(band) = band_for_rank(rank) {
                    coverage_sums[band] += 1.0;
                    comprehension_sums[band] += comp_term(vocab.interval, anki.known_interval());
                }
            }
        }

        for (idx, (lo, hi, label)) in FREQUENCY_BANDS.iter().enumerate() {
            let hi = (*hi).min(max_rank);
            if hi < *lo {
                continue;
            }
            let size = (hi - *lo + 1) as usize;
            let coverage = (coverage_sums[idx] / size as f32).clamp(0.0, 1.0);
            let comprehension = (comprehension_sums[idx] / size as f32).clamp(0.0, 1.0);
            summary
                .frequency
                .push((label.to_string(), BandStats { coverage, comprehension, total: size }));
        }
        ranks.sort_unstable();
        ranks.dedup();
        summary.horizon = mining_horizon(&ranks, max_rank);
    }

    summary
}

#[cfg(test)]
mod horizon_tests {
    use super::mining_horizon;

    #[test]
    fn the_horizon_sits_past_where_coverage_falls_off() {
        let ranks: Vec<u32> = (1..=2_000).step_by(2).collect();
        let horizon = mining_horizon(&ranks, 100_000).unwrap();
        assert!((6_000..=12_000).contains(&horizon), "{horizon}");
        assert_eq!(mining_horizon(&[], 100_000), None);
    }
}
