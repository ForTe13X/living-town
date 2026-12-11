# Inside the wood-products mill

The head saw has a wheel guard above its steel table, a log carriage running on rails and a console beside the operator. The two planers have different feed-bed lengths. Both have working stock aligned with the roller throat, a thickness gauge and an extractor outlet. A resident working at the controls drives the carriage or board feed and five offcuts or shavings. The regional simulation supplies the operator and work state.

![Native before and after views of the saw and planers at two generated mill addresses](woodworking-machines.jpg)

The first two rows show the whole player camera at seed 191. The last two show crops from the same camera at seed 57241. Each pair used the same saved player square, camera and observation tick. A fifth visit placed the player one square east of the short planer's controls so the employee could operate it. The complete before and after observation files matched in all five visits, including the two samples at ticks 2 and 14 and the save round trip.

The silent clip follows the short planer for 137 consecutive native frames at 15 fps. In the opening seconds, watch the board at the rollers and the shavings near the outlet. Once the employee leaves, the outlet and roller throat stay still. After the first 12 frames, 36 successive-frame comparisons showed at least six pixels changing by more than eight grayscale levels at the outlet. Five did at the throat and zero on a stationary patch of the housing. [Play the native crop](woodworking-feed.mp4)

## Research and ingredients

The installed 42.22.2 tile definitions include 32 entries named `5 Log Stack`, `6 Log Stack` or `Large Log Stack` in the camping set, plus varied workshop fixtures including bench grinders. The native warehouse observation showed pallet stacks and metal shelving. These support the industrial stock and storage vocabulary. The mill's operative geometry comes from independent historical references. The archival Weare mill photograph shows the relationship between the saw and carriage, and the Kregel factory view shows the arrangement of woodworking machinery. [Weare mill carriage](https://www.loc.gov/resource/hhh.nh0152.photos/?sp=5) · [Kregel woodworking floor](https://www.loc.gov/resource/hhh.ne0071.photos/?sp=39)

The original models use CC0 one-metre bark and wood scans by Rob Tuytel and Dimitrios Savva. The builder creates five glTF binaries, including separate workpieces with visible crosscuts. Regenerate them with `py -3 tools/art_pipeline/build_woodworks.py`. The source manifest supplies the downloads, original checksums, physical dimensions and licenses. [Model builder](../../tools/art_pipeline/build_woodworks.py) · [Source manifest](../../tools/art_pipeline/inputs/woodworks/sources.json)

## Repeat the employee view

Write the following generator-45 save to `local/woodworks-start.json` and launch the native observer from the repository root.

```json
{"schema_version":1,"generator_version":45,"seed":57241,"player":{"x":-116869,"y":-218077},"opened_doors":[],"emptied_caches":[],"relay_active":false}
```

```shell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/woodworks-start.json --observe --kit survey --hide-hud --capture local/woodworks-visit --record local/woodworks-visit/native.mp4 --record-fps 15 --capture-fixed
```
