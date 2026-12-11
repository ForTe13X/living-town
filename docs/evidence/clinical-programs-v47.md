# Clinical buildings in regional generator 47

A small outpatient practice and a hospital now have different programs. A region reserves one sufficiently deep existing service parcel for inpatient care when one is available. The remaining admitted medical parcels become clinics. The street entrance is the parcel's existing address. `--visit hospital` selects a building with inpatient wards and `--visit clinic` selects an outpatient practice. Generator versions 42 through 46 retain their two-storey hospitals and earlier save geometry.

## What the installed game stores

The installed 42.22.2 Java loader `IsoMetaGrid$MetaGridLoaderThread.loadCell(MapFiles,int,int)` reads each room’s signed level and rectangle list, calculates its bounds, and groups rooms in a building. The lot headers preserve room geometry. Furnishings and working doors require separate evidence from tile data or a running game. [Map-loading study](../building-generation.md)

The [clinical measurement tool](../../tools/clinical_buildings.py) examined 4,065 base-map headers and 9,545 header-local building records. It skips empty-space labels and takes the union of each room’s rectangles. For the ground-floor comparison, it counts each covered cell once per building.

- Two records contained at least eight inpatient rooms and an explicit hospital store or hospital hallway. They contained 169 and 275 named rooms over four and five occupied storeys. Their named ground-floor areas were 4,190 and 6,542 cells.
- Eight smaller candidates had `clinic` or `medclinic` on grade, no inpatient rooms, a maximum of 30 named rooms and at most two occupied above-ground storeys. Five had one storey and three had two. Their named ground-floor areas ranged from 144 to 1,630 cells, with a median of 496. Their median room count was 20. Mixed-use buildings can satisfy this filter.
- The two inpatient records contained 79 ward-to-hall room pairs, 41 ward-to-bathroom pairs and 35 ward-to-ward pairs sharing a cardinal cell boundary. Each unordered room pair is counted once per record. This measures physical adjacency. Locating a traversable door requires further evidence.
- Inpatient rooms had a median area of 36 cells. Clinical treatment labels had medians of 30 and 37.5 cells. Bathrooms measured 12 cells and medical stores 15–18 cells. In the small candidates, clinic/examination labels measured 29–30 cells and bathrooms measured six.

## Generated departments and circulation

The inpatient plate has a public entrance opening onto a continuous central hall. Reception and examination rooms open off the public approach. At the rear, a transverse corridor leads from a separate delivery door directly to the main store and staff room. The upper wings contain private patient rooms, nursing stations and wash facilities. Longer wash bays split into separate bathroom and linen-store entrances. The highest level also has examination and staff rooms. Each ward room has its own door to the hall. Single wards retain one bed. Eligible rooms of at least 35 cells and five rows can take two parallel beds against one exterior wall, each with a separate working aisle and a bedside table. The stair opening occupies the middle of the hall, leaving both side aisles open. Each bed has a head and foot tile, both solid to players and residents. Furnishing keeps the space between parallel beds clear for a divider.

A compact clinic uses six rooms around a central passage, with reception, examination, nursing, wash, staff and storage space. A deeper lot can accommodate more examinations, separate deliveries and a second outpatient floor. The public fixture search starts at reception. Examination cabinets use the existing medical inventory generator, and save/reload preserves a player's withdrawal.

| Measure | Installed inpatient records | Generated hospitals | Installed outpatient candidates | Generated clinics |
| --- | ---: | ---: | ---: | ---: |
| Sample size | 2 | 6 | 8 | 25 |
| Occupied storeys | 4–5 | 4–5 | 1–2 | 1–2 |
| Rooms including named circulation | 169–275 | 42–53 | 6–23 | 7–20 |
| Ground-floor room cells | 4,190–6,542 | 313 | 144–1,630 | 72–313 |
| Inpatient room area, median | 36 | 35 | — | — |
| Examination room area, median | 30–37.5 by label | 28 | 29–30 by label | 24 |

The six generated regions used seeds 42, 97, 191, 731, 1701 and 8144. Each generated hospital had 14 or 19 independently entered patient rooms on a 504-cell floor plate including walls. Twenty-two clinics were single-storey and three had a second floor. Small urban service slots account for many 150-cell clinics. The six hospitals produced 58 single rooms and 46 twins, or 150 patient beds. Single rooms measured 28 to 35 cells and twins measured 35 to 42 cells, both with a median of 35. Individually they housed 20 to 28 beds. A tile-level equipment study of the two reference hospitals found 29 single rooms, 20 twins and 15 wards with three to fifteen beds, or 168 complete beds across 64 inpatient rooms. Source single rooms measured 20 to 40 cells with a median of 35. Twins measured 24 to 125 with a median of 36.5. The generator covers the single and twin arrangements. Larger open wards and their additional admissions remain outside this floor program. A full hospital campus still needs a much larger site, more departments and multiple circulation spines. The generator currently supports one shared stairwell, staff rooms and a delivery route without access-control rules. Installed room labels and generated functional rooms also differ in their treatment of circulation and wall cells.

## Reproducing the comparison

Run these commands from the project root with the map directory from a local installation. The header report can be stored under ignored local evidence. The generated audit reports seed, address, class, storeys, plate and named-cell areas, room counts and individual ward/examination room areas.

```powershell
python tools/clinical_buildings.py "<installed map directory>" local/evidence/clinical-program-v47/source.json
cargo run --release -p worldgen --example clinical_programs -- 42 97 191 731 1701 8144
cargo test --release -p worldgen --test clinical_programs -p sandbox_world --test hospital
```

The walkability test follows the furnished aisle to every fixture face and every stair landing. It also checks an exterior delivery route into the store without entering consultation or reception rooms, distinct visit targets, individual ward doors, solid bed footprints and the five archived generator-46 addresses for seed 42. The sandbox tests walk from the street to a ward patient and from clinic reception to a stocked examination cabinet, then rebuild each session from its save. A shared-room test watches two patients' assigned-bed rest over 96 ticks and compares both identities, assignments and behavior through 20 ticks after cold reloading. Returning to the hall selects its separate staff population.
