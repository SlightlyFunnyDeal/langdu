// Tries the page out in Chrome: a first visit opens at a text and names the tab
// after it, About opens at its heading, a word opens its card, a dictionary is
// added, a reload finds the text, the place in it and the dictionary again, and
// a picture is drawn in its own pixels while nothing covers it.
//
//   node .github/scripts/web-smoke.mjs SITE
//
// SITE is what scripts/build-web.sh made. CHROME names the browser, where it is
// not google-chrome. It needs nothing but Node.

import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { crc32, deflateSync } from 'node:zlib';

const [site] = process.argv.slice(2);
const PATIENCE = 60_000;
const KINDS = {
  '.css': 'text/css',
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.svg': 'image/svg+xml',
  '.wasm': 'application/wasm',
};

// Under /langdu/, where GitHub Pages has it, so an address from the root fails.
const server = createServer(async ({ url }, response) => {
  const [, folder, ...file] = new URL(url, 'http://site').pathname.split('/');
  const name = file.join('/') || 'index.html';
  try {
    if (folder !== 'langdu') throw new Error(folder);
    const bytes = await readFile(join(site, name));
    response.setHeader('Content-Type', KINDS[extname(name)] ?? 'application/octet-stream');
    response.end(bytes);
  } catch {
    response.writeHead(404).end();
  }
}).listen(0, '127.0.0.1');
await new Promise((ready) => server.once('listening', ready));

const profile = await mkdtemp(join(tmpdir(), 'web-smoke-'));
// Chrome's own sandbox is not to be had on every machine, and only our page is
// opened. The canvas is drawn without a graphics card.
const chrome = spawn(
  process.env.CHROME ?? 'google-chrome',
  [
    '--headless=new',
    '--no-first-run',
    '--no-sandbox',
    '--enable-unsafe-swiftshader',
    '--use-angle=swiftshader',
    '--remote-debugging-port=0',
    '--window-size=1200,800',
    `--user-data-dir=${profile}`,
    'about:blank',
  ],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);

const wrong = [];
let frame = '';
const leave = async (said, code) => {
  console.log(said);
  if (code) console.log([...wrong, frame].join('\n'));
  const over = new Promise((gone) => chrome.once('exit', gone));
  chrome.kill();
  await Promise.race([over, sleep(5000)]);
  await rm(profile, { recursive: true, force: true, maxRetries: 5 }).catch(() => {});
  process.exit(code);
};
chrome.on('error', (why) => leave(`Chrome did not start: ${why.message}`, 1));

const port = await new Promise((found) => {
  let said = '';
  chrome.stderr.on('data', (more) => {
    said += more;
    const at = said.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)/);
    if (at) found(at[1]);
  });
});
const tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const socket = new WebSocket(tabs.find(({ type }) => type === 'page').webSocketDebuggerUrl);
await new Promise((open) => socket.addEventListener('open', open, { once: true }));

const asked = new Map();
socket.addEventListener('message', ({ data }) => {
  const { id, result, method, params } = JSON.parse(data);
  asked.get(id)?.(result);
  asked.delete(id);
  if (method === 'Runtime.exceptionThrown') wrong.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
  if (method === 'Runtime.consoleAPICalled' && params.type === 'error') wrong.push(params.args.map((arg) => arg.value ?? arg.description).join(' '));
});
let count = 0;
const ask = (method, params = {}) =>
  new Promise((answered) => {
    asked.set(++count, answered);
    socket.send(JSON.stringify({ id: count, method, params }));
  });

// The program's own script, by the address the page asked for it at, so that
// what answers is the program running and not a second one.
const DRAWN = `(async () => {
  const at = performance.getEntriesByType('resource').find(({ name }) => name.includes('/pkg/langdu.js'));
  return at && document.querySelector('#reader canvas') ? (await import(at.name)).drawn() : '';
})()`;

const evaluate = async (expression) =>
  (await ask('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result?.value;

/** Waits until `isSo`, which `what` says in words. */
const until = async (what, isSo) => {
  for (const end = Date.now() + PATIENCE; Date.now() < end; await sleep(200)) {
    if (await isSo()) return console.log(what);
  }
  await leave(`never: ${what}`, 1);
};

/** Waits until what is drawn has `text`. */
const see = (text) =>
  until(`saw ${text}`, async () => {
    frame = (await evaluate(DRAWN)) ?? frame;
    return frame.includes(text);
  });

/** Waits until `expression` is true on the page. */
const holds = (what, expression) => until(what, async () => (await evaluate(expression)) === true);

const press = async (key, code, text) => {
  const pressed = { key, code: key, windowsVirtualKeyCode: code };
  await ask('Input.dispatchKeyEvent', { type: 'keyDown', ...pressed, text });
  await ask('Input.dispatchKeyEvent', { type: 'keyUp', ...pressed });
};
const enter = () => press('Enter', 13, '\r');

/** Chooses a dictionary of one word, as from the browser's own chooser. */
const choose = `(() => {
  const chosen = new DataTransfer();
  chosen.items.add(new File(['#NAME "Smoke"\\n二\\n\\t[m1]the smoke test[/m]\\n'], 'smoke.dsl'));
  const chooser = document.getElementById('dictionary');
  chooser.files = chosen.files;
  chooser.dispatchEvent(new Event('change'));
})()`;

const word = (...values) => Buffer.concat(values.map((value) => Buffer.from(Uint32Array.of(value).buffer)));

/** A PNG of `across` by `down` pixels, red on its left half and blue on its right. */
const png = (across, down) => {
  const line = Buffer.from([0, ...Array.from({ length: across }, (_, at) => (at < across / 2 ? [255, 0, 0] : [0, 0, 255])).flat()]);
  const chunk = (name, held) => {
    const named = Buffer.concat([Buffer.from(name), held]);
    return [word(held.length).swap32(), named, word(crc32(named)).swap32()];
  };
  const header = Buffer.concat([word(across, down).swap32(), Buffer.from([8, 2, 0, 0, 0])]);
  const lines = deflateSync(Buffer.concat(Array(down).fill(line)));
  const signature = Buffer.from('\x89PNG\r\n\x1a\n', 'latin1');
  return Buffer.concat([signature, ...chunk('IHDR', header), ...chunk('IDAT', lines), ...chunk('IEND', Buffer.alloc(0))]);
};

/** A zip of `files`, by name, none of them compressed. */
const zip = (files) => {
  const [local, central] = [[], []];
  let at = 0;
  for (const [name, content] of Object.entries(files)) {
    const held = Buffer.from(content);
    const sizes = Buffer.concat([Buffer.alloc(8), word(crc32(held), held.length, held.length, name.length)]);
    const entry = Buffer.concat([Buffer.from('PK\x03\x04\x0a\0'), sizes, Buffer.from(name), held]);
    central.push(Buffer.from('PK\x01\x02\x0a\0\x0a\0'), sizes, Buffer.alloc(10), word(at), Buffer.from(name));
    local.push(entry);
    at += entry.length;
  }
  const count = Object.keys(files).length;
  const names = Buffer.concat(central);
  const end = [Buffer.from('PK\x05\x06\0\0\0\0'), word(count * 0x10001, names.length, at), Buffer.alloc(2)];
  return Buffer.concat([...local, names, ...end]);
};

const pictured = zip({
  mimetype: 'application/epub+zip',
  'META-INF/container.xml':
    '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="b.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
  'b.opf': `<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>畫</dc:title></metadata>
<manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="p" href="p.png" media-type="image/png"/></manifest>
<spine><itemref idref="a"/></spine></package>`,
  'a.xhtml': '<html xmlns="http://www.w3.org/1999/xhtml"><body><p>看圖說話。</p><p><img src="p.png" alt=""/></p></body></html>',
  'p.png': png(400, 200),
});

/** Opens the book of one picture, as from the browser's own chooser. */
const openPictured = `(() => {
  const chosen = new DataTransfer();
  const bytes = Uint8Array.from(atob('${pictured.toString('base64')}'), (byte) => byte.charCodeAt(0));
  chosen.items.add(new File([bytes], 'picture.epub'));
  const chooser = document.getElementById('file');
  chooser.files = chosen.files;
  chooser.dispatchEvent(new Event('change'));
})()`;

/** Whether the picture is out, over the cells it is drawn in, with its red on the left. */
const isPictured = `(async () => {
  const [picture, ...others] = document.querySelectorAll('#reader .picture');
  if (!picture || others.length) return false;
  const rows = (await ${DRAWN}).split('\\n');
  const row = rows.findIndex((line) => line.includes('▀'));
  const placed = [picture.style.top, picture.style.height];
  const down = rows.filter((line) => line.includes('▀')).length;
  const { width, height } = picture.getBoundingClientRect();
  const at = (x) => String(picture.getContext('2d').getImageData(x, picture.height / 2, 1, 1).data);
  return String(placed) === \`calc(\${row} * var(--down)),calc(\${down} * var(--down))\`
    && Math.abs(width / height / 2 - 1) < 0.1 && at(10) === '255,0,0,255' && at(picture.width - 10) === '0,0,255,255';
})()`;

await ask('Runtime.enable');
await ask('Page.enable');
await ask('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/langdu/` });

await see('道可道');
await holds('the loading screen went', "!document.getElementById('cover')");
await holds('the tab is named', "document.title === '道德經 · LangDu'");
await evaluate("document.getElementById('about').click()");
await holds('About opened at its heading', "document.activeElement.id === 'info-title' && document.getElementById('info').scrollTop === 0");
await evaluate("document.getElementById('info').close()");
await enter();
await see('CC-CEDICT');
await press('Escape', 27);
await press('PageDown', 34);
await see('天下皆知');
await evaluate(choose);
await see('Imported Smoke');
// The place is written every other second.
await sleep(3000);
await ask('Page.reload');
await see('Books read before');
await holds('the tab is named with nothing open', "document.title === 'LangDu 朗讀'");
await enter();
await see('天下皆知');
await enter();
await see('CC-CEDICT  1/2');
await press('Escape', 27);
await evaluate(openPictured);
await see('看圖說話');
await holds('the picture is drawn over its cells', isPictured);
await press('?', 191, '?');
await holds('what covers the picture takes it away', "!document.querySelector('#reader .picture')");
await press('Escape', 27);
await holds('the picture is drawn again', isPictured);

await leave(wrong.length ? 'the page went wrong' : 'the page works', wrong.length ? 1 : 0);
