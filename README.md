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

There is no download yet. The first release will bring them for Linux, Windows
and macOS.

Until then you can build it with [Rust](https://rustup.rs) 1.97.1 or later. On
Linux you also need ALSA's headers (`libasound2-dev` on Debian and Ubuntu,
`alsa-lib-devel` on Fedora). In a copy of this repository, run:

```sh
cargo install --locked --path .
```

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
