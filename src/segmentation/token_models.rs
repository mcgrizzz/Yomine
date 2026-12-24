use wana_kana::IsJapaneseStr;

use super::unidic_tags::UnidicTag;

pub struct VibratoToken {
    pub surface: String,
    pub features: String,
}

impl From<vibrato::token::Token<'_>> for VibratoToken {
    fn from(value: vibrato::token::Token) -> Self {
        Self { surface: value.surface().into(), features: value.feature().into() }
    }
}

/// A UniDic feature row, in column order. POS tags:
/// <https://gist.github.com/masayu-a/e3eee0637c07d4019ec9>
#[derive(serde::Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RawToken {
    pub pos1: String,
    pub pos2: String,
    pub pos3: String,
    pub pos4: String,
    pub c_type: String,
    pub c_form: String,
    pub l_form: String, // Lexeme reading (語彙素読み)
    pub lemma: String,  // Lexeme (語彙素)
    pub orth: String,
    pub pron: String,
    pub orth_base: String,
    pub pron_base: String,
    pub goshu: String,
    pub i_type: String,
    pub i_form: String,
    pub f_type: String,
    pub f_form: String,
    pub i_con_type: String,
    pub f_con_type: String,
    pub _type: String,
    pub kana: String,
    pub kana_base: String,
    pub form: String,
    pub form_base: String,
    pub a_type: String,
    pub a_con_type: String,
    pub a_mod_type: String,
    pub lid: String,
    pub lemma_id: String,
}

/// Splits a UniDic feature string. Some fields are quoted and contain commas
/// (`"B1WB2WB3WB4WBjS,B1WB2WB8SjS"`); a plain split shifts every later column.
fn split_features(features: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (i, c) in features.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(features[start..i].trim_matches('"'));
                start = i + 1;
            }
            _ => {}
        }
    }
    fields.push(features[start..].trim_matches('"'));
    fields
}

impl From<VibratoToken> for RawToken {
    fn from(vt: VibratoToken) -> Self {
        let fields = split_features(&vt.features);

        let get_field = |idx: usize| fields.get(idx).unwrap_or(&"*").to_string();

        RawToken {
            pos1: get_field(0),
            pos2: get_field(1),
            pos3: get_field(2),
            pos4: get_field(3),
            c_type: get_field(4),
            c_form: get_field(5),
            l_form: get_field(6),
            lemma: get_field(7),
            orth: get_field(8),
            pron: get_field(9),
            orth_base: get_field(10),
            pron_base: get_field(11),
            goshu: get_field(12),
            i_type: get_field(13),
            i_form: get_field(14),
            f_type: get_field(15),
            f_form: get_field(16),
            i_con_type: get_field(17),
            f_con_type: get_field(18),
            _type: get_field(19),
            kana: get_field(20),
            kana_base: get_field(21),
            form: get_field(22),
            form_base: get_field(23),
            a_type: get_field(24),
            a_con_type: get_field(25),
            a_mod_type: get_field(26),
            lid: get_field(27),
            lemma_id: get_field(28),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnidicToken {
    pub surface: String,
    pub pos1: UnidicTag,
    pub pos2: UnidicTag,
    pub pos3: UnidicTag,
    pub pos4: UnidicTag,
    pub conjugation_type: UnidicTag,
    pub conjugation_form: UnidicTag,

    pub surface_hatsuon: String,
    pub lemma_form: String,
    pub lemma_hatsuon: String,
    /// UniDic lexical form (すごい → 凄い), distinct from the written base `lemma_form`.
    pub lexeme: String,
    /// The lexeme's reading (ナル for なれる, whose lexeme is 成る).
    pub lexeme_reading: String,
    /// UniDic's word origin (語種) is foreign: ゲーム and ページ, not クマ or ダメ.
    pub foreign: bool,

    pub start_byte: usize,
    pub end_byte: usize,
}

impl UnidicToken {
    pub fn from_parts(surface: &str, features: &str, span: std::ops::Range<usize>) -> Self {
        let raw: RawToken =
            VibratoToken { surface: surface.to_string(), features: features.to_string() }.into();
        let mut token: UnidicToken = (surface.to_string(), raw).into();
        token.start_byte = span.start;
        token.end_byte = span.end;
        token
    }
}

/// Words UniDic gives a rare reading in every sentence: the dictionary form, how its reading
/// starts, and how the usual one does.
const USUAL_READINGS: &[(&str, &str, &str)] = &[
    ("私", "ワタクシ", "ワタシ"),
    ("叩き込む", "ハタ", "タタ"),
    ("封じる", "ホウ", "フウ"),
    ("緩い", "ヌル", "ユル"),
];

impl From<(String, RawToken)> for UnidicToken {
    fn from(item: (String, RawToken)) -> Self {
        let (surface, raw) = item;

        let replace_missing = |s: String| if s == "*" { surface.clone() } else { s };
        // The kana columns spell readings the way dictionaries do (は, を, 気づく's づ);
        // pron spells them as spoken (ワ, オ, ズ) and covers entries without kana.
        let spelled =
            |kana: String, pron: String| if kana.as_str().is_kana() { kana } else { pron };
        let mut surface_hatsuon = replace_missing(spelled(raw.kana, raw.pron));
        let mut lemma_form = replace_missing(raw.orth_base);
        let lexeme = replace_missing(raw.lemma);
        let lexeme_reading = replace_missing(raw.l_form);
        let mut lemma_hatsuon = replace_missing(spelled(raw.kana_base, raw.pron_base));
        // UniDic files 信じる/感じる under the literary 信ずる/感ずる; a じ-stem is the
        // modern verb.
        if raw.pos1 == "動詞"
            && ["ジ", "ジル", "ジレ", "ジロ"].iter().any(|e| surface_hatsuon.ends_with(e))
        {
            if let (Some(form), Some(reading)) =
                (lemma_form.strip_suffix("ずる"), lemma_hatsuon.strip_suffix("ズル"))
            {
                (lemma_form, lemma_hatsuon) = (format!("{form}じる"), format!("{reading}ジル"));
            }
        }

        if let Some((_, rare, usual)) = USUAL_READINGS
            .iter()
            .find(|(form, rare, _)| lemma_form == *form && lemma_hatsuon.starts_with(rare))
        {
            for reading in [&mut surface_hatsuon, &mut lemma_hatsuon] {
                *reading = reading.replacen(rare, usual, 1);
            }
        }

        UnidicToken {
            surface,
            pos1: raw.pos1.as_str().into(),
            pos2: raw.pos2.as_str().into(),
            pos3: raw.pos3.as_str().into(),
            pos4: raw.pos4.as_str().into(),
            conjugation_type: raw.c_type.as_str().into(),
            conjugation_form: raw.c_form.as_str().into(),
            surface_hatsuon: surface_hatsuon,
            lemma_form: lemma_form,
            lemma_hatsuon: lemma_hatsuon,
            lexeme,
            lexeme_reading,
            foreign: raw.goshu == "外",
            start_byte: 0,
            end_byte: 0,
        }
    }
}

#[cfg(test)]
mod lexeme_tests {
    use super::*;

    /// Column 8 is the 語彙素, column 11 the written base form; a kana spelling makes
    /// them differ, which is the whole point of carrying both.
    const SUGOI: &str = "形容詞,一般,*,*,形容詞,終止形-一般,スゴイ,凄い,すごい,スゴイ,すごい,スゴイ,和,*,*,*,*,*,*,相,スゴイ,スゴイ,スゴイ,スゴイ,2,C1,*,5267493954396843,19163";
    const MONOSUGOI: &str = "形容詞,一般,*,*,形容詞,終止形-一般,モノスゴイ,物凄い,ものすごい,モノスゴイ,ものすごい,モノスゴイ,和,*,*,*,*,*,*,相,モノスゴイ,モノスゴイ,モノスゴイ,モノスゴイ,4,C1,*,10416506907271851,37895";

    #[test]
    fn the_lexeme_is_the_kanji_form_of_a_kana_spelling() {
        let token = UnidicToken::from_parts("すごい", SUGOI, 0..9);

        assert_eq!(token.lexeme, "凄い");
        assert_eq!(token.lemma_form, "すごい", "the written base form is unchanged");
    }

    #[test]
    fn it_reads_the_lexeme_for_compounds_too() {
        assert_eq!(UnidicToken::from_parts("ものすごい", MONOSUGOI, 0..15).lexeme, "物凄い");
    }

    /// UniDic writes `*` when a field does not apply; the surface stands in, as it
    /// already does for the other derived fields.
    #[test]
    fn a_missing_lexeme_falls_back_to_the_surface() {
        let features = SUGOI.replacen(",凄い,", ",*,", 1);
        assert_eq!(UnidicToken::from_parts("すごい", &features, 0..9).lexeme, "すごい");
    }

    #[test]
    fn a_quoted_field_does_not_shift_the_kana_columns() {
        const DOORI: &str = "名詞,普通名詞,助数詞可能,*,*,*,トオリ,通り,どおり,ドーリ,どおり,ドーリ,和,ト濁,濁音形,*,*,*,\"B1WB2WB3WB4WBjS,B1WB2WB8SjS\",体,ドオリ,ドオリ,ドオリ,トオリ,3,C2,*,7202643009225216,26203";
        assert_eq!(UnidicToken::from_parts("どおり", DOORI, 0..9).surface_hatsuon, "ドオリ");
    }
}
