# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1] - 2026-12-27

### Added

- The browser version has a loading screen that says what LangDu is and how to
  start. Its tab is named after the book that is open, and About says which
  version it is.

### Changed

- With no voice downloaded, the text is in its full colour instead of grey, and
  the notice about the voice goes after 8 seconds.
- The browser version no longer offers a translation in the row of keys, since
  only the installed app translates. `e` still shows the English that a saved
  book carries.

### Fixed

- Pressing Space before a voice is downloaded asks to download it. It used to
  say that the model stopped, and wait for good.
- A saved book plays the audio it carries, and articles are saved for later,
  without a false warning that the model stopped.
- In the browser version, the news of 科技新報 is no longer hours old or
  refused.
- A Wikipedia article read in Traditional Chinese has its title in Traditional
  too.

## [0.2.0] - 2026-12-26

### Added

- Try LangDu in the browser of a computer or a tablet, with nothing to install,
  at <https://slightlyfunnydeal.github.io/langdu/>. It opens your EPUBs and text
  files, Wikipedia, and sites built with WordPress, whose news it follows. It
  looks up words in CC-CEDICT, in eleven more dictionaries it can download and
  in your own, reads aloud with the Taiwan voices, and saves your words for Anki
  and your books with their audio. Your books, your place and your words stay in
  that browser.

## [0.1.1] - 2026-12-24

### Added

- Install LangDu, and update it, with Homebrew on macOS or Scoop on Windows.

### Changed

- The macOS download is half the size, about 143 MB.

## [0.1.0] - 2026-12-24

The first release of LangDu, a reader for people learning Chinese, for Linux,
Windows and macOS, in a window or in a terminal. The
[README](https://github.com/SlightlyFunnyDeal/langdu#install) says how to
install it.

### Added

- Open an EPUB, a web page, a text file or a pasted text, and follow the news in
  Chinese.
- Look up any word where it stands, in Traditional or Simplified characters.
  CC-CEDICT is built in, 22 more dictionaries can be downloaded, and you can add
  your own.
- Hear the text sentence by sentence, each word marked as it is spoken. The
  mainland and Taiwan voices need no graphics card; Qwen3, the most natural one,
  does.
- See each sentence in English, translated on your own computer.
- Show the pinyin under the text, or colour each character by its tone.
- Save words with their sentences and audio, and take them to Anki.
- Save a book with its audio and its English, to play in any reader that knows
  EPUB's media overlays.
- Use it in English or Traditional Chinese, with the keyboard, the mouse or
  touch.
