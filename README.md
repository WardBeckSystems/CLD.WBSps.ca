# M423C-CLD.WBSps.ca: the M423C Crazy Long Delay (CLD)

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **M423C Crazy Long Delay** | DELAYS OF 15, 30, 60 AND 120 MINUTES | [#cld](https://xtm.wbsps.ca/#cld) | new module | [wbs-cld](https://github.com/WardBeckSystems/M423C-CLD.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

One input, four outputs: the input **15, 30, 60 and 120 minutes** late, with an **ENABLE**.

- The XTM shows it under **EFFECTS → CLD**.
- The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) does the delay (crate `wbs-cld`,
  `/api/cld`), with the four MXL outputs `wbs-cld-15` … `wbs-cld-120`.
- The user asked for it (user, 2026-12-11: "a new module called a CLD … the Crazy long delay. This device takes in 1
  signal and has 4 outputs 15 30 60 and 120 minutes delay outputs", "with an enable").

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the M423C Crazy Long Delay" height="560">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: CLD in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number M423C for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#cld](https://xtm.wbsps.ca/#cld). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

1. PICK the source at INPUT.
2. PUSH ENABLE to start the delay.
3. WATCH FILL rise as the line fills.
4. WATCH 15 MIN turn green. That output plays.
<!-- /made:use -->

Use it to hear a program again 15 minutes to 2 hours later, for example for another time zone.

In the XTM, open EFFECTS → CLD. Push INPUT and pick a flow, then push ENABLE. The line starts empty, so each output is
silent until its time has gone by. The screens count down to that time. To send an output on, pick its flow
(`wbs-cld-15`, `-30`, `-60` or `-120`) in the router.

ENABLE off empties the line, and so does a restart of the Tap: each output is then silent until its time has gone by
again. An INPUT with another number of channels or another sample rate empties it too.

## Controls

| Control | What it does |
|---|---|
| INPUT | A dot-matrix screen with the flow that the CLD delays (green while heard). A click lists the flows. |
| ENABLE | Starts the line (it fills from empty), or stops it (the outputs are silence). |
| FILL | How much of the two hours the line holds, with marks at 15, 30, 60 and 120 minutes. |
| 15 · 30 · 60 · 120 MIN | One row for each output: green and live when the line holds that much, else red with the time until then. |

Rest the pointer on a control to see its API call. Without the Tap, the module is dim.

## Ins and outs

<!-- made:io -->
| Module |  | Flow | Channels | Rate |
|---|---|---|---|---|
| M423C | in | the audio that you pick on the face | – | – |
| M423C | out | `wbs-cld-<n>` | 2 | 48000 Hz |

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `cld/enable` is `GetCldEnable` and `SetCldEnable`; by OSC, the address `/cld/enable`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/cld`**: the CLD: input, enable, how full the line is, each output

```json
{
  "id": "CLD",
  "enable": false,
  "src": "",
  "src_label": "",
  "channels": 2,
  "rate": 48000,
  "filled_s": 0,
  "max_s": 7200,
  "taps": [
    {
      "min": 15,
      "flow": "wbs-cld-15",
      "label": "M423C 15 MIN",
      "live": false,
      "starts_in_s": 900,
      "…": "1 more key"
    },
    "… 3 more"
  ],
  "in_dbfs": [-120, -120],
  "ring": { "path": "~/log/cld.ring", "bytes": 1382592000 },
  "error": ""
}
```

**`POST /api/cld`**. The answer is the new state, as `GET` gives it.

```jsonc
{"enable":false}
```
<!-- /made:api -->

```
GET  /api/cld                   enable, src, channels, rate, filled_s, taps[{min, flow, live, starts_in_s, dbfs}]
POST /api/cld {"enable": true}  start the line
POST /api/cld {"src": "<flow>"} the input ("" nothing)
```

The Tap keeps the source and ENABLE in `cld.json` next to its log. The registry parameters (IS-07, IS-12, the API
card, LOGIC) are `cld/enable` and `cld/src`.

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `cld/enable` | M423C · ENABLE | bool | true, false | – | – | get, set |
| `cld/src` | M423C · INPUT | text | – | – | – | get, set |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-cld`](https://github.com/WardBeckSystems/M423C-CLD.WBSps.ca/tree/main/rust/src)

| Public item | What it does |
|---|---|
| `fn status() -> Value` | Gives the state for GET /api/cld: the input, ENABLE, how full the line is, each output and the file of the line. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Gives the CLD as a device (GET /api/plugins): one input, four outputs. |
| `fn post(d: &Map<String, Value>) -> Result<Value, String>` | Does one POST /api/cld (ENABLE, the source). |
| `struct CldPost` (`body`) | The POST /api/cld body: ENABLE and / or the input. |
| `fn parse(d: &Map<String, Value>) -> Result<CldPost, String>` (`body`) | Reads a POST /api/cld body, whole, before anything changes. |
| `fn plug()` | Plugs the CLD into the host, and starts it 3 s later. |
| `struct CldTap` (`types`) | One output of the CLD. |
| `struct Ring` (`types`) | The delay line on disk. |
| `struct Cld` (`types`) | The GET /api/cld reply: the input, ENABLE, how full the line is, each output and the file of the line. |
| `const TAPS_MIN: [u32; 4] = [15, 30, 60, 120]` | The delays of the four outputs, minutes. |
| `fn out_flow_id(min: u32) -> String` | Gives the flow id of the output with delay `min`: `wbs-cld-<min>`. |
| `fn start()` | Brings back the CLD as it was saved, and starts it transmitting. |

### Face

| Export | File | What it is |
|---|---|---|
| `const MINUTES` | [web/cld.ts](web/cld.ts) | The delays of the four outputs, minutes. |
| `const fresh` | [web/cld.ts](web/cld.ts) | Makes the CLD before the TAP answers: no input, ENABLE off. |
| `const cld` | [web/cld.ts](web/cld.ts) | The one client of the CLD. |
| `class CldView` | [web/index.ts](web/index.ts) | The CLD view: draws the module and handles the input pick and ENABLE. |

`data-*` handles (the code looks for them): `data-cld-enable`, `data-cld-src`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-rack-units`, `data-title`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-cld` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/CLD.WBSps.ca`. It builds there, not alone. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-cld = { path = "../../CLD.WBSps.ca/rust" }
```

The example [rust/examples/use_it.rs](rust/examples/use_it.rs):

```rust
//! Checks a change for the CLD, as POST /api/cld does, and lists its four outputs.
use serde_json::json;
use wbs_cld::{body::parse, out_flow_id, status, TAPS_MIN};

fn main() {
    let body = json!({"src": "wbs-flow-master-1", "enable": true});
    let change = parse(body.as_object().unwrap()).expect("a good change");
    assert_eq!(change.enable, Some(true));
    // In the Tap, `wbs_cld::post` makes the change and `wbs_cld::plug` starts the delay.
    for (min, tap) in TAPS_MIN.iter().zip(status()["taps"].as_array().unwrap()) {
        assert_eq!(tap["flow"], out_flow_id(*min));
        println!("{} on {}: starts in {} s", tap["label"], tap["flow"], tap["starts_in_s"]);
    }
}
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-cld
cargo run -p wbs-cld --example use_it

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-cld` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `CLD.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  mountLazy(cldStageEl, () => import('../CLD.WBSps.ca/web'), (m, el) => new m.CldView(el).build());
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

- **In the Tap:** `wbs_cld::plug()` adds the delay, `/api/cld` and the four flows. The crate needs the Tap's workspace
  (MXL flows, log, plugin contract). See `rust/examples/use_it.rs`.
- **From another program:** call `/api/cld`, and read the flows `wbs-cld-<min>` from MXL.
- **As a face:** `CldView` in `web/index.ts` draws the module into an element.
- It is not a plugin for an audio program, and not an insert: two hours do not fit in memory.

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs CLD.WBSps.ca
```
<!-- /made:test -->

## How it works

- **INPUT**: any MXL flow, 1 … 64 channels. The outputs are as wide as the input.
- **ENABLE on**: the line fills from empty. Each output is silence until the line holds its delay. Then it plays the
  input from that many minutes before. **Off**: nothing is written, and the outputs are silence.
- **The line** is a ring on disk next to the log of the Tap (`cld.ring`), 16-bit, 2 h + 1 s long: 48 kHz stereo =
  1.4 GB. Its contents are not kept after a restart of the Tap.

## Files

| File | Job |
|---|---|
| `web/index.ts` | The rack (`CldView`): draws the module, handles the input pick and ENABLE, gives the API hover cards |
| `web/cld.ts` | The client of `/api/cld` (one poll a second while the rack shows) |
| `web/cld.css` | The look of the module |
| `rust/src/lib.rs` | The crate root: the state, the flow ids, `start` |
| `rust/src/ring.rs` | The delay line on disk (`cld.ring`) and the block that each output plays |
| `rust/src/line_clock.rs` | The clock of the line: one frame of the line for each frame of the media clock, with and without an input |
| `rust/src/worker.rs` | The audio thread: reads the input, writes the line, writes the four outputs |
| `rust/src/api.rs` | GET and POST /api/cld, and the device |
| `rust/src/store.rs` | `cld.json`: save |
| `rust/src/plugin.rs` | Plugs the CLD into the Tap: routes, device, signal path, parameters |
| `rust/examples/use_it.rs` | A small program that uses the crate |
| `module.json` | The card of the module: its board, its guide and the checks read it |
| `rust/build.rs` | Writes the endpoint catalogue of the plugin |
| `test/module-test.json` | The view, the model, the crate and the API keys that `tools/module-test.mjs` checks |

The XTM mounts this repo as `CLD.WBSps.ca/` (for `web/`). The Audio Tap mounts it as `modules/CLD.WBSps.ca/` and
builds `rust/` in its workspace.

## Licence

Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). See [LICENSE](LICENSE) and [NOTICE](NOTICE).
