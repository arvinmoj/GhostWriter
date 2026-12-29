// Downloads the dictation models into src-tauri/models/ (gitignored).
// Build-time only; the app itself never uses the network for dictation.
// Behind a proxy, Node 24+ needs NODE_USE_ENV_PROXY=1.
import { createHash } from "node:crypto";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gunzipSync } from "node:zlib";

const REVISION = "7a22af6ecb5b28aab96afb92be6b528b079a4d7d";
const BASE_URL = `https://huggingface.co/TelegramMessenger/TinyASR/resolve/${REVISION}/models`;
const DIR = fileURLToPath(new URL("../src-tauri/models", import.meta.url));

// sha256 of the downloaded .gz and of the un-gzipped file.
const FILES = [
  {
    name: "en-fa.tzf",
    gzSha256: "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411",
    sha256: "35464d05b0f542c898a1194fb7d5abcb99f2743760abcf4dc48934e08a0583c8",
  },
  {
    name: "silero_vad.onnx",
    gzSha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
  },
  {
    name: "tinylid.bin",
    gzSha256: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876",
    sha256: "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
  },
];

const sha256 = (data) => createHash("sha256").update(data).digest("hex");

function verify(name, data, expected) {
  const actual = sha256(data);
  if (actual !== expected) {
    throw new Error(`sha256 mismatch for ${name}: expected ${expected}, got ${actual}`);
  }
}

export async function fetchModels({
  baseUrl = BASE_URL,
  dir = DIR,
  files = FILES,
  log = console.log,
} = {}) {
  await mkdir(dir, { recursive: true });
  for (const file of files) {
    const path = join(dir, file.name);
    const existing = await readFile(path).catch((e) => {
      if (e.code === "ENOENT") return null;
      throw e;
    });
    if (existing && sha256(existing) === file.sha256) {
      log(`${file.name}: already present`);
      continue;
    }

    const url = `${baseUrl}/${file.name}.gz`;
    log(`${file.name}: downloading ${url}`);
    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status} for ${url}`);
    const gz = Buffer.from(await response.arrayBuffer());
    verify(`${file.name}.gz`, gz, file.gzSha256);
    const data = gunzipSync(gz);
    verify(file.name, data, file.sha256);

    // Rename so an interrupted run cannot leave a half-written model.
    await writeFile(`${path}.partial`, data);
    await rename(`${path}.partial`, path);
    log(`${file.name}: ok`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  fetchModels().catch((e) => {
    console.error(`fetch-models failed: ${e.message}`);
    process.exit(1);
  });
}
