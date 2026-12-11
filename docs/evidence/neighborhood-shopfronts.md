# Reading a shop from the sidewalk

At seed 17, the ground-floor sales room belongs to a bookshop. Its street windows carry facing covers and book spines. Inside, Sam Hale works as the shopkeeper with Jules Lane as stock clerk. At seed 191, the grocer has shallow striped canvas over its preserves display. The clothing shops alternate dressed forms and stacks of folded fabric. The six printed sign cabinets have original trading names, type, emblems and trim. [Full street views and window details](neighborhood-shop-street.jpg) · [Five matched before-and-after storefronts](neighborhood-shopfronts.jpg)

## From the installed game

The native Muldraugh storefront on build 42.22.2, observed from square (12383, 1508, 0), placed a short contrasting wordmark across several units of the shopfront. Upper windows followed the rhythm of the dwelling. The fixture arrangement and books visible from the threshold identified the trade a second way.

The installed tile-definition records separate sign faces, named retail counters and movable display furniture. The generic shop-sign sheet and its lit companion each contain 128 tile records. Twelve records are labeled Mannequin, two Mannequin Stand and four Greene’s Grocery Display Counter. These counts describe the pieces available to the original map designer.

## Fitting a generated shop

The renderer finds the existing sales entrance and follows its contiguous grade wall while each bay has a retail square immediately behind it. The sign spans up to 4.12 m, and goods sit inside a roughly 38 cm deep case. Door bays keep more than two metres of clear height. The installation uses the one-storey independent shop program. Both the inventory and the street display read `ShopGoods::at(seed, building.id)`. Showcase models represent the trade assortment. The sales-room inventory supplies the removable quantities. Each address selects a stable trading name, separate from its employees’ personal names.

The physical cabinet, face artwork, book covers, preserve jars, tailoring forms and folded goods were built for this project. The lettering uses Fira Sans distributed with Bevy Feathers 0.20.1. `py -3 tools/art_pipeline/build_shop_signs.py --fonts <Fira-Sans-folder>` rebuilds all six glTF binaries. [Shopfront fitter](../../crates/bevy_client/src/assembly_view/retail_front.rs) · [Asset builder](../../tools/art_pipeline/build_shop_signs.py) · [Fira type family](https://github.com/mozilla/Fira)

## Matched native observation

All five exterior captures used the ordinary player camera and survey kit, a cold generator-46 save and the same square before and after the change. The street plate uses the full 1440 × 900 frame alongside a detail from that frame. The before-and-after plate crops the original frames identically.

| Seed | Ground-floor sales door (x, y) | Camera subject (x, y) | Display |
|---|---|---|---|
| 191 | −115544, −23304 | −115544, −23299 | Grocery |
| 17 | 114631, 84423 | 114631, 84428 | Books |
| 101 | 62795, −185896 | 62795, −185891 | Books |
| 42 | 31212, 293550 | 31212, 293553 | Clothing |
| 57241 | 16811, 21337 | 16816, 21337 | Clothing, east-facing frontage in shade |

Two controls placed the player inside the seed-17 bookshop at (114631, 84422) and on the seed-83557 cottage sidewalk at (17613, −297149). Across all seven pairs the complete observation JSON matched, including simulation ticks 2 and 14 and the save round trip. At 1440 × 900, the shop views changed between 78,019 and 105,035 pixels by more than ten levels in at least one RGB channel. The controls changed by that amount in 287 and 280 pixels respectively.

To replay, write the following seed-17 example to `local/shopfront.json` and run the observer from the repository root.

```json
{"schema_version":1,"generator_version":46,"seed":17,"player":{"x":114631,"y":84428},"opened_doors":[],"emptied_caches":[],"relay_active":false}
```

```shell
cargo run --release --locked -p bevy_client --bin sandbox -- --region --resume --save local/shopfront.json --observe --kit survey --hide-hud --capture local/bookshop-street
```
