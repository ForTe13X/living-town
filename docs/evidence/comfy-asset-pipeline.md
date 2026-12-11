# Measuring image refinement and single-view prop reconstruction

Can one picture supply a replacement asset for an isometric game? On a condenser and an open crate stack, TripoSR produced coloured, watertight meshes in seconds. Each mesh fit its input silhouette better than a cube. The cube fit all six withheld silhouettes better. The difference matters when the player walks around an object or can see through its slats.

## One material face

The ComfyUI experiment used an original generated condenser-panel image. A 1,254 px square RGB source was resampled to a 1,024 px reference and then to 512 px with Lanczos. Both restorations received exactly the same 512 px pixels. Scores compare the 1,024 px outputs to the retained reference in 8-bit RGB. Higher peak signal-to-noise ratio (PSNR) and lower mean absolute error (MAE) indicate a closer reconstruction.

| Restoration | PSNR (dB) | MAE (0–255) |
| --- | ---: | ---: |
| Bicubic interpolation | 30.40 | 4.39 |
| Real-ESRGAN x2plus | 28.13 | 6.15 |

The stock ComfyUI graph used `LoadImage`, `UpscaleModelLoader`, `ImageUpscaleWithModel` and `SaveImage`. Submission to observed completion took 1.59 s including polling. Submitting the same pixels again produced a byte-identical restored PNG on the same installation. The scores measure recovery of this known panel. They do not measure whether a viewer prefers one version.

## Hooked wool at two viewing sizes

The gallery flat’s parlor rug uses a landscape illustration of two marsh cranes. To test how the wool survives enlargement, the client retained the 1,152 × 768 original as its reference, reduced it to 576 × 384 with Lanczos and enlarged the same pixels with each method. For a smaller view it also reduced all three full-size images to 192 × 128 with Lanczos. This flat preview isolates the texture from camera angle, lighting and filtering in the game. [Source image](../../tools/art_pipeline/inputs/marsh-cranes.jpg)

| Measured footprint | Bicubic MAE | Real-ESRGAN x2plus MAE | Bicubic PSNR | Real-ESRGAN x2plus PSNR |
| --- | ---: | ---: | ---: | ---: |
| 1,152 × 768 | 9.12 | 13.33 | 26.60 dB | 23.39 dB |
| 192 × 128 | 0.17 | 5.75 | 55.95 dB | 31.26 dB |

![Three small rug previews over matching full-resolution crops. The reference has individual orange wool loops. Bicubic blurs their edges and the neural upscaler merges them into horizontal ridges.](parlor-rug-refinement.png)

All three small previews retain the cranes, reeds and border. The full-size crop shows why the kit keeps the original. The hooked loops are distinctive there, especially on the rust-coloured cattails. The right-hand preview also shows a darker field between the birds.

The RTX 4090 completed the ComfyUI job in 1.27 seconds from submission to observed completion. A second cold start produced the same restored PNG (SHA-256 `1f269173d0eae5571c84f4ad9789c276248a597eec5a28bdf3435389df9b79b9`). Both runs released the GPU container after the queue cleared.

```sh
python tools/art_pipeline/comfy_refine.py tools/art_pipeline/inputs/marsh-cranes.jpg run/rug --max-reference-side 1152 --preview-side 192
```

With the Windows SSH wrapper, pass `-MaxReferenceSide 1152 -PreviewSide 192` and the connection arguments below. Both entry points write the comparison plate and the full-size and preview scores to the run directory.

## The unseen side of a prop

Each Blender prop supplied one transparent 768 px square orthographic image as input. Three images rendered from the same scene at quarter turns were reserved for evaluation. TripoSR produced vertex colours. A single scale, yaw and screen translation were fitted to the input alpha mask. A unit cube received its own fit under the same rules. Both transforms were then frozen. Each score is foreground intersection divided by union (IoU) on a 256 px square mask at an alpha threshold of 128.

| Prop and mesh | Input IoU | +90° | +180° | +270° | Unseen mean |
| --- | ---: | ---: | ---: | ---: | ---: |
| Condenser, TripoSR | .912 | .699 | .816 | .675 | .730 |
| Condenser, cube | .877 | .751 | .877 | .751 | .793 |
| Crate stack, TripoSR | .921 | .793 | .805 | .755 | .784 |
| Crate stack, cube | .885 | .824 | .872 | .821 | .839 |

The crate exposed an additional error that outer silhouettes can hide. A four-neighbour flood from outside the image isolated background enclosed by crate slats. Across the three withheld views, only 48 of 2,919 enclosed reference pixels coincided with reconstructed openings (1.64%). The source and predicted condenser silhouettes both had zero enclosed openings.

| Prop | Vertices / triangles | Connected components | Load / encode / mesh (s) |
| --- | ---: | ---: | ---: |
| Condenser | 19,750 / 39,496 | 1 | 5.81 / 1.74 / 0.26 |
| Crate stack | 33,286 / 66,576 | 9 | 5.63 / 0.84 / 0.28 |

Peak allocated PyTorch memory after loading was 1.82 GiB for each run on a 24 GiB-class GPU. Repeating the condenser inference in a new process yielded identical conditioning PNG, PLY and GLB file hashes. This test covers repeatability on one machine. Moving the condenser into game coordinates also required identifying the grille, setting its front normal and scaling to the known 0.84 m height. The inferred width was 0.807 m against the authored 0.910 m. For these props the authored shells retain the known pivots, dimensions, openings, UVs and material maps. The single-view result supports a private shape and colour study.

## Reproducing the measurements

1. Supply an opaque original material face. Start a local or loopback-forwarded ComfyUI instance with the official `RealESRGAN_x2plus.pth` in `models/upscale_models`. The tested file was 67,061,725 bytes, SHA-256 `49fafd45f8fd7aa8d31ab2a22d14d91b536c34494a5cfe31eb5d89c2fa266abb`. The client uses Requests and Pillow. It checks the installed nodes, model and queue, submits its graph, then fetches its completed image. The separate ComfyUI server uses GPL-3.0 and the Real-ESRGAN repository carries BSD-3-Clause. [Tested ComfyUI revision](https://github.com/Comfy-Org/ComfyUI/tree/02a1b01aad28470f06c8b4f95b90914413d3e4c8), [server routes](https://docs.comfy.org/development/comfyui-server/comms_routes), [official x2plus release](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.1), [Real-ESRGAN licence](https://github.com/xinntao/Real-ESRGAN/blob/master/LICENSE)
2. For a whole prop, render four RGBA views with the same framing. The experiment used yaw 31°, 121°, 211° and 301°, camera elevation `atan(1.13 / 2.4)` and orthographic width 1.45 times the largest object dimension. Aim at the same bounding-box centre for every view. Pass only the first image to TripoSR.
3. Check out the pinned TripoSR code and obtain its `config.yaml` and `model.ckpt`. The wrapper verifies the 1,677,246,742-byte checkpoint against the publisher's SHA-256. Cache the DINO configuration upstream uses. The model and code are MIT-licensed. Mesh evaluation uses NumPy, trimesh, Pillow and Matplotlib. [TripoSR code](https://github.com/VAST-AI-Research/TripoSR/tree/107cefdc244c39106fa830359024f6a2f1c78871), [weights and terms](https://huggingface.co/stabilityai/TripoSR/tree/5b521936b01fbe1890f6f9baed0254ab6351c04a), [DINO configuration](https://huggingface.co/facebook/dino-vitb16/blob/f205d5d8e640a89a2b8ef0369670dfc37cc07fc2/config.json)

```sh
python tools/art_pipeline/comfy_refine.py face.png run/refine --api http://127.0.0.1:8188
python tools/art_pipeline/comfy_triposr.py front.png run/mesh --upstream TripoSR --weights models/TripoSR
python tools/art_pipeline/comfy_mesh_views.py run/mesh/reconstructed.ply front.png right.png back.png left.png run/mesh
```

For the observed server and inference environments, start separate virtual environments with `--system-site-packages` on the PyTorch base image `pytorch/pytorch@sha256:11691e035a3651d25a87116b4f6adc113a27a29d8f5a6a583f8569e0ee5ff897` (Python 3.10, PyTorch 2.2.1, CUDA 12.1). Install each phase's recorded supplemental packages with `python -m pip install --no-deps -r <file>`. ComfyUI ran with custom nodes disabled. TripoSR ran as a separate PyTorch process with a foreground ratio of 0.85, a 128³ grid, density threshold 25 and chunk size 8,192. GPU code predicts the density and vertex colours. The tested installation used scikit-image's CPU marching cubes because the native torchmcubes extension was absent. The scripts write settings, hashes, timings, scores and a comparison plate alongside each output. [Server packages](../../tools/art_pipeline/comfy_refine_packages.txt), [inference packages](../../tools/art_pipeline/comfy_triposr_packages.txt)

### Windows shortcut for the texture experiment

Use PowerShell 7.2 or newer, Windows OpenSSH, and Python with Pillow and Requests. Configure a dedicated SSH alias with key-based login, a verified host key and no preconfigured forwards. The wrapper takes an optional `-SshConfig` path and `-Python` executable. Supply an original opaque image and a fresh output directory. [Windows wrapper](../../tools/art_pipeline/comfy_refine.ps1), [four-node API prompt used by the client](../../tools/art_pipeline/comfy_x2_api.json)

```powershell
# Use the prepared experiment container, including when it starts stopped.
./tools/art_pipeline/comfy_refine.ps1 -SshDestination research-gpu -Container kit-refine -InputImage face.png -OutputDirectory run/face -TimeoutSeconds 120

# Use an already running ComfyUI API at the remote loopback port.
./tools/art_pipeline/comfy_refine.ps1 -SshDestination research-gpu -RemotePort 8188 -InputImage panel.png -OutputDirectory run/panel -TimeoutSeconds 120
```

Container mode expects an existing Linux Docker container with a `scope` label exactly equal to its name, port 8188 published on host loopback only, the prepared `/work/ComfyUI` checkout and `/work/fast-comfy/bin/python`. The SSH host supplies `flock` and `base64`. A per-container lease prevents two wrappers from taking ownership at once. A stopped container is started with the prepared service. An already running container must already serve ComfyUI. The client rejects queued work and forwards a temporary local loopback port. On exit it closes the tunnel. For a container it started, it checks the queue before stopping it and leaves a busy queue running. The deadline covers startup and inference, with up to 12 seconds for the SSH lease to close afterward. Live tests recovered the same PNG starting cold and from a pre-existing service, preserved the running service, and returned to the stopped state after a one-second deadline. A controlled busy endpoint received a single queue check. Mismatched container labels and a held lease both prevented startup.

## Where the PixelArtistry workflows fit

| Workflow inspected | Input and output | Constraint for an educational project |
| --- | --- | --- |
| Watertight Meshes | Image to shape, then remeshing and optional baking | A closed surface still needs opening, scale and material checks. [Workflow](https://github.com/pixelartistry/PixelArtistry-Watertight-Meshes/tree/5b3a0e9d2c5783ed05ba45bbcc157b9509fb267b) |
| Pixal3D Multiview | Prompt to Qwen turnaround and then a mesh | Eight required weight files total 26,571,640,096 bytes (24.75 GiB) before optional enhancers. Disk footprint and peak VRAM are distinct. The layout is MIT. The Qwen model materials and DINOv3 have their own terms. [Workflow and file list](https://github.com/pixelartistry/PixelArtistry-Pixal3D-Multiview), [Qwen Research License](https://huggingface.co/Qwen/Qwen-Image-2.1/blob/main/LICENSE), [DINOv3 model terms](https://huggingface.co/facebook/dinov3-vitl16-pretrain-lvd1689m) |
| UltraTex | Authored UV mesh and a reference image to baked textures | This preserves the source mesh. The workflow’s MIT terms and the underlying FLUX.2 model’s non-commercial model-use terms apply to different components. [Workflow](https://github.com/pixelartistry/PixelArtistry-UltraTex), [underlying model and licence](https://huggingface.co/black-forest-labs/FLUX.2-klein-base-9b-fp8) |

The PixelArtistry comparison covers the published workflows and upstream file metadata. The timed runs above used the stock ComfyUI upscaler and standalone TripoSR. All experiment inputs were independently created for this project. A new input or model calls for its own provenance record.

## What the mesh change looks like in Bevy

Two fresh native Bevy processes ran the same executable, survey kit, seed, address, route and fixed cameras. Only the condenser GLB changed. The reconstructed model was aligned to the original floor pivot, height and front. At the equipment close-up, 154,061 of 1,296,000 native framebuffer pixels changed (11.89%). Three of 14 stills matched exactly, all taken indoors away from the machine. The reconstructed case slopes and its fan and side vents lose detail. Each panel below is the same 460 × 496 crop at native pixel scale.

![Native Bevy close-up of the authored and single-view reconstructed condensers](court-condenser-native-v35.png)

All 113 player positions, 11 door operations, 14 recorded camera states, the 532-byte save and all 736,000 decoded audio samples matched. Of 460 decoded H.264 frames, 23 matched exactly. Compression can propagate differences across frames, so the per-pixel still measurement uses the uncompressed capture. The original metric shell and the generated front panel remain in the Survey Workshop kit. [Per-frame measurements](../../local/art/v35/triposr/native-comparison.json) · [Authored run](../../local/art/v35/triposr/native-authored/walkthrough.mp4) · [Reconstructed run](../../local/art/v35/triposr/native-reconstructed/walkthrough.mp4) · [Replacement asset ingredients](../../assets/kits/README.md)
