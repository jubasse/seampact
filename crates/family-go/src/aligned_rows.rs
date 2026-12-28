//! Rows of text in columns, as `gofmt` aligns the fields of a struct, constants and keyed values.

/// The cells of one line. The last one is never padded, so a row of one cell ends the columns around it.
pub(crate) type Row = Vec<String>;

/// The line of each of `rows`: a cell is as wide as the widest of its column among the consecutive rows that have
/// another cell after it.
pub(crate) fn aligned_rows(mut rows: Vec<Row>) -> Vec<String> {
    let most_cells = rows.iter().map(Vec::len).max().unwrap_or_default();

    for column in 0..most_cells {
        let is_padded = |row: &Row| row.len() > column + 1;

        for block in rows.chunk_by_mut(|row, next| is_padded(row) == is_padded(next)) {
            pad_column(block, column);
        }
    }

    rows.into_iter().map(|cells| cells.concat()).collect()
}

fn pad_column(block: &mut [Row], column: usize) {
    let width = block
        .iter()
        .filter_map(|row| row.get(column))
        .map(|cell| cell.chars().count())
        .max()
        .unwrap_or_default();

    for row in block {
        if row.len() <= column + 1 {
            continue;
        }

        if let Some(cell) = row.get_mut(column) {
            let missing = width - cell.chars().count();

            cell.push_str(&" ".repeat(missing + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_without_a_column_ends_it() {
        let rows = [
            vec!["ID", "string", "`a`"],
            vec!["Été", "bool"],
            vec!["Longer", "int64", "`b`"],
            vec!["// Alone."],
            vec!["X", "any"],
        ];
        let rows = rows
            .into_iter()
            .map(|row| row.into_iter().map(str::to_owned).collect())
            .collect();

        assert_eq!(
            aligned_rows(rows),
            [
                "ID     string `a`",
                "Été    bool",
                "Longer int64 `b`",
                "// Alone.",
                "X any",
            ]
        );
    }
}
