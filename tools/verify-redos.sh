#!/usr/bin/env bash
# Run as a regular user after installing the RPM.
set -euo pipefail
rpm -V kinetra
exec bash "$(dirname "$0")/verify-linux.sh"
