//! Furigana typed straight after its word with nothing around it: 早川はやかわの部屋.

use vibrato::tokenizer::worker::Worker;

use super::{
    token_models::UnidicToken,
    unidic_tags::UnidicTag,
};
use crate::{
    core::{
        given_readings::{
            is_base_kanji,
            is_base_letter,
        },
        GivenReading,
        Sentence,
    },
    dictionary::{
        frequency_manager::fold_katakana,
        jmdict_lexicon,
    },
};

/// How much UniDic's cost for the line must drop once the kana is gone. In 126,000 lines of
/// subtitles and novels no ordinary text reached 9,000 (４時起きで came closest, at 5,941).
const SURE: i64 = 9_000;
const LIKELY: i64 = 4_000;
/// This many sure ones, and the file is taken to write its furigana this way.
const HABIT: usize = 3;
const LONGEST: usize = 8;
/// Letters either side that are parsed with it; a novel's line can be a whole paragraph.
const AROUND: usize = 20;
/// 根 is read ね, but the ね of いい根ね is a particle.
const PARTICLES: [&str; 18] = [
    "は", "が", "も", "に", "と", "の", "や", "か", "ね", "な", "わ", "よ", "さ", "で", "を", "へ",
    "ぞ", "ぜ",
];

struct Bare {
    sentence: usize,
    base: usize,
    kana: usize,
    end: usize,
    gain: i64,
    likely: bool,
}

pub(super) fn take_bare_readings(worker: &mut Worker, sentences: &mut [Sentence]) {
    let mut found: Vec<Bare> = Vec::new();
    for (i, sentence) in sentences.iter().enumerate() {
        find(worker, i, sentence, &mut found);
    }
    let habit = found.iter().filter(|bare| bare.gain >= SURE).count() >= HABIT;
    for bare in found.iter().rev() {
        if bare.gain < SURE && !(habit && bare.likely) {
            continue;
        }
        let sentence = &mut sentences[bare.sentence];
        sentence.read_before.get_or_insert_with(|| sentence.text.clone());
        let reading: String = sentence.text.drain(bare.kana..bare.end).collect();
        for given in sentence.readings.iter_mut().filter(|given| given.start >= bare.end) {
            given.start -= reading.len();
            given.end -= reading.len();
        }
        let at = sentence.readings.partition_point(|given| given.start < bare.base);
        let given = GivenReading { start: bare.base, end: bare.kana, reading, exact: true };
        sentence.readings.insert(at, given);
    }
}

fn find(worker: &mut Worker, index: usize, sentence: &Sentence, found: &mut Vec<Bare>) {
    let text = &sentence.text;
    let hiragana = |c: char| matches!(c, 'ぁ'..='ゖ');
    let stop = |c: char| !c.is_alphanumeric() && !matches!(c, '々' | 'ー');
    for (kana, _) in text.match_indices(hiragana) {
        if !text[..kana].ends_with(is_base_kanji)
            || sentence.readings.iter().any(|given| given.start < kana && kana <= given.end)
        {
            continue;
        }
        let run = text[..kana].trim_end_matches(is_base_kanji).len();
        // The ひと of ２人ひと組 is a word.
        let counted = text[..run].ends_with(is_base_letter);
        let from = text[..run].char_indices().rev().take(AROUND).take_while(|&(_, c)| !stop(c));
        let from = from.last().map_or(run, |(at, _)| at);
        let to = text[kana..].char_indices().take(LONGEST + AROUND).take_while(|&(_, c)| !stop(c));
        let to = to.last().map_or(kana, |(at, c)| kana + at + c.len_utf8());
        let (before, cost_before) = parse(worker, &text[from..to]);
        let apart = !before.iter().any(|t| t.start_byte < kana - from && t.end_byte > kana - from);
        let particle = before.iter().any(|t| {
            t.start_byte == kana - from && matches!(t.pos1, UnidicTag::Joshi | UnidicTag::Jodoushi)
        });
        let ends = text[kana..].char_indices().map(|(at, c)| (kana + at + c.len_utf8(), c));
        let bare = ends
            .take_while(|&(_, c)| hiragana(c))
            .take(LONGEST)
            .filter_map(|(end, _)| {
                let without = format!("{}{}", &text[from..kana], &text[end..to]);
                let (tokens, cost) = parse(worker, &without);
                let noun = tokens.iter().any(|t| t.end_byte == kana - from);
                if noun && PARTICLES.contains(&&text[kana..end]) {
                    return None;
                }
                let base = from + read_as(&tokens, run - from, kana - from, &text[kana..end])?;
                let likely = base == run && !counted && apart && !particle;
                let gain = cost_before - cost;
                Some(Bare { sentence: index, base, kana, end, gain, likely })
            })
            .max_by_key(|bare| bare.gain);
        // 一人ひとり and 何なに are words of their own.
        let own_word = |bare: &Bare| {
            let written = &text[bare.base..bare.end];
            written == "何なに" || jmdict_lexicon::word_type(written).is_some()
        };
        // 母 is read はは, but 母はははと is 母は and a laugh.
        let noun_and_particle =
            |bare: &Bare| particle && text[bare.kana..bare.end].chars().count() <= 2;
        found.extend(
            bare.filter(|bare| bare.gain >= LIKELY && !own_word(bare) && !noun_and_particle(bare)),
        );
    }
}

fn parse(worker: &mut Worker, text: &str) -> (Vec<UnidicToken>, i64) {
    worker.reset_sentence(text);
    worker.tokenize();
    let tokens = worker
        .token_iter()
        .map(|t| UnidicToken::from_parts(t.surface(), t.feature(), t.range_byte()))
        .collect();
    (tokens, worker.total_cost().unwrap_or_default())
}

/// Where the kanji ending at `end` start, if the parse reads them, or the last of them, this way.
fn read_as(tokens: &[UnidicToken], run: usize, end: usize, reading: &str) -> Option<usize> {
    let last = tokens.iter().position(|t| t.start_byte < end && t.end_byte >= end)?;
    let okurigana = tokens[last].surface.get(end - tokens[last].start_byte..)?;
    let expected = format!("{reading}{okurigana}");
    let mut read = String::new();
    for token in tokens[..=last].iter().rev().take_while(|t| t.start_byte >= run) {
        read.insert_str(0, &fold_katakana(&token.surface_hatsuon));
        if read == expected {
            return Some(token.start_byte);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segmentation::lexeme_resolver::test_tokenizer;

    #[test]
    fn takes_only_furigana_out() {
        let Some(tokenizer) = test_tokenizer() else { return };
        for (written, text) in [
            ("狐きつねで のみ込めば", "狐で のみ込めば"),
            ("胸は揉もませてやるわ", "胸は揉ませてやるわ"),
            ("早川はやかわと魔人まじんだ", "早川と魔人だ"),
            ("姫野ひめの先輩は", "姫野先輩は"),
            ("何なんだ 何なに？", "何なんだ 何なに？"),
            ("歯は大事だ", "歯は大事だ"),
            ("殻から出て", "殻から出て"),
            ("専門家か？", "専門家か？"),
            ("一人ひとりの昔むかし", "一人ひとりの昔むかし"),
            ("その話はなしだ", "その話はなしだ"),
            ("あの根ねなんだろう 許可か？", "あの根ねなんだろう 許可か？"),
            ("母はははと笑った", "母はははと笑った"),
            ("２人ひと組で言いなさい", "２人ひと組で言いなさい"),
        ] {
            let line = |text: &str| Sentence { text: text.into(), ..blank() };
            let mut file = vec![line(written), line("狐きつねと魔人まじんと林檎りんご")];
            take_bare_readings(&mut tokenizer.new_worker(), &mut file);
            assert_eq!(file[0].text, text);
            assert_eq!(file[0].read_before.as_deref(), (written != text).then_some(written));
        }
    }

    fn blank() -> Sentence {
        Sentence {
            id: 0,
            source_id: 0,
            text: String::new(),
            readings: Vec::new(),
            read_before: None,
            segments: Vec::new(),
            timestamp: None,
            comprehension: 0.0,
        }
    }
}
