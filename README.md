# LangDu 朗讀

LangDu is a reader for people learning Chinese. Open a book, a web page or any
text, look up the words you don't know, and have it read aloud to you, sentence
by sentence.

![LangDu opens a short text, looks up a word, shows pinyin and English, and marks each word as it reads aloud](assets/demo.gif)

- Look up any word where it stands, in Traditional or Simplified characters.
- Listen in a mainland or a Taiwan voice, with each word marked as it is spoken.
- Show the pinyin, the tones in colour, or the sentence in English.
- Save words with their sentences, and take them to Anki.
- Follow the news in Chinese, or save a book with its audio to play elsewhere.

It is free, needs no account, and does its reading and translating on your own
computer.

## Install

- **Debian, Ubuntu**, from Debian 12 or Ubuntu 22.04 on:

  ```sh
  curl -LO https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.deb
  sudo apt install ./langdu-x86_64-unknown-linux-gnu.deb
  ```

- **Fedora**:

  ```sh
  sudo dnf install https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.rpm
  ```

- **Other Linux**, as a tarball with both programs inside:

  ```sh
  curl -LO https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-unknown-linux-gnu.tar.gz
  tar xzf langdu-x86_64-unknown-linux-gnu.tar.gz
  ```

- **Windows**: download [langdu-x86_64-pc-windows-msvc.zip][Windows], unzip it
  and open `langdu-desktop.exe`. It is not signed, so Windows warns the first
  time: choose "More info", then "Run anyway".

- **macOS** 11 or newer: download [langdu-universal-apple-darwin.zip][macOS],
  unzip it and open `LangDu.app`. macOS refuses the first time: open System
  Settings, Privacy & Security, choose "Open Anyway", then open it again.

- **With Rust**: `cargo binstall langdu` fetches the released programs on Linux
  and Windows, and `cargo install --locked langdu` builds them. On Linux the
  build needs ALSA's headers (`libasound2-dev` on Debian and Ubuntu,
  `alsa-lib-devel` on Fedora).

On an ARM computer running Linux, put `aarch64` where these names say `x86_64`.
LangDu does not update itself: install a newer one the same way.

## Use

`langdu-desktop` opens LangDu in a window, and `langdu` opens it in a terminal.
The welcome page offers a voice to download. The model that translates is
downloaded the first time you ask for the English.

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

[Taking your saved words to Anki](docs/anki.md) needs a little setting up, once.

## Contributing

Bug reports and changes are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how
to build and test LangDu.

## License

MIT or Apache-2.0, at your option. The dictionaries, fonts and voices keep their
own licences, which the settings list under About and Dictionaries;
[packaging/copyright](packaging/copyright) covers what is built in.

[Windows]:
  https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-x86_64-pc-windows-msvc.zip
[macOS]:
  https://github.com/SlightlyFunnyDeal/langdu/releases/latest/download/langdu-universal-apple-darwin.zip
