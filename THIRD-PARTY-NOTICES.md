# Third-party notices

GhostWriter's own source code is MIT licensed (see `LICENSE`).

Builds with the `dictation` feature, which is on by default, link TinyASR and
ship its models. Those builds, as a whole, are distributed under the GNU General
Public License, version 3 or later (`GPL-3.0.txt`, next to this file in an
installed package, `src-tauri/licenses/` in the source tree). There is no
warranty.

Whoever distributes such a build must also provide its complete corresponding
source: GhostWriter's source at the revision that was built, from
https://github.com/arvinmoj/GhostWriter, and TinyASR at the commit below.
Official releases attach all of it, with every Rust dependency and the models,
as `GhostWriter_<version>_source.tar.gz` at
https://github.com/arvinmoj/GhostWriter/releases.

To build without TinyASR and the models, under MIT terms only:

    npm run tauri build -- --config '{"bundle":{"resources":null}}' -- --no-default-features

## TinyASR (library)

GPL-3.0-or-later. https://github.com/dkaraush/tinyasr, commit
`39021c5372df3d311c9968583c60331e03ab097b`.

## TinyASR models: `en-fa.tzf`, `tinylid.bin`

GPL-3.0, from https://huggingface.co/TelegramMessenger/TinyASR, revision
`7a22af6ecb5b28aab96afb92be6b528b079a4d7d`. Changed: decompressed from `.gz`.

According to their authors, the models were trained primarily on YODAS v3
(https://huggingface.co/datasets/espnet/yodas3), by ESPnet, licensed CC BY 3.0
(https://creativecommons.org/licenses/by/3.0/), a corpus of Creative
Commons-licensed YouTube audio; see the dataset card for per-source
attribution.

`tinylid.bin` contains a Whisper-tiny encoder. Whisper
(https://github.com/openai/whisper) is MIT licensed, Copyright (c) 2022 OpenAI.

## TinyASR models downloaded on request

These are not shipped with GhostWriter. When you choose a language in Settings,
the app downloads its pack from https://huggingface.co/TelegramMessenger/TinyASR,
revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`, and decompresses it. That
revision is published under Apache-2.0
(https://www.apache.org/licenses/LICENSE-2.0). According to its authors, the
models were trained primarily on YODAS v3, credited as above.

## Silero VAD: `silero_vad.onnx`

MIT, Copyright (c) 2020-present Silero Team.
https://github.com/snakers4/silero-vad. Changed: decompressed from `.gz`.

## MIT licence text (Whisper, Silero VAD)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
