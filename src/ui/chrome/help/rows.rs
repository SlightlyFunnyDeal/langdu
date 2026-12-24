//! What the help lists: every binding, those reaching whatever held the
//! keyboard first, then the rest under the area each belongs to.

use crate::common::keys::{Binding, Holder, When, spelled};
use rust_i18n::t;

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpRow {
    /// The name of an area, over its keys.
    Area(String),
    /// One key, and what it does.
    Key {
        /// The key, spelled as it is pressed.
        keys: String,
        /// What the command it runs does.
        doc: String,
    },
}

/// What an area is called: a holder's, or everywhere for a binding that
/// reaches more than one.
fn area_name(area: Option<Holder>) -> String {
    let Some(holder) = area else {
        return t!("help.area.everywhere").into_owned();
    };
    t!(format!("help.area.{}", holder.name().to_ascii_lowercase())).into_owned()
}

/// The area a binding belongs to when it is listed apart from the holder.
const fn area_of(when: When) -> Option<Holder> {
    match when {
        When::Any(&[holder]) => Some(holder),
        When::Any(_) | When::Always => None,
    }
}

/// A binding as a row, its argument left to the key: every bound argument
/// is a direction, which the arrow already shows.
fn row_for(binding: &Binding) -> HelpRow {
    let doc = binding
        .command()
        .map(|(command, _)| command.doc().into_owned())
        .unwrap_or_default();
    HelpRow::Key {
        keys: spelled(&binding.key, binding.held),
        doc,
    }
}

/// Whether `row` is one `filter` asks for: its key, its command or what
/// it does contains what was typed, whatever the case.
fn matches(binding: &Binding, row: &HelpRow, filter: &str) -> bool {
    let HelpRow::Key { keys, doc } = row else {
        return false;
    };
    [keys.as_str(), binding.line, doc.as_str()]
        .iter()
        .any(|said| said.to_lowercase().contains(filter))
}

/// The list for a help opened over `over`, narrowed to what `filter`
/// matches.
#[must_use]
pub fn help_rows(over: Holder, filter: &str, bindings: &[Binding]) -> Vec<HelpRow> {
    let filter = filter.trim().to_lowercase();
    let areas = Holder::ALL
        .into_iter()
        .filter(|holder| *holder != over)
        .map(Some)
        .chain([None]);
    let mut rows = Vec::new();
    push_area(&mut rows, (Some(over), bindings), &filter, |binding| {
        binding.when.allows(over)
    });
    for area in areas {
        push_area(&mut rows, (area, bindings), &filter, |binding| {
            !binding.when.allows(over) && area_of(binding.when) == area
        });
    }
    rows
}

/// The bindings `belongs` picks out, under the area's name, if `filter`
/// leaves any of them.
fn push_area(
    rows: &mut Vec<HelpRow>,
    (area, bindings): (Option<Holder>, &[Binding]),
    filter: &str,
    belongs: impl Fn(&Binding) -> bool,
) {
    let listed: Vec<HelpRow> = bindings
        .iter()
        .filter(|binding| belongs(binding))
        .map(|binding| (binding, row_for(binding)))
        .filter(|(binding, row)| matches(binding, row, filter))
        .map(|(_, row)| row)
        .collect();
    if listed.is_empty() {
        return;
    }
    rows.push(HelpRow::Area(area_name(area)));
    rows.extend(listed);
}
