# Test: M423C (CLD)

One input, four outputs 15, 30, 60 and 120 minutes late, with an ENABLE.

## Automated test

Run this command in the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca), where this repo is a
submodule):

```sh
node tools/module-test.mjs CLD.WBSps.ca
```

The command uses [test/module-test.json](test/module-test.json). It checks these items:

| Check | What it checks |
|---|---|
| Links | Each link in the Markdown and HTML of this repo goes to a file that git tracks, and each `#anchor` goes to a heading. |
| `cargo test -p wbs-cld` (in the checkout of the Audio Tap) | The delay line plays what was written its delay before, across the wrap. The line holds 2 h + 1 s. With no input, the silence keeps the pace of the clock (no underruns). The delay stays exact to the frame when the input goes, stands still and comes back. The flow ids. The device (the one CLD with its four outputs). |
| The XTM, headless, on EFFECTS → CLD | Min. 1 module. M423C shows. 4 `.cld-row` items. No part is outside its module. No script error. |
| `GET /api/cld` (only when the Tap answers on :8467) | Status 200, JSON with the keys `enable`, `src`, `taps` and `filled_s` |

Exit 0: each check passed or was skipped. On a failure, the reason is below the summary table. The screenshot is in
the scratch folder.

## Test by hand

Start the Audio Tap (`http://localhost:8467`) and open the XTM.

1. Open EFFECTS → CLD. Click INPUT and pick a flow. Make sure that the screen goes green.
2. Push ENABLE. Make sure that FILL starts to rise and that the outputs count down (15:00, 30:00 …).
3. Wait 15 minutes. Make sure that `15 MIN` goes green and that `wbs-cld-15` plays the input from 15 minutes before.
4. Set ENABLE off. Make sure that the outputs go silent. Set it on again. Make sure that the line starts empty.

Last test by hand: not recorded.

## Links

This repo has no link workflow. To check the links, run the command above (add `--external` to check outside links
too).
