# Offline Whisper model benchmark

Use multilingual **Whisper Base Q5_1** as the Local Whisper default. Keep **Whisper Tiny Q5_1** available for shorter wait times and a smaller download. Base lowered word error in both clean languages and in noisy Portuguese. Noisy English was poor with either model on this sample.

## Results

| Input | Tiny word error | Base word error | Tiny elapsed | Base elapsed |
| --- | ---: | ---: | ---: | ---: |
| English, clean | 17.31% | 7.69% | 0.73 s | 1.48 s |
| English, +10 dB SNR | 80.13% | 80.13% | 0.71 s | 1.49 s |
| Brazilian Portuguese, clean | 27.88% | 19.71% | 0.83 s | 1.61 s |
| Brazilian Portuguese, +10 dB SNR | 77.88% | 47.12% | 0.92 s | 1.65 s |
| Brazilian Portuguese, 15 minutes clean | 27.09% | 17.48% | 35.34 s | 69.67 s |

Short-clip times are medians across eight fresh CLI processes per condition. The 15-minute row times a single process per model. The elapsed time includes opening the model. Peak resident memory on that long recording was 273 MiB for Tiny and 321 MiB for Base. The weights are 32,152,673 bytes for Tiny and 59,707,625 bytes for Base. [Pinned model catalog](https://huggingface.co/ggerganov/whisper.cpp/tree/5359861c739e955e79d9a303bcbc70fb988958b1)

## Method

Ran the `whisper-cli` from whisper.cpp v1.8.3 on Fedora Linux, using four CPU threads on an AMD Ryzen 7 6800H. The Release build disabled host-specific tuning and OpenMP. The x86-64 CPU backend used AVX2. Timings and memory describe the standalone process on this host. [whisper.cpp v1.8.3](https://github.com/ggml-org/whisper.cpp/releases/tag/v1.8.3)

```sh
whisper-cli -m ggml-base-q5_1.bin -f sample.wav -t 4 -ng -l pt -bs 1 -bo 1 -oj -of result
```

Use the FLEURS test splits `en_us` and `pt_br`. Read each Parquet split in row order, selecting the first occurrence of each clip ID with 3 to 20 seconds of audio. Take the first eight clips per language for dictation. Convert to 16 kHz mono signed 16-bit PCM and add 0.5 seconds of trailing silence per clip. Generate the noisy copies with seeded Gaussian noise (Python seed 137) at 10 dB SNR relative to the combined clean signal for each language, then split back into clips. The 15-minute input combines 70 selected Portuguese clips with the same pauses and pads the remaining time with silence. Supply `en` or `pt` as the language hint. [FLEURS dataset and license](https://huggingface.co/datasets/google/fleurs)

English dictation clip IDs are `1904, 1675, 1950, 1728, 1972, 1938, 1876, 1914`. Portuguese dictation clip IDs are `1960, 1769, 1853, 1660, 1785, 1863, 1869, 1987`. Word error uses the dataset's raw references, Unicode NFC normalization, case folding, and punctuation-insensitive tokenization. Short-clip errors are summed before dividing by the total reference words.

The CLI comparison uses a small sample of read speech and a single synthetic noise condition. It used an explicit language hint and a fresh process for every run.

## Linux desktop AVX2 benchmark

Timed **Stop and transcribe** through the appearance of the transcript in a debug desktop build with bundled frontend assets on Fedora Linux with an AMD Ryzen 7 6800H. An isolated PulseAudio server fed a FLEURS test recording into SpeakeX’s microphone for each run. Both backends used Whisper Base Q5_1, an explicit language hint, and four inference threads. Each pair used a first recording after launch and a second recording in the same process. Launch the same binary with `SPEAKEX_WHISPER_PORTABLE=1` to reproduce the portable run. [FLEURS dataset and license](https://huggingface.co/datasets/google/fleurs)

| Test clip | Portable first | AVX2 first | Portable repeat | AVX2 repeat |
| --- | ---: | ---: | ---: | ---: |
| English, FLEURS 1904 (10.6 s) | 15.88 s | 2.92 s | 14.76 s | 1.61 s |
| Brazilian Portuguese, FLEURS 1960 (17.8 s) | 16.79 s | 3.09 s | 16.03 s | 1.84 s |

The transcript text matched across the two backends for both clips. These timings are single runs per condition on this machine.

## Live Recorder preview prototype

Ran the Linux debug desktop app on a Ryzen 7 6800H with the bundled AVX2 backend in an isolated GNOME Wayland session. An isolated PipeWire microphone played six short eSpeak NG sentences per run. Recorder displayed all six updates before Stop, and **Stop and transcribe** produced the full transcript. Each run started a fresh app process, then kept one model context for the five later phrases.

| Model | Speech | Cold phrase | Warm median | Warm range |
| --- | --- | ---: | ---: | ---: |
| Base Q5_1 | English | 2,769 ms | 828 ms | 728–880 ms |
| Tiny Q5_1 | English | 1,651 ms | 624 ms | 561–691 ms |
| Base Q5_1 | Brazilian Portuguese | 2,824 ms | 891 ms | 725–919 ms |

With `SPEAKEX_MEASURE_LIVE_PREVIEW=1`, a debug build reports milliseconds from the last detected speech frame to the native preview event. That interval includes pause detection and inference. WebView visibility was checked separately while capture was active. This sample used synthetic speech and pauses between phrases. The Portuguese fixture yielded substantial substitutions in both the preview and the full-WAV transcript. Release-level p95, word error rate on human speech, and portable-backend performance still need measurement.

An isolated IBus engine on GNOME 49 committed test phrases into GTK 4 entries. The experiment required a matching focus generation and an eligible content type. It rejected a delayed phrase after changing fields in the same window or switching to another app, and rejected insertion in a password field. That experiment exercised known GTK input contexts.

## Live draft and ChatGPT composer

Ran the Linux debug desktop build on a Ryzen 7 6800H in an isolated GNOME 49.10 Wayland session. A PipeWire test microphone played ten seconds of continuous synthetic speech and two public recordings of read speech from the FLEURS-R test split. The app used the bundled AVX2 backend, Tiny Q5_1, and an explicit language hint. A test-only bridge observed Recorder drafts and fed them through an IBus engine to the actual guest composer at chatgpt.com in Chrome 158. Chrome used native Wayland with text-input-v3 enabled. The bridge verified the composer text and native composition events while audio was playing. No messages were sent. [FLEURS-R dataset and license](https://huggingface.co/datasets/google/fleurs-r)

| Speech | Model cache | Clip duration | First text in ChatGPT | Visible updates during playback | Median update interval |
| --- | --- | ---: | ---: | ---: | ---: |
| Synthetic English | Cold | 10.45 s | 2.18 s | 11 | 1.01 s |
| Read English, `8756381645087147947.wav` | Warm | 12.12 s | 1.81 s | 11 | 1.02 s |
| Read Brazilian Portuguese, `15780929422664717597.wav` | Warm | 10.00 s | 2.84 s | 7 | 1.13 s |

Times start when playback is launched and include capture, inference, the test bridge, and composer delivery. These are individual runs. They do not establish a release latency percentile or word error rate. After Stop, a single Wayland commit put the exact final Recorder transcript in the composer.

The test engine refused delayed updates and commits after focus moved to another field or app, and refused to arm for a password field. Chrome retained the previous draft in the original composer when it lost focus, even though the engine used IBus's clear-on-focus-out mode. Focus notifications also leave a gap before the engine observes the change. The IBus bridge is experimental. At the time of this experiment, the shipping Wayland insertion sent completed phrases to supported GTK fields.

Separately, the shipping shortcut flow was exercised from the ChatGPT composer with **Auto-copy transcript** off. With **Clipboard only** selected, and again with **Insert automatically** selected followed by cancelling the keyboard access prompt, the composer stayed empty through Stop. The full transcript was available with Ctrl+V in both cases.

## Stable words in GNOME Text Editor

In an isolated GNOME Wayland desktop, switched on **Insert automatically** in Settings → Shortcuts, approved keyboard access, focused a note in GNOME Text Editor, and started the global shortcut. The test replayed the same FLEURS-R clips through an isolated PipeWire microphone with Local Whisper Tiny Q5_1. Timings start when playback is launched and include silence at the start of each clip. [FLEURS-R dataset and license](https://huggingface.co/datasets/google/fleurs-r)

| Speech | Language setting | First text in the note | Updates during playback |
| --- | --- | ---: | ---: |
| Read English | Auto-detect | 3.95 s | 5 |
| Read Brazilian Portuguese | Portuguese | 3.96 s | 6 |
| Read Brazilian Portuguese | Auto-detect | 6.78 s | 3 |

The recordings show individual runs with varying early hypotheses. The first update in the auto-detected Portuguese run came from the end of the first segment. Later updates arrived during playback. All three runs copied the completed transcript on Stop. Moving the caret stopped later writes. Selecting **Clipboard only** and dismissing the keyboard access dialog each left the note empty and copied the full transcript on Stop, even with **Auto-copy transcript** off.

## Live Recorder MVP

Compared the previous Recorder preview with the live transcript field on the same Linux host and AVX2 debug build profile. A private PipeWire source played the same 14.5-second synthetic English clip in one cold and two warm runs per build. Both builds used Tiny Q5_1 and an explicit English hint. The first-word timer started at playback, and the WebView was sampled until the first text arrived.

| Measurement | Previous preview | Live transcript field |
| --- | ---: | ---: |
| First visible words, cold | 1.94 s | 0.86 s |
| First visible words, warm median | 1.20 s | 0.86 s |
| Median SpeakeX process CPU time during playback | 7.99 s | 5.39 s |

Each optimized run displayed 11 or 12 native updates during playback and produced an editable full transcript after Stop. A repeat against the final MVP build showed first words at 0.93 s with Tiny and 2.32 s with Base and Auto-detect. The Base run displayed 10 updates while speech played.

A separate decode-only benchmark reused identical synthetic English windows and Auto-detect. The median later-pass inference time fell from 858 to 207 ms with Tiny and from 2,294 to 464 ms with Base. These samples measure one machine and synthetic speech. They do not establish latency percentiles or accuracy for human speech.

## Quiet microphone input

Replayed two human read-speech clips per language through a remapped microphone on a private Linux PipeWire server. The probe used SpeakeX's native Recorder and captured its live events, then transcribed the recorded WAV with Whisper Base Q5_1. Each clip ran at its original level and again scaled to a maximum RMS of 260 on 20 ms windows at 16 kHz. The fixed Recorder threshold was 350 RMS. Both runs supplied the spoken language explicitly. The controls were four seconds of silence and four seconds of seeded white noise at roughly 180 RMS.

The English FLEURS IDs were `1980` (`12741024238657315067.wav`) and `1914` (`621925716775998155.wav`). The Brazilian Portuguese IDs were `1907` (`16465353713071621886.wav`) and `1860` (`3120476782377592022.wav`). [FLEURS dataset and license](https://huggingface.co/datasets/google/fleurs)

| Input at 260 RMS peak | Clips with live words before, after | Time to first live words after | Live word edits after |
| --- | ---: | ---: | ---: |
| English | 0/2 → 2/2 | 3.80–4.81 s | 14/33 |
| Brazilian Portuguese | 0/2 → 2/2 | 3.80–4.54 s | 12/27 |

Word edits are substitutions, insertions, and deletions against the reference after case folding and removing punctuation. Time starts at playback, including any leading silence. At original levels, both runs showed live words on three of four clips. The fourth clip peaked at 34 RMS and produced text after Stop. Both controls yielded zero words during capture and after Stop. The final transcript matched between builds in every speech case. These single-run results cover two clips per language and the specified noise control.
