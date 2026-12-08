# Prism 3D — real GPU graphics laboratory

Prism 3D is an installed utility (id prism_3d), the first new app specifically approved after the 141-app migration. Its Slint panel renders an original 3D signed-distance-field scene in a WGPU compute shader, directly to a GPU texture on the same device as Slint. Three scenes: Orbital Core (rotating metallic rings, emissive satellites); Spectral Terrain (animated procedural heightfield); Infinite City (repeated 3D towers and an animated fly-through). Includes true 3D ray intersections, normals, lighting, shadows, ambient occlusion, fog, rim lighting and a secondary reflection ray in High. Not a video, pre-render, CPU canvas or hardware ray-tracing accelerator.

## Run on Mac or supported Linux graphics stack
```sh
cargo run --release --example slint_home_live -- --gpu-lab --view pixel-perfect
cargo run --release --example slint_home_live -- --view large
```
The second command opens the regular catalog; select Prism 3D in Utilities. New view modes use Slint 1.18 / WGPU30 / FemtoVG-WGPU by default. Existing legacy launch unchanged unless --gpu is supplied. Use --software for UI debugging if GPU initialization fails; Prism then honestly reports no GPU. macOS is intended to use WGPU's native Metal backend; Linux is intended to use Vulkan on a supported Mali driver. No exact adapter name is measured by this implementation. The actual host OS/CPU architecture and logical CPU count are shown separately from the design target. RK3588 Linux/driver validation is required.

## Workload presets
- Low: 960x540 offscreen, up to 48 primary ray steps
- Mid: 1280x720, 72 steps
- High: 1920x1080, 100 steps and secondary reflections

Rendering workload is independent of window mode. One scene submission in flight; no synchronous GPU wait on the audio thread. Scene textures are bounded by the BB native panel and 64 MiB proposed lab allocation budget; High has 8,294,400 bytes of RGBA output (excluding driver/compositor allocations). No texture readback. A target 60 FPS cap can be disabled. Completed scene FPS and p95 queue-completion latency are measured on the host. Queue latency includes previous shared-queue work and callback polling, not isolated GPU timestamp execution or actual screen presentation. The budget miss count uses the latest up to 120 completions, compared with 16.67 ms. The cap and display refresh can limit throughput. It is not a silicon simulator or a prediction of RK3588 performance. CPU and total RAM are not constrained on Mac. Existing audio continues on its own thread; listen for underruns when running a patch with Prism. Test actual device using identical workloads, clocks, cooling, driver, audio patch and recorded settings.

## Verification pending
```sh
cargo check --release --example slint_home_live
cargo test --release --lib target_profile
cargo test --release --example slint_home_live gpu_lab
```
Verify shader compilation and GPU texture import, scene animation, all view sizes, pause, cap and exiting the app. Offline 1080p audit captures the no-GPU placeholder, not a graphics benchmark. The shader/source and profile have been committed but were not compiled or executed on the Mac or ARM64 hardware in this environment. Cargo may need to refresh its lockfile for the added Slint feature set; the existing lock already includes WGPU 30.0.1. No hardware FPS claims.
