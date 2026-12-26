//! Dictionaries, as the page's script has their files and a worker of its own
//! compiles each.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::client::fetch::Fetchable;
use crate::client::shelf::{self, Compiled, apart};
use crate::common::i18n::{self, Locale};
use crate::ui::{Handed, hand_over};

/// Imports the files the reader chose, called `names`, which the script holds.
#[wasm_bindgen]
pub fn dictionary_chosen(names: Vec<String>) {
    let files = names.into_iter().map(Into::into).collect();
    hand_over(Handed::Dictionary(files));
}

/// Hears the dictionary asked for under `number`, as `bytes` holds it compiled.
#[wasm_bindgen]
pub fn dictionary_compiled(
    number: u32,
    name: String,
    entries: usize,
    skipped: usize,
    bytes: Vec<u8>,
) {
    let compiled = Compiled {
        name,
        entries,
        skipped,
        bytes,
    };
    apart::compiled(number, Ok(compiled));
}

/// Hears why the dictionary asked for under `number` does not compile.
#[wasm_bindgen]
pub fn dictionary_refused(number: u32, why: String) {
    apart::compiled(number, Err(why));
}

/// The files of a dictionary, in the worker that compiles it.
#[wasm_bindgen]
#[derive(Debug, Default)]
pub struct DictionaryFiles(Vec<(String, Vec<u8>)>);

#[wasm_bindgen]
impl DictionaryFiles {
    /// None yet.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the file called `name` with `bytes` in it.
    pub fn take(&mut self, name: String, bytes: Vec<u8>) {
        self.0.push((name, bytes));
    }

    /// Compiles them, as the fetch called `what` lists what it downloads, or
    /// where none is named the one a file of theirs is published by.
    ///
    /// # Errors
    ///
    /// They are no dictionary this reads, said in the language of `tag`.
    pub fn compile(self, what: &str, tag: &str) -> Result<CompiledDictionary, String> {
        i18n::set(Locale::from_tag(tag));
        let published = || (self.0.iter()).find_map(|(name, _)| Fetchable::publishing(name));
        let naming = (Fetchable::named(what).or_else(published)).and_then(Fetchable::naming);
        shelf::compile(self.0, &naming.unwrap_or_default()).map(CompiledDictionary)
    }
}

/// A dictionary compiled, for the script to carry to the page.
#[wasm_bindgen]
#[derive(Debug)]
pub struct CompiledDictionary(Compiled);

#[wasm_bindgen]
impl CompiledDictionary {
    /// What it is called.
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.0.name.clone()
    }

    /// How many entries it holds.
    #[wasm_bindgen(getter)]
    pub fn entries(&self) -> usize {
        self.0.entries
    }

    /// How many were left out.
    #[wasm_bindgen(getter)]
    pub fn skipped(&self) -> usize {
        self.0.skipped
    }

    /// What its file is to hold.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0.bytes
    }
}
