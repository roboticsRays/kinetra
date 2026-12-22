#!/usr/bin/env bash
set -euo pipefail
pacman -Qkk kinetra
test -x /usr/lib/kinetra/kinetra-update
test -s /usr/share/doc/kinetra/arch.md
exec bash "$(dirname "$0")/verify-linux.sh"
