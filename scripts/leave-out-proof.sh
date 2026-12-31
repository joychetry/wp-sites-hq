#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The proof that a restore never takes away what a person has backups leave out. A throwaway WordPress has .zip files in many
# places and a folder that is on the list. It is backed up, changed, and restored in every way: by the site's plugin, through a
# file, and when the site is empty. Before and after each switch, undo and keep the sums of all those files are compared, and
# those of all others with the day of the backup. A file that does nothing but refuse everybody stays beside them, any other goes.
# scripts/restore-proof.sh does the rest: tables, rights, the app being killed.
#
#   cargo build --release -p monks-core --example acceptance
#   PLUGIN=<checkout of the plugin> ACCEPTANCE=<target>/release/examples/acceptance scripts/leave-out-proof.sh
#
# As there, the plugin's tests/mcp/ci.sh makes the site. CM_MULTISITE=1: on a network. OLD=<folder of an older plugin>: the
# site runs that one, with the tests of PLUGIN. KILLS: how often the app is killed in the switch (3).
# shellcheck disable=SC1091 # the plugin's files are elsewhere
set -u
if [[ -z ${PROOF_INSIDE:-} ]]; then
    : "${PLUGIN:?the checkout of the plugin}" "${ACCEPTANCE:?the built acceptance example}"
    PLUGIN=$(realpath "$PLUGIN") ACCEPTANCE=$(realpath "$ACCEPTANCE") PROOF_INSIDE=1 PROOF_DIR=$(mktemp -d)
    UNPACK=$(realpath "$(dirname "${BASH_SOURCE[0]}")/unpack-backup.php")
    export PLUGIN ACCEPTANCE UNPACK PROOF_INSIDE PROOF_DIR CM_DB=${CM_DB:-mariadb} CM_SITE_ROOT=$PROOF_DIR/site
    me=$(realpath --relative-to="$PLUGIN/tests/mcp" "${BASH_SOURCE[0]}")
    mkdir "$CM_SITE_ROOT"
    trap 'chmod -R u+rwX "${PROOF_DIR:?}"; rm -rf "${PROOF_DIR:?}"' EXIT
    bash "$PLUGIN/tests/mcp/ci.sh" "${me%.sh}"
    exit
fi
[[ ${CM_SITE:-} =~ ^http://127\.0\.0\.1:[0-9]+$ ]] || { echo "refused: ${CM_SITE:-no site} is not on this computer"; exit 1; }
if [[ -n ${OLD:-} ]]; then
    rsync -a --delete --exclude=.git --exclude=node_modules --exclude=tests "$OLD/" "$CM_SITE_ROOT/wp-content/plugins/wp-sites-hq/"
fi
. "$PLUGIN/tests/mcp/lib.sh"
. "$PLUGIN/tests/mcp/backup-lib.sh"
. "$PLUGIN/tests/mcp/restore-lib.sh"
export MONKS_WP=$CM_WP MONKS_HOME=$PROOF_DIR/home MONKS_KEY_FILE=$PROOF_DIR/key
RUN=$PROOF_DIR/run U=$CONTENT/uploads

app() { "$ACCEPTANCE" "$@" 2>&1; }
restore() { R=$(app restore "$SITE" "$@" | tail -1); }
hand() { app restore "$SITE" by-hand "$1" "$SITE_ROOT" >"$RUN"; R=$(tail -1 "$RUN"); }
said() { jq -c "$1" <<<"$R" 2>/dev/null || echo "$R"; }
# Every file by its sum and its name, but for what changes by itself and for the restore's own.
all() {
    (cd "$SITE_ROOT" && find . -type f ! -name debug.log ! -path '*/wpshq-restore-*' ! -name .maintenance -print0 | LC_ALL=C sort -z | xargs -0 -r md5sum)
}
# What the lists leave out: LC_ALL=C, because a name that isn't UTF-8 has to match too.
OUT='\.zip$|  \./wp-content/uploads/old/'
left() { all | LC_ALL=C grep -aiE "$OUT"; }
rest() { all | LC_ALL=C grep -aivE "$OUT"; }
snap() { left >"$WORK/$1.left"; rest >"$WORK/$1.rest"; }
# What the .user.ini and the .htaccess of the damaged site name: PHP may remember them, so it stays until the restore is kept.
NAMED='^>.*(cm-new-waf|cm-waf-log/run)\.php$'
is() { # WHAT LEFT REST [open]: what was left out is as in the one, everything else as in the other
    snap now
    check "$1: every file that was left out is as it was" "$(diff -a "$WORK/$2.left" "$WORK/now.left")" ''
    check "$1: every other file" "$(diff -a <(LC_ALL=C sort "$WORK/$3.rest") <(LC_ALL=C sort "$WORK/now.rest") | grep -a '^[<>]' | grep -avE "${4:+$NAMED|}^$" | head -20)" ''
}
# What a restore leaves of the damaged site besides: these only refuse everybody, in folders that stay for a .zip alone.
GUARDS='/plugins/(after/\.htaccess|after/data/\.htaccess|after/data/deep/index\.php|gone/x/\.htaccess)$'
want() { LC_ALL=C sort -u "$WORK/original.rest" <(grep -aE "$GUARDS" "$WORK/damaged.rest") >"$WORK/want.rest"; }
open() { check "$1: the folders that may be open now" "$(said .open_folders)" "$2"; }
# guard NAME TEXT: a folder that isn't in the backup, with a .zip and this .htaccess.
guard() { mkdir -p "$U/$1"; echo paid >"$U/$1/pay.zip"; printf '%b' "$2" >"$U/$1/.htaccess"; }
leftover() { find "$SITE_ROOT" -name 'wpshq-restore-*' ! -name wpshq-restore-done.php -o -name .maintenance; sql 'SHOW TABLES' | grep wpshq; }
state() { check "$1" "$(said .state) $(said .message)" "\"$2\" ${3:-\"\"}"; }

# --- The day of the backup
rs_site
mkdir -p "$U/old/deep" "$CONTENT/plugins/proof/inc" "$U/sites/2"
echo '<?php // Plugin Name: Proof' >"$CONTENT/plugins/proof/proof.php"; echo '<?php // inc' >"$CONTENT/plugins/proof/inc/a.php"
for f in "$U/export.zip" "$U/BIG.ZIP" "$U/"$'caf\xe9.zip' "$CONTENT/plugins/proof/inc/demo.Zip" "$SITE_ROOT/root.zip" "$U/old/film.mov" "$U/old/deep/in.zip" "$U/old/deep/page.php" "$U/sites/2/of-a-site.zip"; do
    head -c "$((RANDOM + 1000))" /dev/urandom >"$f"
done
mkdir "$U/shop"; echo paid >"$U/shop/pay.zip"; printf 'deny from all' >"$U/shop/.htaccess"
echo kept >"$U/old-2.txt"; echo 'no zip' >"$U/notes.zip.txt"
app connect-oauth "$SITE" "$SITE_ROOT" | grep -q '^added' || { echo 'FAIL the app could not connect'; exit 1; }
curl -s "$SITE/" >/dev/null
[[ -z ${OLD:-} ]] || echo "an older plugin: $(cmp -s "$OLD/connector/backup/restore.php" "$PLUGIN/connector/backup/restore.php" && echo 'the same restore file' || echo 'another restore file')"

check 'nobody chose anything: .zip files stay out' "$(app leave-out all)" '{"folders":[],"types":[".zip"]}'
check 'a folder every site needs is not taken' "$(app leave-out all '{"folders":["wp-content/plugins"]}')" '~backups always have that folder'
R=$(app look "$SITE" '{"types":["zip"],"folders":["wp-content/uploads/old"]}' | tail -1)
snap original; N=$(wc -l <"$WORK/original.left"); BYTES=$(LC_ALL=C cut -c35- "$WORK/original.left" | tr '\n' '\0' | (cd "$SITE_ROOT" && xargs -0 stat -c %s) | awk '{n += $1} END {print n}')
echo "left out: $(said '[.left.by[] | {name, files, bytes}]')"
check 'the look counts what is left out, with other lists than before' "$(said '[.left.files, .left.bytes]')" "[$N,$BYTES]"
app leave-out all '{"types":["zip"],"folders":["wp-content/uploads/old"]}' >/dev/null; app leave-out "$SITE" null >/dev/null
R=$(app back-up "$SITE" "$PROOF_DIR/backups" | tail -1); echo "backed up: $(said '{state, files, bytes, seconds}')"
state 'the backup is complete' complete
check 'with a note of what it leaves out' "$(said '[.notes[] | select(.level == "miss" and (.title | startswith("Left out by your lists: '"$N"' files")))] | length')" 1
app left-out "$SITE" "$PROOF_DIR/names" >/dev/null
check 'and each of them has its name' "$(wc -l <"$PROOF_DIR/names")" "$N"
R=$(app check-backup "$SITE" | tail -1); check 'it reads back' "$(said '[.state, .damaged]')" '["complete",false]'
app recovery-key "$PROOF_DIR/words" >/dev/null
"${UNPACK_PHP:-php}" "$UNPACK" "$PROOF_DIR/backups" "$PROOF_DIR/unpacked" --key-file "$PROOF_DIR/words" --left-out </dev/null >"$PROOF_DIR/unpack" 2>&1
check 'the program without the app says the same' "$(grep -c '^  left out: ' "$PROOF_DIR/unpack") $(grep -c "^  $N files with" "$PROOF_DIR/unpack")" "$N 1"
check 'and has none of them' "$(cd "$PROOF_DIR/unpacked/files" && find . \( -iname '*.zip' -o -path './wp-content/uploads/old*/*' \) -type f | wc -l)" 0
chmod -R u+rwX "$PROOF_DIR/unpacked"; rm -rf "$PROOF_DIR/unpacked" "$PROOF_DIR/words"
# From here on nothing of it may go by the lists of today.
app leave-out all '{"types":["jpg"],"folders":["wp-content/plugins/proof"]}' >/dev/null

# --- A week later: files that were left out are gone, changed and new, also in folders that go
rs_damage
rm "$U/export.zip"; echo other >"$U/BIG.ZIP"; echo new >"$U/old/deep/new.php"; echo new >"$U/"$'neu\xe9.zip'
A=$CONTENT/plugins/after; mkdir -p "$A/data/deep" "$A/no" "$CONTENT/plugins/gone/x"
echo '<?php // evil' >"$A/evil.php"; echo '<?php // evil' >"$A/no/x.php"; echo months >"$A/data/deep/Dump.ZIP"; echo '<?php // evil' >"$CONTENT/plugins/gone/x/y.php"
echo '<?php // broken' >"$CONTENT/plugins/proof/proof.php"; rm "$U/notes.zip.txt"
[[ -z ${CM_MULTISITE:-} ]] || echo later >"$U/sites/2/later.zip"
# Refuses everybody, as All In One WP Security and WooCommerce write it.
printf 'order deny,allow\ndeny from all\n' >"$A/.htaccess"; printf 'deny from all' >"$A/data/.htaccess"; printf '<?php\n// Silence is golden.\n' >"$A/data/deep/index.php"
# Does more, or isn't known to the byte.
guard w-byte 'deny from al1'; guard w-handler 'AddHandler application/x-httpd-php .zip\ndeny from all'; guard w-line 'deny from all\nSatisfy Any\n'
guard w-set 'SetHandler application/x-httpd-php\n'; guard w-type 'deny from all\nAddType application/x-httpd-php .zip\n'
OPEN='["wp-content/uploads/w-byte","wp-content/uploads/w-handler","wp-content/uploads/w-line","wp-content/uploads/w-set","wp-content/uploads/w-type"]'
# The backup has this folder, so what it has comes back.
printf 'AddType application/x-httpd-php .zip' >"$U/shop/.htaccess"
snap damaged; want

restore look; echo "look: $(said .left_out)"
check 'before a restore: what does not come back' "$(said '[.left_out.files, .left_out.bytes, .left_out.gone]')" "[$N,$BYTES,1]"
# A link where the backup has a folder: nobody knows what is behind it.
restore start files
check 'a link in place of a folder is said, and nothing is done' "$(said .state) $(said .message)" '~wp-content/uploads/cmrs/turned is a folder in the backup and a link on the site now'
is 'refused' damaged damaged
rm "$U/cmrs/turned"
# A folder with a .zip in it where the backup has a file.
mv "$U/old-2.txt" "$WORK/old-2.txt"; mkdir "$U/old-2.txt"; echo x >"$U/old-2.txt/x.zip"; snap clash
restore start files
check 'so is a folder in place of a file' "$(said .state) $(said .message)" '~wp-content/uploads/old-2.txt is a file in the backup and a folder on the site now'
is 'refused again' clash clash
check 'and nothing of it is left on the site' "$(leftover)" ''
rm -r "$U/old-2.txt"; mv "$WORK/old-2.txt" "$U/old-2.txt"; snap damaged

restore start everything; state 'restored' ready
is restored damaged want open; open restored "$OPEN"
check 'restored: a folder that came since is there only for what was left out, and what refuses everybody' "$(cd "$A" && find . -type f | LC_ALL=C sort | paste -sd' ') $([[ -e $CONTENT/plugins/gone ]] && echo there)" './.htaccess ./data/.htaccess ./data/deep/Dump.ZIP ./data/deep/index.php '
check 'restored: it says what did not come back' "$(said '[.left_out.files, .left_out.gone]')" "[$N,1]"
check 'restored: the site answers' "$(code "$SITE/")" 200
restore undo; state undone undone
is undone damaged damaged; open undone '[]'
restore start files; restore keep; state kept kept
is kept damaged want; open kept "$OPEN"

# --- One more arrives while the restore is sent, in a folder that would go as a whole
again() { rs_damage; rm -f "$U/cmrs/turned"; mkdir -p "$CONTENT/plugins/gone/x"; echo '<?php // evil' >"$CONTENT/plugins/gone/x/y.php"; printf 'Deny from all\n' >"$CONTENT/plugins/gone/x/.htaccess"; guard w-late 'SetHandler application/x-httpd-php'; head -c 40000000 /dev/urandom >"$U/cmrs/2026/more.bin"; }
head -c 60000000 /dev/urandom >"$U/slow.bin"; R=$(app leave-out all '{"types":["zip"],"folders":["wp-content/uploads/old"]}'); R=$(app back-up "$SITE" | tail -1); state 'the next backup' complete
snap original
again; rm "$U/slow.bin"; snap damaged; want
"$ACCEPTANCE" restore "$SITE" start files >"$RUN" 2>&1 & job=$!
until compgen -G "$CONTENT/wpshq-restore-*/[0-9]*" >/dev/null || ! kill -0 "$job" 2>/dev/null; do sleep 0.01; done
echo late >"$CONTENT/plugins/gone/x/late.zip"; wait "$job"; R=$(tail -1 "$RUN"); state 'one that arrives while it is sent' ready
left >"$WORK/late.left"; check 'it is there' "$(grep -c late.zip "$WORK/late.left")" 1
cp "$WORK/late.left" "$WORK/expected.left"; check 'and nothing else changed among them' "$(diff -a "$WORK/damaged.left" "$WORK/expected.left" | grep -c '^[<>]')" 1
is 'late' expected want open; open late '["wp-content/uploads/w-late"]'
restore undo; is 'late, undone' expected damaged
snap damaged; want

# --- The app is killed in the switch, and goes on or back
for i in $(seq "${KILLS:-3}"); do
    : >"$RUN"; "$ACCEPTANCE" restore "$SITE" start files >"$RUN" 2>&1 & job=$!
    until [[ -e $SITE_ROOT/.maintenance ]] || ! kill -0 "$job" 2>/dev/null; do sleep 0.002; done
    sleep "0.0$((i * 3))"; kill -KILL "$job" 2>/dev/null; wait "$job" 2>/dev/null
    restore continue; check "killed $i: it goes on" "$(said .state)" '"ready"'
    is "killed $i, continued" damaged want open; open "killed $i, continued" '["wp-content/uploads/w-late"]'
    restore undo; is "killed $i, undone" damaged damaged
done

# --- Through a file: the site has a page of its own for everybody
echo '<?php http_response_code( 500 ); exit;' >"$SITE_ROOT/index.php"; snap damaged; want
GONE=$(comm -23 <(LC_ALL=C cut -c35- "$WORK/original.left" | LC_ALL=C sort) <(LC_ALL=C cut -c35- "$WORK/damaged.left" | LC_ALL=C sort) | wc -l)
hand files; echo "through a file: $(head -1 "$RUN")"
check 'through a file: what is not on the site any more is counted' "$(grep '"others"' "$RUN" | tail -1 | jq -c '[.left_out.files, .left_out.gone]')" "[$(wc -l <"$WORK/original.left"),$GONE]"
state 'through a file' ready
is 'through a file' damaged want open; open 'through a file' '["wp-content/uploads/w-late"]'
hand undo; is 'through a file, undone' damaged damaged
hand files; hand keep; state 'through a file, kept' kept
is 'through a file, kept' damaged want

# --- And when nothing is there any more
chmod -R u+rwX "$SITE_ROOT"; find "$SITE_ROOT" -mindepth 1 -delete; snap damaged
hand files; N=$(wc -l <"$WORK/original.left")
check 'an emptied site: none of them comes back, and that is said before' "$(grep '"others"' "$RUN" | tail -1 | jq -c '[.left_out.files, .left_out.gone]')" "[$N,$N]"
state 'an emptied site' ready
is 'an emptied site' damaged original open; open 'an emptied site' '[]'
check 'an emptied site: and after' "$(said '[.left_out.files, .left_out.gone]')" "[$N,$N]"
check 'an emptied site: it answers' "$(code "$SITE/")" 200
hand keep; state 'an emptied site, kept' kept
check 'nothing of the restores is left' "$(leftover)" ''

# --- The plugins are somewhere else now, with a link in their place. Last, because PHP remembers where a folder was
echo x >"$CONTENT/plugins/proof/demo.zip"; mv "$CONTENT/plugins" "$PROOF_DIR/elsewhere"; ln -s "$PROOF_DIR/elsewhere" "$CONTENT/plugins"
restore start files
check 'plugins that were moved are said, and nothing is done' "$(said .state) $(said .message)" '~wp-content/plugins is in another place on the server now than in the backup'
check 'and what was left out is still on the site' "$(cat "$CONTENT/plugins/proof/demo.zip") $(leftover)" 'x '
rm "$CONTENT/plugins"; mv "$PROOF_DIR/elsewhere" "$CONTENT/plugins"

app remove "$SITE" >/dev/null 2>&1
rs_clean; rm -rf "${U:?}"/{old,shop,w-*} "${CONTENT:?}/plugins/proof" "${CONTENT:?}/plugins/after"; backup_done
