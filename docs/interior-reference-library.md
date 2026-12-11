# Interior reference library

## Living-room cabinet recipes

The cabinet in v137 can hold a coordinated group with room for its optional reading lamp. Each recipe has a defined visual focus, companion pieces, and a measured footprint. The surrounding room fit supplies the working cabinet, reachable standing tile, and any supported wall print or ledge. Serviceable rooms are more sparsely furnished. The building's design school and a separate tone draw set the group's finish. [Worldgen fit](../crates/worldgen/src/furnishing/living/composition.rs) · [Original art builder](../tools/art_pipeline/build_living137_compositions.py)

| Recipe | Published arrangement | Survival Lab interpretation |
| --- | --- | --- |
| Reading | Reading nooks pair a seat with task light and a nearby place for a drink. The House & Garden archive also shows short books below the silhouette of a porcelain lamp. [Reading nooks](https://www.houseandgarden.co.uk/gallery/reading-nook-ideas) · [House & Garden archive](https://www.houseandgarden.co.uk/gallery/charming-tableaux-to-copy) | Two offset books and a small drinking vessel. On a cabinet with a lamp, the lamp remains the tallest object. |
| Catchall | Susanna Salk's Architectural Digest feature shows India Hicks grouping keepsakes in a single tray. The Oakley Road apartment shows a desk recess with stationery and framed pieces in the joinery. [Architectural Digest](https://www.architecturaldigest.com/gallery/susanna-salk-its-the-little-things) · [The Modern House Oakley Road](https://themodernhouse.com/journal/listing-of-the-week-victorian-apartment-de-beauvior/) | Put small daily-use pieces and an envelope in a shallow tray with a recognizable outer shape. Reserve the separate front tray for playable stock. |
| Stoneware | The Augusta Hoffman Studio apartment shows a single foyer vessel, paired shelf bowls, and low dishes on the coffee table. Talbot Cooley's console uses a bowl and books below wall art. [Architectural Digest apartment](https://www.architecturaldigest.com/story/brittany-albert-brooklyn-apartment-by-augusta-hoffman-studio) · [ELLE Decor console examples](https://www.elledecor.com/design-decorate/room-ideas/g28690675/console-table-styling-ideas/) | Give one vessel the strongest silhouette and use a lower ceramic companion. The fitted wall group can read independently across the room. |

Each school has its own forms for the three recipes and two finishes per form. The catalogue stores these as 18 scenes. [Existing design references](interior-programs-plan.md#furniture-and-artwork-families) · [School selection](../crates/worldgen/src/design.rs)

| School | Pattern and material | Paired tones |
| --- | --- | --- |
| Arts and Crafts | Botanical book covers, raised sprigs on turned clay, and oak grain | Celadon and honey, madder and smoked oak |
| Art Deco | Stepped book-cover lines, a faceted vessel with a metallic band, and a shaped tray | Petrol and pale brass, tobacco and rose |
| Bauhaus | Color-blocked book covers, cylindrical ware, and a low rectangular organizer | Chalk and vermilion, slate and mustard |

The maximum composition envelope is 260 × 180 mm in plan and 200 mm tall. The existing side cabinet provides a deck 720 mm above the floor. In its own frame, the composition occupies the left rear, the right rear fits the optional lamp, and the front holds inventory where the room supplies it. Wall art follows the existing opaque-bay and window-clearance checks. [Cabinet support](../crates/bevy_client/src/assembly_view/dressing/lounge.rs) · [Room projection](../crates/bevy_client/src/assembly_view/dressing/living.rs)

## Housing and furnishing references for room fitting

| Source | Published evidence | Rule to carry forward |
| --- | --- | --- |
| IKEA furnished apartment and shelf specification | Open shelving displays objects, separates living and dining, and keeps glassware near use. One product gives a measured 800 × 200 mm shelf. [Furnished apartment](https://www.ikea.com/us/en/ideas/home-furnishings/hide-and-display-storage-across-the-home-pub708bd6e0/) · [Shelf size](https://www.ikea.com/gb/en/p/bergshult-shelf-brown-black-30426285/) | Distinguish shallow display ledges, full-depth working surfaces, and open dividers. Check the usable depth of the exact support model. |
| Inigo, Derwent Grove | The rooms include a reading bench under open shelving and a rear utility room behind the kitchen. [Archived listing](https://www.inigo.com/past-sales/derwent-grove) | Fit built-ins into selected bays around a specific use. A rear utility room can have its own storage and working space. |
| The Modern House, Coningham Mews | The designer explains how low built-in joinery defines distinct areas downstairs, and how a bookcase divider and high glazing connect the two rooms upstairs. [Designer interview](https://themodernhouse.com/journal/open-house-coningham-mews-ii-london) · [Published floor plan](https://tmhmedia.themodernhouse.com/uploads/Coningham-Mews-II-Revised.pdf#page=1) | Fit room dividers as their own furniture family. Give each usable side a signed access tile and model light passing above low joinery. |
| Barratt, Alderney | Published furnished plans dimension the main bedroom at 4.618 × 3.104 m and the smallest bedroom at 2.148 × 2.270 m. The brochure describes its plan as illustrative and shows maximum dimensions. [Brochure, page 13](https://assets.barratthomes.co.uk/pdfbrochures/dev000976.pdf#page=13) | Compare room tiers within one house type. Fit a different set of useful objects where the working depth around the bed changes. |
| Berkeley, Palmer House | Adjacent 45 m² apartments have reflected plans with small differences in room spans. Cupboards and storage use their own plan labels. [Brochure, page 14](https://www.berkeleygroup.co.uk/-/media/migration/berkeley-group/developments/fulham-reach/brochures/fulham-reach_palmer-house_floorplan-brochure_08102026.ashx#page=14) | Let repeated apartments share a plan family while fitting storage and movable pieces to each signed orientation and usable surface. |

For each addition to the library, record the room use, published layout or composition, the intended focal object, and the actual module dimensions available in the game. A photograph can establish an arrangement and relative scale. A dimensioned plan or product specification provides measurements. A game recipe earns a catalogue entry when the generator can fit it to real supports and show it at the playable camera.
