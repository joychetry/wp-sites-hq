#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The app carries the plugin's restore file, for sites that are down. It is a copy, byte for byte: a fix is made in the plugin.
#
#   scripts/restore-file.sh <checkout of the plugin>           copies it
#   scripts/restore-file.sh <checkout of the plugin> --check   says whether the two are the same
set -euo pipefail
from=${1:?the checkout of the plugin}/connector/backup/restore.php
to=$(dirname "${BASH_SOURCE[0]}")/../crates/core/src/backup/restore-file.php
case ${2:-} in
    --check) cmp "$from" "$to" || { echo "The app's restore file isn't the plugin's. Run scripts/restore-file.sh." >&2; exit 1; } ;;
    '') cp "$from" "$to" ;;
    *) echo "Not known: $2" >&2; exit 2 ;;
esac
