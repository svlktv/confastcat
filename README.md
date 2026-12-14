# confastcat · Windows x64

[Download the installer](https://github.com/svlktv/confastcat/releases/latest/download/confastcat-setup.exe) · [Builds](https://github.com/svlktv/confastcat/actions/workflows/confastcat.yml) · [Upstream source](https://github.com/jub0t/Concat/tree/v0.2.14)

Unofficial Windows fork of Concat 0.2.14 by Jareer Abdullah and contributors. Changes dated 2026-12-14. AGPL-3.0-or-later. This build is unsigned. Report fork-specific problems here, separately from the upstream project.

- The screen reader pool and background proxy writer can use D3D11VA for 8-bit H.264 and 8/10-bit HEVC 4:2:0. Existing software recovery remains active. Export policy, output settings and source files are unchanged.
- Proxy admission checks both decoder reservations (25% of the driver budget) and current GPU use plus the requested allocation (75%). Missing memory telemetry keeps proxies on the CPU. The normal preview limits remain 37.5% and 87.5%. Checks run when opening a decoder. They cannot guarantee that Windows will keep the same memory budget.
- Each simple FFmpeg preview filter graph uses up to four threads. Proxies and keyframe requests use up to two. CPU and GPU can work on different streams at once. There is still a copy to system memory for filtering.
- Install alongside Concat. The program inside is still named `concat.exe`. The fork has its own settings, logs and model directory under `app.confastcat.editor`. Keep a copy of your project before switching builds. Install updates from this fork's Releases page.

### Compare playback on your PC

Close all instances before each run. Try the same 30-second range at Full, then Half after proxy preparation. Keep the same source, cache state and timeline settings. For a baseline start the installed program from PowerShell in its directory with `$env:CONFASTCAT_HYBRID='0'; .\concat.exe`. Close it and use a fresh shell or the normal shortcut for the hybrid run. To compare proxy creation, use separate new project folders. Check `%LOCALAPPDATA%\app.confastcat.editor\logs` for `decode:`, `hardware`, `playback`, skipped frames and worst wait. A decoder may fall back after opening. Hardware performance is machine-dependent.

### Build

The Windows workflow builds the pinned source of this branch, runs tests, stages dependencies, runs the upstream smoke checks and tests the installer before publication. Source code is included with every GitHub release. See [the upstream README](README-upstream.md) for editor and developer documentation.
