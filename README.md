# GTA VI VR (viper_vr)

A virtual reality mod for GTA VI running on [Darner](https://git.gtahub.st/TrustNo1/Darner) (Xbox Series emulator) through
[VIper](https://github.com/viper-community/viper), made for the **Meta Quest 3** with
**Virtual Desktop** (VDXR OpenXR runtime). Other OpenXR headsets may work but are untested.

> **Status: early and experimental.** Head tracking and a mono (same picture in both eyes) view in
> the headset work. No stereo 3D, no controllers, no body yet. Expect crashes.

The long-term goal is something like VRIK for Skyrim: full body, arms that follow your hands (IK),
aiming with your hands, holsters and gestures. See the [roadmap](#roadmap).

*Hablamos español e inglés: puedes abrir issues y PRs en cualquiera de los dos. Parte de la
documentación (`docs/`) está en español.*

## How it works

The mod has two parts that talk through shared memory:

| Part | What it is | What it does |
|------|------------|--------------|
| `viper_vr/` | VIper mod (`viper_vr.dll`, `no_std` Rust) | Inside the game: turns a first-person script camera with your head on every frame, hides the player's body while VR is on. |
| `viper_vr_host/` | DLL loaded by stock Darner (`viper_vr_host.dll`, Rust + `windows` + `openxr-sys`) | Hooks DXGI `Present`, copies each finished frame, runs an OpenXR session on Darner's D3D12 device, sends the picture to the headset with the head pose it was drawn with, and publishes the head pose for the mod. |

The shared-memory protocol (`Local\ViperVrPose` VRP1 and `Local\ViperVrGame` VRG1) is described in
[`docs/PROTOCOLO_POSE.md`](docs/PROTOCOLO_POSE.md). The plan and the lessons learned from other VR
mods are in [`docs/PLAN_VR.md`](docs/PLAN_VR.md) (both in Spanish for now).

Darner itself is **not** modified: the host DLL is picked up from Darner's own mods folder.

## Requirements

- A legally obtained copy of GTA VI playable with Darner and VIper. **This repository does not and
  will not contain any game files, game dumps, keys, or binaries from Darner, VIper or the game.**
- VIper v0.2.22 (the mod builds against the `v0.2.22` tag).
- Windows 10/11, a D3D12 GPU, Meta Quest 3 + Virtual Desktop (with VDXR set as the active OpenXR
  runtime).
- To build: [Rust](https://rustup.rs) (stable, 1.85 or newer) with the MSVC toolchain
  (Visual Studio Build Tools, "Desktop development with C++").

## Building

```bat
rem Point the scripts at your game folder (the one with viper.exe and viper.toml):
set GTA6_DIR=D:\Games\GTA6

scripts\build_viper_vr.cmd       rem builds viper_vr.dll and copies it to %GTA6_DIR%\hotreload\
scripts\build_host.cmd           rem builds viper_vr_host.dll and copies it to %LOCALAPPDATA%\darner\mods\
```

Set `ONLY_BUILD=1` to build without installing anything. Or build by hand:

```bat
cd viper_vr       && cargo build --release   & rem -> target\x86_64-pc-windows-msvc\release\viper_vr.dll
cd viper_vr_host  && cargo build --release   & rem -> target\release\viper_vr_host.dll
```

To hack on VIper itself at the same time, point `viper_vr/Cargo.toml` at a local checkout
(`viper = { path = "../../viper/crates/viper" }`, same for `viper-rt`), but don't commit that change.

## Using it

1. Turn **frame generation (DLSS MFG / FSR 3 FG) and HDR off**: generated frames have no head pose
   and make the picture shake.
2. Connect the headset with Virtual Desktop **before** starting the game.
3. Start the game through VIper/Darner. The host shows the game on a flat screen in the headset.
4. With NumLock on, press **Numpad0** to turn VR on or off. **Numpad5** recenters.

Settings: `viper_vr_host.toml` (example in `viper_vr_host/`, goes in the game's `mods\` folder,
re-read on save) and `viper_vr.toml` next to `viper_vr.dll`. Logs: `<game>\mods\viper_vr.log` and
`<game>\mods\viper_vr_host.log`. Please attach both to bug reports.

Host hotkeys (game focused): Ctrl+Alt+PageUp/PageDown frame delay, Ctrl+Alt+Left/Right image
scale, Ctrl+Alt+Home re-center the flat screen, Ctrl+Alt+End cycle mode.

## Roadmap

1. **VR base**: smooth head-tracked camera ✅, picture in the headset (mono) ✅, depth-based stereo.
2. **Quest controllers** merged into the gamepad Darner gives the game.
3. **Body and arm IK** (needs a post-animation bone hook).
4. **Hand aiming**, holsters, gestures.
5. Steering wheel, calibration.

Good first contributions: testing on other headsets/runtimes, finding per-frame and
post-animation hook points, depth buffer access for stereo, controller input. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), because the mod links against VIper, which is
GPL-3.0-or-later. Third-party code and where ideas came from: [THIRD_PARTY.md](THIRD_PARTY.md).

This is an unofficial fan project, not affiliated with or endorsed by Rockstar Games or Take-Two
Interactive. GTA and Grand Theft Auto are their trademarks.
