//! Reading a workbook: the one a zip holds, a sheet it cannot be, and what
//! a cell leaves out or escapes.

use super::*;

#[test]
fn a_zip_is_read_for_its_largest_workbook() {
    let data = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(&CONCISED_HEADER, &BALE)],
    ));
    let notes = workbook(&[vec!["欄位名稱", "說明"], vec!["字詞名", "字詞名稱"]]);
    let bytes = zipped(&[
        ("dict_revised_2015_20260929_欄位說明.xlsx", &notes),
        ("dict_concised_2014_20260929.xlsx", &data),
    ]);
    let dictionary = imported("dict_concised_2014_20260929.zip", &bytes);
    assert_eq!(dictionary.look_up("罷了").len(), 1);
}

#[test]
fn a_sheet_that_is_none_of_the_three_is_refused() {
    let bytes = workbook(&[
        vec!["單字", "部首", "注音", "解釋"],
        vec!["漂", "水", "ㄆㄧㄠ", "浮在水面上。"],
    ]);
    let error = Dictionary::import(
        &[Named {
            name: "dict_mini_2019_20260929.xlsx",
            bytes: &bytes,
        }],
        None,
    )
    .expect_err("the 小字典 is not read");
    let Error::Unsupported(reason) = error else {
        panic!("not refused as unsupported: {error}");
    };
    assert!(
        reason.contains(CONCISED) && reason.contains(IDIOMS),
        "{reason}"
    );
}

#[test]
fn a_cell_left_out_reads_as_empty() {
    let bytes = workbook(&rows_of(
        &CONCISED_HEADER,
        vec![row(
            &CONCISED_HEADER,
            &[("字詞名", "八"), ("釋義", "數目。")],
        )],
    ));
    let dictionary = imported("c.xlsx", &bytes);
    assert_eq!(dictionary.look_up("八")[0].reading(), None);
    assert_eq!(drawn(&dictionary, "八"), [(0, "數目。".to_owned())]);
}

#[test]
fn an_escape_is_undone_only_where_it_is_one() {
    assert_eq!(sheet::unescaped("a_x000D_b"), "a\rb");
    assert_eq!(sheet::unescaped("_x005F_x000D_"), "_x000D_");
    assert_eq!(sheet::unescaped("_xZZ_ and _x€€_"), "_xZZ_ and _x€€_");
}
