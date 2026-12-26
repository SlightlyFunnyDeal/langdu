# Saved words and Anki

`s` saves the word in focus with its sentence, and `w` lists the saved words; in
that list `x` removes one and `e` exports them all. The export is
`langdu-words.tsv` in the directory the reader was started in (or the path given
to `words-export`), with a `langdu-words-media` folder beside it, or one named
after the path given, holding the audio of each sentence the voice has spoken.

In a browser the export is one download, `langdu-words.zip`: unpack it for the
file and the folder. Opened on LangDu's page again, it puts the words back on
your list.

To import it into Anki (2.1.54 or later):

1. Once, add a note type named `langdu` with the fields `Word`, `Reading`,
   `Definition`, `Sentence`, `English`, `Audio` and `Source`, in that order, and
   lay its cards out as you like.
2. Copy the files inside that folder into your profile's `collection.media`
   folder.
3. Import the `.tsv` as a text file. It names its note type, columns and tags;
   importing it again updates the notes already made.
