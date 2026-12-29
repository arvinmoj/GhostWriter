// Run with: npm run test:scripts
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { gzipSync } from "node:zlib";
import { fetchModels } from "./fetch-models.mjs";

const sha = (b) => createHash("sha256").update(b).digest("hex");
const plain = Buffer.from("pretend model weights");
const gz = gzipSync(plain);
const good = { name: "m.bin", gzSha256: sha(gz), sha256: sha(plain) };

async function withServer(body, run) {
  let hits = 0;
  const server = createServer((req, res) => {
    hits += 1;
    if (req.url !== "/m.bin.gz") return res.writeHead(404).end();
    res.end(body);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const dir = await mkdtemp(join(tmpdir(), "gw-models-"));
  try {
    const baseUrl = `http://127.0.0.1:${server.address().port}`;
    await run({
      dir,
      hits: () => hits,
      fetch: (file = good) => fetchModels({ baseUrl, dir, files: [file], log: () => {} }),
    });
  } finally {
    server.close();
    await rm(dir, { recursive: true, force: true });
  }
}

test("downloads, verifies and un-gzips", () =>
  withServer(gz, async ({ dir, fetch }) => {
    await fetch();
    assert.deepEqual(await readFile(join(dir, "m.bin")), plain);
    assert.deepEqual(await readdir(dir), ["m.bin"]);
  }));

test("a second run does not download again", () =>
  withServer(gz, async ({ fetch, hits }) => {
    await fetch();
    await fetch();
    assert.equal(hits(), 1);
  }));

test("a damaged local file is replaced", () =>
  withServer(gz, async ({ dir, fetch }) => {
    await writeFile(join(dir, "m.bin"), "truncated");
    await fetch();
    assert.deepEqual(await readFile(join(dir, "m.bin")), plain);
  }));

test("a download with the wrong checksum fails and writes nothing", () =>
  withServer(gzipSync(Buffer.from("tampered")), async ({ dir, fetch }) => {
    await assert.rejects(fetch(), /sha256 mismatch for m\.bin\.gz/);
    assert.deepEqual(await readdir(dir), []);
  }));

test("a wrong un-gzipped checksum fails and writes nothing", () =>
  withServer(gz, async ({ dir, fetch }) => {
    await assert.rejects(fetch({ ...good, sha256: sha("other") }), /sha256 mismatch for m\.bin\b/);
    assert.deepEqual(await readdir(dir), []);
  }));

test("an HTTP error fails", () =>
  withServer(gz, async ({ fetch }) => {
    await assert.rejects(fetch({ ...good, name: "missing" }), /HTTP 404/);
  }));
