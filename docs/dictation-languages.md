# Dictation languages: which packs work

Measured 2026-12-31 on the development host (i7-1165G7, Ubuntu 24.04). Models: `TelegramMessenger/TinyASR` revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`.[1] Engine: GhostWriter's pinned TinyASR `39021c5372df3d311c9968583c60331e03ab097b`.[2]

## Result

- All 38 recognizer packs matched their published sha256 and loaded. **None is left out** of `src-tauri/catalogue.json`. It offers 94 language codes.
- **15 packs differ** from the copies in the engine's own repository: `ar`, `bg-sr-hr-bs-sl-mk`, `fa`, `hi-mr-ur`, `id-ms`, `kk-ky`, `ku`, `pl-cs-sk`, `tg`, `th-lo`, `tr-az`, `tt-ba`, `uz`, `vi`, `zh`. These account for 117 of the 270 recognition runs. All 38 packs decoded at least one clip with recognizable output against its reference; no engine change was required. The 94 selectable codes include dialects and script variants, so this is not a count of distinct spoken languages.
- **Loaded only (10 codes):** Sinhala (`si`) and the Arabic variants `ar-Gulf`, `ar-IQ`, `ar-MA`, `ar-DZ`, `ar-TN`, `ar-LY`, `ar-SD`, `ar-YE`, `ar-MR`. No suitable reference clip was run for these modes. The other codes of both packs were exercised with speech. An OpenSLR Sinhala source was located but no matching audio/reference pair was recovered in this run.[6]

## Load time and memory

One process per pack: load the recognizer and Silero VAD, then decode `tests/fixtures/en.wav` (3.3 s) in the pack's first language for measurement only; this does not establish recognition in other languages. Four threads, `--release` profile, warm file cache. Peak is the probe process's `VmHWM`, including this decode but excluding TinyLID, microphone capture and the rest of the app. MB is 10^6 bytes; exact byte sizes and SHA-256 values are in the catalogue.

| Pack | `langs()` | Download MB | Unpacked MB | Load ms | Peak MiB |
|---|---|---|---|---|---|
| am | am | 36.7 | 41.2 | 231 | 68 |
| ar | ar, ar-EG, ar-Levantine, ar-Gulf, ar-IQ, ar-MA, ar-DZ, ar-TN, ar-LY, ar-SD, ar-YE, ar-MR | 31.3 | 47.7 | 247 | 81 |
| be | be | 36.8 | 41.2 | 212 | 67 |
| bg-sr-hr-bs-sl-mk | bg, sr, sr_latn, hr, bs, sl, mk | 36.8 | 41.2 | 218 | 70 |
| bn | bn | 35.8 | 40.1 | 245 | 67 |
| el | el | 35.8 | 40.1 | 205 | 67 |
| en-es-it-pt | en, es, it, pt | 32.2 | 36.9 | 197 | 62 |
| en-fa | en, fa | 30.1 | 34.6 | 199 | 65 |
| en-km | en, km | 30.1 | 34.6 | 187 | 65 |
| en-ru-uk | en, ru, uk | 33.4 | 38.3 | 200 | 63 |
| fa | fa | 35.8 | 40.1 | 209 | 66 |
| fr-de | fr, de | 32.3 | 37.0 | 188 | 64 |
| gu-bn-pa-si-or-as | gu, bn, pa, si, or, as | 38.3 | 42.8 | 212 | 71 |
| he | he | 37.8 | 42.2 | 207 | 69 |
| hi-mr-ur | hi, hi-Deva, mr, mr-Deva, ur | 31.8 | 42.9 | 217 | 74 |
| hu-fi-et | hu, fi, et | 37.8 | 42.2 | 252 | 69 |
| id-ms | id, ms | 31.3 | 37.0 | 217 | 66 |
| ja | ja, ja-Hira, ja-Kana | 38.8 | 43.3 | 222 | 74 |
| ka-hy | ka, hy | 36.8 | 41.2 | 237 | 68 |
| kk-ky | kk, ky | 37.8 | 42.2 | 218 | 70 |
| ko | ko | 37.8 | 42.2 | 216 | 69 |
| ku | ku-Kurmanji, ku-Sorani | 36.8 | 41.2 | 209 | 67 |
| lt-lv | lt, lv | 36.8 | 41.2 | 213 | 68 |
| mn | mn | 36.7 | 41.2 | 204 | 68 |
| my | my | 35.8 | 40.1 | 214 | 66 |
| nl-sv-no-da-is-af | nl, sv, no-Bokmål, no-Nynorsk, da, is, af | 38.3 | 42.8 | 235 | 79 |
| pl-cs-sk | pl, cs, sk | 31.8 | 39.7 | 197 | 68 |
| ro-sq | ro, sq | 36.8 | 41.2 | 209 | 67 |
| ta-te-kn-ml | ta, te, kn, ml | 38.7 | 43.3 | 262 | 70 |
| tg | tg | 36.7 | 41.2 | 264 | 67 |
| th-lo | th, lo | 36.8 | 41.2 | 234 | 68 |
| tk | tk | 36.8 | 41.2 | 238 | 68 |
| tr-az | tr, az | 31.3 | 37.0 | 220 | 67 |
| tt-ba | tt, ba | 37.8 | 42.2 | 216 | 71 |
| uz | en, uz-Latn, uz-Latin-Russian, uz-Cyrl | 34.2 | 39.2 | 208 | 71 |
| vi | vi | 36.8 | 41.2 | 206 | 66 |
| yue | yue | 39.7 | 44.4 | 209 | 71 |
| zh | zh-Hans, zh-Hant | 37.2 | 49.9 | 238 | 79 |

## What was heard

270 decodes across 222 distinct openly licensed clips. Clip IDs and per-clip scores are in [dictation-language-clips.tsv](dictation-language-clips.tsv); no audio or transcriptions are included. FLEURS = `google/fleurs` `dev` split, revision `70bb2e84b976b7e960aa89f1c648e09c59f894dd`, CC BY 4.0.[3] CV = Common Voice 22.0 `dev` split, CC0, from the mirror `fsicoli/common_voice_22_0` revision `ae911de250fe9375d08e2daa2105b671d659d446`.[4] Arabic Speech Corpus = Nawar Halabi’s Damascene recordings, CC BY 4.0.[5] Clips were converted to 16 kHz mono signed PCM and sent directly to the indicated code. CER is the arithmetic mean of per-clip character error rates after NFKC, lowercasing, ignoring punctuation and spacing, stripping Arabic vowel marks, and normalizing Arabic/Persian yeh and kaf. This is a smoke test, **not a general measure of accuracy**: digits against number words and foreign names count as errors.

| Pack | Code | Clips | CER % |
|---|---|---|---|
| am | am | 3 × FLEURS am_et | 3.1 |
| ar | ar | 3 × FLEURS ar_eg | 1.6 |
| ar | ar-EG | 3 × FLEURS ar_eg | 1.6 |
| ar | ar-Levantine | 3 × Arabic Speech Corpus | not scored |
| be | be | 3 × FLEURS be_by | 4.0 |
| bg-sr-hr-bs-sl-mk | bg | 3 × FLEURS bg_bg | 0.5 |
| bg-sr-hr-bs-sl-mk | sr | 3 × FLEURS sr_rs | 0.0 |
| bg-sr-hr-bs-sl-mk | sr_latn | 3 × FLEURS sr_rs | not scored |
| bg-sr-hr-bs-sl-mk | hr | 3 × FLEURS hr_hr | 1.9 |
| bg-sr-hr-bs-sl-mk | bs | 3 × FLEURS bs_ba | 6.0 |
| bg-sr-hr-bs-sl-mk | sl | 3 × FLEURS sl_si | 0.5 |
| bg-sr-hr-bs-sl-mk | mk | 3 × FLEURS mk_mk | 0.8 |
| bn | bn | 3 × FLEURS bn_in | 3.1 |
| el | el | 3 × FLEURS el_gr | 0.0 |
| en-es-it-pt | en | 3 × FLEURS en_us | 1.3 |
| en-es-it-pt | es | 3 × FLEURS es_419 | 2.1 |
| en-es-it-pt | it | 3 × FLEURS it_it | 1.1 |
| en-es-it-pt | pt | 3 × FLEURS pt_br | 5.5 |
| en-fa | en | 3 × FLEURS en_us | 1.6 |
| en-fa | fa | 3 × FLEURS fa_ir | 2.1 |
| en-km | en | 3 × FLEURS en_us | 0.8 |
| en-km | km | 3 × FLEURS km_kh | 16.2 |
| en-ru-uk | en | 3 × FLEURS en_us | 1.3 |
| en-ru-uk | ru | 3 × FLEURS ru_ru | 6.5 |
| en-ru-uk | uk | 3 × FLEURS uk_ua | 8.3 |
| fa | fa | 3 × FLEURS fa_ir | 2.1 |
| fr-de | fr | 3 × FLEURS fr_fr | 4.2 |
| fr-de | de | 3 × FLEURS de_de | 2.9 |
| gu-bn-pa-si-or-as | gu | 3 × FLEURS gu_in | 3.7 |
| gu-bn-pa-si-or-as | bn | 3 × FLEURS bn_in | 6.0 |
| gu-bn-pa-si-or-as | pa | 3 × FLEURS pa_in | 2.2 |
| gu-bn-pa-si-or-as | or | 3 × FLEURS or_in | 4.6 |
| gu-bn-pa-si-or-as | as | 3 × FLEURS as_in | 10.9 |
| he | he | 3 × FLEURS he_il | 21.5 |
| hi-mr-ur | hi | 3 × FLEURS hi_in | 10.9 |
| hi-mr-ur | hi-Deva | 3 × FLEURS hi_in | 5.5 |
| hi-mr-ur | mr | 3 × FLEURS mr_in | 9.0 |
| hi-mr-ur | mr-Deva | 3 × FLEURS mr_in | 4.0 |
| hi-mr-ur | ur | 3 × FLEURS ur_pk | 7.2 |
| hu-fi-et | hu | 3 × FLEURS hu_hu | 4.8 |
| hu-fi-et | fi | 3 × FLEURS fi_fi | 0.8 |
| hu-fi-et | et | 3 × FLEURS et_ee | 1.0 |
| id-ms | id | 3 × FLEURS id_id | 2.4 |
| id-ms | ms | 3 × FLEURS ms_my | 1.0 |
| ja | ja | 3 × FLEURS ja_jp | 7.7 |
| ja | ja-Hira | 3 × FLEURS ja_jp | not scored |
| ja | ja-Kana | 3 × FLEURS ja_jp | not scored |
| ka-hy | ka | 3 × FLEURS ka_ge | 4.0 |
| ka-hy | hy | 3 × FLEURS hy_am | 15.8 |
| kk-ky | kk | 3 × FLEURS kk_kz | 1.7 |
| kk-ky | ky | 3 × FLEURS ky_kg | 4.4 |
| ko | ko | 3 × FLEURS ko_kr | 5.8 |
| ku | ku-Kurmanji | 3 × CV 22.0 | 0.0 |
| ku | ku-Sorani | 3 × FLEURS ckb_iq | 5.1 |
| lt-lv | lt | 3 × FLEURS lt_lt | 2.0 |
| lt-lv | lv | 3 × FLEURS lv_lv | 3.8 |
| mn | mn | 3 × FLEURS mn_mn | 3.1 |
| my | my | 3 × FLEURS my_mm | 7.5 |
| nl-sv-no-da-is-af | nl | 3 × FLEURS nl_nl | 2.7 |
| nl-sv-no-da-is-af | sv | 3 × FLEURS sv_se | 0.0 |
| nl-sv-no-da-is-af | no-Bokmål | 3 × FLEURS nb_no | 1.5 |
| nl-sv-no-da-is-af | no-Nynorsk | 3 × FLEURS nb_no | 10.3 (Bokmål reference only) |
| nl-sv-no-da-is-af | da | 3 × FLEURS da_dk | 2.7 |
| nl-sv-no-da-is-af | is | 3 × FLEURS is_is | 3.3 |
| nl-sv-no-da-is-af | af | 3 × FLEURS af_za | 3.4 |
| pl-cs-sk | pl | 3 × FLEURS pl_pl | 1.3 |
| pl-cs-sk | cs | 3 × FLEURS cs_cz | 3.6 |
| pl-cs-sk | sk | 3 × FLEURS sk_sk | 0.7 |
| ro-sq | ro | 3 × FLEURS ro_ro | 3.5 |
| ro-sq | sq | 3 × CV 22.0 | 1.2 |
| ta-te-kn-ml | ta | 3 × FLEURS ta_in | 2.7 |
| ta-te-kn-ml | te | 3 × FLEURS te_in | 11.0 |
| ta-te-kn-ml | kn | 3 × FLEURS kn_in | 7.7 |
| ta-te-kn-ml | ml | 3 × FLEURS ml_in | 4.8 |
| tg | tg | 3 × FLEURS tg_tj | 1.1 |
| th-lo | th | 3 × FLEURS th_th | 0.0 |
| th-lo | lo | 3 × FLEURS lo_la | 14.7 |
| tk | tk | 3 × CV 22.0 | 1.7 |
| tr-az | tr | 3 × FLEURS tr_tr | 8.8 |
| tr-az | az | 3 × FLEURS az_az | 3.9 |
| tt-ba | tt | 3 × CV 22.0 | 3.2 |
| tt-ba | ba | 3 × CV 22.0 | 0.0 |
| uz | en | 3 × FLEURS en_us | 1.6 |
| uz | uz-Latn | 3 × FLEURS uz_uz | 16.2 |
| uz | uz-Latin-Russian | 3 × FLEURS uz_uz | 12.4 |
| uz | uz-Cyrl | 3 × FLEURS uz_uz | not scored |
| vi | vi | 3 × FLEURS vi_vn | 3.7 |
| yue | yue | 3 × FLEURS yue_hant_hk | 5.2 |
| zh | zh-Hans | 3 × FLEURS cmn_hans_cn | 3.2 |
| zh | zh-Hant | 3 × FLEURS cmn_hans_cn | not scored |

For `sr_latn`, `ja-Hira`, `ja-Kana`, `uz-Cyrl`, `zh-Hant`, and `ar-Levantine`, the reference was in a different script or character set (the Damascene corpus viewer exposes romanized text). These modes produced nonempty output in the expected script or character family; no comparable CER is claimed. `no-Nynorsk` was not verified against a Nynorsk reference. Arabic `ar` and `ar-EG` were scored on Egyptian-collected FLEURS read speech, not a dialect-accuracy benchmark.

## Preferred pack per language

The catalogue records the reason for each. Only three codes are in more than one pack and therefore involve a choice (an installed pack always wins over this):

| Code | Preferred | Also in | Why |
|---|---|---|---|
| `en` | `en-fa` | `en-es-it-pt`, `en-km`, `en-ru-uk`, `uz` | bundled, nothing to download |
| `fa` | `en-fa` | `fa` | bundled; no clear loss of accuracy (`dictation-engine.md`) |
| `bn` | `bn` | `gu-bn-pa-si-or-as` | smaller, and CER 3.1 against 6.0 on the same clips |

## Names

`uz-Latin-Russian` labels the mixed-script Uzbek mode. The reported Uzbek scores do not verify its handling of Russian speech or code-switching. `hi-Deva` and `mr-Deva` wrote foreign words in Devanagari where `hi` and `mr` kept Latin letters.

## Regenerating

```bash
npm run fetch-models   # for silero_vad.onnx
npm run build          # Tauri requires the frontend build before Cargo
cargo build --release --example probe_pack --manifest-path src-tauri/Cargo.toml
NODE_USE_ENV_PROXY=1 node scripts/make-catalogue.mjs \
  --revision 0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239 --cache "$(mktemp -d)"
```

Use a scratch cache with about 3 GB free. The script verifies the listing revision and the downloaded or cached gzip size and SHA-256 against the published values, computes the unpacked size and SHA-256, and re-probes the packs. It writes `src-tauri/catalogue.json` plus `table.md` and `measurements.json` (without decoded text) in the cache. Rerunning on the verified cache regenerated the same catalogue byte for byte. Names, preferred packs and exclusions are in `scripts/catalogue-meta.json`; a new code without a name, or a shared one without a preferred pack, stops the run. The script does not judge recognition quality: test new or changed packs with speech and exclude a bad pack in the metadata with the reason. To rerun a recognition case, get the public clip identified in the manifest, convert it to 16 kHz mono signed 16-bit PCM WAV, and pass `<code>=<wav>` to the probe as shown in `src-tauri/examples/probe_pack.rs`.

The catalogue has `revision`, `engine`, `packs` (`name`, `file`, `url`, `gz_size`, `gz_sha256`, `size`, `sha256`, `languages`) and `languages` (`code`, `name`, `pack`, `reason`).

## Not verified

- Accuracy, beyond the three-clip check. Noisy or live microphone speech.
- Automatic language detection for any of these packs.
- macOS, Windows, and CPUs without AVX-512 VNNI. Cold-disk load time.

## Sources

[1] https://huggingface.co/api/models/TelegramMessenger/TinyASR/revision/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239?blobs=true — TelegramMessenger/TinyASR: pinned Hugging Face model listing
[2] https://api.github.com/repos/dkaraush/tinyasr/commits/39021c5372df3d311c9968583c60331e03ab097b — TinyASR: pinned engine commit
[3] https://huggingface.co/api/datasets/google/fleurs/revision/70bb2e84b976b7e960aa89f1c648e09c59f894dd — Google FLEURS: pinned CC BY 4.0 dataset
[4] https://huggingface.co/api/datasets/fsicoli/common_voice_22_0/revision/ae911de250fe9375d08e2daa2105b671d659d446 — Mozilla Common Voice 22.0: pinned CC0 mirror
[5] https://huggingface.co/datasets/tunis-ai/arabic_speech_corpus/tree/30aa0f8d6ab14c52a360fa2b6e6e319d258fcf69 — Arabic Speech Corpus: Nawar Halabi’s Damascene recordings (CC BY 4.0)
[6] https://www.openslr.org/52 — OpenSLR 52: Google’s Sinhala speech corpus (CC BY-SA 4.0)
