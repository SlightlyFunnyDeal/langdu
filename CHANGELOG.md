# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2027-01-01

### Added

- In a terminal that can show pictures, a book's are drawn in real pixels
  instead of coloured blocks. This works with sixel, kitty's and iTerm2's
  pictures, and inside tmux when the terminal around it has sixel. While a popup
  or a notice covers part of a picture, the picture is in blocks.
- The browser version draws pictures in real pixels too.
- A web article is opened and saved with its pictures. It waits up to 5 seconds
  for them, then opens without those that have not come. An article saved before
  has none until it is fetched again, and turning Pictures off in the settings
  fetches none. The browser version shows only the pictures a site lets other
  pages read, which most news sites do not.

### Changed

- LangDu works in a terminal, a window or a browser page as small as 40 by 12
  characters, where it needed 80 by 24. On a small screen the boxes over the
  page fill it, a setting with several choices shows only the one chosen, and
  the top line and the row of keys say less. Nothing changes at 80 by 24 and
  over.
- Making the text larger in the window no longer makes the window larger, unless
  fewer than 40 by 12 characters would fit.
- The browser version no longer turns away a screen as small as a phone's.
- The built-in CC-CEDICT is the one of 1 January 2027.

### Fixed

- Pictures keep their shape. They were drawn a quarter too tall in the window, a
  third too tall in the browser, and stretched in a terminal whose characters
  are not twice as tall as they are wide.
- Two langdu programs open at once, or `langdu export` beside an open reader, no
  longer lose or repeat each other's work. Starting one could delete audio the
  other was still writing, and each spoke and translated again what the other
  had finished. An export or an import in the app now takes up what the other
  has made, and clearing a text clears that too.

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
