#!/usr/bin/env bash
# The Okkama side end to end, the way an independent user's project gets the
# package, in an empty environment (env -i: its own empty HOME and
# CARGO_HOME, PATH with only okkama/blade, cargo and /usr/bin:/bin):
#
#  1. a copy of this repository as git would ship it (tracked plus new,
#     unignored files), outside the checkout;
#  2. `blade new app`, the package declared as a pinned path dependency with
#     [native] allow, the README quickstart as src/main.ok, `blade sync`
#     (installs it into pkg/image), `okkama check` and `okkama lint`;
#  3. `blade build` (the extension through cargo build --release --locked)
#     and `blade run`, compared with examples/quickstart.expected; then
#     `blade run --no-native` must refuse;
#  4. the library's exports (`okkama ext declare`) compared with src/native.ok;
#  5. every tests/*.ok suite (codec, errors, tasks) with `okkama run -t --ext`
#     on the library Blade built, plainly and with OKKAMA_EXT_CHECK=1;
#  6. tests/memory/declared.ok: a picture's pixels are declared to the host
#     (#[state(bytes = held)], Okkama #1301), so `--max-memory 64M` stops the
#     run that makes a 108 MB picture, which runs to its end without a budget;
#     plainly and with OKKAMA_EXT_CHECK=1.
#
# Needs okkama and blade (0.7.3) and cargo (Rust 1.97+) on PATH, rsync.
#
# The Rust SDK (okkama-ext 0.1.0, Okkama-lang/okkama#1238) is not on
# crates.io. OKKAMA_SDK_CANDIDATE names an OUT_DIR of scripts/sdk-candidate.sh:
# its config.toml (crates.io replaced by a directory with the packed SDK and
# the locked crates) becomes the empty CARGO_HOME's config.toml. With
# OKKAMA_SDK_PUBLISHED=1 Cargo uses crates.io as is. With neither the script
# stops after step 2 with BLOCKED (exit 3).
#
#     OKKAMA_SDK_CANDIDATE=/path/to/sdk scripts/okkama-tests.sh
#
# OKKAMA_IMAGE_CHECK_ONLY=1 stops after step 2 (no Cargo, no SDK).
# OKKAMA_IMAGE_TEST_DIR is where to work (default .test/blade; emptied first).
# OKKAMA_IMAGE_SUITES_CHECKED=0 skips the OKKAMA_EXT_CHECK=1 passes of steps 5 and 6.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="${OKKAMA_IMAGE_TEST_DIR:-$here/.test/blade}"
rm -rf "$work"
mkdir -p "$work/okkama-image" "$work/home/.cargo"
work="$(cd "$work" && pwd)"

# 1. The package exactly as git would ship it.
(cd "$here" && git ls-files -co --exclude-standard | grep -v '^\.test/' | rsync -a --files-from=- ./ "$work/okkama-image/")

okkama_bin="$(cd "$(dirname "$(command -v okkama)")" && pwd)"
if [[ ! -x "$okkama_bin/blade" ]]; then
    echo "blade is not next to okkama in $okkama_bin" >&2
    exit 1
fi
path="$okkama_bin"
if command -v cargo > /dev/null; then path="$path:$(cd "$(dirname "$(command -v cargo)")" && pwd)"; fi
path="$path:/usr/bin:/bin"
# The empty environment every step runs in. RUSTUP_HOME keeps rustup's
# toolchains reachable; nothing else of the caller's environment passes.
clean() {
    env -i HOME="$work/home" CARGO_HOME="$work/home/.cargo" TERM=dumb PATH="$path" \
        RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" ${RUSTUP_TOOLCHAIN:+RUSTUP_TOOLCHAIN="$RUSTUP_TOOLCHAIN"} \
        "$@"
}
echo "== empty environment: HOME=$work/home, PATH=$path"
clean okkama --version
clean blade --version

# 2. A new project that depends on the package.
cd "$work"
clean blade new app
cd app
cat >> blade.toml << 'TOML'
image = { path = "../okkama-image", version = "0.1.0" }

[native]
allow = ["image"]
TOML
cp "$here/examples/quickstart.ok" src/main.ok
mkdir -p tests
for suite in "$here"/tests/*.ok; do
    # The suites import the package as its own root does; here it is pkg/.
    sed 's|import "src/image"|import "pkg/image/src/image"|' "$suite" > "tests/$(basename "$suite")"
done
sed 's|import "src/image"|import "pkg/image/src/image"|' "$here/tests/memory/declared.ok" > tests/declared.ok
echo "== blade sync"
clean blade sync
for f in src/main.ok tests/*.ok; do
    echo "== okkama check $f"
    clean okkama check "$f"
done
clean okkama lint src/main.ok
if [[ "${OKKAMA_IMAGE_CHECK_ONLY:-}" == 1 ]]; then
    echo "compiled against pkg/image (native build not attempted)"
    exit 0
fi
if [[ -n "${OKKAMA_SDK_CANDIDATE:-}" ]]; then
    cp "$OKKAMA_SDK_CANDIDATE/config.toml" "$work/home/.cargo/config.toml"
    echo "== SDK candidate packed locally: $OKKAMA_SDK_CANDIDATE (crates.io replaced in the empty CARGO_HOME)"
elif [[ "${OKKAMA_SDK_PUBLISHED:-0}" != 1 ]]; then
    echo "BLOCKED: the Okkama Rust SDK (okkama-ext 0.1.0) is not published (Okkama-lang/okkama#1238)," >&2
    echo "BLOCKED: so the native extension cannot be built here. Pack a candidate with" >&2
    echo "BLOCKED: scripts/sdk-candidate.sh and set OKKAMA_SDK_CANDIDATE to its output." >&2
    exit 3
fi

# 3. Build, run, refuse without native code.
echo "== blade build"
clean blade build
lib="$(ls "$PWD"/target/native/image/extension.* | head -1)"
echo "== blade run (README quickstart)"
clean blade run | tee "$work/quickstart.out"
diff -u "$here/examples/quickstart.expected" "$work/quickstart.out"
echo "quickstart output matches examples/quickstart.expected"
echo "== blade run --no-native refuses"
if clean blade run --no-native > "$work/no-native.out" 2>&1; then
    echo "expected a refusal without the native library" >&2
    exit 1
fi
sed 's/^/    /' "$work/no-native.out"

# 4. The exports are what src/native.ok declares.
echo "== okkama ext declare $lib"
clean okkama ext declare "$lib" > "$work/declared.ok"
clean okkama fmt "$work/declared.ok" > "$work/declared-fmt.ok"
strip() { grep -v -E '^[[:space:]]*(//|$)' "$1"; }
diff -u <(strip "$here/src/native.ok") <(strip "$work/declared-fmt.ok")
echo "the library's exports match src/native.ok"

# 5. The suites through the library.
status=0
for check in 0 1; do
    if [[ $check == 1 && "${OKKAMA_IMAGE_SUITES_CHECKED:-1}" == 0 ]]; then continue; fi
    for suite in codec errors tasks; do
        echo "== OKKAMA_EXT_CHECK=$check okkama run -t --ext ... tests/$suite.ok"
        clean OKKAMA_EXT_CHECK=$check okkama run -t --ext "$lib" "tests/$suite.ok" || status=1
    done
done

# 6. The pixels' memory reaches the host's accounting, plainly and with OKKAMA_EXT_CHECK=1.
for check in 0 1; do
    if [[ $check == 1 && "${OKKAMA_IMAGE_SUITES_CHECKED:-1}" == 0 ]]; then continue; fi
    echo "== OKKAMA_EXT_CHECK=$check tests/memory/declared.ok without a budget, then with --max-memory 64M"
    clean OKKAMA_EXT_CHECK=$check okkama run --ext "$lib" tests/declared.ok | tee "$work/declared.out"
    [[ "$(cat "$work/declared.out")" == 6000x6000 ]] || status=1
    if clean OKKAMA_EXT_CHECK=$check okkama run --max-memory 64M --ext "$lib" tests/declared.ok \
        > "$work/declared-budget.out" 2>&1; then
        echo "a 108 MB picture under --max-memory 64M ran to its end: its pixels were not declared" >&2
        status=1
    elif ! grep -q "Execution budget exhausted: memory" "$work/declared-budget.out"; then
        cat "$work/declared-budget.out" >&2
        status=1
    else
        sed 's/^/    /' "$work/declared-budget.out"
    fi
done
[[ $status == 0 ]] && echo "Okkama suites passed" || echo "OKKAMA SUITES FAILED" >&2
exit $status
