use wana_kana::IsJapaneseStr;

use super::unidic_tags::UnidicTag;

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
    /// `features` is a UniDic row. Its columns:
    /// <https://gist.github.com/masayu-a/e3eee0637c07d4019ec9>
    pub fn from_parts(surface: &str, features: &str, span: std::ops::Range<usize>) -> Self {
        let fields = split_features(features);
        let column = |at: usize| fields.get(at).copied().unwrap_or("*");
        let or_surface = |s: &str| if s == "*" { surface } else { s }.to_string();
        // The kana columns spell readings the way dictionaries do (は, を, 気づく's づ);
        // pron spells them as spoken (ワ, オ, ズ) and covers entries without kana.
        let spelled = |kana: usize, pron: usize| {
            or_surface(column(if column(kana).is_kana() { kana } else { pron }))
        };
        let pos1 = column(0);
        let (lexeme_reading, lexeme) = (or_surface(column(6)), or_surface(column(7)));
        let mut lemma_form = or_surface(column(10));
        let surface_hatsuon = spelled(20, 9);
        let mut lemma_hatsuon = spelled(21, 11);
        // UniDic files 信じる/感じる under the literary 信ずる/感ずる; a じ-stem is the
        // modern verb.
        if pos1 == "動詞"
            && ["ジ", "ジル", "ジレ", "ジロ"].iter().any(|e| surface_hatsuon.ends_with(e))
        {
            if let (Some(form), Some(reading)) =
                (lemma_form.strip_suffix("ずる"), lemma_hatsuon.strip_suffix("ズル"))
            {
                (lemma_form, lemma_hatsuon) = (format!("{form}じる"), format!("{reading}ジル"));
            }
        }

        UnidicToken {
            surface: surface.to_string(),
            pos1: pos1.into(),
            pos2: column(1).into(),
            pos3: column(2).into(),
            pos4: column(3).into(),
            conjugation_type: column(4).into(),
            conjugation_form: column(5).into(),
            surface_hatsuon,
            lemma_form,
            lemma_hatsuon,
            lexeme,
            lexeme_reading,
            foreign: column(12) == "外",
            start_byte: span.start,
            end_byte: span.end,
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
