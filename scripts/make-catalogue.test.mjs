import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { gzipSync } from "node:zlib";

import { makeCatalogue, renderTable } from "./make-catalogue.mjs";

const REV = "a".repeat(40);
const sha = (data) => createHash("sha256").update(data).digest("hex");
const PACKS = { "en-fa": "one", fa: "twotwo", uz: "three" };
const LANGS = { "en-fa": ["en", "fa"], fa: ["fa"], uz: ["uz-Latn", "uz-Cyrl"] };
const META = {
  engine: "e".repeat(40),
  names: { en: "English", fa: "Persian", "uz-latn": "Uzbek (Latin)", "uz-cyrl": "Uzbek (Cyrillic)" },
  preferred: { fa: { pack: "en-fa", reason: "bundled" } },
  exclude: {},
};

let server, base, served, requests, cacheDir, listedRevision;

before(async () => {
  server = createServer((req, res) => {
    requests.push(req.url);
    if (req.url === `/api/revision/${REV}?blobs=true`) {
      const siblings = Object.entries(PACKS).map(([name, text]) => {
        const gz = gzipSync(text);
        return { rfilename: `models/${name}.tzf.gz`, size: gz.length, lfs: { sha256: sha(gz) } };
      });
      siblings.push({ rfilename: "models/tinylid.bin.gz", size: 1, lfs: { sha256: sha("x") } });
      return res.end(JSON.stringify({ sha: listedRevision, siblings }));
    }
    const name = req.url.match(/\/models\/(.+)\.tzf\.gz$/)?.[1];
    if (name in served) return res.end(served[name]);
    res.writeHead(404).end();
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  base = `http://127.0.0.1:${server.address().port}`;
});
after(() => server.close());

beforeEach(async () => {
  if (cacheDir) await rm(cacheDir, { recursive: true, force: true });
  cacheDir = await mkdtemp(join(tmpdir(), "catalogue-"));
  requests = [];
  listedRevision = REV;
  served = Object.fromEntries(Object.entries(PACKS).map(([n, t]) => [n, gzipSync(t)]));
});
after(() => rm(cacheDir, { recursive: true, force: true }));

const probe = async (path) => {
  const name = path.split("/").pop().replace(".tzf", "");
  return { langs: LANGS[name], load_ms: 5, peak_kb: 2048 };
};
const make = (options = {}) =>
  makeCatalogue({
    revision: REV,
    apiUrl: `${base}/api`,
    repoUrl: `${base}/repo`,
    cacheDir,
    meta: META,
    probe,
    log: () => {},
    ...options,
  });

test("describes every pack with its pinned url, sizes, hashes and languages", async () => {
  const { catalogue } = await make();
  assert.equal(catalogue.revision, REV);
  assert.equal(catalogue.engine, META.engine);
  assert.deepEqual(catalogue.packs.map((p) => p.name), ["en-fa", "fa", "uz"]);
  const gz = served.fa;
  assert.deepEqual(catalogue.packs[1], {
    name: "fa",
    file: "fa.tzf",
    url: `${base}/repo/resolve/${REV}/models/fa.tzf.gz`,
    gz_size: gz.length,
    gz_sha256: sha(gz),
    size: PACKS.fa.length,
    sha256: sha(PACKS.fa),
    languages: ["fa"],
  });
  assert.equal(await readFile(join(cacheDir, "fa.tzf"), "utf8"), PACKS.fa);
});

test("lists each language once, by name, with a preferred pack and the reason", async () => {
  const { catalogue } = await make();
  assert.deepEqual(catalogue.languages, [
    { code: "en", name: "English", pack: "en-fa", reason: "the only pack that has it" },
    { code: "fa", name: "Persian", pack: "en-fa", reason: "bundled" },
    { code: "uz-Cyrl", name: "Uzbek (Cyrillic)", pack: "uz", reason: "the only pack that has it" },
    { code: "uz-Latn", name: "Uzbek (Latin)", pack: "uz", reason: "the only pack that has it" },
  ]);
});

test("uses a cached download instead of fetching it again", async () => {
  await make();
  requests = [];
  await make();
  assert.deepEqual(requests, [`/api/revision/${REV}?blobs=true`]);
});

test("refetches a damaged cached download", async () => {
  await writeFile(join(cacheDir, "fa.tzf.gz"), "junk");
  const { catalogue } = await make();
  assert.equal(catalogue.packs[1].gz_sha256, sha(served.fa));
});

test("stops on a download that does not match the published hash", async () => {
  served.fa = gzipSync("tampered");
  await assert.rejects(make(), /fa\.tzf\.gz/);
});

test("leaves out a pack that does not load, and records why", async () => {
  const failing = async (path) => {
    if (path.endsWith("uz.tzf")) throw new Error("unknown tensor");
    return probe(path);
  };
  const { catalogue, excluded } = await make({ probe: failing });
  assert.deepEqual(catalogue.packs.map((p) => p.name), ["en-fa", "fa"]);
  assert.deepEqual(catalogue.languages.map((l) => l.code), ["en", "fa"]);
  assert.deepEqual(excluded, [{ name: "uz", reason: "does not load: unknown tensor" }]);
});

test("fails when no pack loads, since the setup is then at fault", async () => {
  const broken = async () => {
    throw new Error("vad file: cannot read");
  };
  await assert.rejects(make({ probe: broken }), /no pack loads: does not load: vad file/);
});

test("leaves out a pack the metadata excludes, and records why", async () => {
  const meta = { ...META, exclude: { uz: "gives nonsense" } };
  const { catalogue, excluded } = await make({ meta });
  assert.deepEqual(catalogue.packs.map((p) => p.name), ["en-fa", "fa"]);
  assert.deepEqual(excluded, [{ name: "uz", reason: "gives nonsense" }]);
});

test("refuses a code without a readable name", async () => {
  const meta = { ...META, names: { ...META.names, fa: undefined } };
  await assert.rejects(make({ meta }), /no name for "fa"/);
});

test("refuses two languages with the same name", async () => {
  const meta = { ...META, names: { ...META.names, "uz-cyrl": "Uzbek (Latin)" } };
  await assert.rejects(make({ meta }), /Uzbek \(Latin\)/);
});

test("refuses a shared language without a valid preferred pack", async () => {
  await assert.rejects(make({ meta: { ...META, preferred: {} } }), /preferred pack for "fa"/);
  const preferred = { fa: { pack: "uz", reason: "wrong" } };
  await assert.rejects(make({ meta: { ...META, preferred } }), /preferred pack for "fa"/);
});

test("refuses a revision that is not a full commit hash", async () => {
  await assert.rejects(make({ revision: "main" }), /40-character/);
});

test("refuses a listing from a different revision before fetching any pack", async () => {
  listedRevision = "b".repeat(40);
  await assert.rejects(make(), /listing revision mismatch/);
  assert.deepEqual(requests, [`/api/revision/${REV}?blobs=true`]);
});

test("does not retain recognizer output in measurements", async () => {
  const { measurements } = await make({
    probe: async (path) => ({ ...await probe(path), texts: ["not a measurement"] }),
  });
  assert.deepEqual(Object.keys(measurements[0]), ["name", "gz_size", "size", "langs", "load_ms", "peak_kb"]);
});

test("renders one measured row per pack", async () => {
  const { measurements } = await make();
  const rows = renderTable(measurements).split("\n");
  assert.equal(rows.length, 2 + 3);
  assert.match(rows[3], /^\| fa \| fa \| 0\.0 \| 0\.0 \| 5 \| 2 \|$/);
});
