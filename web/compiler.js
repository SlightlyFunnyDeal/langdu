// A worker that compiles one dictionary: the program once more, which would
// keep the page from drawing for as long as a large one takes.

import init, { DictionaryFiles } from './pkg/langdu.js';

onmessage = async ({ data: { compiled, files, what, tag } }) => {
  try {
    await init({ module_or_path: compiled });
    const held = new DictionaryFiles();
    for (const file of files) held.take(file.name, new Uint8Array(await file.arrayBuffer()));
    const made = held.compile(what, tag);
    const { name, entries, skipped } = made;
    const bytes = made.into_bytes();
    postMessage({ name, entries, skipped, bytes }, [bytes.buffer]);
  } catch (why) {
    if (why instanceof Error) console.error(why);
    postMessage({ why: String(why) });
  }
};
