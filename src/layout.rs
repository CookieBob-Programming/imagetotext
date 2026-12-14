//! Converts Tesseract TSV words into a string with layout-preserving
//! space indentation (a monospace approximation of the image).

use std::collections::BTreeMap;

/// A recognized word including its bounding box (pixels, Tesseract TSV).
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub block: i32,
    pub par: i32,
    pub line: i32,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub text: String,
}

/// Parses Tesseract TSV output. Only rows with `level = 5` are words.
pub fn parse_tsv(tsv: &str) -> Vec<Word> {
    let mut words = Vec::new();

    for raw in tsv.lines() {
        let line = raw.trim_end_matches('\r');
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 {
            continue;
        }
        if f[0].parse::<i32>().unwrap_or(0) != 5 {
            continue;
        }
        let text = f[11].trim().to_string();
        if text.is_empty() {
            continue;
        }
        let num = |i: usize| f[i].parse::<i32>().unwrap_or(0);
        words.push(Word {
            block: num(2),
            par: num(3),
            line: num(4),
            left: num(6),
            top: num(7),
            width: num(8),
            height: num(9),
            text,
        });
    }

    words
}

fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

/// Produces the indented text. Leading spaces match the horizontal position
/// in the image; blank lines represent vertical gaps.
pub fn render(words: &[Word]) -> String {
    if words.is_empty() {
        return String::new();
    }

    // Estimate the average character width and line height from the recognized
    // words – this defines the monospace grid.
    let mut ratios: Vec<f64> = words
        .iter()
        .filter(|w| w.width > 0)
        .map(|w| w.width as f64 / w.text.chars().count().max(1) as f64)
        .collect();
    let char_w = median(&mut ratios).max(1.0);

    let mut heights: Vec<f64> = words
        .iter()
        .filter(|w| w.height > 0)
        .map(|w| w.height as f64)
        .collect();
    let line_h = (median(&mut heights).max(1.0) * 1.15).max(1.0);

    let origin_left = words.iter().map(|w| w.left).min().unwrap_or(0);
    let origin_top = words.iter().map(|w| w.top).min().unwrap_or(0);

    // Tesseract already provides the line membership – more reliable than
    // clustering by y-coordinate alone.
    let mut groups: BTreeMap<(i32, i32, i32), Vec<&Word>> = BTreeMap::new();
    for word in words {
        groups
            .entry((word.block, word.par, word.line))
            .or_default()
            .push(word);
    }

    let mut placed: Vec<(usize, usize, &Word)> = Vec::new();
    let mut row_ends: BTreeMap<usize, usize> = BTreeMap::new();
    let mut max_row = 0usize;
    let mut max_col = 0usize;

    for group in groups.values_mut() {
        group.sort_by_key(|w| w.left);
        let row = (((group[0].top - origin_top) as f64 / line_h).round() as isize).max(0) as usize;

        for word in group.iter() {
            let mut col =
                (((word.left - origin_left) as f64 / char_w).round() as isize).max(0) as usize;

            // Keep at least one blank cell between words on the same line so
            // an imprecise width estimate does not glue words together.
            if let Some(end) = row_ends.get(&row)
                && col <= end + 1
            {
                col = end + 2;
            }
            let len = word.text.chars().count();
            row_ends.insert(row, col + len.saturating_sub(1));

            max_row = max_row.max(row);
            max_col = max_col.max(col + len);
            placed.push((row, col, *word));
        }
    }

    let mut grid = vec![vec![' '; max_col + 1]; max_row + 1];
    for (row, col, word) in placed {
        for (i, ch) in word.text.chars().enumerate() {
            if row < grid.len() && col + i < grid[row].len() {
                grid[row][col + i] = ch;
            }
        }
    }

    let mut lines: Vec<String> = Vec::new();
    let mut previous_empty = false;
    for row in grid {
        let text: String = row.into_iter().collect();
        let text = text.trim_end().to_string();
        if text.is_empty() {
            // Collapse multiple blank lines into one, and never start with one.
            if previous_empty || lines.is_empty() {
                continue;
            }
            previous_empty = true;
        } else {
            previous_empty = false;
        }
        lines.push(text);
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tsv_extracts_words() {
        let tsv = concat!(
            "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n",
            "1\t1\t0\t0\t0\t0\t0\t0\t800\t300\t-1\t\n",
            "5\t1\t1\t1\t1\t1\t10\t20\t40\t20\t95\tHello\n",
            "5\t1\t1\t1\t1\t2\t110\t20\t40\t20\t95\tWorld\n",
        );
        let words = parse_tsv(tsv);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "Hello");
        assert_eq!(words[0].left, 10);
        assert_eq!(words[1].text, "World");
        assert_eq!(words[1].left, 110);
    }

    #[test]
    fn render_preserves_indentation() {
        let words = vec![
            Word {
                block: 1,
                par: 1,
                line: 1,
                left: 0,
                top: 0,
                width: 40,
                height: 20,
                text: "ABCD".into(),
            },
            Word {
                block: 1,
                par: 1,
                line: 2,
                left: 100,
                top: 23,
                width: 40,
                height: 20,
                text: "EFGH".into(),
            },
        ];

        let rendered = render(&words);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "ABCD");
        assert_eq!(lines[1], "          EFGH");
        assert!(!rendered.contains(" \n"));
    }

    #[test]
    fn render_keeps_words_on_one_line_separated() {
        let words = vec![
            Word {
                block: 1,
                par: 1,
                line: 1,
                left: 0,
                top: 0,
                width: 20,
                height: 20,
                text: "Hi".into(),
            },
            Word {
                block: 1,
                par: 1,
                line: 1,
                left: 30,
                top: 0,
                width: 50,
                height: 20,
                text: "there".into(),
            },
        ];
        assert_eq!(render(&words), "Hi there");
    }
}
