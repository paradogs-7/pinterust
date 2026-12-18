set -euo pipefail

wasm-pack build --target web --release --out-dir extension_package/webassembly_compiled_output
rm -f extension_package/webassembly_compiled_output/.gitignore
