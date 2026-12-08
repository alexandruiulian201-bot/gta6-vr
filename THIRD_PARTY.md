# Third-party code and credits

## Dependencies (linked, not copied)

| Project | Licence | Used by |
|---------|---------|---------|
| [VIper](https://github.com/viper-community/viper) (`viper`, `viper-rt`) | GPL-3.0-or-later | `viper_vr` |
| [libm](https://crates.io/crates/libm) | MIT OR Apache-2.0 | `viper_vr` |
| [windows](https://crates.io/crates/windows) | MIT OR Apache-2.0 | `viper_vr_host` |
| [openxr-sys](https://crates.io/crates/openxr-sys) | MIT OR Apache-2.0 | `viper_vr_host` |

The host DLL runs inside the Xbox Series emulators [Darner](https://git.gtahub.st/TrustNo1/Darner)
(GPL-3.0-or-later) or [larp](https://github.com/larpcity/larp) (GPL-3.0), but does not link to them
or include any of their code.

## Projects we learned from (no code copied so far)

| Project | Licence | Notes |
|---------|---------|-------|
| [Cyberpunk 2077 VR port](https://github.com/dariulone/cyberpunk-vr-port) | MIT | Frame/pose labelling, depth-based stereo (OSR). Code may be reused with its MIT notice. |
| [FRIK, Fallout 4 VR Body](https://github.com/rollingrock/Fallout-4-VR-Body) | GPL-3.0 | Body placement, head hiding, smoothing. Compatible with this repo's licence; keep its notices if code is reused. |
| OFXR-Bridge, HIGGS, PLANCK | GPL-3.0 | Ideas only so far. |
| VRIK (Skyrim VR), AFW | Closed source | Inspiration only. Never copy or decompile. |

If you add code from another project, add a row here and keep the original copyright notice in the
file.
