#!/bin/zsh
# Open the installed build. Does not require the checkout, Node, Cargo or Vite.
set -eu
qc_installed_app="${HOME}/Applications/Quiet Core.app"
if [[ ! -x "${qc_installed_app}/Contents/MacOS/quiet-core" ]]; then
  print -u2 -- "Quiet Core 未安装在 ${qc_installed_app}。请恢复已安装的应用副本后再启动。"
  exit 1
fi
# Launch Services reuses the running app; do not request a new instance.
exec /usr/bin/open -a "$qc_installed_app"
