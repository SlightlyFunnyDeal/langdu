// The page's worker: the program once more, holding the voice, which would
// keep the page from drawing for as long as a sentence takes to make.

import init, { WorkerVoice } from './pkg/langdu.js';

let opening;

const open = async (compiled) => {
  await init({ module_or_path: compiled });
  const voice = new WorkerVoice();
  const kept = await caches.open('voice');
  for (const file of await kept.keys()) {
    voice.take(file.url, new Uint8Array(await (await kept.match(file)).arrayBuffer()));
  }
  voice.open();
  return voice;
};

onmessage = async ({ data: { compiled, number, speaker, sentence } }) => {
  try {
    if (compiled) {
      opening ??= open(compiled);
      await opening;
      return postMessage({ opened: true });
    }
    const spoken = (await opening).say(speaker, sentence);
    const said = { samples: spoken.samples(), encoded: spoken.encoded(), marks: spoken.marks() };
    spoken.free();
    postMessage({ number, said }, [said.samples.buffer, said.encoded.buffer]);
  } catch (why) {
    console.error(why);
    // The program is not to be called again once it has panicked, which the
    // page is told as the worker's end.
    if (why instanceof WebAssembly.RuntimeError) return postMessage({});
    if (compiled) opening = undefined;
    postMessage(compiled ? { opened: false } : { number, why: String(why) });
  }
};
