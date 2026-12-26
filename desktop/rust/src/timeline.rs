//! Playback-only timing. Corrections live in the profile, never in the user's sidecars.
use crate::store::{digest, lyrics, Song, Store};
use anyhow::{ensure, Result};
use std::collections::BTreeMap;

pub fn stamp(s: &str) -> Option<u64> {
    let (m, s) = s.split_once(':')?;
    let seconds = s.replace(',', ".").parse::<f64>().ok()?;
    if !(0.0..60.).contains(&seconds) {
        return None;
    }
    Some(m.parse::<u32>().ok()? as u64 * 60000 + (seconds * 1000.).round() as u64)
}

#[derive(Default)]
pub struct Line {
    pub start: u64,
    pub text: String,
    marks: Vec<(u64, usize)>,
}
impl Line {
    fn parse(ms: u64, raw: &str) -> Self {
        let mut rest = raw;
        let mut text = String::new();
        let mut marks = vec![];
        while let Some((before, after)) = rest.split_once('<') {
            let Some((tag, tail)) = after.split_once('>') else {
                break;
            };
            let Some(time) = stamp(tag) else { break };
            text.push_str(before);
            marks.push((time, text.len()));
            rest = tail;
        }
        text.push_str(rest);
        Self {
            start: ms,
            text,
            marks,
        }
    }
    // Use Enhanced LRC boundaries where available, interpolate only between anchors.
    pub fn fill(&self, at: u64, end: u64, source: u64) -> usize {
        let local = at.saturating_sub(self.start);
        let mut left = (0, 0);
        let mut right = (
            end.saturating_sub(self.start).clamp(1, 12000),
            self.text.len(),
        );
        for &(ms, byte) in &self.marks {
            let t = ms.saturating_sub(source);
            if t > local {
                right = (t, byte);
                break;
            }
            left = (t, byte);
        }
        let span = &self.text[left.1..right.1];
        let ratio = (local.saturating_sub(left.0) as f64
            / right.0.saturating_sub(left.0).max(1) as f64)
            .min(1.);
        let count = (span.chars().count() as f64 * ratio).ceil() as usize;
        left.1 + span.char_indices().nth(count).map_or(span.len(), |v| v.0)
    }
}
#[derive(Default)]
pub struct Timeline {
    pub rows: Vec<Line>,
    pub base: Vec<u64>,
    pub estimated: bool,
    pub anchors: BTreeMap<usize, u64>,
    key: String,
    duration: u64,
}
impl Timeline {
    pub fn read(song: &Song, store: &Store) -> Self {
        let lines = lyrics(&song.path);
        let key = format!(
            "timing-{}.json",
            digest(format!("{}:{:?}", song.id, lines).as_bytes())
        );
        let mut t = Self::new(lines, song.ms);
        t.key = key;
        if let Ok(v) = store.get(&t.key) {
            if let Ok(anchors) = serde_json::from_value(v) {
                let _ = t.apply(anchors);
            }
        }
        t
    }
    fn new(lines: Vec<(u64, String)>, duration: u64) -> Self {
        let estimated = !lines.iter().any(|(ms, _)| *ms != 0);
        let mut rows: Vec<_> = lines
            .into_iter()
            .map(|(ms, t)| Line::parse(ms, &t))
            .filter(|r| !r.text.trim().is_empty())
            .collect();
        if estimated {
            let weight = |s: &str| {
                s.chars()
                    .filter(|c| c.is_alphanumeric())
                    .count()
                    .clamp(5, 70) as f64
                    + 15.
            };
            let total: f64 = rows.iter().map(|l| weight(&l.text)).sum();
            let mut passed = 0.;
            for line in &mut rows {
                line.start = (duration as f64 * (0.05 + 0.91 * passed / total)) as u64;
                passed += weight(&line.text);
            }
        }
        let base = rows.iter().map(|r| r.start).collect();
        Self {
            rows,
            base,
            estimated,
            duration,
            ..Default::default()
        }
    }
    fn apply(&mut self, anchors: BTreeMap<usize, u64>) -> Result<()> {
        let mut prev = None;
        for (&i, &ms) in &anchors {
            ensure!(
                i < self.rows.len() && ms < self.duration && prev.is_none_or(|t| t < ms),
                "Время строки должно быть между соседними отметками"
            );
            prev = Some(ms);
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            let left = anchors.range(..=i).next_back();
            let right = anchors.range(i..).next();
            row.start = match (left, right) {
                (Some((&a, &x)), Some((&b, &y))) if a != b => {
                    let ratio = if self.base[b] > self.base[a] {
                        (self.base[i] - self.base[a]) as f64 / (self.base[b] - self.base[a]) as f64
                    } else {
                        (i - a) as f64 / (b - a) as f64
                    };
                    x + ((y - x) as f64 * ratio) as u64
                }
                (Some((&a, &x)), _) => x
                    .saturating_add(self.base[i] - self.base[a])
                    .min(self.duration.saturating_sub(1)),
                (_, Some((&b, &y))) => y.saturating_sub(self.base[b] - self.base[i]),
                _ => self.base[i],
            }
        }
        self.anchors = anchors;
        Ok(())
    }
    pub fn mark(&mut self, store: &Store, at: Option<(usize, u64)>) -> Result<()> {
        let old = self.anchors.clone();
        let mut next = old.clone();
        if let Some((index, ms)) = at {
            next.insert(index, ms);
        } else {
            next.clear()
        }
        self.apply(next)?;
        if let Err(e) = store.put(&self.key, &serde_json::to_value(&self.anchors)?) {
            self.apply(old)?;
            return Err(e);
        }
        Ok(())
    }
    pub fn active(&self, ms: u64) -> Option<usize> {
        self.rows.partition_point(|r| r.start <= ms).checked_sub(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precision() {
        let l = Line::parse(1000, "<00:01.00>Один <00:02.00>два");
        assert_eq!(l.text, "Один два");
        assert_eq!(&l.text[..l.fill(2000, 3000, 1000)], "Один ");
        assert_eq!(stamp("00:01,25"), Some(1250));
        assert_eq!(stamp("00:NaN"), None);
    }
    #[test]
    fn persisted_marks_and_reset() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = Store::at(root.path().to_owned())?;
        let song = Song {
            id: "42".into(),
            ms: 15000,
            path: root.path().join("test.mp3"),
            ..Default::default()
        };
        let path = song.path.with_extension("txt");
        let input = "Раз\nДва\nТри";
        std::fs::write(&path, input)?;
        let mut t = Timeline::read(&song, &store);
        let base = t.base.clone();
        t.mark(&store, Some((1, 6000)))?;
        let mut again = Timeline::read(&song, &store);
        assert_eq!(again.rows[1].start, 6000);
        again.mark(&store, None)?;
        assert_eq!(Timeline::read(&song, &store).rows[1].start, base[1]);
        assert_eq!(std::fs::read_to_string(path)?, input);
        Ok(())
    }
    #[test]
    fn alignment() {
        let mut t = Timeline::new(
            vec![(0, "a".into()), (0, "b".into()), (0, "c".into())],
            30000,
        );
        assert!(t.estimated);
        assert_eq!(t.active(0), None);
        t.apply(BTreeMap::from([(0, 3000), (2, 17000)])).unwrap();
        assert_eq!(t.rows[1].start, 10000);
        assert_eq!(t.active(16999), Some(1));
        assert!(t.apply(BTreeMap::from([(0, 4000), (2, 500)])).is_err());
        assert_eq!(t.active(3000), Some(0));
    }
}
