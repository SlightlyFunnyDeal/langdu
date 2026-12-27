// Tries the page out in Chrome: a first visit opens at a text and names the tab
// after it, About opens at its heading, a word opens its card, a dictionary is
// added, and a reload finds the text, the place in it and the dictionary again.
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

/** Waits until what is drawn has `text`. */
const see = async (text) => {
  for (const end = Date.now() + PATIENCE; Date.now() < end; await sleep(200)) {
    const { result } = await ask('Runtime.evaluate', { expression: DRAWN, awaitPromise: true, returnByValue: true });
    frame = result?.value ?? frame;
    if (frame.includes(text)) return console.log(`saw ${text}`);
  }
  await leave(`never saw ${text}`, 1);
};

/** Waits until `expression` holds on the page, which `what` says in words. */
const holds = async (what, expression) => {
  for (const end = Date.now() + PATIENCE; Date.now() < end; await sleep(200)) {
    const { result } = await ask('Runtime.evaluate', { expression });
    if (result?.value === true) return console.log(what);
  }
  await leave(`never: ${what}`, 1);
};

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

await ask('Runtime.enable');
await ask('Page.enable');
await ask('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/langdu/` });

await see('道可道');
await holds('the loading screen went', "!document.getElementById('cover')");
await holds('the tab is named', "document.title === '道德經 · LangDu'");
await ask('Runtime.evaluate', { expression: "document.getElementById('about').click()" });
await holds('About opened at its heading', "document.activeElement.id === 'info-title' && document.getElementById('info').scrollTop === 0");
await ask('Runtime.evaluate', { expression: "document.getElementById('info').close()" });
await enter();
await see('CC-CEDICT');
await press('Escape', 27);
await press('PageDown', 34);
await see('天下皆知');
await ask('Runtime.evaluate', { expression: choose });
await see('Imported Smoke');
// The place is written every other second.
await sleep(3000);
await ask('Page.reload');
await see('Books read before');
await enter();
await see('天下皆知');
await enter();
await see('CC-CEDICT  1/2');

await leave(wrong.length ? 'the page went wrong' : 'the page works', wrong.length ? 1 : 0);
