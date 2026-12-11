# Residential walks from the door to the sidewalk, v198

The ordinary two-storey village house from the door replay had a signed front entrance and a public sidewalk three grass cells away. The old frontage treatment supplied decorative walks in some land-use classes, so this house still opened onto meadow. The residential front walk now comes from the final district lot, its signed street address and its actual grade entrance.

The fit validates the door, its room landing and both wall jambs. It follows the lot's frontage slot and connects to its own side of the public street. A straight route takes precedence. A short lateral turn can fit around a blocked private cell while retaining the first landing. The path uses one continuous grade. Buildings, vehicle space, planted areas, water and other fitted sites keep their original ownership. The private cells supply the same pavement to point lookup, chunk streaming, ground cover and movement audio. The accepted sidewalk and the door remain separate endpoints.

The private approach uses broomed concrete with narrow control joints or staggered limestone flags with individual clay edge bricks. The stone grain comes from three original seamless maps with a 1.7 m repeat. A low contact band meets the door's sill. The same materials finish the center of already-signed compact approaches in settlement tracts and urban districts, with aggregate shoulders on the wider parcels. The Chicago Bungalow Association's examples use narrow walks, planted front yards and stone or brick hardscape scaled to the lot. [Chicago Bungalow Association landscape guidance](https://www.chicagobungalow.org/landscaping)

[Fitting rules](../../crates/worldgen/src/regional/residential_walks.rs) · [Paving projection](../../crates/bevy_client/src/assembly_view/residential_walk.rs) · [Original stone material](../../tools/art_pipeline/build_residential_limestone.py)

## Parcel survey

Two bounded village and metro surveys examined 128 addresses and verified 45 grade approaches. They include 21 houses and 24 apartment buildings. The walks use 104 private cells. All 45 keep the v197 building plans, public sidewalks and road tiles. The survey traced all 149 links from door to sidewalk and back, including a doorway-to-landing link across a chunk seam. The independent seed 731 test checks a second ordinary village and a limestone walk. [Measured census and commands](../../local/verification/residential-front-walks-v198/worldgen-census.json) · [Differential test](..\..\crates\worldgen\tests\regional\residential_front_walks.rs)

## Native gameplay

Six matched RTX 4090 DX12 runs followed the sidewalk into the ordinary two-storey village house in seed 20261117, the compact urban house in seed 42, and the ten-storey metro apartment in seed 42. Each visit opened the existing door once and crossed its sill. The village has three metres of new concrete. The apartment has a one-metre limestone landing with clay edges. The compact parcel kept the planted bed and used concrete down the center of the signed walk, with aggregate shoulders.

The observed route records and start and terminal saves match after normalizing the generator number. The compact walk audio matches byte for byte. The village and metro audio clocks have identical cue timing, with exactly four and two earth footsteps respectively becoming pavement footsteps. The paired runs completed on the same boot without new display or hardware alerts. Tests cover both finishes at straight and turning contacts, the checked dogleg, and legacy garden and drive placement. Formatting and strict workspace Clippy passed.

[Matched in-game views](../../local/verification/residential-front-walks-v198/frontage-before-after.png) · [52-second gameplay recording](../../local/verification/residential-front-walks-v198/front-walks-gameplay.mp4) · [Native replay checks](../../local/verification/residential-front-walks-v198/native-match.json)
