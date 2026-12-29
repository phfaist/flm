#!/usr/bin/env bash
#
# Build the compiled files of the editor extensions, which are committed:
#
#     tools/editors/build.sh vscode      vscode/flm.vsix
#     tools/editors/build.sh zed         zed/extension.wasm, zed/grammars/flm.wasm
#
# The other extensions have nothing to compile. Run it after a change of one of these two
# extensions, and commit its results with the change.
#
# `vscode` needs Node.js with npm. `zed` needs the Rust target `wasm32-wasip2`, and the
# program `tree-sitter` (0.26 or later), which downloads a C compiler for WebAssembly when
# TREE_SITTER_WASI_SDK_PATH does not name one.

set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

build_vscode() {
    # In a copy, so that no installed package stays in the repository.
    cp -R "$here/vscode/." "$tmp/vscode"
    rm -rf "$tmp/vscode/node_modules" "$tmp/vscode/flm.vsix"
    cp "$here/../../LICENSE-MIT" "$here/../../LICENSE-APACHE" "$tmp/vscode"
    (
        cd "$tmp/vscode"
        npm ci
        # The licenses of the packages that `extension.js` is bundled with.
        npm ls --omit=dev --all --parseable | tail -n +2 | sort | while IFS= read -r package; do
            echo "=== ${package##*node_modules/}"
            cat "$package"/[Ll][Ii][Cc][Ee][Nn][SsCc][Ee]*
            echo
        done > THIRD-PARTY-LICENSES.txt
        npm run package
    )
    cp "$tmp/vscode/flm.vsix" "$here/vscode/flm.vsix"
}

build_zed() {
    (cd "$here/zed/grammar" && tree-sitter generate --abi 14 && tree-sitter build --wasm -o "$tmp/flm.wasm")
    cp "$tmp/flm.wasm" "$here/zed/grammars/flm.wasm"
    # Without the paths of this machine in the program.
    RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$here=flm" \
        cargo build --release --locked --target wasm32-wasip2 \
        --manifest-path "$here/zed/Cargo.toml" --target-dir "$tmp/zed"
    cp "$tmp/zed/wasm32-wasip2/release/flm_zed.wasm" "$here/zed/extension.wasm"
}

case "${1:-}" in
    vscode) build_vscode ;;
    zed) build_zed ;;
    *) echo "usage: tools/editors/build.sh vscode|zed" >&2; exit 2 ;;
esac
