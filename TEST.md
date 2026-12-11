# Test: CLD

## Automated

From the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs CLD.WBSps.ca
```

It runs [test/module-test.json](test/module-test.json): links, `cargo test -p wbs-cld` (the delay line plays what was
written its delay ago, across the wrap), the XTM headless on EFFECTS → CLD, and `GET /api/cld` when the Tap answers.

## By hand

1. EFFECTS → CLD. Click INPUT, pick a flow: the screen goes green.
2. Press ENABLE: FILL starts to rise, the outputs count down (15:00, 30:00 …).
3. After 15 minutes `15 MIN` goes green and `wbs-cld-15` plays the input from 15 minutes before.
4. ENABLE off: the outputs go silent; on again: the line starts empty.
