use super::*;
use crate::dictionary::entry::EntryRef;

const NTI: &[u8] = include_bytes!("../../../tests/fixtures/terms/nti.tsv");
const CNOTES: &[u8] = include_bytes!("../../../tests/fixtures/terms/cnotes.tsv");
const YUPIAN: &[u8] = include_bytes!("../../../tests/fixtures/terms/yupian.tsv");
const GUANGYUN: &[u8] = include_bytes!("../../../tests/fixtures/terms/guangyun.csv");

fn imported(bytes: &[u8], layout: Layout) -> Dictionary {
    Dictionary::import_delimited(bytes, "terms", layout)
        .expect("the fixture imports")
        .dictionary
}

/// How many senses an entry lists: its lines at no indent.
fn senses(entry: EntryRef<'_>) -> usize {
    entry.lines().filter(|line| line.indent == 0).count()
}

fn lines(entry: EntryRef<'_>) -> Vec<String> {
    entry.lines().map(|line| line.text()).collect()
}

/// A headword's rows are one entry, found in either script: each sense a
/// line led by its part of speech, its notes indented under it.
#[test]
fn an_nti_headwords_rows_are_its_senses() {
    let dictionary = imported(NTI, Layout::Nti);
    assert_eq!(dictionary.entry_count(), 3, "般若, 菩提 and 七寶");
    let awakening = dictionary.look_up("菩提");
    assert_eq!(awakening[0].reading(), Some("pútí"));
    assert_eq!(
        lines(awakening[0])[0],
        "noun bodhi; enlightenment; awakening"
    );

    let treasures = dictionary.look_up("七寶");
    assert_eq!(treasures.len(), 1);
    assert_eq!(dictionary.look_up("七宝").len(), 1);
    assert_eq!(treasures[0].reading(), Some("qī bǎo"));
    let said = lines(treasures[0]);
    assert!(said[0].starts_with("phrase seven treasures"), "{said:?}");
    assert!(
        said.iter()
            .any(|line| line.starts_with("phrase seven cakravartin")),
        "the second sense: {said:?}"
    );
}

/// A row whose traditional form is `\N` is found under its one form, and
/// its notes are kept whole.
#[test]
fn an_nti_row_the_same_in_both_scripts_keeps_its_notes() {
    let dictionary = imported(NTI, Layout::Nti);
    let wisdom = dictionary.look_up("般若");
    assert_eq!(wisdom.len(), 1);
    assert_eq!(wisdom[0].headwords().collect::<Vec<_>>(), ["般若"]);
    let said = lines(wisdom[0]);
    assert_eq!(said[0], "noun prajna; prajñā; paññā; great wisdom");
    assert!(
        said[1].starts_with("Sanskrit equivalent: prajñā"),
        "{said:?}"
    );
    assert!(said[1].contains("(BCSD '般若', p. 1002;"), "{said:?}");
}

/// An entry that is a note and nothing else is drawn from the left edge, not
/// a level in under a sense it does not have.
#[test]
fn an_nti_row_of_notes_alone_is_not_indented() {
    let row = "1\t𡾋\t\\N\tlěi\t\\N\t\\N\t\\N\t\\N\t\\N\t\\N\t\\N\t\\N\t\\N\t\\N\t(Unihan '𡾋')\t1";
    let dictionary = imported(row.as_bytes(), Layout::Nti);
    let entry = dictionary.look_up("𡾋")[0];
    assert_eq!(lines(entry), ["(Unihan '𡾋')"]);
    assert_eq!(senses(entry), 1);
}

/// Chinese Notes' literary rows are kept and the rest left out, though
/// they share a headword id: 之 has sixteen literary senses and one
/// modern.
#[test]
fn only_the_literary_rows_of_chinese_notes_are_kept() {
    let dictionary = imported(CNOTES, Layout::NtiLiterary);
    let zhi = dictionary.look_up("之");
    assert_eq!(zhi.len(), 1);
    assert_eq!(senses(zhi[0]), 16);

    let everything = imported(CNOTES, Layout::Nti);
    assert_eq!(senses(everything.look_up("之")[0]), 17);
}

/// 宋本玉篇 is found under the character and under the book's own form of
/// it, its definition the body; its header row is no entry.
#[test]
fn yupian_is_found_under_either_form() {
    let dictionary = imported(YUPIAN, Layout::Yupian);
    assert_eq!(dictionary.entry_count(), 3, "玉, 祿 and 東");
    assert!(lines(dictionary.look_up("玉")[0])[0].starts_with("魚錄切。"));
    assert_eq!(lines(dictionary.look_up("東")[0]), ["徳紅切。春方也。"]);
    assert_eq!(dictionary.look_up("SYID"), []);
    let blessing = dictionary.look_up("禄");
    assert_eq!(blessing.len(), 1);
    assert_eq!(blessing[0].headwords().collect::<Vec<_>>(), ["祿", "禄"]);
    assert_eq!(lines(blessing[0]), ["音鹿。賞賜也。又福祿也。"]);
    assert_eq!(blessing[0].reading(), None);
}

/// A row of 廣韻 is read by its 反切 and 音韻地位, and glossed.
#[test]
fn a_guangyun_row_is_read_by_its_fanqie() {
    let dictionary = imported(GUANGYUN, Layout::Guangyun);
    assert_eq!(dictionary.entry_count(), 6, "a row each");
    let east = dictionary.look_up("東");
    assert_eq!(east.len(), 1);
    assert_eq!(east[0].reading(), Some("德紅切 端一東平"));
    assert!(lines(east[0])[0].starts_with("春方也"));
    assert!(dictionary.look_up("小韻號").is_empty(), "the header");
}

/// A row marked `下` shares the gloss of the row below it.
#[test]
fn a_guangyun_row_marked_below_takes_the_next_gloss() {
    let dictionary = imported(GUANGYUN, Layout::Guangyun);
    let fog = dictionary.look_up("霿");
    assert_eq!(fog.len(), 1);
    assert_eq!(lines(fog[0]), ["並上同"]);
    // The row below, marked 上, says what it refers to, and is kept so.
    assert_eq!(lines(dictionary.look_up("霚")[0]), ["並上同"]);
}

/// The editors' marks come off a character: a correction is found under
/// both forms, the corrected first, and a deletion keeps its note.
#[test]
fn the_editors_marks_come_off_a_guangyun_character() {
    let dictionary = imported(GUANGYUN, Layout::Guangyun);
    let drum = dictionary.look_up("𪔝");
    assert_eq!(drum.len(), 1);
    assert_eq!(drum[0].headwords().collect::<Vec<_>>(), ["𪔜", "𪔝"]);
    assert_eq!(dictionary.look_up("𪔜").len(), 1);

    let doubled = dictionary.look_up("㶛");
    assert_eq!(doubled.len(), 1);
    assert_eq!(lines(doubled[0]), ["水名", "本紐重出當刪"]);
}

/// A row without a 反切 is read by its 直音.
#[test]
fn a_guangyun_row_without_a_fanqie_is_read_by_its_direct_sound() {
    let dictionary = imported(GUANGYUN, Layout::Guangyun);
    let rescue = dictionary.look_up("拯");
    assert_eq!(rescue[0].reading(), Some("蒸上聲 章開三蒸上"));
}

/// Text that is not UTF-8 is refused, naming the file.
#[test]
fn a_file_that_is_not_utf8_is_refused() {
    let refused = Dictionary::import_delimited(&[0xff, 0xfe, 0x00], "broken", Layout::Nti);
    assert!(
        matches!(refused, Err(Error::Encoding { .. })),
        "{refused:?}"
    );
}
