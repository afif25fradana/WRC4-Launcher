# Third-Party Notices

WRC4-Launcher is licensed under the [MIT License](LICENSE).

This document lists the third-party Rust crates resolved from `Cargo.lock` for target `x86_64-pc-windows-msvc` (277 external crates total: 260 runtime, 17 build-only) and the 2 runtime npm packages bundled into `frontend/dist` from `frontend/package-lock.json`.

## MPL-2.0 Runtime Dependencies (Source-Availability Notice)

The following 5 transitive runtime dependencies are licensed under the **Mozilla Public License 2.0 (MPL-2.0)**. Per MPL-2.0 Section 3.2, WRC4-Launcher distributes these crates unmodified in executable form; the corresponding source code for each crate is available at its upstream repository URL listed below (and via crates.io):

| Crate | Version | Repository | Authors |
| :--- | :--- | :--- | :--- |
| `cssparser` | `0.38.0` | https://github.com/servo/rust-cssparser | Simon Sapin <simon.sapin@exyr.org> |
| `cssparser-macros` | `0.7.1` | https://github.com/servo/rust-cssparser | Simon Sapin <simon.sapin@exyr.org> |
| `dtoa-short` | `0.3.5` | https://github.com/upsuper/dtoa-short | Xidorn Quan <me@upsuper.org> |
| `option-ext` | `0.2.0` | https://github.com/soc/option-ext.git | Simon Ochsenreither <simon@ochsenreither.de> |
| `selectors` | `0.41.0` | https://github.com/servo/stylo | The Servo Project Developers |

## Non-MIT / Non-Apache-2.0 License Texts & Attributions

### Mozilla Public License Version 2.0 (MPL-2.0)

Applies to: `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`.
Full license text: https://www.mozilla.org/en-US/MPL/2.0/

### BSD 3-Clause License (BSD-3-Clause)

Applies to: `alloc-no-stdlib`, `alloc-stdlib` (Copyright Daniel Reiter Horn); `brotli`, `brotli-decompressor` (Copyright Daniel Reiter Horn, The Brotli Authors — dual-licensed with MIT).

```text
Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors
   may be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### ISC License (ISC)

Applies to: `libloading` (Copyright Simonas Kazlauskas).

```text
Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

### Unicode License v3 (Unicode-3.0)

Applies to: `icu_collections`, `icu_locale_core`, `icu_normalizer`, `icu_normalizer_data`, `icu_properties`, `icu_properties_data`, `icu_provider`, `litemap`, `potential_utf`, `tinystr`, `unicode-ident` (with MIT OR Apache-2.0), `writeable`, `yoke`, `yoke-derive`, `zerofrom`, `zerofrom-derive`, `zerotrie`, `zerovec`, `zerovec-derive`.
Full license text: https://www.unicode.org/license.txt

### zlib License (Zlib)

Applies to: `foldhash`, `zlib-rs`, and dual-licensed crates (`miniz_oxide`, `raw-window-handle`, `static_vcruntime`, `tinyvec`).

```text
This software is provided "as-is", without any express or implied warranty. In no
event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
   that you wrote the original software. If you use this software in a product,
   an acknowledgment in the product documentation would be appreciated but is
   not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

### Public Domain / Permissive Alternatives (`Unlicense`, `0BSD`, `CC0-1.0`, `MIT-0`)

Several crates (`adler2`, `aho-corasick`, `byteorder`, `dunce`, `jiff*`, `memchr`, `same-file`, `walkdir`, `winapi-util`) offer `Unlicense`, `0BSD`, `CC0-1.0`, or `MIT-0` as alternatives alongside `MIT` or `Apache-2.0`.

## Frontend Runtime Dependencies (npm)

The following 2 runtime npm packages are bundled into `frontend/dist` (and embedded in release builds via `tauri/custom-protocol`). Dev-only packages in `frontend/package-lock.json` (`jsdom`, `typescript`, `vite`, `vitest`) are not shipped in release binaries.

| Package | Version | SPDX License | Repository | Copyright / Attribution |
| :--- | :--- | :--- | :--- | :--- |
| `@tauri-apps/api` | `2.13.0` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Copyright (c) 2017 - Present Tauri Apps Contributors; Tauri Programme within The Commons Conservancy |
| `@tauri-apps/plugin-dialog` | `2.9.0` | `MIT OR Apache-2.0` | https://github.com/tauri-apps/plugins-workspace | 2019-2022, The Tauri Programme in the Commons Conservancy (per `LICENSE.spdx`) |

- `@tauri-apps/api` (`2.13.0`) ships `LICENSE-APACHE-2.0` (Apache License 2.0) and `LICENSE-MIT` (MIT License) and is imported via `@tauri-apps/api/core`.
- `@tauri-apps/plugin-dialog` (`2.9.0`) declares `MIT OR Apache-2.0` in `package.json` and ships `LICENSE.spdx` declaring `Apache-2.0` and `MIT` (full MIT and Apache-2.0 texts: https://opensource.org/license/mit and https://www.apache.org/licenses/LICENSE-2.0).

## Complete Dependency Inventory (277 Crates)

| Crate | Version | Scope | SPDX License | Repository | Authors |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `adler2` | `2.0.1` | runtime | `0BSD OR MIT OR Apache-2.0` | https://github.com/oyvindln/adler2 | Jonas Schievink <jonasschievink@gmail.com>; oyvindln <oyvindln@users.noreply.github.com> |
| `aho-corasick` | `1.1.5` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/aho-corasick | Andrew Gallant <jamslam@gmail.com> |
| `alloc-no-stdlib` | `3.0.0` | runtime | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib | Daniel Reiter Horn <danielrh@dropbox.com> |
| `alloc-stdlib` | `0.3.0` | runtime | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib | Daniel Reiter Horn <danielrh@dropbox.com> |
| `anyhow` | `1.0.105` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/anyhow | David Tolnay <dtolnay@gmail.com> |
| `autocfg` | `1.5.1` | build | `Apache-2.0 OR MIT` | https://github.com/cuviper/autocfg | Josh Stone <cuviper@gmail.com> |
| `base64` | `0.23.1` | runtime | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 | Marshall Pierce <marshall@mpierce.org> |
| `base64ct` | `1.8.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats | RustCrypto Developers |
| `bit-set` | `0.11.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec | Alexis Beingessner <a.beingessner@gmail.com> |
| `bit-vec` | `0.10.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec | Alexis Beingessner <a.beingessner@gmail.com> |
| `bitflags` | `2.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags | The Rust Project Developers |
| `block-buffer` | `0.12.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils | RustCrypto Developers |
| `brotli` | `9.1.5` | runtime | `BSD-3-Clause AND MIT` | https://github.com/dropbox/rust-brotli | Daniel Reiter Horn <danielrh@dropbox.com>; The Brotli Authors |
| `brotli-decompressor` | `6.4.2` | runtime | `BSD-3-Clause/MIT` | https://github.com/dropbox/rust-brotli-decompressor | Daniel Reiter Horn <danielrh@dropbox.com>; The Brotli Authors |
| `bs58` | `0.5.1` | runtime | `MIT/Apache-2.0` | https://github.com/Nullus157/bs58-rs | - |
| `byteorder` | `1.5.1` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/byteorder | Andrew Gallant <jamslam@gmail.com> |
| `bytes` | `1.12.2` | runtime | `MIT` | https://github.com/tokio-rs/bytes | Carl Lerche <me@carllerche.com>; Sean McArthur <sean@seanmonstar.com> |
| `camino` | `1.2.6` | runtime | `MIT OR Apache-2.0` | https://github.com/camino-rs/camino | Without Boats <saoirse@without.boats>; Ashley Williams <ashley666ashley@gmail.com>; Steve Klabnik <steve@steveklabnik.com>; Rain <rain@sunshowers.io> |
| `cargo-platform` | `0.3.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/cargo | - |
| `cargo_metadata` | `0.23.1` | runtime | `MIT` | https://github.com/oli-obk/cargo_metadata | Oliver Schneider <git-spam-no-reply9815368754983@oli-obk.de> |
| `cargo_toml` | `1.0.1` | build | `Apache-2.0 OR MIT` | https://gitlab.com/lib.rs/cargo_toml | Kornel <kornel@geekhood.net> |
| `cc` | `1.13.0` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs | - |
| `cfb` | `0.14.0` | runtime | `MIT` | https://github.com/mdsteele/rust-cfb | Matthew D. Steele <mdsteele@alum.mit.edu> |
| `cfg-if` | `1.0.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if | Alex Crichton <alex@alexcrichton.com> |
| `chrono` | `0.4.45` | runtime | `MIT OR Apache-2.0` | https://github.com/chronotope/chrono | - |
| `const-oid` | `0.10.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats | RustCrypto Developers |
| `cookie` | `0.18.3` | runtime | `MIT OR Apache-2.0` | https://github.com/SergioBenitez/cookie-rs | Sergio Benitez <sb@sergio.bz>; Alex Crichton <alex@alexcrichton.com> |
| `cpufeatures` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils | RustCrypto Developers |
| `crc32fast` | `1.5.6` | runtime | `MIT OR Apache-2.0` | https://github.com/srijs/rust-crc32fast | Sam Rijs <srijs@airpost.net>; Alex Crichton <alex@alexcrichton.com> |
| `crossbeam-channel` | `0.5.17` | runtime | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam | - |
| `crossbeam-utils` | `0.8.23` | runtime | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam | - |
| `crypto-common` | `0.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits | RustCrypto Developers |
| `cssparser` | `0.38.0` | runtime | `MPL-2.0` | https://github.com/servo/rust-cssparser | Simon Sapin <simon.sapin@exyr.org> |
| `cssparser-macros` | `0.7.1` | runtime | `MPL-2.0` | https://github.com/servo/rust-cssparser | Simon Sapin <simon.sapin@exyr.org> |
| `ctor` | `1.0.14` | runtime | `Apache-2.0 OR MIT` | https://github.com/mmastrac/linktime | Matt Mastracci <matthew@mastracci.com> |
| `darling` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling | Ted Driggs <ted.driggs@outlook.com> |
| `darling_core` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling | Ted Driggs <ted.driggs@outlook.com> |
| `darling_macro` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling | Ted Driggs <ted.driggs@outlook.com> |
| `der` | `0.8.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats | RustCrypto Developers |
| `deranged` | `0.5.9` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/deranged | Jacob Pratt <jacob@jhpratt.dev> |
| `derive_more` | `2.1.1` | runtime | `MIT` | https://github.com/JelteF/derive_more | Jelte Fennema <github-tech@jeltef.nl> |
| `derive_more-impl` | `2.1.1` | runtime | `MIT` | https://github.com/JelteF/derive_more | Jelte Fennema <github-tech@jeltef.nl> |
| `digest` | `0.11.3` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits | RustCrypto Developers |
| `dirs` | `7.0.0` | runtime | `MIT OR Apache-2.0` | https://codeberg.org/dirs/dirs-rs | Simon Ochsenreither <simon@ochsenreither.de> |
| `dirs-sys` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/dirs-dev/dirs-sys-rs | Simon Ochsenreither <simon@ochsenreither.de> |
| `displaydoc` | `0.2.7` | runtime | `MIT OR Apache-2.0` | https://github.com/yaahc/displaydoc | Jane Lusby <jlusby@yaah.dev> |
| `dom_query` | `0.30.0` | runtime | `MIT` | https://github.com/niklak/dom_query | niklak <morgenpurple@gmail.com>; importcjj <importcjj@gmail.com> |
| `dpi` | `0.1.2` | runtime | `Apache-2.0 AND MIT` | https://github.com/rust-windowing/winit | - |
| `dtoa` | `1.0.11` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/dtoa | David Tolnay <dtolnay@gmail.com> |
| `dtoa-short` | `0.3.5` | runtime | `MPL-2.0` | https://github.com/upsuper/dtoa-short | Xidorn Quan <me@upsuper.org> |
| `dunce` | `1.0.5` | runtime | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://gitlab.com/kornelski/dunce | Kornel <kornel@geekhood.net> |
| `dyn-clone` | `1.0.20` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/dyn-clone | David Tolnay <dtolnay@gmail.com> |
| `embed-resource` | `3.0.12` | build | `MIT` | https://github.com/nabijaczleweli/rust-embed-resource | наб <nabijaczleweli@nabijaczleweli.xyz>; Cat Plus Plus <piotrlegnica@piotrl.pl>; Liigo <liigo@qq.com>; azyobuzin <azyobuzin@users.sourceforge.jp>; Peter Atashian <retep998@gmail.com>; pravic <ehysta@gmail.com>; Gabriel Majeri <gabriel.majeri6@gmail.com>; SonnyX; Johan Andersson <repi@repi.se>; Jordan Poles <jpdev.noreply@gmail.com>; MSxDOS <melcodos@gmail.com>; Jim McGrath <jimmc2@gmail.com>; roblabla <unfiltered@roblab.la>; Jasper Bekkers <jasper@traverseresearch.nl>; Richard Markiewicz <rmarkiewicz@devolutions.net>; Emerson de Freitas Barcelos <emersonfxbx@gmail.com>; Li Keqing <me@kaze.ai>; Alexis Bourget <alexis.bourget@gmail.com>; Michael Farrell <micolous+git@gmail.com>; Jacob Okamoto <oko@oko.io>; Marijn Suijten <marijn@traverseresearch.nl>; Lucas Nogueira <lucas@tauri.app>; CharlesChen0823 <yongchen0823@gmail.com>; Daniel Schaefer <dhs@frame.work>; Rene Leonhardt; ssrlive; Kan-Ru Chen <kanru@kanru.info>; Tony <legendmastertony@gmail.com>; Berrysoft <Strawberry_Str@hotmail.com>; Marcus Ahlberg <marcus.ahlberg@kvaser.com>; Thomas Eizinger <thomas@eizinger.io> |
| `equivalent` | `1.0.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent | - |
| `erased-serde` | `0.4.11` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/erased-serde | David Tolnay <dtolnay@gmail.com> |
| `fastrand` | `2.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/fastrand | Stjepan Glavina <stjepang@gmail.com> |
| `fdeflate` | `0.3.7` | runtime | `MIT OR Apache-2.0` | https://github.com/image-rs/fdeflate | The image-rs Developers |
| `filetime` | `0.2.30` | runtime | `MIT/Apache-2.0` | https://github.com/alexcrichton/filetime | Alex Crichton <alex@alexcrichton.com> |
| `find-msvc-tools` | `0.1.17` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs | - |
| `flate2` | `1.1.11` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/flate2-rs | Alex Crichton <alex@alexcrichton.com>; Josh Triplett <josh@joshtriplett.org> |
| `fnv` | `1.0.7` | runtime | `Apache-2.0 / MIT` | https://github.com/servo/rust-fnv | Alex Crichton <alex@alexcrichton.com> |
| `foldhash` | `0.2.0` | runtime | `Zlib` | https://github.com/orlp/foldhash | Orson Peters <orsonpeters@gmail.com> |
| `form_urlencoded` | `1.2.3` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url | The rust-url developers |
| `getrandom` | `0.3.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom | The Rand Project Developers |
| `getrandom` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom | The Rand Project Developers |
| `glob` | `0.3.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/glob | The Rust Project Developers |
| `hashbrown` | `0.12.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown | Amanieu d'Antras <amanieu@gmail.com> |
| `hashbrown` | `0.17.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown | - |
| `heck` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck | - |
| `hex` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/KokaKiwi/rust-hex | KokaKiwi <kokakiwi@kokakiwi.net> |
| `html5ever` | `0.40.1` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever | The html5ever Project Developers |
| `http` | `1.6.0` | runtime | `MIT OR Apache-2.0` | https://github.com/hyperium/http | Alex Crichton <alex@alexcrichton.com>; Carl Lerche <me@carllerche.com>; Sean McArthur <sean@seanmonstar.com> |
| `httparse` | `1.10.1` | runtime | `MIT OR Apache-2.0` | https://github.com/seanmonstar/httparse | Sean McArthur <sean@seanmonstar.com> |
| `hybrid-array` | `0.4.15` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hybrid-array | RustCrypto Developers |
| `ico` | `0.6.0` | runtime | `MIT` | https://github.com/mdsteele/rust-ico | Matthew D. Steele <mdsteele@alum.mit.edu> |
| `icu_collections` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_locale_core` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_normalizer` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_normalizer_data` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_properties` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_properties_data` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `icu_provider` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `ident_case` | `1.0.1` | runtime | `MIT/Apache-2.0` | https://github.com/TedDriggs/ident_case | Ted Driggs <ted.driggs@outlook.com> |
| `idna` | `1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ | The rust-url developers |
| `idna_adapter` | `1.2.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/idna_adapter | The rust-url developers |
| `indexmap` | `1.9.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/bluss/indexmap | - |
| `indexmap` | `2.14.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap | - |
| `infer` | `0.22.0` | runtime | `MIT` | https://github.com/bojand/infer | Bojan <dbojan@gmail.com> |
| `itoa` | `1.0.19` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa | David Tolnay <dtolnay@gmail.com> |
| `jiff` | `0.2.46` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff` | `1.1.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-core` | `0.1.8` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-core` | `1.1.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-tzdb` | `0.1.10` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-tzdb` | `1.0.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-tzdb-platform` | `0.1.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `jiff-tzdb-platform` | `1.0.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff | Andrew Gallant <jamslam@gmail.com> |
| `json-patch` | `5.0.0` | runtime | `MIT/Apache-2.0` | https://github.com/idubrov/json-patch | Ivan Dubrov <dubrov.ivan@gmail.com> |
| `jsonptr` | `0.8.2` | runtime | `MIT OR Apache-2.0` | https://github.com/chanced/jsonptr | chance dinkins; André Sá de Mello <codasm@pm.me>; Oliver Wangler <oliver@wngr.de> |
| `keyboard-types` | `0.8.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-windowing/keyboard-types | Pyfisch <pyfisch@posteo.org> |
| `libc` | `0.2.191` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc | - |
| `libloading` | `0.9.1` | runtime | `ISC` | https://github.com/nagisa/rust_libloading/ | Simonas Kazlauskas <libloading@kazlauskas.me> |
| `litemap` | `0.8.3` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `lock_api` | `0.4.14` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot | Amanieu d'Antras <amanieu@gmail.com> |
| `log` | `0.4.35` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/log | The Rust Project Developers |
| `markup5ever` | `0.40.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever | The html5ever Project Developers |
| `memchr` | `2.8.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr | Andrew Gallant <jamslam@gmail.com>; bluss |
| `mime` | `0.3.18` | runtime | `MIT OR Apache-2.0` | https://github.com/hyperium/mime | Sean McArthur <sean@seanmonstar.com> |
| `miniz_oxide` | `0.8.9` | runtime | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide | Frommi <daniil.liferenko@gmail.com>; oyvindln <oyvindln@users.noreply.github.com>; Rich Geldreich richgel99@gmail.com |
| `miniz_oxide` | `0.9.1` | runtime | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide | Frommi <daniil.liferenko@gmail.com>; oyvindln <oyvindln@users.noreply.github.com>; Rich Geldreich richgel99@gmail.com |
| `mio` | `1.2.5` | runtime | `MIT` | https://github.com/tokio-rs/mio | Carl Lerche <me@carllerche.com>; Thomas de Zeeuw <thomasdezeeuw@gmail.com>; Tokio Contributors <team@tokio.rs> |
| `muda` | `0.22.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/muda | - |
| `native-tls` | `0.2.18` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-native-tls/rust-native-tls | Steven Fackler <sfackler@gmail.com> |
| `new_debug_unreachable` | `1.0.6` | runtime | `MIT` | https://github.com/mbrubeck/rust-debug-unreachable | Matt Brubeck <mbrubeck@limpet.net>; Jonathan Reem <jonathan.reem@gmail.com> |
| `num-conv` | `0.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/num-conv | Jacob Pratt <jacob@jhpratt.dev> |
| `num-traits` | `0.2.19` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-traits | The Rust Project Developers |
| `once_cell` | `1.21.4` | runtime | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell | Aleksey Kladov <aleksey.kladov@gmail.com> |
| `option-ext` | `0.2.0` | runtime | `MPL-2.0` | https://github.com/soc/option-ext.git | Simon Ochsenreither <simon@ochsenreither.de> |
| `parking_lot` | `0.12.5` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot | Amanieu d'Antras <amanieu@gmail.com> |
| `parking_lot_core` | `0.9.12` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot | Amanieu d'Antras <amanieu@gmail.com> |
| `pem-rfc7468` | `1.0.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats | RustCrypto Developers |
| `percent-encoding` | `2.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ | The rust-url developers |
| `phf` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf | Steven Fackler <sfackler@gmail.com> |
| `phf_codegen` | `0.14.0` | build | `MIT` | https://github.com/rust-phf/rust-phf | Steven Fackler <sfackler@gmail.com> |
| `phf_generator` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf | Steven Fackler <sfackler@gmail.com> |
| `phf_macros` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf | Steven Fackler <sfackler@gmail.com> |
| `phf_shared` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf | Steven Fackler <sfackler@gmail.com> |
| `pin-project-lite` | `0.2.19` | runtime | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project-lite | - |
| `plist` | `1.10.5` | runtime | `MIT` | https://github.com/ebarnard/rust-plist/ | Ed Barnard <eabarnard@gmail.com> |
| `png` | `0.18.1` | runtime | `MIT OR Apache-2.0` | https://github.com/image-rs/image-png | The image-rs Developers |
| `potential_utf` | `0.1.6` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `powerfmt` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/powerfmt | Jacob Pratt <jacob@jhpratt.dev> |
| `precomputed-hash` | `0.1.1` | runtime | `MIT` | https://github.com/emilio/precomputed-hash | Emilio Cobos Álvarez <emilio@crisal.io> |
| `proc-macro2` | `1.0.107` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 | David Tolnay <dtolnay@gmail.com>; Alex Crichton <alex@alexcrichton.com> |
| `quick-xml` | `0.42.0` | runtime | `MIT` | https://github.com/tafia/quick-xml | - |
| `quote` | `1.0.47` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote | David Tolnay <dtolnay@gmail.com> |
| `raw-window-handle` | `0.6.2` | runtime | `MIT OR Apache-2.0 OR Zlib` | https://github.com/rust-windowing/raw-window-handle | Osspial <osspial@gmail.com> |
| `ref-cast` | `1.0.27` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast | David Tolnay <dtolnay@gmail.com> |
| `ref-cast-impl` | `1.0.27` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast | David Tolnay <dtolnay@gmail.com> |
| `regex` | `1.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex | The Rust Project Developers; Andrew Gallant <jamslam@gmail.com> |
| `regex-automata` | `0.4.19` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex | The Rust Project Developers; Andrew Gallant <jamslam@gmail.com> |
| `regex-syntax` | `0.8.12` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex | The Rust Project Developers; Andrew Gallant <jamslam@gmail.com> |
| `rfd` | `0.18.0` | runtime | `MIT` | https://github.com/PolyMeilex/rfd | Poly <marynczak.bartlomiej@gmail.com> |
| `rustc-hash` | `2.1.4` | runtime | `Apache-2.0 OR MIT` | https://github.com/rust-lang/rustc-hash | The Rust Project Developers |
| `rustc_version` | `0.4.1` | build | `MIT OR Apache-2.0` | https://github.com/djc/rustc-version-rs | - |
| `rustls-pki-types` | `1.16.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/pki-types | - |
| `same-file` | `1.0.6` | runtime | `Unlicense/MIT` | https://github.com/BurntSushi/same-file | Andrew Gallant <jamslam@gmail.com> |
| `schannel` | `0.1.30` | runtime | `MIT` | https://github.com/steffengy/schannel-rs | Steven Fackler <sfackler@gmail.com>; Steffen Butzer <steffen.butzer@outlook.com> |
| `schemars` | `0.8.22` | runtime | `MIT` | https://github.com/GREsau/schemars | Graham Esau <gesau@hotmail.co.uk> |
| `schemars` | `0.9.0` | runtime | `MIT` | https://github.com/GREsau/schemars | Graham Esau <gesau@hotmail.co.uk> |
| `schemars` | `1.2.3` | runtime | `MIT` | https://github.com/GREsau/schemars | Graham Esau <gesau@hotmail.co.uk> |
| `schemars_derive` | `0.8.22` | runtime | `MIT` | https://github.com/GREsau/schemars | Graham Esau <gesau@hotmail.co.uk> |
| `scopeguard` | `1.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/bluss/scopeguard | bluss |
| `selectors` | `0.41.0` | runtime | `MPL-2.0` | https://github.com/servo/stylo | The Servo Project Developers |
| `semver` | `1.0.28` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/semver | David Tolnay <dtolnay@gmail.com> |
| `serde` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde | Erick Tryzelaar <erick.tryzelaar@gmail.com>; David Tolnay <dtolnay@gmail.com> |
| `serde-untagged` | `0.1.9` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-untagged | David Tolnay <dtolnay@gmail.com> |
| `serde_core` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde | Erick Tryzelaar <erick.tryzelaar@gmail.com>; David Tolnay <dtolnay@gmail.com> |
| `serde_derive` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde | Erick Tryzelaar <erick.tryzelaar@gmail.com>; David Tolnay <dtolnay@gmail.com> |
| `serde_derive_internals` | `0.29.1` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde | Erick Tryzelaar <erick.tryzelaar@gmail.com>; David Tolnay <dtolnay@gmail.com> |
| `serde_json` | `1.0.154` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/json | - |
| `serde_repr` | `0.1.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-repr | David Tolnay <dtolnay@gmail.com> |
| `serde_spanned` | `1.1.3` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml | - |
| `serde_with` | `3.25.0` | runtime | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ | Jonas Bushart; Marcin Kaźmierczak |
| `serde_with_macros` | `3.25.0` | runtime | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ | Jonas Bushart |
| `serialize-to-javascript` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript | Chip Reed <chip@chip.sh> |
| `serialize-to-javascript-impl` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript | Chip Reed <chip@chip.sh> |
| `servo_arc` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/stylo | The Servo Project Developers |
| `sha1` | `0.11.0` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes | RustCrypto Developers |
| `sha2` | `0.11.3` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes | RustCrypto Developers |
| `shlex` | `2.0.1` | build | `MIT OR Apache-2.0` | https://github.com/comex/rust-shlex | comex <comexk@gmail.com>; Fenhl <fenhl@fenhl.net>; Adrian Taylor <adetaylor@chromium.org>; Alex Touchet <alextouchet@outlook.com>; Daniel Parks <dp+git@oxidized.org>; Garrett Berg <googberg@gmail.com> |
| `simd-adler32` | `0.3.10` | runtime | `MIT` | https://github.com/mcountryman/simd-adler32 | Marvin Countryman <me@maar.vin> |
| `siphasher` | `1.0.4` | runtime | `MIT OR Apache-2.0` | https://github.com/jedisct1/rust-siphash | Frank Denis <github@pureftpd.org> |
| `smallvec` | `1.16.6` | runtime | `MIT OR Apache-2.0` | https://github.com/smallvec/smallvec | The Servo Project Developers |
| `socket2` | `0.6.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/socket2 | Alex Crichton <alex@alexcrichton.com>; Thomas de Zeeuw <thomasdezeeuw@gmail.com> |
| `softbuffer` | `0.4.8` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-windowing/softbuffer | - |
| `stable_deref_trait` | `1.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/storyyeller/stable_deref_trait | Robert Grosse <n210241048576@gmail.com> |
| `static_vcruntime` | `3.0.0` | build | `MIT OR Apache-2.0 OR Zlib` | https://github.com/ChrisDenton/static_vcruntime | - |
| `string_cache` | `0.11.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/string-cache | The Servo Project Developers |
| `string_cache_codegen` | `0.11.2` | build | `MIT OR Apache-2.0` | https://github.com/servo/string-cache | The Servo Project Developers |
| `strsim` | `0.11.1` | runtime | `MIT` | https://github.com/rapidfuzz/strsim-rs | Danny Guo <danny@dannyguo.com>; maxbachmann <oss@maxbachmann.de> |
| `syn` | `2.0.119` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn | David Tolnay <dtolnay@gmail.com> |
| `syn` | `3.0.10` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn | David Tolnay <dtolnay@gmail.com> |
| `synstructure` | `0.14.0` | runtime | `MIT` | https://github.com/mystor/synstructure | Nika Layzell <nika@thelayzells.com> |
| `tao` | `0.38.0` | runtime | `Apache-2.0` | https://github.com/tauri-apps/tao | Tauri Programme within The Commons Conservancy; The winit contributors |
| `tar` | `0.4.46` | runtime | `MIT OR Apache-2.0` | https://github.com/composefs/tar-rs | Alex Crichton <alex@alexcrichton.com> |
| `tauri` | `2.13.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-build` | `2.8.0` | build | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-codegen` | `2.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-macros` | `2.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-plugin` | `2.8.0` | build | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-plugin-dialog` | `2.9.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace | Tauri Programme within The Commons Conservancy |
| `tauri-plugin-fs` | `2.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace | Tauri Programme within The Commons Conservancy |
| `tauri-runtime` | `2.13.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-runtime-wry` | `2.13.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-utils` | `2.11.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri | Tauri Programme within The Commons Conservancy |
| `tauri-winres` | `0.3.7` | build | `MIT` | https://github.com/tauri-apps/winres | Tauri Programme within The Commons Conservancy; Max Resch <resch.max@gmail.com> |
| `tendril` | `0.5.1` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever | Keegan McAllister <mcallister.keegan@gmail.com>; Simon Sapin <simon.sapin@exyr.org>; Chris Morgan <me@chrismorgan.info> |
| `thiserror` | `2.0.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror | David Tolnay <dtolnay@gmail.com> |
| `thiserror-impl` | `2.0.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror | David Tolnay <dtolnay@gmail.com> |
| `time` | `0.3.55` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time | Jacob Pratt <open-source@jhpratt.dev>; Time contributors |
| `time-core` | `0.1.9` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time | Jacob Pratt <open-source@jhpratt.dev>; Time contributors |
| `time-macros` | `0.2.32` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time | Jacob Pratt <open-source@jhpratt.dev>; Time contributors |
| `tinystr` | `0.8.5` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `tinyvec` | `1.13.3` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/tinyvec | Lokathor <zefria@gmail.com> |
| `tokio` | `1.54.1` | runtime | `MIT` | https://github.com/tokio-rs/tokio | Tokio Contributors <team@tokio.rs> |
| `toml` | `1.2.3+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml | - |
| `toml_datetime` | `1.1.3+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml | - |
| `toml_parser` | `1.1.7+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml | - |
| `toml_writer` | `1.2.0+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml | - |
| `tracing` | `0.1.44` | runtime | `MIT` | https://github.com/tokio-rs/tracing | Eliza Weisman <eliza@buoyant.io>; Tokio Contributors <team@tokio.rs> |
| `tracing-core` | `0.1.36` | runtime | `MIT` | https://github.com/tokio-rs/tracing | Tokio Contributors <team@tokio.rs> |
| `tray-icon` | `0.27.0` | runtime | `MIT OR Apache-2.0` | https://github.com/tauri-apps/tray-icon | - |
| `typeid` | `1.0.3` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/typeid | David Tolnay <dtolnay@gmail.com> |
| `typenum` | `1.20.1` | runtime | `MIT OR Apache-2.0` | https://github.com/paholg/typenum | - |
| `unicode-ident` | `1.0.27` | runtime | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident | David Tolnay <dtolnay@gmail.com> |
| `unicode-segmentation` | `1.13.3` | runtime | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-segmentation | kwantam <kwantam@gmail.com>; Manish Goregaokar <manishsmail@gmail.com> |
| `ureq` | `3.6.0` | runtime | `MIT OR Apache-2.0` | https://github.com/algesten/ureq | Martin Algesten <martin@algesten.se>; Jacob Hoffman-Andrews <ureq@hoffman-andrews.com> |
| `ureq-proto` | `0.7.2` | runtime | `MIT OR Apache-2.0` | https://github.com/algesten/ureq-proto | Martin Algesten <martin@algesten.se> |
| `url` | `2.5.9` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url | The rust-url developers |
| `urlpattern` | `0.6.0` | runtime | `MIT` | https://github.com/denoland/rust-urlpattern | the Deno authors; crowlKats <crowlkats@toaxl.com> |
| `utf8-zero` | `0.8.1` | runtime | `MIT OR Apache-2.0` | https://github.com/algesten/utf8-zero | Simon Sapin <simon.sapin@exyr.org>; Martin Algesten <martin@algesten.se> |
| `utf8_iter` | `1.1.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf8_iter | Henri Sivonen <hsivonen@hsivonen.fi> |
| `utf_types` | `1.0.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf_types | Henri Sivonen <hsivonen@hsivonen.fi> |
| `uuid` | `1.29.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/uuid-rs/uuid | - |
| `version_check` | `0.9.5` | build | `MIT/Apache-2.0` | https://github.com/SergioBenitez/version_check | Sergio Benitez <sb@sergio.bz> |
| `vswhom` | `0.1.0` | build | `MIT` | https://github.com/nabijaczleweli/vswhom.rs | nabijaczleweli <nabijaczleweli@gmail.com> |
| `vswhom-sys` | `0.1.3` | build | `MIT` | https://github.com/nabijaczleweli/vswhom-sys.rs | наб <nabijaczleweli@nabijaczleweli.xyz>; forrestsmithfb <forrest.smith@fb.com> |
| `walkdir` | `2.5.1` | runtime | `Unlicense/MIT` | https://github.com/BurntSushi/walkdir | Andrew Gallant <jamslam@gmail.com> |
| `web-time` | `1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/daxpedda/web-time | - |
| `web_atoms` | `0.3.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever | The html5ever Project Developers |
| `webview2-com` | `0.39.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs | - |
| `webview2-com-macros` | `0.8.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs | - |
| `webview2-com-sys` | `0.39.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs | - |
| `winapi-util` | `0.1.11` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/winapi-util | Andrew Gallant <jamslam@gmail.com> |
| `window-vibrancy` | `0.8.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri-plugin-vibrancy | Tauri Programme within The Commons Conservancy |
| `windows` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows` | `0.62.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-collections` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-collections` | `0.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-core` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-core` | `0.62.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-future` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-future` | `0.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-implement` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-implement` | `0.60.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-interface` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-interface` | `0.59.3` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-link` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-link` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-numerics` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-numerics` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-reference` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-result` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-result` | `0.4.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-strings` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-strings` | `0.5.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-sys` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-sys` | `0.61.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-threading` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-threading` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-time` | `0.101.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `windows-version` | `0.1.7` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs | - |
| `winnow` | `1.0.5` | runtime | `MIT` | https://github.com/winnow-rs/winnow | - |
| `winreg` | `0.56.0` | build | `MIT` | https://github.com/gentoo90/winreg-rs | Igor Shaula <gentoo90@gmail.com> |
| `writeable` | `0.6.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `wry` | `0.58.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/wry | Tauri Programme within The Commons Conservancy |
| `yoke` | `0.8.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | Manish Goregaokar <manishsmail@gmail.com> |
| `yoke-derive` | `0.8.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | Manish Goregaokar <manishsmail@gmail.com> |
| `zerofrom` | `0.1.8` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `zerofrom-derive` | `0.1.8` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | Manish Goregaokar <manishsmail@gmail.com> |
| `zeroize` | `1.9.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils | The RustCrypto Project Developers |
| `zerotrie` | `0.2.5` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `zerovec` | `0.11.9` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | The ICU4X Project Developers |
| `zerovec-derive` | `0.11.7` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x | Manish Goregaokar <manishsmail@gmail.com> |
| `zlib-rs` | `0.6.9` | runtime | `Zlib` | https://github.com/trifectatechfoundation/zlib-rs | - |
| `zmij` | `1.0.23` | runtime | `MIT` | https://github.com/dtolnay/zmij | David Tolnay <dtolnay@gmail.com> |
