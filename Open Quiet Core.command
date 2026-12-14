#!/bin/zsh
# Launch this checkout with its existing isolated Rust toolchain.
set -eu
cd -- "${0:A:h}"
qc_work_dir="${QUIET_CORE_TOOLCHAIN_DIR:-$PWD/.toolchain.local}"
if [[ ! -x "$qc_work_dir/cargo/bin/cargo" && -z "${QUIET_CORE_TOOLCHAIN_DIR:-}" ]]; then
  qc_work_dir="${PWD:h:h}/work"
fi
if [[ -x "$qc_work_dir/cargo/bin/cargo" && -d "$qc_work_dir/rustup" ]]; then
  export CARGO_HOME="$qc_work_dir/cargo"
  export RUSTUP_HOME="$qc_work_dir/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  print -u2 "Rust cargo was not found. Keep this launcher in the Quiet Core checkout."
  exit 1
fi
exec npm run tauri dev
