// smoke.c for the WebAssembly build: node smoke.mjs [-s SCALE] [-r RUNS] FILE.pdf ...
// The lines are the same as those of smoke.c without a font folder, so the two can be compared.
import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { load } from "../../bindings/node/index.mjs";

const PAGE_LIMIT = 8;

/** 64-bit FNV-1a in two halves. */
function hash(bytes) {
  let hi = 0xcbf29ce4, lo = 0x84222325;
  for (const b of bytes) {
    lo = (lo ^ b) >>> 0;
    const low = lo * 0x1b3;
    hi = (Math.imul(hi, 0x1b3) + Math.floor(low / 2 ** 32) + (lo << 8)) >>> 0;
    lo = low >>> 0;
  }
  return hi.toString(16).padStart(8, "0") + lo.toString(16).padStart(8, "0");
}

const args = process.argv.slice(2);
let scale = 1, runs = 1;
while (args[0]?.startsWith("-")) {
  const [flag, value] = args.splice(0, 2);
  if (flag === "-s") scale = Number(value);
  else if (flag === "-r") runs = Number(value);
  else throw new Error(`unknown option ${flag}`);
}
const pdf = await load();
for (const file of args) {
  const name = basename(file);
  let doc;
  try { doc = pdf.open(readFileSync(file), { fonts: () => null }); } catch (e) { console.log(`${name} refused ${e.code ?? e} trap 0`); continue; }
  for (let i = 0; i < Math.min(doc.pageCount, PAGE_LIMIT); i++) {
    try {
      let best = Infinity, page;
      for (let r = 0; r < runs; r++) {
        const start = performance.now();
        page = doc.render(i, { scale });
        best = Math.min(best, performance.now() - start);
      }
      let text = "0".repeat(16);
      try { text = hash(new TextEncoder().encode(doc.text(i).text)); } catch { /* as in smoke.c */ }
      console.log(`${name} ${i + 1} ${page.width}x${page.height} ${hash(page.data)} ${text} ${best.toFixed(2)}`);
    } catch (e) { console.log(`${name} ${i + 1} failed ${e.code ?? e} trap 0`); if (e.code === -100) break; }
  }
  doc.close();
}
