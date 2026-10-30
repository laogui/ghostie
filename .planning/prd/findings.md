# Findings

- Rust workspace: ghostpng native GPUI UI and ghostpng-core pipeline. oxipng lockfile version 10.2.1.
- Upstream README verified via GitHub connector: PNG/APNG optimization; levels 0–6, default 2; alpha changes hidden RGB; safe stripping preserves rendering; higher levels/Zopfli do not guarantee smaller results.
- App exposes levels 1–6; PNG no-resize uses optimize_from_memory; conversions use RGBA8, JPEG/WebP/AVIF lossy encoders.
- Current default overwrites original path (suffix disabled). UI warning is text, not an overwrite confirmation.
- Current web preset resizes width to 1920 (can upscale), WebP lossy, strip all; extreme uses alpha and strip all.
- Non-PNG same-format no resize/strip copies original. AVIF cannot decode; GIF transformations flatten animation.
- Size fallback applies even to requested resizing/metadata changes; target requirement must not silently discard those requested changes.
- Batch conflicts detected, but pre-existing unrelated destination files and cross-batch conflicts need stronger policy.
- Cancellation lets already-running parallel jobs finish. UI wording currently implies one current image.
- Existing tests inspected, not executed for this documentation-only task.
