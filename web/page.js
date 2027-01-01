// What the program asks of the browser. It is imported by the program itself,
// in the page and in the voice's worker alike, so nothing here runs before it
// is called.

// What the voice's files are kept as.
export const VOICE = 'voice';

let app;
let compiled;
let shelf;
let tabs;
const refusals = new Set();

const answer = (asked) =>
  new Promise((done, failed) => {
    asked.onsuccess = () => done(asked.result);
    asked.onerror = () => failed(asked.error);
  });

// What is kept: the reader's small files, all of them handed to the program at
// the start, and the books opened, each handed over only when it is asked for.

/** Hands `program`, compiled as `module`, every file kept from before. */
export const restore = async (program, module) => {
  app = program;
  compiled = module;
  tabs = new BroadcastChannel('langdu');
  tabs.onmessage = ({ data: { path, bytes, modified } }) =>
    bytes ? app.restore(path, bytes, modified) : app.removed(path);
  try {
    const opening = indexedDB.open('langdu', 1);
    opening.onupgradeneeded = () => ['files', 'books'].map((name) => opening.result.createObjectStore(name));
    shelf = await answer(opening);
    const files = shelf.transaction('files').objectStore('files');
    const [paths, kept] = await Promise.all([answer(files.getAllKeys()), answer(files.getAll())]);
    paths.forEach((path, at) => app.restore(path, kept[at].bytes, kept[at].modified));
  } catch {
    refused('files');
  }
  // Without it there is no voice, and fetching one says why it is not kept.
  try {
    const voice = await caches.open(VOICE);
    for (const { url } of await voice.keys()) if (!app.voice_has(url)) voice.delete(url);
  } catch {}
};

/** Says once of each of the two stores that the browser does not keep what it is given. */
const refused = (name) => {
  if (!refusals.has(name)) app.not_kept(name === 'books');
  refusals.add(name);
};

const change = (name, act) => {
  try {
    const work = shelf.transaction(name, 'readwrite');
    work.onabort = () => refused(name);
    act(work.objectStore(name));
  } catch {
    refused(name);
  }
};

// The program lends its bytes only for the call, so each is copied.
export const store = (path, lent, modified) => {
  const bytes = lent.slice();
  change('files', (files) => files.put({ bytes, modified }, path));
  tabs.postMessage({ path, bytes, modified });
};

export const forget = (path, isBook) => {
  change(isBook ? 'books' : 'files', (kept) => kept.delete(path));
  tabs.postMessage({ path });
};

export const storeBook = (path, lent) => {
  const bytes = lent.slice();
  change('books', (books) => books.put(bytes, path));
};

export const askForBook = async (path) => {
  let bytes;
  try {
    bytes = await answer(shelf.transaction('books').objectStore('books').get(path));
  } catch {}
  app.book_came(path, bytes);
};

export const chooseFile = () => document.getElementById('file').click();

/** Has the browser download what is at `url`, as from a link pressed. */
export const openOutside = (url) => {
  const link = document.createElement('a');
  Object.assign(link, { href: url, target: '_blank', rel: 'noreferrer' });
  link.click();
};

/** Downloads `lent` as a file called `name`. */
export const saveOut = (name, lent) => {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([lent]));
  link.download = name;
  link.click();
  // A browser starts reading it only once this call is over.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
};

/** Opens the text a first visit starts on, which a reader can do without. */
export const openFirstText = async () => {
  try {
    const text = await fetch('./daodejing.epub');
    if (text.ok) app.open_file('道德經.epub', new Uint8Array(await text.arrayBuffer()));
  } catch {}
};

// The pages and the news a reader asks for, from the sites that let a page read
// them.

export const fetchPage = async (number, url, patience, most) => {
  let come = 0;
  const more = (bytes) => {
    come += bytes;
    if (come > most) throw new RangeError(`> ${most}`);
  };
  try {
    const response = await fetch(url, { referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(patience) });
    if (!response.ok) throw new RangeError(response.status);
    const bytes = await counted(response, more).arrayBuffer();
    app.page_came(number, new Uint8Array(bytes), response.headers.get('content-type') ?? undefined);
  } catch (why) {
    // A browser says no more than TypeError of a site that lets no page read it.
    const said = why instanceof TypeError ? undefined : String(why.message ?? why);
    app.page_refused(number, said, !navigator.onLine);
  }
};

// The voice: its files, downloaded by the page, whose
// Content-Security-Policy a worker would not be held to, and the worker that
// speaks with it.

/** What `response` brings, `arrived` told of each part's length. */
export const counted = (response, arrived) => {
  const count = new TransformStream({
    transform(part, onward) {
      arrived(part.length);
      onward.enqueue(part);
    },
  });
  return new Response(response.body.pipeThrough(count), response);
};

let fetching;

// What the next dictionary is compiled from: the files the reader chose, and
// the one downloaded.
let picked = [];
let downloaded = [];

export const fetchFile = async (url, isTheVoices) => {
  fetching = new AbortController();
  try {
    const response = await fetch(url, { signal: fetching.signal });
    if (!response.ok) throw new Error(response.status);
    const bytes = await counted(response, app.fetch_arrived).arrayBuffer();
    const sum = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
    if (!app.fetch_checked(url, Array.from(sum, (byte) => byte.toString(16).padStart(2, '0')).join(''))) return;
    if (isTheVoices) await (await caches.open(VOICE)).put(url, new Response(bytes));
    else downloaded = [new File([bytes], url.split('/').pop())];
    app.fetch_kept(url);
  } catch (why) {
    app.fetch_failed(url, String(why.message ?? why));
  }
};

export const stopFetching = () => fetching?.abort();

export const chooseDictionary = () => document.getElementById('dictionary').click();

/** Notes the files the reader chose, and names them to the program. */
export const dictionaryChosen = (files) => {
  picked = [...files];
  if (picked.length) app.dictionary_chosen(picked.map(({ name }) => name));
};

// A worker of its own, so that neither the page nor the voice waits for it, and
// what it takes of memory is given back.
export const compileDictionary = (number, isPicked) => {
  const compiler = new Worker(new URL('./compiler.js', import.meta.url), { type: 'module' });
  const refuse = (why) => {
    compiler.terminate();
    app.dictionary_refused(number, String(why));
  };
  compiler.onerror = ({ message }) => refuse(message);
  compiler.onmessage = ({ data: { why, name, entries, skipped, bytes } }) => {
    if (!bytes) return refuse(why);
    compiler.terminate();
    app.dictionary_compiled(number, name, entries, skipped, bytes);
  };
  const files = isPicked ? picked : downloaded;
  compiler.postMessage({ compiled, files, tag: document.documentElement.lang });
  if (!isPicked) downloaded = [];
};

let worker;

const dismiss = () => {
  worker.terminate();
  worker = undefined;
  app.voice_ended();
};

export const openVoice = () => {
  if (!worker) {
    worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    worker.onerror = dismiss;
    worker.onmessage = ({ data: { opened, number, said, why } }) => {
      if (said) app.voice_spoke(number, said);
      else if (number) app.voice_refused(number, why);
      else if (opened === undefined) dismiss();
      else app.voice_opened(opened);
    };
  }
  worker.postMessage({ compiled });
};

export const speak = (number, speaker, sentence) => worker.postMessage({ number, speaker, sentence });

// The bar above the reader.

export const say = (id, text) => {
  for (const said of document.querySelectorAll(`[data-say="${id}"]`)) said.textContent = text;
};

export const sayIn = (tag) => {
  document.documentElement.lang = tag;
};

export const entitle = (title) => {
  document.title = title ? `${title} · LangDu` : 'LangDu 朗讀';
};

export const dress = (name, colour) => document.documentElement.style.setProperty(`--${name}`, colour);

// The canvas's renderer makes a cell as large as the ink of a full block, and
// tells no one how large that is, so it is measured here as it is there: 16
// pixels into 128 square, by what is half inked or more.

const SIDE = 128;
const cellOf = ({ font, px }) => {
  const pen = new OffscreenCanvas(SIDE, SIDE).getContext('2d');
  pen.textBaseline = 'top';
  // A browser smooths an edge by the colour too.
  pen.fillStyle = 'white';
  pen.font = `${px * devicePixelRatio}px '${font}', monospace`;
  pen.fillText('█', 16, 16);
  const ink = pen.getImageData(0, 0, SIDE, SIDE).data;
  const [columns, rows] = [new Set(), new Set()];
  for (let at = 0; at < SIDE * SIDE; at++) {
    if (ink[4 * at + 3] < 128) continue;
    columns.add(at % SIDE);
    rows.add(Math.floor(at / SIDE));
  }
  return [columns.size / devicePixelRatio, rows.size / devicePixelRatio];
};

let grid;

/** Leaves out of sight what is left beside and under the cells, which the renderer clears to black.
    Answers how many times as tall as it is wide a cell is. */
export const clipCanvas = () => {
  const reader = document.getElementById('reader');
  const canvas = reader.querySelector('canvas');
  if (!grid || !canvas) return;
  const [across, down] = cellOf(grid);
  const [right, bottom] = [canvas.clientWidth - grid.columns * across, canvas.clientHeight - grid.rows * down];
  canvas.style.clipPath = `inset(0 ${Math.max(right, 0)}px ${Math.max(bottom, 0)}px 0)`;
  reader.style.setProperty('--across', `${across}px`);
  reader.style.setProperty('--down', `${down}px`);
  return down / across;
};

export const trim = (columns, rows, font, px) => {
  grid = { columns, rows, font, px };
  return clipCanvas();
};

// A book's pictures, each on a canvas of its own over the cells that have it in
// half-blocks.

export const clearPictures = () => {
  for (const picture of document.querySelectorAll('#reader .picture')) picture.remove();
};

export const layPicture = ([column, row, columns, rows], across, pixels) => {
  const picture = document.createElement('canvas');
  const image = new ImageData(new Uint8ClampedArray(pixels), across);
  Object.assign(picture, { className: 'picture', width: image.width, height: image.height });
  picture.getContext('2d').putImageData(image, 0, 0);
  const placed = { left: [column, 'across'], top: [row, 'down'], width: [columns, 'across'], height: [rows, 'down'] };
  for (const [side, [cells, size]] of Object.entries(placed)) picture.style[side] = `calc(${cells} * var(--${size}))`;
  document.getElementById('reader').append(picture);
};

// A browser draws no frame of a page out of sight, and a reading aloud would
// stop at the end of its sentence: there the frames come by the clock.

const frames = [];

const turn = () => {
  for (const frame of frames.splice(0)) frame(performance.now());
};

export const runOutOfSight = () => {
  const drawn = requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (frame) => {
    frames.push(frame);
    return document.hidden ? setTimeout(turn, 100) : drawn(turn);
  };
  document.addEventListener('visibilitychange', () => setTimeout(turn));
};

// The player: one clip at a time, held where it was paused.

let speakers;
let clip;
let source;
let began = 0;
let held = 0;

const audio = () => (speakers ??= new AudioContext());

/** Lets sound out, which a browser allows from a key or a press on. */
export const allowSound = () => audio().resume();

const halt = () => {
  if (!source) return;
  source.onended = null;
  source.stop();
  source = undefined;
};

const playFrom = (seconds) => {
  halt();
  source = audio().createBufferSource();
  source.buffer = clip;
  source.connect(speakers.destination);
  source.onended = () => {
    source = undefined;
    held = clip.duration;
    clip = undefined;
  };
  began = speakers.currentTime - seconds;
  source.start(0, seconds);
};

export const playSound = (samples, rate) => {
  clip = audio().createBuffer(1, Math.max(samples.length, 1), rate);
  clip.copyToChannel(samples, 0);
  playFrom(0);
};

export const pauseSound = () => {
  held = soundPosition();
  halt();
};

export const resumeSound = () => {
  if (clip && !source) playFrom(held);
};

export const seekSound = (seconds) => {
  if (source) playFrom(seconds);
  else held = seconds;
};

export const stopSound = () => {
  halt();
  clip = undefined;
  held = 0;
};

export const soundPosition = () => (source ? Math.min(speakers.currentTime - began, clip.duration) : held);

export const isSilent = () => !clip;
