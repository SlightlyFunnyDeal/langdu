# LangDu 朗讀

[![Crate Badge]][Crate] [![CI Badge]][CI] [![License Badge]][License]

Chinese reading app with a pop-up dictionary, read-aloud voices and translation
that run on your own computer.

Open a book, a web page or any text, and look words up where they stand, in
Traditional or Simplified characters. CC-CEDICT is built in. You can download
Buddhist and Classical Chinese dictionaries and the Ministry of Education's, and
add your own, for a field of study or the technical documents you work with.
LangDu splits a text into words by the dictionaries you use, so most of the
terms you add are found whole.

It reads aloud sentence by sentence, in a mainland or a Taiwan voice, and marks
each word as it is spoken. It can show the pinyin, colour the tones, or put a
sentence into English. You can take the words you save to Anki with their
sentences, follow the news in Chinese, and save a book with its audio to play
elsewhere.

It is free and needs no account.

![LangDu opens a short text, looks up a word, shows pinyin and English, and marks each word as it reads aloud][Demo]

[Try it in your browser][Page], with nothing to install. It has one of the
voices and no English, and opens only the web pages and news that a site lets it
read: Wikipedia, sites built with WordPress and a few others. The rest needs the
installed app.

## Requirements

- **Linux** from Ubuntu 22.04, Debian 12 or a current Fedora on, **Windows**, or
  **macOS** 11 or newer.
- **Room for a voice**, 130 to 390 MB, and 1.5 GB more if you want the English.
  LangDu downloads each when you ask for it.
- **A graphics card** only for Qwen3, the most natural voice, which is a 2.5 GB
  download.

## Install

- **Homebrew** (macOS):

  ```sh
  brew install SlightlyFunnyDeal/tap/langdu
  ```

  `brew info langdu` says how to put `LangDu.app` in `~/Applications`.

- **Scoop** (Windows):

  ```sh
  scoop bucket add slightlyfunnydeal https://github.com/SlightlyFunnyDeal/scoop-bucket
  scoop install langdu
  ```

- **Debian, Ubuntu, Fedora** and others: a `.deb` or `.rpm`, for x86_64 or
  aarch64, from the [releases page][Releases]. On Debian and Ubuntu:

  ```sh
  wget https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.deb
  sudo apt install ./langdu-x86_64-unknown-linux-gnu.deb
  ```

  On Fedora:

  ```sh
  sudo dnf install https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.rpm
  ```

- **cargo-binstall** (Linux and Windows), which fetches the released programs:

  ```sh
  cargo binstall langdu
  ```

- **Cargo**, which builds them, on Linux with [ALSA's headers][Setup]:

  ```sh
  cargo install --locked langdu
  ```

Or download a prebuilt archive from the [releases page][Releases]. Each holds
the `langdu` command and the `langdu-desktop` window:

- Linux, x86_64 or aarch64, as a tarball:

  ```sh
  curl -LO https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.tar.gz
  tar xzf langdu-x86_64-unknown-linux-gnu.tar.gz
  ```

- Windows, x86_64, as [langdu-x86_64-pc-windows-msvc.zip][Windows]: unzip it and
  open `langdu-desktop.exe`. It is not signed, so Windows warns the first time;
  choose "More info", then "Run anyway".

- macOS, Apple silicon or Intel, as [langdu-universal-apple-darwin.zip][macOS]:
  unzip it and open `LangDu.app`. macOS refuses the first time; open System
  Settings, Privacy & Security, choose "Open Anyway", then open it again.

On an ARM computer running Linux, put `aarch64` where these names say `x86_64`.
LangDu does not update itself: `brew upgrade` or `scoop update langdu` does, and
otherwise install a newer one the same way.

## Usage

`langdu-desktop` opens LangDu in a window, and `langdu` opens it in a terminal.
The welcome page offers a voice to download.

### Keys

| key         | what it does                                        |
| ----------- | --------------------------------------------------- |
| `o` `u` `P` | open a file, open a web page, or paste a text       |
| arrows      | move from word to word                              |
| `Enter`     | look the word up                                    |
| `Space`     | read aloud, or pause                                |
| `y` `c` `e` | show the pinyin, the tone colours or the English    |
| `s` `w`     | save the word, or list the words you have saved     |
| `n`         | read the news                                       |
| `,` `?`     | open the settings, or the help with every other key |

The mouse works too: click a word to move to it, and double-click to look it up.

### Dictionaries

Press `z` to see the dictionaries you have and 22 to download: 8 Buddhist, 4 of
Classical Chinese, and the Ministry of Education's 3 of Mandarin and 7 of
Taiwanese and Hakka.

Press `a` in that list to add your own, from CC-CEDICT text, DSL, StarDict or
MDict files. You can also write one, as a text file with a line for each word in
CC-CEDICT's form:

```text
微服務 微服务 [wei1 fu2 wu4] /microservice/
```

### Anki

[Taking your saved words to Anki][Anki] needs a little setting up, once.

## Status

LangDu follows Semantic Versioning. [CHANGELOG.md][Changelog] records what
changed in each version, and [ARCHITECTURE.md][Architecture] describes how it
fits together.

## Contributing

Bug reports and changes are welcome. [CONTRIBUTING.md][Contributing] lists the
setup and the checks to run before opening a pull request.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE][Apache])
- MIT license ([LICENSE-MIT][MIT])

at your option. The dictionaries, fonts and voices keep their own licences,
which the settings list under About and Dictionaries;
[packaging/copyright][Copyright] covers what is built in.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

[Crate]: https://crates.io/crates/langdu
[Crate Badge]:
  https://img.shields.io/crates/v/langdu?logo=rust&style=flat-square&color=E05D44
[CI]: https://github.com/SlightlyFunnyDeal/langdu/actions/workflows/ci.yml
[CI Badge]:
  https://img.shields.io/github/actions/workflow/status/SlightlyFunnyDeal/langdu/ci.yml?style=flat-square&logo=github
[License]: #license
[License Badge]:
  https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square
[Demo]:
  https://raw.githubusercontent.com/SlightlyFunnyDeal/langdu/HEAD/assets/demo.gif
[Page]: https://slightlyfunnydeal.github.io/langdu/
[Releases]: https://github.com/SlightlyFunnyDeal/langdu/releases/latest
[Setup]:
  https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/CONTRIBUTING.md#setup
[Windows]:
  https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-pc-windows-msvc.zip
[macOS]:
  https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-universal-apple-darwin.zip
[Anki]: https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/docs/anki.md
[Changelog]: https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/CHANGELOG.md
[Architecture]:
  https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/ARCHITECTURE.md
[Contributing]:
  https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/CONTRIBUTING.md
[Copyright]:
  https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/packaging/copyright
[Apache]: https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/LICENSE-APACHE
[MIT]: https://github.com/SlightlyFunnyDeal/langdu/blob/HEAD/LICENSE-MIT
