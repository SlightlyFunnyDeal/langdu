// Starts LangDu in the page, and carries what the browser is given - files, a
// press on the bar, a change of light - to it.

import init, * as app from './pkg/langdu.js';
import { allowSound, chooseFile, clipCanvas, counted, dictionaryChosen, restore, runOutOfSight } from './page.js';

const FONT = 'LangDu';
// How long the program is once unpacked, which scripts/build-web.sh writes.
const PROGRAM_BYTES = 0;

// The text is the largest of these sizes that leaves room for 80 by 24 cells,
// or the smallest where none does, which opens with room for the reader's least,
// chrome::guard's MIN_SIZE. A cell is half as wide as the text is high, and this
// much taller.
const SIZES = [18, 14];
const ROOMY = [80, 24];
const LEAST = [40, 12];
const CELL_HEIGHT = 1.33;

const by = (id) => document.getElementById(id);
const words = navigator.language.startsWith('zh')
  ? {
      cover: {
        what: '在瀏覽器裡閱讀與學習中文',
        'by-mouse': '點一個詞就能查字典，按空白鍵就會朗讀。',
        'by-touch': '點一個詞就能查字典。',
      },
      loading: '載入中',
      small: '這個視窗太小，放不下朗讀。請把視窗放大，或把螢幕轉個方向。',
      old: '這個瀏覽器太舊，無法執行朗讀。請更新瀏覽器，或安裝朗讀。',
      failed: '朗讀無法載入。請檢查網路，再重新載入這一頁。',
      stopped: '朗讀出錯，已經停止。請重新載入這一頁。',
    }
  : {
      small: 'This window is too small for LangDu. Make it larger, or turn the screen.',
      old: 'This browser is too old for LangDu. Update it, or install LangDu.',
      failed: 'LangDu could not be loaded. Check your connection and reload the page.',
      stopped: 'LangDu ran into an error and stopped. Reload the page to go on.',
    };

const cover = by('cover');
const bar = by('bar');
if (words.cover) {
  cover.lang = 'zh-Hant';
  bar.ariaLabel = words.loading;
  for (const [id, said] of Object.entries(words.cover)) by(id).textContent = said;
}

/** Says `said` over the reader, in the place of the loading bar, or shows the bar again. */
const tell = (said) => {
  by('reader').append(cover);
  by('loading').hidden = said !== '';
  by('status').textContent = said;
};

/** The size of the text in the room there is, if it is enough to open in. */
const fitted = () => {
  const { clientWidth: width, clientHeight: height } = by('reader');
  const holds = (px, [cols, rows]) => {
    const across = Math.ceil((px / 2) * devicePixelRatio);
    const down = Math.ceil(px * CELL_HEIGHT * devicePixelRatio);
    return (width * devicePixelRatio) / across >= cols && (height * devicePixelRatio) / down >= rows;
  };
  const [largest, smallest] = SIZES;
  for (let px = largest; px >= smallest; px--) {
    if (holds(px, ROOMY)) return px;
  }
  if (holds(smallest, LEAST)) return smallest;
};

const room = async () => {
  while (!fitted()) {
    tell(words.small);
    await new Promise((turned) => addEventListener('resize', turned, { once: true }));
    tell('');
  }
};

// A module of one function that needs SIMD, which is refused where there is none.
const SIMD = [0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15, 253, 98, 11];
const isOld = () =>
  !WebAssembly.validate(new Uint8Array(SIMD)) || !document.createElement('canvas').getContext('webgl2');

const program = async () => {
  const response = await fetch('./pkg/langdu_bg.wasm');
  if (!response.ok) throw new Error(`the program: ${response.status}`);
  bar.max = PROGRAM_BYTES;
  const counting = counted(response, (bytes) => {
    bar.value += bytes;
  });
  // It is compiled as it comes, which a browser does for this type alone.
  counting.headers.set('Content-Type', 'application/wasm');
  return WebAssembly.compileStreaming(counting);
};

const load = async () => {
  // One character of each of the font's two declarations.
  const [module] = await Promise.all([program(), document.fonts.load(`${SIZES[0]}px ${FONT}`, '朗↑')]);
  await init({ module_or_path: module });
  await restore(app, module);
};

const back = () => document.querySelector('#reader canvas')?.focus();
const open = async (files) => {
  for (const file of files) app.open_file(file.name, new Uint8Array(await file.arrayBuffer()));
  back();
  // Asked only of who has brought a book, since a browser may ask them in turn.
  navigator.storage?.persist?.();
};

/** Carries what is done on the page to the reader, and the keys back to it. */
const listen = () => {
  const light = matchMedia('(prefers-color-scheme: light)');
  light.onchange = () => app.see_light(light.matches);
  light.onchange();

  const file = by('file');
  by('open').disabled = false;
  by('open').onclick = chooseFile;
  file.onchange = async () => {
    await open(file.files);
    file.value = '';
  };
  file.oncancel = back;
  const dictionary = by('dictionary');
  dictionary.onchange = () => {
    dictionaryChosen(dictionary.files);
    dictionary.value = '';
    back();
  };
  dictionary.oncancel = back;
  addEventListener('resize', clipCanvas);
  addEventListener('dragover', (event) => event.preventDefault());
  addEventListener('drop', (event) => {
    event.preventDefault();
    open(event.dataTransfer.files);
  });
  for (const press of ['pointerdown', 'keydown']) by('reader').addEventListener(press, allowSound, true);
};

const info = by('info');
by('about').onclick = () => info.showModal();
info.onclose = back;

// The reader keeps Tab to itself, so F6 is the way to the bar and back.
addEventListener(
  'keydown',
  (event) => {
    if (event.key !== 'F6' || info.open) return;
    event.preventDefault();
    event.stopPropagation();
    if (document.activeElement?.closest('header')) back();
    else by(by('open').disabled ? 'about' : 'open').focus();
  },
  true,
);

const begin = async () => {
  if (isOld()) return tell(words.old);
  await room();
  try {
    await load();
    await room();
    runOutOfSight();
    app.start(FONT, fitted(), navigator.language, matchMedia('(pointer: coarse)').matches);
  } catch (why) {
    console.error(why);
    return tell(words.failed);
  }
  // A panic ends the frames, and the canvas stays as it was.
  addEventListener('error', ({ error }) => {
    if (error instanceof WebAssembly.RuntimeError) tell(words.stopped);
  });
  listen();
  requestAnimationFrame(() => requestAnimationFrame(() => cover.remove()));
};

begin();
