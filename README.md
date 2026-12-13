# CLD.WBSps.ca: the Crazy Long Delay

One input, four outputs: the input **15, 30, 60 and 120 minutes** late, with an **ENABLE**.

- The XTM shows it under **EFFECTS → CLD**.
- The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) does the delay (crate `wbs-cld`,
  `/api/cld`), with the four MXL outputs `wbs-cld-15` … `wbs-cld-120`.
- The user asked for it (user, 2026-12-11: "a new module called a CLD … the Crazy long delay. This device takes in 1
  signal and has 4 outputs 15 30 60 and 120 minutes delay outputs", "with an enable").

## How it works

- **INPUT**: any MXL flow, 1 … 64 channels. The outputs are as wide as the input.
- **ENABLE on**: the line fills from empty. Each output is silence until the line holds its delay. Then it plays the
  input from that many minutes before. **Off**: nothing is written, and the outputs are silence.
- **The line** is a ring on disk next to the log of the Tap (`cld.ring`), 16-bit, 2 h + 1 s long: 48 kHz stereo =
  1.4 GB. Its contents are not kept after a restart of the Tap.

## Controls

| Control | What it does |
|---|---|
| INPUT | A dot-matrix screen with the flow that the CLD delays (green while heard). A click lists the flows. |
| ENABLE | Starts the line (it fills from empty), or stops it (the outputs are silence). |
| FILL | How much of the two hours the line holds, with marks at 15, 30, 60 and 120 minutes. |
| 15 · 30 · 60 · 120 MIN | One row for each output: green and live when the line holds that much, else red with the time until then. |

Rest the pointer on a control to see its API call. Without the Tap, the module is dim.

## API

```
GET  /api/cld                   enable, src, channels, rate, filled_s, taps[{min, flow, live, starts_in_s, dbfs}]
POST /api/cld {"enable": true}  start the line
POST /api/cld {"src": "<flow>"} the input ("" nothing)
```

The Tap keeps the source and ENABLE in `cld.json` next to its log. The registry parameters (IS-07, IS-12, the API
card, LOGIC) are `cld/enable` and `cld/src`.

## Files

| File | Job |
|---|---|
| `web/index.ts` | The rack (`CldView`): draws the module, handles the input pick and ENABLE, gives the API hover cards |
| `web/cld.ts` | The client of `/api/cld` (one poll a second while the rack shows) |
| `web/cld.css` | The look of the module |
| `rust/src/lib.rs` | The crate root: the state, the flow ids, `start` |
| `rust/src/ring.rs` | The delay line on disk (`cld.ring`) and the block that each output plays |
| `rust/src/worker.rs` | The audio thread: reads the input, writes the line, writes the four outputs |
| `rust/src/api.rs` | GET and POST /api/cld, and the device |
| `rust/src/store.rs` | `cld.json`: save |
| `rust/src/plugin.rs` | Plugs the CLD into the Tap: routes, device, signal path, parameters |
| `rust/build.rs` | Writes the endpoint catalogue of the plugin |
| `test/module-test.json` | The view, the model, the crate and the API keys that `tools/module-test.mjs` checks |

The XTM mounts this repo as `CLD.WBSps.ca/` (for `web/`). The Audio Tap mounts it as `modules/CLD.WBSps.ca/` and
builds `rust/` in its workspace.

Test procedure: [TEST.md](TEST.md).

## Licence

Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). See [LICENSE](LICENSE) and [NOTICE](NOTICE).
