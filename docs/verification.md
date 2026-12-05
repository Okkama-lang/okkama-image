# Verification

What was run, on what, and what came out. Newest first.

## host 0.7.4 candidate 54f9821b4, Packages 47511766886, macOS arm64 (2026-12-05)

A repeat of the host-dependent checks on the 0.7.4 candidate host. The SDK is unchanged (the
crates of the CANDIDATE run below); Rust core, crate hashes and LICENSE are not repeated. Local
only: package CI cannot fetch another repository's artifacts without a token, so Linux x86_64
waits for the tagged, published Packages build.

| Input | Value |
|---|---|
| Host | Okkama `release/074` at `54f9821b4fe67c15a02775acc302229247e8301a`, Packages run [47511766886](https://github.com/Okkama-lang/okkama/actions/runs/47511766886) (artifacts, no release): `okkama-0.7.4-nightly.20261205.54f9821-macos-aarch64.tar.gz`, sha256 `c6bab5edc851b2859235b7d002e90646a72e4ada61544f7b63e15cc06ea0621e` (checked against its `.sha256`); `okkama --version` and `blade --version` print 0.7.4 |
| SDK | the crates of `183536218c49`, repacked from that commit with check.py's `package()`: sha256 as expected (`be7ae499…9211`, `514da5d2…3554`, `50951a79…4699`) |
| Rust | 1.97.1 |
| Package | `work/image-074`; the suites with the new `Within`/`Before` test (commit below) |

`scripts/okkama-tests.sh` (everything under `env -i`, empty `HOME` and `CARGO_HOME`):

| Step | Result |
|---|---|
| `blade new`, `blade sync`, `blade build` (`--locked`), `blade run` of the quickstart | output identical to `examples/quickstart.expected` |
| `blade run --no-native` | refused (`Native symbol "image/native@0::from_pixels/5" is not registered`) |
| `okkama ext declare` against `src/native.ok` | identical |
| `tests/codec.ok`, `errors.ok`, `tasks.ok`, plain | 7 + 6 + 7 passed |
| the same with `OKKAMA_EXT_CHECK=1` | 7 + 6 + 7 passed |
| `tests/memory/declared.ok`, plain and with `OKKAMA_EXT_CHECK=1` | `6000x6000`; `Execution budget exhausted: memory` under `--max-memory 64M` |

Cancellation, timeouts, `Within`/`Before` (`tasks.ok`, the `OKKAMA_EXT_CHECK=1` pass): a
7000 × 5000 Lanczos3 resize (409 ms whole) timed out under `Within` 5 ms after 10 ms and settled
4 ms after `cancel()`; `Before` 5 ms stopped it after 11 ms with `TimedOut`; `Within` 5 ms around a
6000 × 4000 PNG decode (124 ms whole, not cancellable inside) gave `TimedOut` after 124 ms, not a
late value; with generous limits both wrappers gave the value. The plain pass gave the same
outcomes while the machine was loaded (load average about 20–36): resize 848 ms whole, timed out
after 13 ms, cancelled after 40 ms, `Before` after 16 ms, decode `TimedOut` after 133 ms; all within
the bounds. Separately, the new test alone, plain and checked, on 0.7.4 and on released 0.7.3:
identical outcomes (`Before` after 11 ms, decode `TimedOut` after 119–123 ms).

"Native memory the host sees" (README), same programs as before, 60 dropped 12 MB native states,
then the same beside a live 108 MB one; max RSS from `/usr/bin/time -l`, two runs each, identical:

| Host | Declared | 60 states: RSS, collections | + live 108 MB: RSS, collections |
|---|---|---|---|
| 0.7.4 candidate archive | pixels | 37 MiB, — | 243 MiB, — |
| 0.7.4 candidate archive | none | 702 MiB, — | 805 MiB, — |
| release build of `54f9821b4` (for `OKKAMA_DEV=gc`) | pixels | 37 MiB, 61 | 243 MiB, 8 |
| release build of `54f9821b4` | none | 702 MiB, 1 | 805 MiB, 1 |
| 0.7.3 archive (control) | pixels / none | 37 / 702 MiB | 140 / 805 MiB |

Unchanged from the build of `9b0bcf240c62`: #1324 moved where the counters live, not what they
count; #1326 and #1328 change `@byte` and heap internals, and these programs pass no large `@byte`.

## CANDIDATE run: SDK 0.7.4 candidate with LICENSE in the crates (2026-12-05)

A candidate run, not a release check. Before the release, repeat only what gets a different input
(another SDK commit or other crate bytes, another host archive) and what was not checked on the
final host.

| Input | Value |
|---|---|
| SDK | Okkama-lang/okkama `release/074` at `183536218c4974dbe638a881cd6d367ef29e029f` (public) |
| Packing | the `package()` of that commit's `tools/sdk/check.py`, through `scripts/sdk-candidate.sh` |
| `okkama-ext-0.1.0.crate` | sha256 `be7ae499fa33d0f86a050ad5617bd84e6b1868ef93a1817e1c9d1b85d4a39211` |
| `okkama-ext-abi-0.1.0.crate` | sha256 `514da5d29c86586aa61706bfe736e4fcc135dc39fb5e3d5f6d82501f8a8e3554` |
| `okkama-ext-macros-0.1.0.crate` | sha256 `50951a7998385bfa24c90fdb6b473339191c8af81a6381095d5aa902a7404699` |
| Host | released Okkama 0.7.3 (ABI 1): `okkama-0.7.3-macos-aarch64.tar.gz` sha256 `4a59e1f363728b38f4a67c8eec4f9d969309bd57c4129be559959a07e5649891`, `okkama-0.7.3-linux-x86_64.tar.gz` sha256 `e93a96fcbafbd64d27b8c395f6ef08b4f6982c7e247bde56ff6e24586627b612` (each checked against the release's `.sha256` and the pin in `scripts/install-okkama.sh`) |
| Rust | 1.97.1 (macOS arm64 locally and both CI runners) |
| Services | none: the package works on byte buffers, no server or container is involved |
| Package | `work/image-074` at `a515e82` (the SDK pin; code as at `6cebb6c`) |

The three sha256 are the ones Okkama's coordinator got from check.py; the local packing and the
Linux CI runner produced the same bytes (CI requires them).

**LICENSE.** Each of the three crates, unpacked into the Cargo directory source the consumer
builds from, holds `LICENSE`, byte for byte the repository's at that commit (sha256
`3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986`, GPL-3.0; `license =
"GPL-3.0-only"` in each manifest). check.py reported "LICENSE in every package, byte for byte as the
repository's".

**Local, macOS arm64** (`scripts/okkama-tests.sh`, every step under `env -i` with an empty `HOME`
and `CARGO_HOME`, crates.io replaced in that `CARGO_HOME` by the packed SDK):

| Step | Result |
|---|---|
| `blade new`, path dependency, `blade sync`, `okkama check`/`lint` | passed |
| `blade build` (cargo `--release --locked`, lock unchanged) | passed |
| `blade run` of the README quickstart | output identical to `examples/quickstart.expected` |
| `blade run --no-native` | refused (`Native symbol "image/native@0::from_pixels/5" is not registered`) |
| `okkama ext declare` against `src/native.ok` | identical |
| `tests/codec.ok`, `tests/errors.ok`, `tests/tasks.ok`, plain | 7 + 6 + 6 passed |
| the same with `OKKAMA_EXT_CHECK=1` | 7 + 6 + 6 passed |
| `tests/memory/declared.ok`, plain and with `OKKAMA_EXT_CHECK=1` | `6000x6000` without a budget; `Execution budget exhausted: memory` under `--max-memory 64M` |

The machine was busy with other work during this run, so its timings (`tasks.ok` printed a 401 ms
thumbnail and a longest ticker gap of 7 ms, where an idle run gives 156 ms and 3 ms) are not
comparable with the figures in the README; every timing bound still held.

**CI** ([run](https://github.com/Okkama-lang/okkama-image/actions/runs/47501128905)): on `ubuntu-24.04` x86_64 and `macos-15` arm64 natively, the extension
job checked out the public Okkama at the SDK commit, packed it, required the three sha256 and ran
the same `scripts/okkama-tests.sh`. All six jobs passed on
`a515e82`. On both runners: the three crates "sha256 as expected", check.py's "LICENSE in every
package, byte for byte as the repository's", Rust 1.97.1, the quickstart output identical, the
exports as declared, 38 suite tests passed (19 plain, 19 with `OKKAMA_EXT_CHECK=1`), and
`declared.ok` stopped under the budget in both modes. The core jobs (fmt, clippy, codec, hostile,
memory) passed on both platforms too; they do not use the SDK.

## Acceptance run: SDK candidate `9b0bcf240c62` (2026-12-05)

The run #1282 was accepted on: SDK `release/074` at `9b0bcf240c627178a4bf8d73dddc51ddbcb3778c`
(crates without LICENSE: `okkama-ext` `9e49cb98…dd5e`, `okkama-ext-abi` `a5fb8bc8…3695`,
`okkama-ext-macros` `e65445c9…2970`), released Okkama 0.7.3, Rust 1.97.1.
The same scenario passed locally and in CI, except that `declared.ok` then ran only without
`OKKAMA_EXT_CHECK=1`
([run 47497425233](https://github.com/Okkama-lang/okkama-image/actions/runs/47497425233)). The
state-memory measurements in the README ("Native memory the host sees") also ran on a host built
from that commit.
