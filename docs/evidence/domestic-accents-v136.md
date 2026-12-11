# Bedroom lamps and nightstands in v136

Private bedrooms use new lamp and nightstand assemblies from the building’s existing design school. The fit starts with the original signed `Rest` props and bedside fixtures. It relates floor lamps to a reachable writing table or bedside contact in the same room when one fits. Other lamps serve the room as ambient fixtures. Each role has two forms per school. Shape follows its intended use and room size, while a separate draw uses the bedroom’s finish tier to select the tone. [Signed accent fit](../../crates/worldgen/src/furnishing/domestic/accent.rs) · [Design schools](../../crates/worldgen/src/design.rs)

| Design school | Lamp forms | Nightstand forms | Finish pairs |
| --- | --- | --- | --- |
| Arts and Crafts | Turned earthenware and linen, oak reading lantern | Pegged open stand, slatted bedside cupboard | Honey and celadon, smoked oak and iron red |
| Art Deco | Stepped opal globe, ribbed fan shade | Open waterfall stand, stepped fluted chest | Petrol and champagne, oxblood and peach |
| Bauhaus | Upright opal tube frame, folded task hood | Tubular cantilever stand, folded pedestal | Chalk and vermilion, ochre and graphite |

Each catalog has 12 scenes with six actual meshes and two finishes per mesh. Original textures and materials are embedded in the GLBs. The artwork includes small fitting-scale books, stationery, and pottery. Loose inventory stays on its existing stock-bearing surfaces. [Original art builder](../../tools/art_pipeline/build_bedroom136_accents.py) · [Floor lamps](../../assets/kits/models/bedroom136-floor-lamps.glb) · [Nightstands](../../assets/kits/models/bedroom136-nightstands.glb)

## Common supports

Floor lamps retain the signed floor tile and facing. The new models fit within 0.244 × 0.219 × 0.469 m. Nightstand bodies occupy at most 0.443 × 0.380 m in plan with a shared deck at 0.543 m. Lamp-bearing stands mount the corresponding lamp form at 56% scale on the common rear socket at local `(0, 0.543, 0.105)` m. Art verification checked all six lamp forms against all six stand bodies even at 60% scale. The smallest gap to tabletop decoration was 8.5 mm and the smallest deck-edge inset was 12.2 mm. Complete lamp-bearing sets fit below 0.825 m. [Finishing and mounting](../../crates/bevy_client/src/assembly_view/dressing/domestic.rs)

Bevy holds the descriptor for each fixture in its existing floor dressing index. The matching generic floor lamp gives way to the imported assembly when the room is exposed. Bedside fixtures and floor lamps use the same signed room visibility as the other bedroom fittings. The existing interior lighting and movement rules continue to read the original floor, door, and service contacts. [Room projection](../../crates/bevy_client/src/assembly_view/dressing.rs)

## Variation across generated homes

The survey visited 1,228 unique house, apartment, and mixed-use shop plans across seeds 42, 731, and 20261117. It recorded 1,996 floor lamps and 1,585 nightstands. The floor-lamp breakdown was 1,354 bedside, 127 writing, and 515 ambient. All twelve scenes of each family appeared on both grade and upper floors in each seed, and 296 signed structural rooms contained both floor-lamp forms. [Measured census](../../local/verification/domestic-accents-v136/cpu/bedroom-accent-census.json) · [Signed examples](../../local/verification/domestic-accents-v136/cpu/bedroom-accent-witnesses.txt)

One Arts and Crafts house in seed 42 fits a bedside lamp beside the cot, a directional lamp at a reachable table and chair, and an ambient fixture in the same 49 m² bedroom. The same seed also has an Art Deco apartment with an open stand at grade and an enclosed stand at L1. Both storeys share the nightstand's signed operating tile. [Worldgen checks](..\..\crates\worldgen\tests\buildings\bedroom_accents.rs)

## Native comparisons

| Generated home | Storey | Visible result | Matched route states |
| --- | --- | --- | --- |
| Arts and Crafts apartment, seed 42 | Grade | Open stand and a small lamp at the original cot | 36 |
| Bauhaus house, seed 42 | L1 | Tubular open stand and a separate globe floor lamp | 29 |
| Art Deco apartment, seed 20261117 | L1 | Enclosed bedside chest and its compact lamp | 23 |
| Arts and Crafts house, seed 42 | Grade | Bedside, writing, and ambient fittings in the same bedroom | 36 |

The four matched native tours recorded 124 signed movement states and 1,488 frames per side. All tour events, rest and stand interactions, and 2,380,800 decoded PCM samples matched. Initial, rest-checkpoint, and terminal save bytes matched after normalizing the generator version. The archived v135 Bauhaus save retained the legacy decor and produced matching state, events, PCM, and save bytes in the v136 executable. Its raw render hashes matched in 116 of 386 frames. The busiest discrepant held frame changed 136 pixels out of 1,296,000. [Four native comparisons](../../local/verification/domestic-accents-v136/capture/native-accent-verification.json) · [Archived replay](../../local/verification/domestic-accents-v136/capture/historical-native-verification.json) · [In-game contact sheet](../../local/verification/domestic-accents-v136/capture/native-bedroom-accent-comparison.png)

All nine serial launches selected DX12 and the docked RTX 4090. The peak was 36.36 °C over 983.84 seconds, with zero new guard or renderer alerts during the recorded launches. Strict workspace Clippy passed. The two targeted worldgen checks passed, and the full client suite passed 205 tests with one ignored. [GPU guard receipts](../../local/verification/domestic-accents-v136/capture/guard-summary.json)

## Reproduce the CPU checks

```powershell
cargo test --locked -p worldgen --test bedroom_accents
cargo test --locked -p bevy_client --bin sandbox bedroom_accent_tests
py tools/art_pipeline/build_bedroom136_accents.py --output local/verification/domestic-accents-v136/art-rebuild
```
