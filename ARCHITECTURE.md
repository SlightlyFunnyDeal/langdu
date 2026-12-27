# langdu Architecture

This is the spec langdu is built toward: what the program is for, how it is
divided, and the rules every change keeps. The code is the reference for how a
mechanism works. This page changes only when a module or a feature tier is added
or removed, or when one of the rules below changes.

## Purpose

langdu (朗讀, "to read aloud") is an app for reading and studying Chinese. A
reader opens a book, a web page or a pasted text, moves a focus from word to
word, and sees each word's dictionary entry beside the page. The text is read
aloud sentence by sentence, the word being spoken marked as it goes, and each
sentence can be shown in English.

It runs on the reader's own machine, in a terminal, in a window or in a page of
a browser. The voices and the translator are neural models run locally, on a GPU
or on the CPU.

### Non-goals

- A service. There are no accounts and no sync.
- Exact per-word timing from attention or a forced aligner. A word is marked
  where the voice's own timing puts it, or else by a proportional estimate.
- Quantized weights. The models ship at the precision they were published in.
- A library for other programs. It exists for the binary, with no stable API.

## Feature tiers

**In the first release:**

- **Reading.** EPUBs, web pages read through their article, followed news feeds,
  and plain text. Chinese is segmented into words against CC-CEDICT and any
  dictionary fetched or imported, and looked up in either script. Reading aids:
  tone colours and a pinyin row.
- **Voices.** Three: Qwen3-TTS, at its best on a GPU, and Kokoro (a mainland
  voice) and PrimeTTS (Taiwan voices) on the CPU. A sentence can be looped, or
  followed by a silence to say it back in. Spoken sentences are kept between
  sessions.
- **Translation.** A Qwen3 text model renders each sentence in English, shown in
  a band under the page and kept like the audio.
- **Books out.** An EPUB that carries its audio and its English, and plays with
  no model in any reader that knows EPUB's media overlays. Opened in langdu, it
  brings both back.
- **Words.** Heard on the card from recordings, saved with their sentences, and
  exported for Anki.
- **Three frontends.** The terminal, a window and a page of a browser, one
  interface behind them all, in English or Traditional Chinese, with a layout
  for touch. The page has PrimeTTS and no English, reads the sites and fetches
  the dictionaries that let a page read them, and keeps a reader's books, places
  and words in their browser.
- **Distribution.** An installed binary that fetches its first voice from inside
  the app, released for Linux, Windows and macOS. crates.io has the source,
  without the window's fonts, which that build downloads. Each release also puts
  the page on GitHub Pages.

## Modules

One Cargo package, `langdu`: a private library, the `langdu` binary, and
`langdu-desktop`, which starts the `langdu` beside it in a window. Every module
is private, so the compiler reports any item nothing uses.

| module       | owns                                                          |
| ------------ | ------------------------------------------------------------- |
| `dictionary` | dictionaries in the formats they circulate in, compiled into  |
|              | one form and looked up in either script                       |
| `reader`     | the document model: books and chapters, segmentation,         |
|              | sentences, and lookup through the dictionaries                |
| `tts`        | Qwen3-TTS, the Qwen3 translator, Kokoro and PrimeTTS on burn  |
| `epub`       | an EPUB read into the book model, and a book written back out |
| `common`     | the rules every frontend agrees on: clips, commands, keys,    |
|              | word timing, saved words, the words the program speaks        |
| `client`     | what a frontend shares besides UI: opening a book, news,      |
|              | settings, caches, the voice and its queue, export, fetch      |
| `ui`         | the reader: the book, the page, the voice's player, the       |
|              | overlays around them, the window and the browser's page       |
| `cli`        | the command line: its parser and its subcommands              |
| `web`        | the way in from a browser: what the scripts in `web/` start   |
|              | the reader with and hand it, and the page's workers           |

The first five are the libraries, which know no frontend.

The burn models take the device they are loaded onto, so one model definition
serves the GPU through `wgpu` and the CPU through `flex`. CC-CEDICT and what the
program says, in `assets/`, are built into the binary; the models and the other
dictionaries are fetched.

## Flows

**Opening.** `cli` lays its flags over the settings file. `client` reads the
dictionaries and opens what was named: an EPUB through `epub`, a page through
`client::article`, or plain text, which `common` makes a book of one chapter.
`ui` runs the reader as a plurimus app, its tree of nodes laid out in cells,
which the terminal draws as characters and the window with Bevy's renderer.

**Reading.** `reader` reads a chapter into a document of sentences and words,
each a byte span of the chapter's text, and answers what a word means. Where a
focus may rest and what a key or a command does are `common`'s, so no two
frontends can disagree about them.

**Speaking.** `ui` asks for the sentences ahead of the reader. One thread in
`client::voice` owns the device and the models: it is handed sentences, a batch
at a time for Qwen3 on a GPU, and gives back clips. `client::cache` keeps each
under the sentence it says and the voice that said it, so a sentence already
spoken plays from there. `ui` plays clips on an audio thread of its own and
marks the word being spoken from the clip's timeline.

**Translating.** The same thread gives back English, kept beside the clips. One
Qwen3 model is resident at a time; the CPU voices are held beside it.

**Exporting.** The reader saves a book with what the caches hold.
`langdu export` drives `client` with no screen and first speaks what they lack,
and translates it when asked. `epub` writes the book.

**Fetching.** `client::fetch` downloads a voice, a translator, the recordings, a
dictionary or the window's fonts into the data directory, for the reader and
`langdu fetch` alike. Each comes from its publisher, or for the recordings and
the fonts from a release of langdu's own, and is held to a pinned checksum. The
Taiwanese dictionary has none, as its site writes it again each night.

## Rules

1. **Modules depend one way, and the libraries touch no platform.**
   - The libraries (`dictionary`, `reader`, `tts`, `epub`, `common`) name no
     frontend crate (Bevy, plurimus, crossterm, ratatui, winit, clap, rodio),
     and none of `client`, `ui`, `cli` and `web`. `client` names no frontend
     crate, nor `ui`, `cli` or `web`. `web` is to a browser what `cli` is to a
     shell: each names what is below it, and nothing names either. Only `cli`
     names clap.
   - Among the libraries, `dictionary` names none of the others, `reader` names
     only `dictionary`, `epub` and `common` build on `reader` without naming
     each other, and `tts` names none.
   - A library chooses no file, opens no device and starts no thread. Weights,
     configuration, tokenizers and dictionaries arrive as bytes, and a book as
     something the caller opened; audio leaves as samples. The one path that
     crosses is a clip an export carries, which `epub` opens only to copy into
     the book. Finding files, owning devices and running threads are `client`'s
     and `ui`'s work.
   - `scripts/check-modules.sh` checks the names on every change. The platform
     seam is checked in review.
2. **Size limits.** Three tiers, so that code is never split only to get under
   one number:

   | metric         | target | warning band | hard limit |
   | -------------- | ------ | ------------ | ---------- |
   | file lines     | 300    | 300-500      | 500        |
   | function lines | 30     | 30-50        | 50         |
   | parameters     | 4      | 5            | 5          |
   | nesting depth  | 3      | 4            | 5          |

   New code aims at the target. Code in the warning band may stay as it is;
   reaching it while editing is a prompt to ask whether the thing has taken on a
   second job. Past the hard limit is a failure, split by responsibility:
   `scripts/check-modules.sh` fails a file, and `clippy.toml` the rest.

3. **The page is the terminal's interface.** What cannot work in a browser is
   left out by one list, beside the table of commands. No feature waits for the
   page, and none is built for it alone but its way in, its files and its
   voice's worker.
   - Files, threads and std's clocks compile for a browser and fail when they
     run there. A reader's files go through `client::files`, and work that
     answers later through `client::background`; `scripts/check-modules.sh`
     checks that nothing goes round them. These two, and any other module a
     browser cannot run, have a second body for the page, in a file called
     `page.rs`.

## Testing

Unit tests live beside the code; those that span a module are a `tests` module
inside it, their fixtures in `tests/fixtures`. The burn ports are held to
activations recorded once from the reference implementations. Tests that need a
downloaded model, a fetched dictionary or a real book are `#[ignore]`d and run
by hand, and one that changes something the whole process shares runs through
`in_own_process`. [CONTRIBUTING.md](CONTRIBUTING.md) lists the commands.
