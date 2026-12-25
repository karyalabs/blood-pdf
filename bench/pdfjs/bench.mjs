// Times pdf.js in Chromium, where it is meant to run. Reads one JSON request per line and answers with one line, in the
// shape of engines/driver.c. Every request gets a tab of its own. The tab first draws another file three times, so the
// script is loaded and compiled before anything is timed: a native engine has no such start, and pdf.js is not charged for it.
import { chromium } from "playwright";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "node_modules/pdfjs-dist");
const warm = process.argv[2];
let current = null;
const types = { ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = http.createServer((req, res) => {
  // These two headers give the page a clock of 5 microseconds instead of 100.
  const headers = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" };
  const send = (body, type) => res.writeHead(200, { ...headers, "Content-Type": type }).end(body);
  const url = decodeURIComponent(req.url);
  if (url === "/") return send("<!doctype html><title>pdf.js</title>", "text/html");
  if (url === "/file") return send(fs.readFileSync(current), "application/pdf");
  if (url === "/warm") return send(fs.readFileSync(warm), "application/pdf");
  const file = path.join(root, path.normalize(url));
  if (!file.startsWith(root) || !fs.existsSync(file)) return res.writeHead(404, headers).end();
  send(fs.readFileSync(file), types[path.extname(file)] ?? "application/octet-stream");
});
await new Promise(done => server.listen(0, "127.0.0.1", done));
const origin = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch();

async function inPage(request) {
  const lib = await import("/build/pdf.min.mjs");
  lib.GlobalWorkerOptions.workerSrc = "/build/pdf.worker.min.mjs";
  const worker = new lib.PDFWorker();
  const load = async (url) => new Uint8Array(await (await fetch(url)).arrayBuffer());
  const open = (data) => lib.getDocument({
    data, worker, cMapUrl: "/cmaps/", cMapPacked: true, standardFontDataUrl: "/standard_fonts/", wasmUrl: "/wasm/", iccUrl: "/iccs/", verbosity: 0,
  }).promise;
  const draw = async (page, scale) => {
    const [w, h] = [page.view[2] - page.view[0], page.view[3] - page.view[1]];
    const s = w * h * scale * scale > 24e6 ? Math.sqrt(24e6 / (w * h)) : scale;
    const viewport = page.getViewport({ scale: s });
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.ceil(viewport.width - 1e-3));
    canvas.height = Math.max(1, Math.ceil(viewport.height - 1e-3));
    await page.render({ canvas, viewport }).promise;
    // Reading a pixel back waits until the canvas has really been drawn.
    canvas.getContext("2d").getImageData(0, 0, 1, 1);
    return canvas;
  };
  const warmUp = await load("/warm");
  for (let i = 0; i < 3; i++) {
    const doc = await open(warmUp.slice());
    await draw(await doc.getPage(1), request.scale);
    await doc.loadingTask.destroy();
  }
  const data = await load("/file");
  const start = performance.now();
  let doc;
  try { doc = await open(data); } catch (e) { return { ok: false, why: "open" }; }
  if (request.mode === "doc") {
    const pages = Math.min(doc.numPages, request.limit);
    let drawn = 0;
    for (let i = 1; i <= pages; i++) {
      try {
        const page = await doc.getPage(i);
        const canvas = await draw(page, request.scale);
        canvas.width = 0;
        page.cleanup();
        drawn++;
      } catch (e) {}
    }
    return { ok: true, pages, drawn, failed: pages - drawn, died: 0, workers: 1, ms: performance.now() - start };
  }
  if (request.mode === "check") {
    const pictures = {};
    for (const n of request.pages) {
      if (n > doc.numPages) continue;
      try {
        const canvas = await draw(await doc.getPage(n), request.scale);
        pictures[n] = canvas.toDataURL("image/png");
      } catch (e) {}
    }
    return { ok: true, pages: doc.numPages, pictures };
  }
  const page = await doc.getPage(1);
  const opened = performance.now();
  let canvas;
  try { canvas = await draw(page, request.scale); } catch (e) { return { ok: false, why: "draw" }; }
  const first = performance.now();
  const redraws = [];
  for (let i = 0; i < request.redraws; i++) {
    const t = performance.now();
    await draw(page, request.scale);
    redraws.push(performance.now() - t);
  }
  return { ok: true, pages: doc.numPages, width: canvas.width, height: canvas.height, init: 0, open: opened - start, first: first - opened, redraws };
}

console.log(JSON.stringify({ ready: true, browser: browser.version() }));
for await (const line of readline.createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  current = request.file;
  const context = await browser.newContext();
  let answer;
  try {
    const page = await context.newPage();
    await page.goto(origin);
    let timer;
    const late = new Promise((_, no) => { timer = setTimeout(() => no(new Error("timeout")), request.timeout * 1000); });
    const run = page.evaluate(inPage, request);
    run.catch(() => {});
    answer = await Promise.race([run, late]).finally(() => clearTimeout(timer));
    if (answer.pictures) {
      for (const [n, url] of Object.entries(answer.pictures)) fs.writeFileSync(path.join(request.dir, `${n}.png`), Buffer.from(url.split(",")[1], "base64"));
      answer.drawn = Object.fromEntries(Object.keys(answer.pictures).map(n => [n, ""]));
      delete answer.pictures;
    }
  } catch (e) {
    answer = { ok: false, why: e.message === "timeout" ? "timeout" : "crash" };
  }
  // Wait for the tab to be gone, so that it takes no time from the engine that comes next.
  await context.close().catch(() => {});
  console.log(JSON.stringify(answer));
}
await browser.close();
server.close();
