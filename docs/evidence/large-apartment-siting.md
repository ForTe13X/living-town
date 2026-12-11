# Where a larger apartment can meet an existing street

A 28 × 32 m rectangle fits on each of 24 sampled housing blocks in generator v26. Eighteen blocks have an option that leaves every existing building standing. A 36 × 62 m rectangle fits on 15 blocks, including five with an option that leaves every building standing. Four of those 15 need land beyond the proposed rectangle to remove a touched building in full. These are alternative entrance and shell locations in occupied neighborhoods. They establish where an apartment program could be tested before changing generation or housing supply.

| Fixed study window | Sampled blocks | 28 × 32 fits | 28 × 32 fits without removing a building | 36 × 62 fits | 36 × 62 fits without removing a building |
| --- | ---: | ---: | ---: | ---: | ---: |
| Seed 42, metropolitan belt | 9 | 9 | 4 | 2 | 0 |
| Seed 101, metropolitan belt | 4 | 4 | 3 | 3 | 1 |
| Seed 101, regional belt | 11 | 11 | 11 | 10 | 4 |
| **Total** | **24** | **24** | **18** | **15** | **5** |

## Addresses for an implementation

| Seed and envelope | Generated public approach | Proposed envelope, lower corner to exclusive upper corner | Existing dwellings removed |
| --- | --- | --- | --- |
| 42, 28 × 32 m | Road `(51914, -212423)`, pavement `(51919, -212423)`, entrance `(51921, -212423)` | `(51921, -212437)` to `(51953, -212409)` | 0 |
| 101, 36 × 62 m | Road `(43564, -205163)`, pavement `(43569, -205163)`, entrance `(43571, -205163)` | `(43571, -205181)` to `(43633, -205145)` | 0 |
| 42, 36 × 62 m | Road `(52258, -212962)`, pavement `(52258, -212957)`, entrance `(52258, -212955)` | `(52227, -212955)` to `(52289, -212919)` | 4 |

The seed-42 larger shell encloses four entire one-dwelling houses. Their front doors are `(52237, -212953)`, `(52251, -212951)`, `(52266, -212951)` and `(52280, -212954)`. Their full horizontal projections occupy 104, 174, 200 and 209 m² respectively. A replacement building with *N* dwellings would change the local supply by *N − 4*. At the seed-101 larger-shell address the corresponding change would be *N*. Both larger sites are level at the resolution of the generator's metre-valued terrain measurements.

## Sample and admission rules

1. Reuse three previously measured 1 km squares. The minimum world coordinates are `(51766, -213394)`, `(43159, -205622)` and `(-118977, 289669)` in table order. Query from each minimum every 48 m in both axes, giving 441 probes per window. Keep every distinct settlement and block identified by the published housing-mix record. Use the full block even when it crosses the window edge. These are occupied blocks already known to support the earlier housing pair. The counts do not estimate the fraction of all regional land available. [Fixed district windows](../../crates/worldgen/examples/attached_district.rs) · [Housing-mix block and public street record](../../crates/worldgen/src/regional/housing_mix.rs)
2. Start at each metre of the block's four actual street centrelines. Walk inward across contiguous road and public pavement. Place the middle of the facade 2, 4 or 6 m from the last pavement tile, trying both rotations. The existing approach must be clear through the square just outside the proposed entrance. Adjacent approach tiles must differ in height by at most one metre. Different approaches can share a footprint.
3. Check every metre of the rectangle against the generated chunk and atlas. Admit grass, field or an inventoried dwelling floor. Exclude pavement, roads, bridges, surface or underlying water, mapped arterial corridors and protected sites. Preserve the earlier paired buildings, their published street route and approach paths. Keep shops, mixed-use buildings, workshops, civic buildings, the mission building, farm buildings, compact attached homes, site catalogues and previously relocated donor footprints. Retain a surviving building's shortest clear cardinal approach to pavement within 24 m when one exists, and any published resident approach to a shop.
4. When an ordinary house or apartment intersects the shell, count all its declared dwellings once by its street door. Inspect its full ground footprint and the union of its resolved storey cells. Require the complete donor to be inside the block and clear of reservations. The CSV separates zero removals, acquisitions wholly enclosed in the shell, and acquisitions extending past the shell. For the latter the ledger distinguishes total building area from overlap. Count each proposal independently.

The geometry test can admit existing gardens and backyards. Parcel ownership and the extra land for servicing, parking or setbacks need a separate site decision. An envelope and street entrance also leave the level count, stairs, shared corridors and independently accessible flats to the architectural fitter. No new dwellings enter the world in this study.

## Reproduce

```powershell
cargo run --locked --release -p worldgen --example large_apartment_sites > large-apartment-sites-v26.csv
```

The CSV gives the count of entrance proposals in each acquisition class and one worked location per nonempty class per block. To total block counts, group by seed, window, block and target size. Every ledger entry records door x, door y, building kind, whole dwelling count, full projected area and overlapping area, in that order. The two final columns give the lowest and highest terrain elevation under the selected shell. [Executable study](../../crates/worldgen/examples/large_apartment_sites.rs)
