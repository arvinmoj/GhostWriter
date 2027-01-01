// Generates src-tauri/catalogue.json, the recognizer packs the app offers, from
// one revision of the Hugging Face repository. See docs/dictation-languages.md.
//
//   cargo build --release --example probe_pack --manifest-path src-tauri/Cargo.toml
//   NODE_USE_ENV_PROXY=1 node scripts/make-catalogue.mjs --revision <commit> --cache <dir>
//
// Downloads about 1.35 GB into the cache directory (the unpacked packs need as
// much again). The proxy variable is only needed behind a proxy.
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs, promisify } from "node:util";
import { gunzipSync } from "node:zlib";

const REPO = "TelegramMessenger/TinyASR";
const root = (path) => fileURLToPath(new URL(`../${path}`, import.meta.url));

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const normal = (code) => code.toLowerCase().replaceAll("_", "-");

async function get(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`HTTP ${response.status} for ${url}`);
  return response;
}

async function cachedDownload(url, path, expected, log) {
  const existing = await readFile(path).catch((e) => {
    if (e.code === "ENOENT") return null;
    throw e;
  });
  if (existing && sha256(existing) === expected) return existing;
  log(`downloading ${url}`);
  const data = Buffer.from(await (await get(url)).arrayBuffer());
  if (sha256(data) !== expected) {
    throw new Error(`sha256 mismatch for ${url}: expected ${expected}, got ${sha256(data)}`);
  }
  await writeFile(`${path}.partial`, data);
  await rename(`${path}.partial`, path);
  return data;
}

function listLanguages(packs, meta) {
  const byCode = new Map();
  for (const pack of packs) {
    for (const code of pack.languages) {
      const entry = byCode.get(normal(code)) ?? { code, packs: [] };
      entry.packs.push(pack.name);
      byCode.set(normal(code), entry);
    }
  }
  const named = new Map();
  return [...byCode.keys()].sort().map((key) => {
    const { code, packs: having } = byCode.get(key);
    const name = meta.names[key];
    if (!name) throw new Error(`no name for "${code}" in the metadata`);
    if (named.has(name)) {
      throw new Error(`"${named.get(name)}" and "${code}" are both named ${name}`);
    }
    named.set(name, code);

    if (having.length === 1) {
      return { code, name, pack: having[0], reason: "the only pack that has it" };
    }
    const choice = meta.preferred[key];
    if (!choice?.reason || !having.includes(choice.pack)) {
      throw new Error(`no valid preferred pack for "${code}", which is in ${having.join(", ")}`);
    }
    return { code, name, pack: choice.pack, reason: choice.reason };
  });
}

export async function makeCatalogue({
  revision,
  cacheDir,
  meta,
  probe,
  apiUrl = `https://huggingface.co/api/models/${REPO}`,
  repoUrl = `https://huggingface.co/${REPO}`,
  log = console.log,
}) {
  if (!/^[0-9a-f]{40}$/.test(revision)) {
    throw new Error("the revision must be a full 40-character commit hash");
  }
  await mkdir(cacheDir, { recursive: true });

  const listing = await (await get(`${apiUrl}/revision/${revision}?blobs=true`)).json();
  if (listing.sha !== revision) throw new Error(`listing revision mismatch for ${revision}`);
  const files = listing.siblings
    .filter((s) => /^models\/[^/]+\.tzf\.gz$/.test(s.rfilename))
    .sort((a, b) => (a.rfilename < b.rfilename ? -1 : 1));
  if (files.length === 0) throw new Error(`no recognizer packs at ${revision}`);

  const packs = [];
  const excluded = [];
  const measurements = [];
  for (const { rfilename, size: gzSize, lfs } of files) {
    const name = rfilename.slice("models/".length, -".tzf.gz".length);
    const url = `${repoUrl}/resolve/${revision}/${rfilename}`;
    const gzPath = join(cacheDir, `${name}.tzf.gz`);
    const gz = await cachedDownload(url, gzPath, lfs.sha256, log);
    if (gz.length !== gzSize) throw new Error(`wrong size for ${name}.tzf.gz`);
    const data = gunzipSync(gz);
    const path = join(cacheDir, `${name}.tzf`);
    await writeFile(path, data);

    const row = { name, gz_size: gz.length, size: data.length };
    let loaded;
    try {
      loaded = await probe(path);
    } catch (e) {
      excluded.push({ name, reason: `does not load: ${e.message}` });
      measurements.push(row);
      continue;
    }
    const { langs, load_ms, peak_kb } = loaded;
    measurements.push({ ...row, langs, load_ms, peak_kb });
    log(`${name}: ${langs.join(", ")}`);

    if (meta.exclude[name]) {
      excluded.push({ name, reason: meta.exclude[name] });
      continue;
    }
    packs.push({
      name,
      file: `${name}.tzf`,
      url,
      gz_size: gz.length,
      gz_sha256: lfs.sha256,
      size: data.length,
      sha256: sha256(data),
      languages: langs,
    });
  }

  // Nothing loading at all means a broken probe or VAD file, not 38 bad packs.
  if (measurements.every((m) => !m.langs)) {
    throw new Error(`no pack loads: ${excluded[0].reason}`);
  }

  const catalogue = {
    revision,
    engine: meta.engine,
    packs,
    languages: listLanguages(packs, meta),
  };
  return { catalogue, excluded, measurements };
}

/** The Markdown table of docs/dictation-languages.md. Sizes are MB (10^6 bytes), memory MiB. */
export function renderTable(measurements) {
  const mb = (bytes) => (bytes / 1e6).toFixed(1);
  return [
    "| Pack | `langs()` | Download MB | Unpacked MB | Load ms | Peak MiB |",
    "|---|---|---|---|---|---|",
    ...measurements.map((m) => {
      const loaded = m.langs
        ? [m.load_ms, m.peak_kb == null ? "?" : Math.round(m.peak_kb / 1024)]
        : ["does not load", ""];
      const cells = [m.name, m.langs?.join(", ") ?? "", mb(m.gz_size), mb(m.size), ...loaded];
      return `| ${cells.join(" | ")} |`;
    }),
  ].join("\n");
}

async function main() {
  const { values } = parseArgs({
    options: {
      revision: { type: "string" },
      cache: { type: "string" },
      probe: { type: "string", default: root("src-tauri/target/release/examples/probe_pack") },
      vad: { type: "string", default: root("src-tauri/models/silero_vad.onnx") },
      // Decoded by every pack, so that peak memory includes recognition.
      clip: { type: "string", default: root("src-tauri/tests/fixtures/en.wav") },
      out: { type: "string", default: root("src-tauri/catalogue.json") },
    },
  });
  if (!values.revision || !values.cache) {
    throw new Error("usage: make-catalogue.mjs --revision <commit> --cache <dir>");
  }
  // One process per pack, so its peak memory is its own.
  const probe = async (path) => {
    try {
      const { stdout } = await promisify(execFile)(values.probe, [path, values.vad, `=${values.clip}`]);
      return JSON.parse(stdout);
    } catch (e) {
      if (e.code === "ENOENT") throw e;
      throw new Error(e.stderr?.trim() || e.message);
    }
  };
  const meta = JSON.parse(await readFile(root("scripts/catalogue-meta.json"), "utf8"));
  // A missing probe must not read as 38 packs that do not load.
  await readFile(values.probe);
  const { catalogue, excluded, measurements } = await makeCatalogue({
    revision: values.revision,
    cacheDir: values.cache,
    meta,
    probe,
  });
  await writeFile(values.out, `${JSON.stringify(catalogue, null, 2)}\n`);
  await writeFile(join(values.cache, "measurements.json"), JSON.stringify(measurements, null, 2));
  await writeFile(join(values.cache, "table.md"), `${renderTable(measurements)}\n`);
  console.log(`${catalogue.packs.length} packs, ${catalogue.languages.length} languages`);
  for (const { name, reason } of excluded) console.log(`left out ${name}: ${reason}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`make-catalogue failed: ${e.message}`);
    process.exit(1);
  });
}
