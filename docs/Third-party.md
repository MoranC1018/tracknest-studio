# Tracknest Studio third-party disclosures

This development branch contains source code. The notices below describe the dependencies of a locally built Windows package. The license texts for dependencies apply to those components. No license for the original application has been selected in this checkpoint.

## Distributed dependencies

**Licenses.txt** in the Windows package contains the Windows dependency inventory derived from the locked Cargo graph. It lists upstream sources, license expressions, contributor notices and the full available license texts with shared texts deduplicated. The inventory includes build dependencies. The generator uses the Apache option for applicable dual-licensed packages whose archives omit their own legal files. The corresponding standard texts for Boost and the Unlicense are also included. Windows system libraries and the locally installed compiler and FFmpeg are outside the package.

The egui font dependency includes Ubuntu Light, Hack, Noto Emoji and emoji-icon-font. The inventory checks the Ubuntu Font Licence, the Hack notices, the SIL Open Font License and the icon font MIT notice in the locked font crate.

## Windows panel locations

The Windows build uses [WinSafe 0.0.29](https://docs.rs/winsafe/0.0.29/winsafe/) under the MIT license. Only its user and kernel features are enabled. Tracknest asks Windows for monitor work areas when placing and restoring panels. The package notice inventory includes the crate's LICENSE.md.

## Imported audio

The application uses unmodified Symphonia 0.5.5 crates for audio decoding under the Mozilla Public License 2.0. Licenses.txt includes the MPL text and download links for the exact source archives. The license copy was verified against [upstream source revision 6d533f2](https://github.com/pdeljanov/Symphonia/blob/6d533f26150953a882a6a111ebd13f0abf7129d5/LICENSE). The source bundle also includes packaging/MPL-2.0.txt. The included synthetic checks can be rerun with FFmpeg installed separately. Tracknest does not call FFmpeg to open audio.

## FLAC master

The application uses the unmodified [flacenc 0.5.1 crate](https://docs.rs/flacenc/0.5.1/flacenc/) under Apache 2.0, with its optional features disabled. The Windows package includes the license and notices for the encoder and its locked dependencies. FLAC carries a PCM checksum for integrity. Symphonia verifies the encoded samples before the new file is committed. [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639.html) specifies the stream format.

## Loudness measurement

The application uses unmodified [ebur128 0.1.11](https://docs.rs/ebur128/0.1.11/ebur128/) under the MIT license, with optional features disabled. It estimates true peaks with fourfold oversampling at 48 kHz. FFmpeg is used separately during verification.

## Tracknest artwork

The owner selected the original Tracknest Takeoff C mark. The source archive retains the exact approved SVG under app/assets alongside the Windows ICO. The in-app header uses the same two paths with the tile omitted and the color supplied by the application. The optional regeneration script uses the installed fontTools and Pillow libraries during development. Neither library is included in the application. No third-party icon pack is used.

## Audio and reference provenance

The 50 original synthesized instrument presets including Brass Saw, Drift Lead, Picked Bass, Stage Kick, Live Snare, Loose Hat and Rim Click, seeded percussion, mixer code and synthetic test performances were created for this project. Two verses and Lantern Steps are original exercises. Ode to Joy uses a public-domain melody from Beethoven's Ninth Symphony with an original synthetic voice, accompaniment and transition. The package includes no commercial recording, microphone take or private reference song.

The original [Bosca Ceoil](https://github.com/TerryCavanagh/boscaceoil) and [Bosca Ceoil Blue](https://github.com/YuriSizov/boscaceoil-blue) provided workflow references. Blue's upstream LICENSE contains MIT terms and the original Terry Cavanagh BSD-2-Clause-Views notice. [GDSiON](https://github.com/YuriSizov/gdsion) includes upstream and original SiON MIT notices. Its instrument catalog consists of synthesized presets. Example song and individual asset rights can differ from engine licensing. No Bosca or GDSiON source, preset catalog, example music, samples or fonts were copied into this build.

Before a public release, verify notices against the exact shipping target again, review the source license chosen by the owner and exclude all private materials. The source archive in this package contains original code, lockfiles, tests and build instructions. Third-party crate sources can be fetched at locked versions through Cargo.
