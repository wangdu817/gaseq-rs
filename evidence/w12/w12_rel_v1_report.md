# Gaseq-RS v1.0.0 release receipt

- Repository https://github.com/wangdu817/gaseq-rs
- GitHub Release https://github.com/wangdu817/gaseq-rs/releases/tag/v1.0.0
- Annotated tag v1.0.0
- Release commit 47196dc9935cff6689520225bd2d6f6f5349b15f
- GitHub reports a public, final release with three uploaded assets. Asset sizes and server SHA-256 digests match independent local recomputation.

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| [Gaseq-RS-v1.0.0-windows-x64-setup.exe](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.0/Gaseq-RS-v1.0.0-windows-x64-setup.exe) | 35184640 | 2a65ca3deb52e94d98894f975b7907eae7bada51a0003dab99b32019c25010d7 |
| [Gaseq-RS-v1.0.0-windows-x64-portable.zip](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.0/Gaseq-RS-v1.0.0-windows-x64-portable.zip) | 35471219 | a260730508287c7fdd9b451ef690d2b0417f5acfadc3a96db0c7af5c7acfd778 |
| [SHA256SUMS.txt](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.0/SHA256SUMS.txt) | 212 | 8501e189338449e0a70d2bc39f8a6ffe568c9123c0ae425ad6654dd766a5e639 |

## Verification

- [W10 portable G4 receipt](g4_portable_w10_v1_final.json) PASS. Schema 2.0, zero writes True, Debug CRT 0, Conda native modules 0, and 36 DLLs.
- W10 desktop executable SHA-256 1BA0051E8F281361FDAB8D8DE9C42DF7FD8DD7AB230BC346242383C2722652BC.
- G0-pure PASS. Offline cargo tests for gaseq-domain, gaseq-app and gaseq-view-model reported 33 passed and 0 failed.
- Root Cargo.lock SHA-256 585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D.
- Both README files include the toolchain and data citations, and all six screenshot links match the original images in the extracted ZIP.
- Portable ZIP was extracted and checked independently. It contains 36 DLLs, C3Mech V4.2.0, both README files, third-party notices and the SPDX SBOM. Zero burcat-prefixed files and zero Debug CRT imports were found.
- The IExpress setup cabinet contains the byte-identical portable ZIP and the installation scripts. Interactive installer execution was outside the completed checks.
- Reviewed the 98 paths in the release commit and 986 tracked paths. Zero burcat-prefixed files, EXE/DLL/LIB files, portable-stage or release-dist paths, or mixed-project snapshots named verify_mixed.gaseq.json. Local WebView profile and raw G4 run directories were excluded through .gitignore.
- Credential-pattern scan of the staged tree reported zero matching paths.
