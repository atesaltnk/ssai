//! Recover aligned numeric tables when Windows returns one line per cell,
//! an entire row, or the columns in reading order. Keep ordinary OCR verbatim.
use crate::paint::R;

pub(super) struct Cell {
    line: usize,
    area: R,
    text: String,
}

impl Cell {
    fn mid_y(&self) -> i32 {
        self.area.y + self.area.h / 2
    }

    fn numeric(&self) -> bool {
        self.text
            .trim_start_matches(['+', '-', '−', '(', '$', '€', '₺', '%', ' '])
            .starts_with(|c: char| c.is_ascii_digit())
    }
}

pub(super) fn split_line(cells: &mut Vec<Cell>, line: usize, text: &str, words: Vec<(R, String)>) {
    // All parts of one native line must end up in the same row. In particular,
    // a short punctuation mark must never be consumed by a different table.
    let top = words.iter().map(|(r, _)| r.y).min().unwrap();
    let bottom = words.iter().map(|(r, _)| r.bottom()).max().unwrap();
    let split = text.split(' ').eq(words.iter().map(|(_, s)| s.as_str()))
        && words.windows(2).all(|pair| pair[0].0.x <= pair[1].0.x);
    for (mut area, word) in words {
        area.y = top;
        area.h = bottom - top;
        if let Some(last) = cells.last_mut().filter(|c| c.line == line) {
            let gap = area.x - last.area.right();
            if !split || gap * 4 < 5 * area.h {
                let right = last.area.right().max(area.right());
                last.area.x = last.area.x.min(area.x);
                last.area.w = right - last.area.x;
                last.text.push(' ');
                last.text.push_str(&word);
                continue;
            }
        }
        cells.push(Cell {
            line,
            area,
            text: word,
        });
    }
    if !split {
        // Preserve the recognizer's punctuation and spacing inside a cell.
        cells.last_mut().unwrap().text = text.to_owned();
    }
}

pub(super) fn arrange(source: &mut Vec<String>, mut cells: Vec<Cell>) {
    if cells.len() < 4 {
        return;
    }
    cells.sort_by_key(Cell::mid_y);
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for cell in cells {
        if let Some(row) = rows.last_mut() {
            let first = &row[0];
            if 2 * (cell.mid_y() - first.mid_y()) <= cell.area.h.max(first.area.h) {
                row.push(cell);
                continue;
            }
        }
        rows.push(vec![cell]);
    }
    let mut start = 0;
    for i in 0..rows.len() {
        let row = &mut rows[i];
        row.sort_by_key(|c| c.area.x);
        let separated = row.len() >= 2
            && row.windows(2).all(|pair| {
                pair[1].area.x - pair[0].area.right() >= pair[0].area.h.min(pair[1].area.h)
            });
        if !separated {
            rewrite(source, &rows[start..i]);
            start = i + 1;
        } else if i > start {
            let (a, b) = (&rows[i - 1][0], &rows[i][0]);
            if b.mid_y() - a.mid_y() > 4 * a.area.h.max(b.area.h) {
                rewrite(source, &rows[start..i]);
                start = i;
            }
        }
    }
    rewrite(source, &rows[start..]);
    source.retain(|line| !line.is_empty());
}

fn rewrite(source: &mut [String], rows: &[Vec<Cell>]) {
    if rows
        .iter()
        .filter(|row| row.iter().any(Cell::numeric))
        .count()
        < 2
    {
        return;
    }
    // Cells in a column overlap horizontally even when numbers are right
    // aligned and headers are centered. Never shift a value over an empty cell.
    let mut by_x: Vec<_> = rows.iter().flatten().collect();
    by_x.sort_by_key(|c| c.area.x);
    let mut columns: Vec<(i32, usize)> = Vec::new();
    for cell in &by_x {
        if let Some((right, count)) = columns.last_mut() {
            if cell.area.x <= *right + cell.area.h / 3 {
                *right = (*right).max(cell.area.right());
                *count += 1;
                continue;
            }
        }
        columns.push((cell.area.right(), 1));
    }
    if columns.len() < 2
        || columns.len() * rows.len() > by_x.len() * 2
        || columns.iter().any(|&(_, n)| n < 2 || n > rows.len())
    {
        return;
    }
    let mut indices: Vec<_> = by_x.iter().map(|c| c.line).collect();
    indices.sort_unstable();
    indices.dedup();
    let first = indices[0];
    if indices.last().unwrap() + 1 != first + indices.len() {
        return; // Another text block is interleaved in Windows reading order.
    }
    let mut output = Vec::new();
    for row in rows {
        let mut values = vec![""; columns.len()];
        for cell in row {
            let index = columns.partition_point(|&(right, _)| right < cell.area.x);
            if !values[index].is_empty() {
                return; // Overlapping columns or a spanning header.
            }
            values[index] = &cell.text;
        }
        output.push(values.join("\t"));
    }
    source[first] = output.join("\n");
    for &i in &indices[1..] {
        source[i].clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::r;

    fn read(lines: &[&[(i32, i32, &str)]]) -> String {
        let mut cells = Vec::new();
        let mut source = Vec::new();
        for line in lines {
            let text = line
                .iter()
                .map(|&(_, _, s)| s)
                .collect::<Vec<_>>()
                .join(" ");
            let words = line
                .iter()
                .map(|&(x, y, s)| (r(x, y, 6 * s.chars().count() as i32, 12), s.to_owned()))
                .collect();
            split_line(&mut cells, source.len(), &text, words);
            source.push(text);
        }
        arrange(&mut source, cells);
        source.join("\n")
    }

    #[test]
    fn column_first_ocr_keeps_blank_cells_zero_and_signed_decimals_distinct() {
        let result = read(&[
            &[(0, 0, "Balance")],
            &[(0, 30, "Item")],
            &[(0, 54, "A")],
            &[(0, 78, "B")],
            &[(0, 102, "C")],
            &[(90, 30, "Jan")],
            &[(84, 53, "−2,5")],
            &[(102, 103, "0")],
            &[(180, 30, "Feb")],
            &[(192, 55, "3")],
            &[(186, 78, "12")],
            &[(0, 135, "Total?")],
        ]);
        assert_eq!(
            result,
            "Balance\nItem\tJan\tFeb\nA\t−2,5\t3\nB\t\t12\nC\t0\t\nTotal?"
        );
    }

    #[test]
    fn multiple_words_and_whole_rows_keep_their_columns() {
        let result = read(&[
            &[(0, 0, "City"), (108, 0, "Net"), (131, 0, "sales")],
            &[(0, 23, "New"), (23, 23, "York"), (146, 24, "12")],
            &[(0, 48, "Paris"), (152, 48, "8")],
        ]);
        assert_eq!(result, "City\tNet sales\nNew York\t12\nParis\t8");
    }

    #[test]
    fn uncertain_columns_and_interleaved_captions_preserve_native_order() {
        assert_eq!(
            read(&[
                &[(0, 0, "One"), (90, 0, "two")],
                &[(0, 20, "Three"), (90, 20, "four")]
            ]),
            "One two\nThree four"
        );
        assert_eq!(
            read(&[
                &[(0, 0, "A"), (90, 0, "1")],
                &[(0, 20, "B"), (150, 20, "2")]
            ]),
            "A 1\nB 2"
        );
        assert_eq!(
            read(&[
                &[(0, 0, "A")],
                &[(0, 20, "B")],
                &[(0, 60, "Caption")],
                &[(90, 0, "1")],
                &[(90, 20, "2")]
            ]),
            "A\nB\nCaption\n1\n2"
        );
    }
}
