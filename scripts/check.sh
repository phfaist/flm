#!/usr/bin/env bash
# Runs the checks of the repository: the tests, clippy, the documentation build, the
# minimum supported Rust versions, the builds with features turned off, the WebAssembly
# builds, the test suites that need an outside program (LaTeX, Chrome, Node), and the
# tests and clippy of the desktop app (`flm-app/`, a crate outside the workspace).
#
#     scripts/check.sh [OPTIONS] [PART ...]
#
# The checks are grouped in parts; `scripts/check.sh --list` lists them with what each
# runs. With no PART, the script runs the part group `quick` (the parts `test`, `clippy`,
# `docs` and `msrv`, what the continuous integration runs on every push); `all` names every
# part. The parts run in the order of the list, whatever the order they are given in.
#
# Every command runs, even after one fails. Each command's output is shown and also
# written to its own log file, `LOGDIR/NAME.log`, and one line per command, with its
# outcome and test counts, is added to `LOGDIR/summary.txt`, whose last line is
# `CHECKS PASSED` or `CHECKS FAILED`. LOGDIR is `target/check/` of the checkout
# (`$CARGO_TARGET_DIR/check/` when that variable is set). The script exits with status 0
# when every command passed, 1 otherwise, 2 on a usage error.
#
# Options:
#
#     --locked          pass --locked to cargo: the committed Cargo.lock must be up to date
#     --strict          count a test that was skipped for a missing program as a failure
#     --on-tight-disk-space
#                       run the tests in pieces, and delete the test programs after each
#                       command (see below)
#     --log-dir DIR     write the logs into DIR instead of LOGDIR
#     -q, --quiet       write each command's output to its log only, not to the terminal
#     -n, --dry-run     print the commands without running them
#     --list            list the parts and the commands of each
#     -h, --help        print this help
#
# What a part needs besides a stable Rust toolchain:
#
# - `msrv`: the toolchains 1.86 and 1.88 (`rustup toolchain install 1.86 1.88`), the
#   floors that the crates declare in their `rust-version` (1.86 for the library crates
#   flm-core and flm-info, 1.88 for the others);
# - `wasm`: the target `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`),
#   and, for the JavaScript engine, whose C sources are compiled for that target, a `clang`
#   on the PATH that has the target `wasm32` with `llvm-ar` in its program folders (on
#   Debian and Ubuntu, the packages `clang` and `llvm`); Apple's `clang` has no such target:
#   there, the variables CC_wasm32_unknown_unknown and AR_wasm32_unknown_unknown name the
#   `clang` and the `llvm-ar` of an LLVM installed apart (Homebrew's `llvm`);
# - `latex`: `pdflatex`, `lualatex` and `latexmk` on the PATH, with the LaTeX packages the
#   generated documents load (a full TeX Live has them), and Poppler's `pdftotext`; on
#   macOS, the MacTeX folder /Library/TeX/texbin is added to the PATH when `pdflatex` is
#   not found on it;
# - `browser`: Google Chrome or Chromium (the variable FLM_TESTS_CHROME may give its path),
#   and MathJax's files, installed by `npm ci` in `npm/`;
# - `npm`: Node 22 or later, and the npm workspace's dependencies (`npm ci` in `npm/`);
# - `app`: Rust 1.94 or later (the floor of the app's dependencies), and, on Linux, the
#   libraries of the web view and the windows with their development files (on Debian and
#   Ubuntu, the packages libwebkit2gtk-4.1-dev, libgtk-3-dev, libsoup-3.0-dev,
#   libjavascriptcoregtk-4.1-dev, librsvg2-dev, libayatana-appindicator3-dev and
#   libxdo-dev). The app builds in its own folder, `flm-app/target/` (or
#   $CARGO_TARGET_DIR when that variable is set).
#
# A test whose program is missing passes after writing a line beginning `skipped:`; the
# summary lists these lines. With --strict, such a command counts as failed: the
# continuous integration, which installs every program it needs, runs the script that way.
#
# Each file of a package's `tests/` folder is its own test program, linked with all its
# dependencies; together they take more disk than a runner of the continuous integration
# has free. With --on-tight-disk-space, each command that tests whole packages runs in
# pieces: the unit tests of the libraries, programs and examples (NAME-units), the
# documentation tests (NAME-doc), then the integration tests, 50 programs at a time
# (NAME-1, NAME-2, ...). After each command, the test programs that cargo linked are
# deleted from its build folder (the `build_directory` of `cargo metadata`: `target/` of the
# checkout, `flm-app/target/` for the part `app`, or $CARGO_TARGET_DIR, unless cargo's
# `build.build-dir` names another). The same tests run, and the compiled libraries stay: no
# dependency is compiled twice. When a command ran test programs and none was found to
# delete, the summary says so.
#
# In GitHub Actions, each command's output is folded into a group, a failed command is
# reported as an error annotation, and the summary is added to the job summary.

set -u

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root" || exit 2

# The parts, in the order they run.
parts_all="test clippy docs msrv features wasm latex browser npm app"
parts_quick="test clippy docs msrv"
# The parts a machine without the LaTeX programs, a browser, the older toolchains and the
# libraries of the desktop app can run.
parts_cloud="test clippy docs features wasm npm"

# The floors of the minimum supported Rust versions (each crate's `rust-version`).
msrv_library=1.86
msrv_host=1.88

wasm_target=wasm32-unknown-unknown
# With --on-tight-disk-space, the integration-test programs linked per piece.
tests_per_piece=50
# `cargo docs` is the workspace alias of .cargo/config.toml. A RUSTDOCFLAGS value replaces
# the rustdoc flags of that file, so the header flag is repeated next to `-D warnings`.
docflags="-D warnings --html-in-header docs/rustdoc-header.html"

usage() {
    sed -n '2,/^$/s/^# \{0,1\}//p' "$0"
}

describe() { # describe <part>
    case "$1" in
        test)     echo "the lock files of the crates outside the workspace, the version written in each crate and output header, the tests of the workspace, of flm-info without its optional feature, and of the guest client without the feature native" ;;
        clippy)   echo "clippy with warnings denied, on the workspace and on the guest client without the feature native" ;;
        docs)     echo "the API documentation with warnings denied" ;;
        msrv)     echo "the crates build with the oldest Rust versions they declare" ;;
        features) echo "the builds and tests with default features turned off, clippy on flm-host with each of its cargo features alone (warnings denied), the parts of flm-host for a program with its own host services, and the parallel build on one thread" ;;
        wasm)     echo "the builds for WebAssembly, the JavaScript engine among them, and the tests of extensions compiled to WebAssembly" ;;
        latex)    echo "the tests that compile the generated LaTeX documents" ;;
        browser)  echo "the tests of the live preview's page in Chrome without a window" ;;
        npm)      echo "the tests that run the tools of the npm workspace (npm/)" ;;
        app)      echo "the tests of the desktop app (flm-app/), and clippy on it with warnings denied" ;;
    esac
}

locked=""
strict=0
tight=0
quiet=0
dry=0
list=0
logdir=""
requested=""
while [ $# -gt 0 ]; do
    case "$1" in
        --locked) locked="--locked" ;;
        --strict) strict=1 ;;
        --on-tight-disk-space) tight=1 ;;
        -q | --quiet) quiet=1 ;;
        -n | --dry-run) dry=1 ;;
        --list) list=1 ;;
        --log-dir)
            if [ $# -lt 2 ]; then
                echo "check.sh: the option --log-dir must be followed by a folder" >&2
                exit 2
            fi
            logdir=$2
            shift
            ;;
        --log-dir=*) logdir=${1#--log-dir=} ;;
        -h | --help) usage; exit 0 ;;
        -*)
            echo "check.sh: unknown option $1 (see scripts/check.sh --help)" >&2
            exit 2
            ;;
        quick) requested="$requested $parts_quick" ;;
        cloud) requested="$requested $parts_cloud" ;;
        all) requested="$requested $parts_all" ;;
        *)
            case " $parts_all " in
                *" $1 "*) requested="$requested $1" ;;
                *)
                    echo "check.sh: unknown part $1 (the parts: $parts_all; the groups: quick, cloud, all)" >&2
                    exit 2
                    ;;
            esac
            ;;
    esac
    shift
done
[ -n "$requested" ] || requested=$parts_quick

selected() { # selected <part>
    case " $requested " in *" $1 "*) return 0 ;; esac
    return 1
}

if [ "$list" = 1 ]; then
    dry=1
    quiet=1
    requested=$parts_all
fi

target_dir=${CARGO_TARGET_DIR:-$root/target}
if [ -z "$logdir" ]; then
    logdir="$target_dir/check"
fi
summary="$logdir/summary.txt"
# Prints cargo's build folder, where --on-tight-disk-space deletes the test programs, for
# the manifest given by the options after the first argument (with no option, the
# workspace's manifest). The folder is the `build_directory` that `cargo metadata` reports,
# or the first argument when cargo reports none or when the programs are not deleted.
cargo_build_dir() {
    local dir=$1 reported
    shift
    if [ "$tight" = 1 ] && [ "$dry" = 0 ]; then
        reported=$(cargo metadata --format-version 1 --no-deps "$@" 2>/dev/null \
            | sed -n 's/.*"build_directory":"\([^"]*\)".*/\1/p')
        [ -n "$reported" ] && dir=$reported
    fi
    printf '%s\n' "$dir"
}
# Cargo's build folder of the workspace.
build_dir=$(cargo_build_dir "$target_dir")
in_actions=0
[ "${GITHUB_ACTIONS:-}" = true ] && in_actions=1

if [ "$dry" = 0 ]; then
    mkdir -p "$logdir" || exit 2
    : > "$summary"
    echo "checks: $(echo $requested), at $(git rev-parse --short HEAD 2>/dev/null) on $(git rev-parse --abbrev-ref HEAD 2>/dev/null), $(date '+%Y-%m-%d %H:%M')" >> "$summary"
fi

failed=0
trap 'echo; echo "check.sh: interrupted"; exit 130' INT TERM

note() { # note <line>: a line of the summary, shown as it is written
    echo "$1" >> "$summary"
    echo "$1"
}

run() { # run <name> <command ...>
    local name=$1
    shift
    if [ "$dry" = 1 ]; then
        printf '  %-26s %s\n' "$name" "$*"
        return 0
    fi
    local log="$logdir/$name.log"
    local status started elapsed
    started=$(date +%s)
    [ "$in_actions" = 1 ] && echo "::group::$name: $*"
    [ "$quiet" = 0 ] && echo "== $name: $*"
    if [ "$quiet" = 1 ]; then
        "$@" > "$log" 2>&1
        status=$?
    else
        "$@" 2>&1 | tee "$log"
        status=${PIPESTATUS[0]}
    fi
    [ "$in_actions" = 1 ] && echo "::endgroup::"
    elapsed=$(( $(date +%s) - started ))
    local deleted=""
    [ "$tight" = 1 ] && deleted=$(delete_programs)

    local counts skips outcome
    counts=$(grep -E '^test result:' "$log" | awk '{ p += $4; f += $6; i += $8 } END { if (NR) printf ", passed %d, failed %d, ignored %d", p, f, i }')
    skips=$(grep -o 'skipped: .*' "$log" | LC_ALL=C sort -u)
    if [ "$status" != 0 ]; then
        outcome=FAILED
    elif [ -n "$skips" ] && [ "$strict" = 1 ]; then
        outcome="FAILED (skipped tests)"
    elif [ -n "$skips" ]; then
        outcome="ok (skipped tests)"
    else
        outcome=ok
    fi
    case "$outcome" in FAILED*) failed=1 ;; esac
    note "$(printf '%-26s %s%s (%ss)' "$name" "$outcome" "$counts" "$elapsed")"
    if [ -n "$skips" ]; then
        printf '%s\n' "$skips" | sed 's/^/    /' >> "$summary"
        [ "$quiet" = 1 ] || printf '%s\n' "$skips" | sed 's/^/    /'
    fi
    # Cargo writes a line `Running ... (PROGRAM)` for each test program it runs.
    if [ "$deleted" = 0 ] && grep -Eq 'Running .+ \(.+\)' "$log"; then
        local missed="No test program found to delete in $build_dir/debug"
        echo "    $missed" >> "$summary"
        [ "$quiet" = 1 ] || echo "    $missed"
        [ "$in_actions" = 1 ] && echo "::warning title=check.sh::$name: $missed"
    fi
    case "$outcome" in
        FAILED*) [ "$in_actions" = 1 ] && echo "::error title=check.sh::$name $outcome (log: $log)" ;;
    esac
    return 0
}

# With --on-tight-disk-space, after each command: the programs that cargo linked into its
# build folder BUILD, each named NAME-HASH (HASH: 16 hexadecimal digits); prints how many.
# Cargo 1.100 and later put them in BUILD/debug/build/PACKAGE/HASH/out/, older versions in
# BUILD/debug/deps/. They are the test programs, and with the older versions also the
# packages' own programs (cargo links one again when a later command needs it). The
# libraries stay, with the shared libraries of the procedural macros, and so do the build
# scripts.
delete_programs() {
    local h='[0-9a-f]' d dirs=()
    local program="*-$h$h$h$h$h$h$h$h$h$h$h$h$h$h$h$h"
    for d in "$build_dir/debug/deps" "$build_dir"/debug/build/*/*/out; do
        [ -d "$d" ] && dirs+=("$d")
    done
    if [ ${#dirs[@]} = 0 ]; then
        echo 0
        return 0
    fi
    find "${dirs[@]}" -maxdepth 1 -type f -perm -u+x \( -name "$program" -o -name "$program.exe" \) \
        -print -delete | wc -l | tr -d ' '
}

run_tests() { # run_tests <name> <command ...>: `cargo test` over whole packages
    local name=$1
    shift
    if [ "$tight" = 0 ]; then
        run "$name" "$@" --no-fail-fast
        return 0
    fi
    # In pieces (see --on-tight-disk-space). Every piece selects the same packages, so that
    # cargo builds their dependencies once, with the same features.
    run "$name-units" "$@" --lib --bins --examples --no-fail-fast
    run "$name-doc" "$@" --doc --no-fail-fast
    # The integration tests, as cargo lists them after `--test` given without a name. A
    # name found in two packages selects the program of each. Should the list come out
    # empty, a single piece runs them all.
    local tests=() piece=() t i=0 k=0
    while IFS= read -r t; do
        tests+=("$t")
    done < <("$@" --test 2>&1 | sed -n '/^Available test targets:/,$ s/^    //p' | LC_ALL=C sort -u)
    [ ${#tests[@]} -gt 0 ] || tests=('*')
    while [ "$i" -lt ${#tests[@]} ]; do
        piece=()
        for t in "${tests[@]:i:tests_per_piece}"; do
            piece+=(--test "$t")
        done
        k=$((k + 1))
        run "$name-$k" "$@" "${piece[@]}" --no-fail-fast
        i=$((i + tests_per_piece))
    done
}

part() { # part <name>: the heading of a part
    if [ "$dry" = 1 ]; then
        echo "$1: $(describe "$1")"
    else
        note "-- $1: $(describe "$1")"
    fi
}

# The version of FLM is written once, in the workspace's Cargo.toml. The lock files and the
# generated flm-ext/flm.d.ts follow from it, and are checked elsewhere (the lock-file checks,
# --locked, and the test api_surface of flm-ext). This checks the other places: every crate
# of the workspace has that one version, and every header of an output written in the
# repository's files (`"kind": ..., "flm": VERSION`, as in the guides' examples) names it.
# The desktop app, outside the workspace, writes the version again in its Cargo.toml.
check_versions() {
    local crates versions version stale
    crates=$(cargo tree $locked --workspace --depth 0 --prefix none --format '{p}') || return 1
    crates+=$'\n'$(cargo tree $locked --manifest-path flm-app/Cargo.toml --depth 0 --prefix none --format '{p}') || return 1
    versions=$(printf '%s\n' "$crates" | awk 'NF { print $2 }' | LC_ALL=C sort -u)
    case $versions in
        *$'\n'*)
            echo "The crates of the workspace and the desktop app have different versions:"
            printf '%s\n' "$crates" | awk 'NF { print "    " $1 " " $2 }'
            return 1
            ;;
    esac
    version=${versions#v}
    stale=$(git grep -n -E '"kind": ?"[a-z]+", ?"flm": ?"' | grep -v -F -e "\"flm\":\"$version\"" -e "\"flm\": \"$version\"")
    if [ -n "$stale" ]; then
        echo "These output headers do not have the version of the workspace, $version:"
        printf '%s\n' "$stale" | sed 's/^/    /'
        return 1
    fi
    echo "Every crate of the workspace, the desktop app and every output header have the version $version."
}

# A program with its own host services takes the template engine `minijinja` and the built-in
# compose templates from flm-host (its feature `compose-minijinja-templates`) without the
# crates that only the processing of documents in files needs. This checks that the two
# largest of them, `jsonschema` and `cachette`, are not among the dependencies of that build.
check_custom_host_tree() {
    local crates found
    crates=$(cargo tree $locked -p flm-host --no-default-features --features compose-minijinja-templates -e normal --prefix none --format '{p}') || return 1
    found=$(printf '%s\n' "$crates" | awk '$1 == "jsonschema" || $1 == "cachette" { print "    " $1 " " $2 }' | LC_ALL=C sort -u)
    if [ -n "$found" ]; then
        echo "The build of flm-host with the feature compose-minijinja-templates alone depends on:"
        printf '%s\n' "$found"
        return 1
    fi
    echo "The build of flm-host with the feature compose-minijinja-templates alone depends on neither jsonschema nor cachette."
}

# The cargo features of flm-host, one per line: the names of the table `[features]` of its
# manifest, without `default`. Each entry of the table begins at the start of a line.
host_features() {
    awk '/^\[/ { inside = ($0 ~ /^\[features\]/) } inside && /^[A-Za-z0-9_-]+ *=/ { sub(/ *=.*/, ""); if ($0 != "default") print }' flm-host/Cargo.toml
}

if selected test; then
    part test
    # The crates outside the workspace (the guest crates of flm-ext/tests/, which the tests
    # build, and the desktop app flm-app/) each have a lock file of their own, which a change
    # of the workspace's dependencies leaves out of date. `cargo tree --locked` refuses such
    # a lock file and builds nothing. It is given --locked whatever the options, since that
    # refusal is the check.
    while IFS= read -r lock; do
        crate=$(dirname "$lock")
        run "lock-$(basename "$crate")" cargo tree --locked --depth 0 --manifest-path "$crate/Cargo.toml"
    done < <(git ls-files -- '*/Cargo.lock')
    run versions check_versions
    # Cargo builds each crate of the workspace once, with every feature that any crate of
    # the workspace turns on: flm-ext with all its features, flm-info with `flm-host`.
    run_tests test-workspace   cargo test $locked --workspace
    # flm-info without its feature `flm-host`, the build that needs flm-core alone.
    run_tests test-info-core   cargo test $locked -p flm-info
    # The guest client without the feature `native`, as a WebAssembly module has it (its
    # requests cross as JSON): the unit tests whose requests the ABI's test hook answers.
    # Package-scoped on purpose: in a workspace build, the extensions turn `native` on.
    run test-guest-json        cargo test $locked -p flm-ext --no-default-features --features guest --lib --no-fail-fast
fi

if selected clippy; then
    part clippy
    run clippy-workspace       cargo clippy $locked --workspace --all-targets -- -D warnings
    # The guest client without the feature `native` (see `test-guest-json`).
    run clippy-guest-json      cargo clippy $locked -p flm-ext --all-targets --no-default-features --features guest -- -D warnings
fi

if selected docs; then
    part docs
    run docs-workspace         env RUSTDOCFLAGS="$docflags" cargo docs $locked
fi

if selected msrv; then
    part msrv
    run msrv-library           cargo +$msrv_library check $locked -p flm-core -p flm-info --all-targets
    run msrv-workspace         cargo +$msrv_host check $locked --workspace --all-targets
fi

if selected features; then
    part features
    # flm-core without its default features `parallel` and `docs` (the sequential path).
    # Package-scoped on purpose: in a workspace build, the program flm turns the features
    # back on (through the features `parallel` and `docs` of flm-host).
    run_tests test-core-nodefault cargo test $locked -p flm-core --no-default-features
    run clippy-core-nodefault  cargo clippy $locked -p flm-core --all-targets --no-default-features -- -D warnings
    # The parallel build on a pool of one thread.
    run_tests test-core-1thread env RAYON_NUM_THREADS=1 cargo test $locked -p flm-core
    # The host library with one of its cargo features at a time: each part compiles with
    # what its feature turns on, and leaves no code unused. This builds the library without
    # its tests. The features are read from the manifest, so that one added there is checked
    # too. Package-scoped on purpose, as above.
    while IFS= read -r feature; do
        run "clippy-host-$feature" cargo clippy $locked -p flm-host --no-default-features --features "$feature" -- -D warnings
    done < <(host_features)
    # The host library for documents in files (its feature `session`) without the other
    # default features: no disk, no thread pool and no documentation texts (`one_thread`
    # builds a document on one marked thread). The test `watch_update` needs the features
    # `watch-update` and `report` beside it. Then `session` with one optional feature at a
    # time, which compiles the code of the assembly that this feature selects.
    run test-host-nodefault    cargo test $locked -p flm-host --no-default-features --features session,report,watch-update --test watch_update --test one_thread --no-fail-fast
    run check-host-graphics    cargo check $locked -p flm-host --no-default-features --features session,graphics
    run check-host-svg2pdf     cargo check $locked -p flm-host --no-default-features --features session,svg2pdf
    run check-host-resvg       cargo check $locked -p flm-host --no-default-features --features session,resvg
    run check-host-citations   cargo check $locked -p flm-host --no-default-features --features session,citations
    run check-host-watch       cargo check $locked -p flm-host --no-default-features --features session,watch
    run check-host-download    cargo check $locked -p flm-host --no-default-features --features session,download-ureq
    # The parts of the host library for a program with its own host services, without
    # `session`: the template engine `minijinja` alone, then with the built-in compose
    # templates, whose test plays such a program; and the crates that this last build leaves
    # out.
    run check-host-minijinja   cargo check $locked -p flm-host --no-default-features --features compose-minijinja
    run test-host-custom       cargo test $locked -p flm-host --no-default-features --features compose-minijinja-templates --test custom_host --no-fail-fast
    run tree-host-custom       check_custom_host_tree
    # The program without its default engines (`js`, `wasm`) and without the extensions
    # shipped with FLM (`bundled-extensions`).
    run check-cli-nodefault    cargo check $locked -p flm --no-default-features
    # flm-extensions with the feature of one extension alone: the test that the tables hold
    # that extension alone exists in this build only. Package-scoped on purpose: in a
    # workspace build, the feature `all` is on.
    run test-extensions-one    cargo test $locked -p flm-extensions --no-default-features --features phfpack --lib --no-fail-fast
fi

if selected wasm; then
    part wasm
    run wasm-core              cargo check $locked -p flm-core --no-default-features --target $wasm_target
    run wasm-host              cargo check $locked -p flm-host --no-default-features --features session --target $wasm_target
    run wasm-info              cargo check $locked -p flm-info --no-default-features --target $wasm_target
    # The extension layer without its bindings, and the guest client that an extension
    # compiled to WebAssembly is written against.
    run wasm-ext               cargo check $locked -p flm-ext --no-default-features --target $wasm_target
    run wasm-guest-client      cargo check $locked -p flm-ext --no-default-features --features guest --target $wasm_target
    # The JavaScript engine (QuickJS) in the extension layer, and in the host library
    # without the disk: the crate `rquickjs-sys` compiles QuickJS's C sources for the target,
    # with a `clang` that has the target `wasm32` and the `llvm-ar` beside it.
    run wasm-ext-quickjs       cargo check $locked -p flm-ext --no-default-features --features quickjs --target $wasm_target
    run wasm-host-js           cargo check $locked -p flm-host --no-default-features --features session,js --target $wasm_target
    # The extension `phfpack` (written in Rust) in its WebAssembly form: the package
    # `flm-extensions` selected alone with the extension's feature, so that `flm-ext` has the
    # guest client without the feature `native`, as extensions/rust/build-wasm.sh builds it.
    run wasm-phfpack           cargo check $locked -p flm-extensions --no-default-features --features phfpack --target $wasm_target
    # The extension `math-techxt` in its WebAssembly form, as for `phfpack`; the line
    # `wasm-guest-math-techxt` below builds the module and runs it.
    run wasm-math-techxt       cargo check $locked -p flm-extensions --no-default-features --features math-techxt --target $wasm_target
    # The guest crates of flm-ext/tests/wasm/ built for WebAssembly and run through the
    # engine `wasm`; the engine `native` in a program built for WebAssembly.
    run wasm-guest-ext         env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm-ext --all-features --test wasm_case1 --test native --test native_wasm32 --no-fail-fast -- --nocapture
    run wasm-guest-cli         env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm --test extensions_wasm --no-fail-fast -- --nocapture
    # The extension `profile-pdf-latex` built by extensions/rust/build-wasm.sh gives the PDF
    # of its form compiled into the program. Selected by name: the other gated test of the
    # file needs LaTeX (the part `latex`).
    run wasm-guest-pdf-latex   env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm --test pdf_latex --no-fail-fast -- --nocapture the_webassembly_form
    # The extension `profile-tty` built by the same script gives the bytes of its form
    # compiled into the program.
    run wasm-guest-tty         env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm --test tty --no-fail-fast -- --nocapture the_webassembly_form
    # The extension `math-techxt` built by the same script gives the text and HTML outputs of
    # its form compiled into the program.
    run wasm-guest-math-techxt env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm --test math_techxt --no-fail-fast -- --nocapture the_webassembly_form
    # A collection built from `flm-extensions` with the feature `collection`, and the files
    # that its custom section holds, read back.
    run wasm-collection        env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm-extensions --features all --test collection --no-fail-fast -- --nocapture
    # A collection loaded by a program: the guest crate flm-ext/tests/wasm/collection/ run
    # through the engine `wasm`, its two extensions in one instance.
    run wasm-guest-collection  env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm-ext --features wasm --test wasm_collection --no-fail-fast -- --nocapture
    # A collection built by extensions/rust/build-wasm.sh --collection, given in a request of
    # flm-host, renders a document as the program's own tables do.
    run wasm-host-collection   env FLM_TESTS_WASM_GUEST=1 cargo test $locked -p flm-host --features wasm,native --test collection --no-fail-fast -- --nocapture
fi

if selected latex; then
    part latex
    if [ "$dry" = 0 ] && ! command -v pdflatex > /dev/null 2>&1 && [ -d /Library/TeX/texbin ]; then
        PATH="/Library/TeX/texbin:$PATH"
        export PATH
    fi
    # A test of these suites fails, rather than being skipped, when a LaTeX program is missing.
    run_tests latex-core       env FLM_TESTS_LATEX_COMPILE=1 cargo test $locked -p flm-core
    run latex-cli              env FLM_TESTS_LATEX_COMPILE=1 cargo test $locked -p flm --test templates --test end_to_end --test pdf_latex --no-fail-fast
    run latex-phfpack          env FLM_TESTS_LATEX_COMPILE=1 cargo test $locked -p flm-extensions --features phfpack --test phfpack-macros --test phfpack-quantities --no-fail-fast
fi

if selected browser; then
    part browser
    # The feature `js`: the cases of the `math-mathjax` extension's pages are behind it.
    run browser-watch-page     env FLM_TESTS_BROWSER=1 cargo test $locked -p flm-host --features watch,js --test watch_page --no-fail-fast -- --nocapture
fi

if selected npm; then
    part npm
    # The TypeScript check of flm-ext/flm.d.ts.
    run npm-typescript-check   env FLM_TESTS_TYPESCRIPT=1 cargo test $locked -p flm-ext --all-features --test typescript_check --no-fail-fast -- --nocapture
    # The committed lecture-notes bundle is the one its sources build (this test also runs
    # in the part `test`, where it is skipped when the npm workspace is not installed).
    run npm-lecturenotes       cargo test $locked -p flm --test lecturenotes --no-fail-fast -- --nocapture
    # The committed bundle of the watch client is the one its sources build (this test also
    # runs in the part `test`, where it is skipped when the npm workspace is not installed).
    run npm-watchclient        cargo test $locked -p flm-host --test watch_client --no-fail-fast -- --nocapture
fi

if selected app; then
    part app
    # The app's own build folder, where --on-tight-disk-space deletes its test programs.
    workspace_build_dir=$build_dir
    build_dir=$(cargo_build_dir "${CARGO_TARGET_DIR:-$root/flm-app/target}" --manifest-path flm-app/Cargo.toml)
    run app-test               cargo test $locked --manifest-path flm-app/Cargo.toml --no-fail-fast
    run app-clippy             cargo clippy $locked --manifest-path flm-app/Cargo.toml --all-targets -- -D warnings
    build_dir=$workspace_build_dir
fi

if [ "$dry" = 1 ]; then
    [ "$list" = 1 ] && echo "groups: quick = $parts_quick; cloud = $parts_cloud; all = every part"
    exit 0
fi

if [ "$failed" = 0 ]; then note "CHECKS PASSED"; else note "CHECKS FAILED"; fi
echo "(summary: $summary)"
if [ "$in_actions" = 1 ] && [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    { echo '```text'; cat "$summary"; echo '```'; } >> "$GITHUB_STEP_SUMMARY"
fi
exit "$failed"
