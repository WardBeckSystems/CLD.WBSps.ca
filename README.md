# CLD: the Crazy Long Delay

One input, four outputs: the input **15, 30, 60 and 120 minutes** late, with an **ENABLE**. A module in the XTM's
EFFECTS → CLD rack, run by the Ward-Beck Audio Tap.

| Part | Where | What |
| --- | --- | --- |
| Face | [web/](web/) | the CLD module: INPUT screen, ENABLE, the line's FILL, the four outputs (green = live, red = time to go) |
| Engine | [rust/](rust/) | crate `wbs-cld`: `/api/cld`, the delay line, the four MXL outputs `wbs-cld-15` … `wbs-cld-120` |

## How it works

- **INPUT** any MXL flow, 1 … 64 channels; the outputs are as wide as it.
- **ENABLE on**: the line fills from empty. Each output is silence until the line holds its delay, then plays the
  input that many minutes ago. **Off**: nothing is written, the outputs are silence.
- **The line** is a ring on disk beside the Tap's log (`cld.ring`), 16-bit, 2 h + 1 s long: 48 kHz stereo = 1.4 GB.
  It is not kept across a Tap restart.

## API

```
GET  /api/cld                   enable, src, channels, rate, filled_s, taps[{min, flow, live, starts_in_s, dbfs}]
POST /api/cld {"enable": true}  start the line
POST /api/cld {"src": "<flow>"} the input ("" nothing)
```

Parameters `cld/enable`, `cld/src` in `/api/params` (IS-07, IS-12, LOGIC).

The XTM holds this repo at `CLD.WBSps.ca/`, the Audio Tap at `modules/CLD.WBSps.ca/`.

Apache 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
