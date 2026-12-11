# Reclaimed aggregate and precast kerbs, v193

The county-road generator can fit a concrete recovery yard and a precast hall as a pair. Both parcel sizes reserve staff entries, vehicle approach and return paths, and signed working positions. The recovery yard separates clean rubble, screened aggregate and leftover fines. The precast hall fits a covered mixer, binder and water supplies, a curing rack and a dispatch pallet. Reclaimed concrete supply, clean stockpile separation and the batching, moulding and curing sequence informed the game layout. [Illinois Tollway recycled aggregate guidance](https://agency.illinoistollway.com/documents/20184/87186/12-02%2BConstruction%2BBulletin%2BNo%2B12-02%2B%2BProduction%2Bof%2BCertified%2BAggregate.pdf/66386595-d46a-401f-8758-3286b3db7c8f?download=true&t=1357727029482&version=1.0#page=2) · [PCI Midwest precast production](https://www.pci.org/PCI_Docs/PCI_Midwest_Docs/Precast-Focus/2025/Precast-Concrete-Production.pdf)

Four units of reclaimed concrete produce three units of graded aggregate and one of fines. A truck reserves the aggregate and carries it to the paired plant when the intake has space. The operator uses that lot and a binder and water allotment to start mixing. The rack shows the curing state. After cure, operating the signed output station demoulds two nonstructural kerbs. All quantities and times are game units. [Parcel fitting](../../crates/worldgen/src/regional/construction.rs) · [Stocks and timed operations](../../crates/sandbox_world/src/construction.rs)

The thirteen original models include separate stock shapes for rubble, graded stone and fines. The client loads the bins, machine lights, curing rack and dispatch pallet from live state. The truck follows the signed county route. [Models and fit checks](../../tools/art_pipeline/build_construction193.py) · [Site assembly](../../crates/bevy_client/src/assembly_view/construction_yard.rs)

## Reproduced checks

The world-generation check found two compact and two standard pairs per seed for seeds 42 and 81. It tested retained-road attachment, prior occupied land, the signed walks, and clearance at operations. CPU replay walked the compact seed 81 and standard seed 42 routes and operated the three processing contacts. Independent starts covered a loaded truck near the receiving yard and a partly cured cast at the rack. Both starts for each seed restored byte for byte and completed the remaining operation. [Signed route observer](../../crates/bevy_client/src/site_observation/route/construction.rs)

## Native playthroughs

| Case | Retained-road haul | Receipt tick | Demould tick | Recorded frames |
| --- | ---: | ---: | ---: | ---: |
| Compact, seed 81 | 129 m | 113 | 145 | 1,434 |
| Standard, seed 42 | 182 m | 146 | 181 | 1,784 |

Both visits walk sixteen stops. The player starts the crusher and mixer and demoulds the cured kerbs through the same controls used in regular play. Each of the seven operation checkpoints and the final save round-trip exactly. The views show the active crusher, the received material, the covered curing rack and two kerbs at dispatch. The yard aprons in these views have sparse surface and edge detail. [Compact gameplay](../../local/verification/precast-v193/native/compact-81/v193/warm/visit.mp4) · [Standard gameplay](../../local/verification/precast-v193/native/standard-42/v193/warm/visit.mp4)

The compact cold starts load a truck in transit at tick 102 and a covered cast at tick 128. The truck unloads three units at tick 107. The cast reaches readiness at tick 137, then the player demoulds it at tick 138. All signed cold checkpoints round-trip exactly. The stationary shipment observation has a 57-frame silent clip. The curing and demoulding visit has 111 frames and game audio. All four yard recordings used the RTX 4090 through DX12 and completed on the same boot without a new display or hardware event. [Loaded-truck restart](../../local/verification/precast-v193/native/shipment-resume-compact-81/v193/cold/visit.mp4) · [Curing restart](../../local/verification/precast-v193/native/curing-resume-compact-81/v193/cold/visit.mp4)

The thirteen original GLBs passed their placement checks, rebuilt byte for byte, and passed Khronos validation with zero errors and warnings. The native Cargo build, workspace Clippy, and focused sandbox custody test passed.
