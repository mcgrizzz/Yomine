//! ASS has no furigana of its own, so files draw it as separate lines placed over the text.
//! This finds the kanji each one was drawn over.

use std::{
    collections::HashMap,
    ops::Range,
    sync::LazyLock,
};

use regex::Regex;
use rsubs_lib::{
    SSAEvent,
    SSAStyle,
    SSA,
};

use crate::{
    core::given_readings::{
        is_base_kanji,
        is_base_letter,
        is_reading,
        BASE,
        END,
        READING,
    },
    dictionary::jmdict_lexicon,
};

/// How far off its kanji a reading may be drawn, in characters.
const REACH: f32 = 0.75;

struct Glyph {
    at: usize,
    c: char,
    /// In full-width characters from the start of the row.
    left: f32,
    width: f32,
}

struct Row {
    event: usize,
    glyphs: Vec<Glyph>,
    width: f32,
    /// Where the row's anchor is: 0 its left edge, 0.5 its middle, 1 its right edge.
    anchor: f32,
    x: f32,
    y: f32,
    size: f32,
    /// Pixels a full-width character takes if the font has no padding.
    advance: f32,
}

impl Row {
    fn left(&self, advance: f32) -> f32 {
        self.x - self.width * self.anchor * advance
    }

    fn bases(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let base = |glyph: &Glyph| is_base_kanji(glyph.c) || is_base_letter(glyph.c);
        (0..self.glyphs.len()).flat_map(move |from| {
            let run = self.glyphs[from..].iter().take_while(|g| base(g)).count();
            (1..=run).map(move |len| from..from + len)
        })
    }

    /// How far off the glyphs the reading is drawn, in characters.
    fn off(&self, base: &Range<usize>, ruby: &Row, scale: f32) -> f32 {
        let advance = self.advance * scale;
        let (first, last) = (&self.glyphs[base.start], &self.glyphs[base.end - 1]);
        let left = self.left(advance) + first.left * advance;
        let middle = (left + self.left(advance) + (last.left + last.width) * advance) / 2.0;
        let ruby_left = ruby.left(ruby.advance * scale);
        let off = (ruby_left + ruby.width * ruby.advance * scale / 2.0 - middle).abs();
        let off = if ruby.anchor == 0.0 { off.min((ruby_left - left).abs()) } else { off };
        off / advance
    }

    fn nearest(&self, ruby: &Row, scale: f32) -> f32 {
        self.bases().map(|base| self.off(&base, ruby, scale)).fold(f32::INFINITY, f32::min)
    }

    fn text(&self) -> String {
        self.glyphs.iter().map(|glyph| glyph.c).collect()
    }
}

fn number(text: &str, tag: &Regex) -> Option<Vec<f32>> {
    tag.captures(text)?.iter().skip(1).flatten().map(|m| m.as_str().parse().ok()).collect()
}

fn glyph_width(c: char) -> f32 {
    if c.is_ascii() || matches!(c, '\u{A0}' | '\u{FF61}'..='\u{FF9F}') {
        0.5
    } else {
        1.0
    }
}

fn rows(ssa: &SSA, index: usize, event: &SSAEvent, style: &SSAStyle) -> Vec<Row> {
    static POS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:pos|move)\(\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)").expect("pos regex")
    });
    static ALIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\an([1-9])").expect("alignment regex"));
    static SIZE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\fs(\d+(?:\.\d+)?)").expect("font size regex"));

    let mut lines: Vec<Vec<Glyph>> = vec![Vec::new()];
    let mut chars = event.text.char_indices().peekable();
    let mut tagged = false;
    while let Some((at, c)) = chars.next() {
        match (c, chars.peek().map(|&(_, next)| next)) {
            ('{', _) => tagged = true,
            ('}', _) if tagged => tagged = false,
            _ if tagged => {}
            ('\\', Some('N' | 'n')) => {
                chars.next();
                lines.push(Vec::new());
            }
            _ => {
                let hard_space = c == '\\' && chars.next_if(|&(_, next)| next == 'h').is_some();
                let c = if hard_space { '\u{A0}' } else { c };
                let line = lines.last_mut().expect("a first line");
                let left = line.last().map_or(0.0, |glyph| glyph.left + glyph.width);
                line.push(Glyph { at, c, left, width: glyph_width(c) });
            }
        }
    }
    while lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }

    let align = number(&event.text, &ALIGN).map_or(style.alignment as u8, |n| n[0] as u8);
    let anchor = f32::from((align - 1) % 3) / 2.0;
    let from_bottom = 1.0 - f32::from((align - 1) / 3) / 2.0;
    let size = number(&event.text, &SIZE).map_or(style.fontsize, |n| n[0]);
    let (width, height) =
        (ssa.info.play_res_x.unwrap_or(384) as f32, ssa.info.play_res_y.unwrap_or(288) as f32);
    let margin = |own: f32, style: f32| if own == 0.0 { style } else { own };
    let (left, right) =
        (margin(event.margin_l, style.margin_l), width - margin(event.margin_r, style.margin_r));
    let edge = margin(event.margin_v, style.margin_v);
    let (x, y) = number(&event.text, &POS).map_or_else(
        || (left + (right - left) * anchor, edge + (height - 2.0 * edge) * from_bottom),
        |pos| (pos[0], pos[1]),
    );
    let top = y - lines.len() as f32 * size * from_bottom;
    lines
        .into_iter()
        .enumerate()
        .map(|(i, glyphs)| Row {
            event: index,
            width: glyphs.last().map_or(0.0, |glyph| glyph.left + glyph.width),
            glyphs,
            anchor,
            x,
            y: top + (i as f32 + 0.5) * size,
            size,
            advance: size * style.scale_x / 100.0 + style.spacing,
        })
        .filter(|row| !row.glyphs.is_empty())
        .collect()
}

/// 0 when a dictionary has these kanji read so, more the less the reading fits their number.
fn unlikely(row: &Row, base: &Range<usize>, reading: &str) -> f32 {
    let written = |to: usize| row.glyphs[base.start..to].iter().map(|g| g.c).collect::<String>();
    let mut okurigana = String::new();
    for to in base.end..=row.glyphs.len().min(base.end + 3) {
        if to > base.end {
            match row.glyphs[to - 1].c {
                c @ 'ぁ'..='ゖ' => okurigana.push(c),
                _ => break,
            }
        }
        let read = format!("{reading}{okurigana}");
        if jmdict_lexicon::readings(&written(to)).iter().any(|r| *r == read) {
            return 0.0;
        }
    }
    let (kanji, kana) = (base.len() as f32, reading.chars().count() as f32);
    0.5 + 0.1 * (kana - 3.0 * kanji).max(kanji - kana).max(0.0)
}

struct Placed {
    event: usize,
    bytes: Range<usize>,
    reading: String,
}

/// Writes the readings drawn in `ruby` styles into the lines they were drawn over.
pub(super) fn mark_drawn_readings(ssa: &mut SSA, is_ruby: impl Fn(&str) -> bool) {
    if !ssa.events.iter().any(|event| is_ruby(&event.style)) {
        return;
    }
    let styles: HashMap<&str, &SSAStyle> =
        ssa.styles.iter().map(|style| (style.name.as_str(), style)).collect();
    let mut drawn: Vec<Row> = Vec::new();
    let mut lines_at: HashMap<_, Vec<Row>> = HashMap::new();
    for (i, event) in ssa.events.iter().enumerate() {
        let Some(style) = styles.get(event.style.as_str()) else { continue };
        let rows = rows(ssa, i, event, style);
        if is_ruby(&event.style) {
            drawn.extend(rows.into_iter().filter(|row| is_reading(&row.text())));
        } else {
            lines_at.entry((event.start, event.end)).or_default().extend(rows);
        }
    }
    let pairs: Vec<(&Row, &[Row])> = drawn
        .iter()
        .filter_map(|ruby| {
            let event = &ssa.events[ruby.event];
            Some((ruby, lines_at.get(&(event.start, event.end))?.as_slice()))
        })
        .collect();

    // Fonts pad their characters differently, and the readings show by how much.
    let style_of = |row: &Row| ssa.events[row.event].style.as_str();
    let mut scales: HashMap<&str, f32> = HashMap::new();
    for style in pairs.iter().flat_map(|(_, rows)| rows.iter().map(style_of)) {
        if scales.contains_key(style) {
            continue;
        }
        let misfit = |scale: f32| {
            let off = pairs.iter().map(|(ruby, rows)| {
                let rows = rows.iter().filter(|row| style_of(row) == style);
                rows.map(|row| row.nearest(ruby, scale)).fold(1.0, f32::min)
            });
            off.sum::<f32>() + (scale - 1.0).abs()
        };
        let best = (50..=150)
            .map(|percent| percent as f32 / 100.0)
            .map(|scale| (misfit(scale), scale))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        scales.insert(style, best.map_or(1.0, |(_, scale)| scale));
    }

    let mut placed: Vec<(f32, Placed)> = Vec::new();
    for (ruby, rows) in &pairs {
        let reading = ruby.text();
        let apart = |row: &Row| {
            let below = row.y - ruby.y;
            if below > 0.0 {
                below
            } else {
                -2.5 * below
            }
        };
        let row = rows
            .iter()
            .filter(|row| row.nearest(ruby, scales[style_of(row)]) < REACH)
            .min_by(|a, b| apart(a).total_cmp(&apart(b)));
        let Some(row) = row.filter(|row| apart(row) < 6.0 * row.size) else { continue };
        let base = row
            .bases()
            .map(|base| (row.off(&base, ruby, scales[style_of(row)]), base))
            .filter(|(off, _)| *off < REACH)
            .map(|(off, base)| (off + unlikely(row, &base, &reading), base))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, base)) = base {
            let last = &row.glyphs[base.end - 1];
            let bytes = row.glyphs[base.start].at..last.at + last.c.len_utf8();
            placed.push((ruby.x, Placed { event: row.event, bytes, reading }));
        }
    }
    placed.sort_by(|(x, a), (y, b)| {
        (a.event, a.bytes.start).cmp(&(b.event, b.bytes.start)).then(x.total_cmp(y))
    });
    let mut kept: Vec<Placed> = Vec::new();
    for (_, next) in placed {
        match kept.last_mut() {
            Some(last) if last.event == next.event && last.bytes.end > next.bytes.start => {
                // Madoka draws the り of 理(ことわり) twice.
                if !last.reading.ends_with(&next.reading) {
                    last.reading.push_str(&next.reading);
                    last.bytes.end = last.bytes.end.max(next.bytes.end);
                }
            }
            _ => kept.push(next),
        }
    }
    for Placed { event, bytes, reading } in kept.into_iter().rev() {
        let text = &mut ssa.events[event].text;
        text.insert_str(bytes.end, &format!("{READING}{reading}{END}"));
        text.insert(bytes.start, BASE);
    }
}
