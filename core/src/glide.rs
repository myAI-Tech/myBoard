//! Swipe typing: slide one finger across the letters and lift, and the word whose shape the
//! slide follows is typed.
//!
//! How it matches, in three steps (pure, and all on the device: the word list is built in, and
//! nothing about the slide or the word goes anywhere but the computer it's typed on):
//!
//! 1. **Ends.** The slide starts on (or near) the word's first letter and ends on its last, so
//!    only words starting and ending on the letters within [`END_REACH`] of those ends are
//!    tried.
//! 2. **Shape.** Each of those words is drawn as the line through its letters' centres (a
//!    doubled letter counts once: "hello" is h, e, l, o). The slide and that line are each
//!    cut into [`SAMPLES`] evenly spaced points, and the score is how far apart matching
//!    points are on average, in key widths, with how far the slide starts and ends from the
//!    word's first and last letters counting extra ([`ENDS`]): a slide that follows the
//!    word's line closely scores near 0.
//! 3. **Commonness.** Common words win a near tie: the word's place in the list (most used
//!    first) adds a little ([`COMMON`]).
//!
//! The list (`style/words/en.txt`, its source and licence in `style/words/README.md`) holds
//! about 19,000 English words.

use crate::geometry::Point;

/// Points each line is cut into for comparing.
const SAMPLES: usize = 24;
/// How far, in key widths, a slide's end may be from a letter's centre for that letter to
/// count as where the word starts or ends.
const END_REACH: f64 = 1.1;
/// How much more the slide's two ends count than any other point along it.
const ENDS: f64 = 0.5;
/// What being further down the list costs, per doubling of its place, in key widths.
const COMMON: f64 = 0.03;
/// Worse than this (mean key widths off the word's line) and it isn't that word.
const WORST: f64 = 0.9;

/// The built-in English word list, most used first.
pub fn english() -> Words {
    Words::parse(include_str!("../../style/words/en.txt"))
}

/// Words, most used first.
#[derive(Debug, Clone, PartialEq)]
pub struct Words(Vec<String>);

impl Words {
    /// One word a line, most used first; blank lines and anything but a to z are skipped.
    pub fn parse(text: &str) -> Words {
        Words(
            text.lines()
                .map(str::trim)
                .filter(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase()))
                .map(String::from)
                .collect(),
        )
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The words a slide could be, best first (at most `most`): `path` is the finger's track,
/// `letters` each letter key's centre on the screen, `pitch` a key's width. Empty if the
/// slide is no word in `words`.
pub fn decode(path: &[Point], letters: &[(char, Point)], pitch: f64, words: &Words, most: usize) -> Vec<String> {
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else { return Vec::new() };
    if pitch <= 0.0 || letters.is_empty() {
        return Vec::new();
    }
    let centre = |c: char| letters.iter().find(|(l, _)| *l == c).map(|(_, p)| *p);
    let near = |p: Point| -> Vec<char> {
        letters.iter().filter(|(_, at)| at.distance(p) <= pitch * END_REACH).map(|(c, _)| *c).collect()
    };
    let (starts, ends) = (near(first), near(last));
    let slide = resample(path);
    let mut scored: Vec<(f64, &str)> = words
        .0
        .iter()
        .enumerate()
        .filter(|(_, w)| w.len() >= 2)
        .filter(|(_, w)| w.chars().next().is_some_and(|c| starts.contains(&c)))
        .filter(|(_, w)| w.chars().last().is_some_and(|c| ends.contains(&c)))
        .filter_map(|(rank, w)| {
            // The word's line: its letters' centres, a doubled letter once.
            let mut line: Vec<Point> = Vec::with_capacity(w.len());
            for c in w.chars() {
                let p = centre(c)?;
                if line.last() != Some(&p) {
                    line.push(p);
                }
            }
            let along = slide.iter().zip(resample(&line)).map(|(a, b)| a.distance(b)).sum::<f64>() / SAMPLES as f64;
            // Where a finger starts and lifts is the surest part of a slide: those count extra.
            let ends = first.distance(line[0]) + last.distance(*line.last()?);
            let off = (along + ENDS * ends) / pitch;
            (off <= WORST).then(|| (off + COMMON * (1.0 + rank as f64).log2(), w.as_str()))
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    scored.into_iter().take(most).map(|(_, w)| w.to_string()).collect()
}

/// `line` as [`SAMPLES`] points evenly spaced along it, first to last (all the same point if
/// it doesn't go anywhere).
fn resample(line: &[Point]) -> Vec<Point> {
    let Some(&first) = line.first() else { return Vec::new() };
    let lengths: Vec<f64> = line.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f64 = lengths.iter().sum();
    if total <= 0.0 {
        return vec![first; SAMPLES];
    }
    let (mut out, mut seg, mut before) = (Vec::with_capacity(SAMPLES), 0, 0.0);
    for i in 0..SAMPLES {
        let at = total * i as f64 / (SAMPLES - 1) as f64;
        // Along to the segment this distance falls in.
        while seg + 1 < lengths.len() && before + lengths[seg] < at {
            before += lengths[seg];
            seg += 1;
        }
        let (a, b) = (line[seg], line[seg + 1]);
        let t = if lengths[seg] > 0.0 { ((at - before) / lengths[seg]).clamp(0.0, 1.0) } else { 0.0 };
        out.push(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain QWERTY, keys 40 points wide, rows staggered as on a phone.
    fn qwerty() -> Vec<(char, Point)> {
        let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        rows.iter()
            .enumerate()
            .flat_map(|(r, row)| {
                row.chars().enumerate().map(move |(i, c)| {
                    (c, Point::new(20.0 + i as f64 * 40.0 + r as f64 * 20.0, 20.0 + r as f64 * 40.0))
                })
            })
            .collect()
    }

    /// A slide through `word`'s letters as a finger makes it: a sample every few points,
    /// each stretch bowing off the straight line by up to a quarter of a key, alternately
    /// one way and the other, and ending a little off the last letter's centre.
    fn slide(word: &str, keys: &[(char, Point)]) -> Vec<Point> {
        let at = |c| keys.iter().find(|(l, _)| *l == c).unwrap().1;
        let mut centres: Vec<Point> = word.chars().map(at).collect();
        centres.dedup();
        let mut path = Vec::new();
        for (i, w) in centres.windows(2).enumerate() {
            let side = if i % 2 == 0 { 10.0 } else { -10.0 };
            for s in 0..8 {
                let t = s as f64 / 8.0;
                let bow = (t * std::f64::consts::PI).sin() * side;
                path.push(Point::new(w[0].x + (w[1].x - w[0].x) * t, w[0].y + (w[1].y - w[0].y) * t + bow));
            }
        }
        let end = *centres.last().unwrap();
        path.push(Point::new(end.x + 6.0, end.y - 5.0));
        path
    }

    #[test]
    fn a_slide_through_a_words_letters_types_that_word() {
        let (keys, words) = (qwerty(), english());
        assert!(words.len() > 15_000, "the built-in list");
        for word in ["the", "hello", "keyboard", "typing", "quick", "world", "phone", "private", "thanks"] {
            let found = decode(&slide(word, &keys), &keys, 40.0, &words, 3);
            assert_eq!(found.first().map(String::as_str), Some(word), "{word}: {found:?}");
        }
    }

    #[test]
    fn a_slide_that_is_no_word_types_nothing() {
        let keys = qwerty();
        let words = Words::parse("hello\nworld\n");
        // From q down to m: neither word starts or ends there.
        assert!(decode(&slide("qm", &keys), &keys, 40.0, &words, 3).is_empty());
        assert!(decode(&[], &keys, 40.0, &words, 3).is_empty());
    }

    #[test]
    fn the_list_is_plain_lowercase_words_only() {
        let words = Words::parse("the\nOK\n\ncafé\nof\n");
        assert_eq!(words, Words(vec!["the".into(), "of".into()]));
    }
}
