#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Print what a GitHub release page says: the version's section of CHANGELOG.md,
# then how to install. Fails when the version has no section.
#
#   scripts/release-page.sh <version> [CHANGELOG.md]
set -euo pipefail
notes=$("$(dirname "$0")/changelog-notes.sh" "$@")
cat <<END
$notes

### Install
Installers for macOS, Windows and Linux are below. How to install and open them: [docs/install.md](https://github.com/joychetry/wp-sites-hq/blob/v$1/docs/install.md).
END
