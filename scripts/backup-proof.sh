#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The proof of a backup: a throwaway WordPress on MariaDB is backed up by the app's own code, also killed ten times
# on the way, and after its log of the tools was read, then rebuilt from the backup folder and the recovery key alone, and compared with the original byte for byte.
# The same without the app, by scripts/unpack-backup.php. Then one on its schedule, and the folder opened on another computer (a second data folder) with nothing but the key.
#
#   cargo build --release -p monks-core --example acceptance
#   PLUGIN=<checkout of the plugin> ACCEPTANCE=<target>/release/examples/acceptance scripts/backup-proof.sh
#
# The plugin's tests/mcp/ci.sh makes the site and stops it; this removes it. CM_MARIADB: the folder with bin/mariadbd (/usr).
# PROOF_MB: what the uploads hold that packing can't make smaller (300). KILLS: how often the app is killed at random (10).
# UNPACK_PHP: a PHP with sodium, when the one that runs the site has none.
# Linux only: the full disk is a small one in memory, in a namespace of its own. The keychain is left alone.
# shellcheck disable=SC1091,SC2016 # the plugin's files are elsewhere, and PHP and another bash are quoted on purpose
set -u
if [[ -z ${PROOF_INSIDE:-} ]]; then
    : "${PLUGIN:?the checkout of the plugin}" "${ACCEPTANCE:?the built acceptance example}"
    PLUGIN=$(realpath "$PLUGIN") ACCEPTANCE=$(realpath "$ACCEPTANCE") PROOF_INSIDE=1 PROOF_DIR=$(mktemp -d)
    UNPACK=$(realpath "$(dirname "${BASH_SOURCE[0]}")/unpack-backup.php")
    UNPACK_PHP=${UNPACK_PHP:-php}
    "$UNPACK_PHP" -m | grep -qx sodium || { echo "$UNPACK_PHP has no sodium: set UNPACK_PHP to one that has"; exit 1; }
    export UNPACK UNPACK_PHP PLUGIN ACCEPTANCE PROOF_INSIDE PROOF_DIR CM_DB=mariadb CM_SITE_ROOT=$PROOF_DIR/site
    me=$(realpath --relative-to="$PLUGIN/tests/mcp" "${BASH_SOURCE[0]}")
    mkdir "$CM_SITE_ROOT"
    trap 'chmod -R u+rwX "$PROOF_DIR"; rm -rf "$PROOF_DIR"' EXIT
    bash "$PLUGIN/tests/mcp/ci.sh" "${me%.sh}"
    exit
fi
[[ ${CM_SITE:-} =~ ^http://127\.0\.0\.1:[0-9]+$ ]] || { echo "refused: ${CM_SITE:-no site} is not on this computer"; exit 1; }
. "$PLUGIN/tests/mcp/lib.sh"
. "$PLUGIN/tests/mcp/backup-lib.sh"
export MONKS_WP=$CM_WP
CONTENT=$SITE_ROOT/wp-content
U=$CONTENT/uploads/proof
(cd "$SITE_ROOT" && $WP_CMD config set DISABLE_WP_CRON true --raw --quiet)

# app HOME args...: the app's own code with its data in a folder of its own.
app() { local h=$PROOF_DIR/$1; shift; mkdir -p "$h"; MONKS_HOME=$h MONKS_KEY_FILE=$h.key "$ACCEPTANCE" "$@"; }
# gate RUN MOST: how many answers with content the site gives in all. given: how many it gave.
gate() { echo "$1 $2" >"$PROOF_DIR/gate.new"; mv "$PROOF_DIR/gate.new" "$PROOF_DIR/gate"; [[ $1 == 1 || $1 == start ]] && echo 0 >"$PROOF_DIR/given"; return 0; }
given() { cat "$PROOF_DIR/given" 2>/dev/null || echo 0; }
gate start 999999999
add() { app "$1" connect-oauth "$SITE" "$SITE_ROOT" 2>&1 | grep -q '^added' || { echo "FAIL $1 could not connect"; exit 1; }; }
last() { tail -1 | jq -c "$1"; }
short='{state, files, tables, rows, mb: (.bytes/1048576|floor), new_mb: (.new_bytes/1048576*10|floor/10), disk_mb: ((.on_disk // 0)/1048576|floor), seconds, peak_mb, message}'

# --- A site with something in it
fixtures
wpe 'foreach (range(1, 60) as $i) { $p = wp_insert_post(["post_title" => "Proof 🎉 $i", "post_content" => str_repeat("日本 \"q\" \\\\ é\n", 400), "post_status" => "publish"]); add_post_meta($p, "_proof", ["a" => "ü", "n" => $i]); wp_insert_comment(["comment_post_ID" => $p, "comment_content" => "c\u{2019}est $i"]); }' >/dev/null
sql "CREATE TABLE wp_proof_log (id bigint unsigned NOT NULL AUTO_INCREMENT PRIMARY KEY, at datetime NOT NULL, body text) AS SELECT seq id, '2026-01-02 03:04:05' + INTERVAL seq SECOND at, REPEAT(MD5(seq), 40) body FROM seq_1_to_60000"
mkdir -p "$U/deep/er" "$CONTENT/cache"
MB=${PROOF_MB:-300}
head -c "$((MB * 1048576 / 2))" /dev/urandom >"$U/big.bin"
for i in $(seq "$((MB / 2))"); do head -c 1048576 /dev/urandom >"$U/deep/$i.jpg"; done
head -c 12000000 /dev/zero >"$U/zeros.bin"; : >"$U/empty"
printf x >"$U/"$'bad\xff.txt'; printf x >"$U/deep/er/ünï \"'&.txt"; mkdir -m 710 "$U/deep/nothing"; printf x >"$CONTENT/cache/left-out"; ln -s big.bin "$U/link"
chmod 600 "$U/empty"; touch -d '2001-02-03 04:05:06' "$U/empty"
# Counts the answers with files or rows in them, and holds the ones after the gate back. Notes the first one asked for when
# the log of the tools was done. In the backup like any other file.
mkdir -p "$CONTENT/mu-plugins"
cat >"$CONTENT/mu-plugins/proof-gate.php" <<PHP
<?php
\$proof = '$PROOF_DIR/';
\$asked = (string) file_get_contents( 'php://input' );
if ( preg_match( '/"name":"backup-read-(files|rows)"/', \$asked, \$tool ) ) {
	\$run = strtok( file_get_contents( \$proof . 'gate' ), ' ' );
	for ( ;; ) {
		list( \$now, \$most ) = explode( ' ', file_get_contents( \$proof . 'gate' ) );
		if ( \$now !== \$run ) {
			exit; // The app that asked was killed.
		}
		\$given = (int) file_get_contents( \$proof . 'given' );
		if ( \$given < (int) \$most ) {
			break;
		}
		usleep( 10000 );
	}
	file_put_contents( \$proof . 'given', \$given + 1 );
	if ( 'rows' === \$tool[1] && ! str_contains( \$asked, '"wp_cm_ai_log"' ) && ! file_exists( \$proof . 'logged' ) ) {
		file_put_contents( \$proof . 'logged', \$given + 1 );
	}
}
PHP
curl -s "$SITE/" >/dev/null

# --- The rebuilt site against the original
cat >"$PROOF_DIR/tree.py" <<'PY'
# Every difference between two folders: names, bytes, mode, time; folders by name and mode. Links are not backed up.
import hashlib, os, stat, sys
def tree(root):
    out, root = {}, root.encode()
    for at, _, files in os.walk(root):
        if at != root and not any(p in at + b"/" for p in (b"/wp-content/cache/", b"/wp-content/upgrade/", b"/wpshq-kept-")):
            out[os.path.relpath(at, root) + b"/"] = os.lstat(at).st_mode & 0o7777
        for f in files:
            p = os.path.join(at, f); s = os.lstat(p)
            if stat.S_ISREG(s.st_mode):
                with open(p, "rb") as h:
                    out[os.path.relpath(p, root)] = (hashlib.file_digest(h, "sha256").hexdigest(), s.st_mode & 0o7777, int(s.st_mtime))
    return out
a, b = tree(sys.argv[1]), tree(sys.argv[2])
print(len(b) > 3000, sorted(set(a) - set(b)), sorted(set(b) - set(a)), [k for k in a if k in b and a[k] != b[k]])
PY
cat >"$PROOF_DIR/home.php" <<'PHP'
<?php // The home page of the copy without a web server.
$_SERVER = array( 'HTTP_HOST' => $argv[2], 'SERVER_NAME' => '127.0.0.1', 'SERVER_PORT' => explode( ':', $argv[2] )[1], 'REQUEST_URI' => '/', 'REQUEST_METHOD' => 'GET', 'SERVER_PROTOCOL' => 'HTTP/1.1', 'SCRIPT_NAME' => '/index.php', 'PHP_SELF' => '/index.php', 'REMOTE_ADDR' => '127.0.0.1', 'SCRIPT_FILENAME' => $argv[1] . '/index.php' ) + $_SERVER;
chdir( $argv[1] );
require $argv[1] . '/index.php';
global $wpdb;
fwrite( STDERR, $wpdb->dbname . ' ' . http_response_code() );
PHP
# compare_log COPY: the table every backup-start writes into, so one that went on after the table was read left the site with
# more. Each row by the bytes of its values: how many the copy has, how many of those the site doesn't have or has otherwise,
# how many more the site has, and how many of those are something else or not newer. Then whether the structure is the same.
compare_log() {
    local t=wp_cm_ai_log cols
    cols=$(mariadb_sql -N -B -r -e "SET SESSION group_concat_max_len=1000000; SELECT GROUP_CONCAT(CONCAT('SHA2(CONCAT(\`', COLUMN_NAME, '\`), 256)') ORDER BY ORDINAL_POSITION) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA='wp' AND TABLE_NAME='$t'")
    mariadb_sql -N -B -e "SET @last = (SELECT MAX(id) FROM \`$1\`.$t); SELECT CONCAT_WS(' ', (SELECT COUNT(*) FROM \`$1\`.$t),
        (SELECT COUNT(*) FROM (SELECT $cols FROM \`$1\`.$t EXCEPT ALL SELECT $cols FROM wp.$t) x),
        (SELECT COUNT(*) FROM wp.$t) - (SELECT COUNT(*) FROM \`$1\`.$t),
        (SELECT COUNT(*) FROM wp.$t w WHERE NOT EXISTS (SELECT 1 FROM \`$1\`.$t c WHERE c.id = w.id) AND NOT (w.id > @last AND BINARY w.ability = 'classic-monks/backup-start')))" 2>&1
    cmp <(structure wp $t | sed -E 's/ AUTO_INCREMENT=[0-9]+//') <(structure "$1" $t | sed -E 's/ AUTO_INCREMENT=[0-9]+//') 2>&1 && echo same
}
# unpack FOLDER OUT [KEY FILE]: what somebody without the app does, with the first site and the newest backup.
unpack() { printf '1\n1\n' | env -u PHP_INI_SCAN_DIR "$UNPACK_PHP" "$UNPACK" "$1" "$2" --key-file "${3:-$PROOF_DIR/words}" 2>&1; }
# same WHAT FOLDER HOME [unpack]: the newest backup in FOLDER, opened with the recovery key alone, is the site as it is now.
same() {
    local out=$PROOF_DIR/copy left n log
    app "$3" recovery-key "$PROOF_DIR/words" >/dev/null
    if [[ -n ${4:-} ]]; then
        echo "  unpacked: $(unpack "$2" "$out" | grep '^Done')"
        mv "$out/files" "$out/wordpress"; mv "$out/database.sql" "$out/db.sql"
    else
        echo "  rebuilt: $("$ACCEPTANCE" rebuild "$2" "$PROOF_DIR/words" "$out")"
    fi
    rm -f "$PROOF_DIR/words"
    left=$(cd "$SITE_ROOT" && find . -name debug.log -o -path './wp-content/upgrade/*' -type f -o -path './wp-content/wpshq-kept-*' -type f | sed "s#^\./#b'#; s#\$#'#" | cat - <(echo "b'wp-content/cache/left-out'") | sort | paste -sd, | sed 's/,/, /g')
    check "$1: every file and folder, byte for byte, with mode and time" "$(python3 "$PROOF_DIR/tree.py" "$SITE_ROOT" "$out/wordpress")" "True [$left] [] []"
    check "$1: the SQL loads without a word" "$(load wp_copy "$out/db.sql")" ''
    n=$(sql "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA='wp'")
    check "$1: every table, by structure, checksum and row by row" "$(BUT='wp_cm_mcp_oauth_tokens wp_cm_ai_log' compare_db wp_copy)" "$((n - 2)) tables"
    log=$(compare_log wp_copy | paste -sd' '); MORE=$(cut -d' ' -f3 <<<"$log")
    echo "  the log of the tools (in the copy, not on the site, more on the site, of those others): $log"
    check "$1: the log of the tools, and the site has only later backup-starts more" "$(sed -E 's/^[1-9][0-9]* 0 [0-9]+ 0 same$/yes/' <<<"$log")" yes
    check "$1: the apps' sign-ins did not come along" "$(mariadb_sql -N wp_copy -e 'SELECT COUNT(*) FROM wp_cm_mcp_oauth_tokens')" 0
    sed -i -E "s/(DB_NAME', *)'wp'/\\1'wp_copy'/" "$out/wordpress/wp-config.php"
    php -d display_errors=stderr "$PROOF_DIR/home.php" "$out/wordpress" "${SITE#http://}" >"$PROOF_DIR/copy.html" 2>"$PROOF_DIR/copy.err"
    check "$1: WordPress runs on the copy" "$(cat "$PROOF_DIR/copy.err")" '~wp_copy'
    check "$1: its home page is the same" "$(cmp <(curl -s "$SITE/") "$PROOF_DIR/copy.html" 2>&1)" ''
    check "$1: with the newest post on it" "$(cat "$PROOF_DIR/copy.html")" '~Proof 🎉 60'
    chmod -R u+rwX "$out"; rm -rf "$out"
}

# --- One without a break, then one with little new
check 'a site elsewhere is refused' "$(app a back-up https://example.com 2>&1)" '~is not on this computer'
add a
R=$(app a back-up "$SITE" "$PROOF_DIR/A"); echo "unbroken: $(last "$short" <<<"$R")"
check 'the backup is complete' "$(last .state <<<"$R")" '"complete"'
check 'and says what is not in it' "$(last '[.notes[].title]' <<<"$R")" '~Links to other places'
echo "  notes: $(last '[.notes[] | "\(.level): \(.title) (\(.names|length))"]' <<<"$R")"
WHOLE=$(given) LOGGED=$(cat "$PROOF_DIR/logged")
same unbroken "$PROOF_DIR/A" a
same 'without the app' "$PROOF_DIR/A" a unpack

# --- What the program without the app refuses: it names what is wrong, and never says it is done
app a recovery-key "$PROOF_DIR/words" >/dev/null
tr 0-9A-F 1-9A-F0 <"$PROOF_DIR/words" >"$PROOF_DIR/wrong"
check 'unpack: a slip in the key' "$(unpack "$PROOF_DIR/A" "$PROOF_DIR/copy" "$PROOF_DIR/wrong")" "~isn't right"
# Another key, made from what docs/restore-by-hand.md says about them.
python3 - >"$PROOF_DIR/other" <<'PY'
import hashlib, os
key = os.urandom(32)
bits = int.from_bytes(key, "big") << 4 | hashlib.sha256(b"wpshq recovery key" + key).digest()[0] >> 4
print("".join("0123456789ABCDEFGHJKMNPQRSTVWXYZ"[bits >> 5 * i & 31] for i in range(51, -1, -1)))
PY
check 'unpack: the key of other backups' "$(unpack "$PROOF_DIR/A" "$PROOF_DIR/copy" "$PROOF_DIR/other")" '~made with another key'
check 'unpack: neither writes anything' "$(ls -A "$PROOF_DIR/copy" 2>&1)" '~No such file'
mkdir "$PROOF_DIR/full"; echo mine >"$PROOF_DIR/full/mine"
check 'unpack: a folder with something in it' "$(unpack "$PROOF_DIR/A" "$PROOF_DIR/full") $(ls "$PROOF_DIR/full")" '~has to be an empty folder'
cp -r "$PROOF_DIR/A" "$PROOF_DIR/flipped"
pack=$(find "$PROOF_DIR/flipped" -name '*.pack' | sort | head -1)
printf '%b' "\\x$(printf %02x $((0x$(od -An -tx1 -j 5000 -N 1 "$pack" | tr -d ' ') ^ 1)))" | dd of="$pack" bs=1 seek=5000 conv=notrunc status=none
R=$(unpack "$PROOF_DIR/flipped" "$PROOF_DIR/copy"); echo "  $(grep damaged <<<"$R")"
check 'unpack: one flipped byte is found, and where' "$(grep -c '^Done' <<<"$R") $R" "~$(basename "$pack") is damaged at byte"
check 'unpack: and the rest is not called whole' "$(grep -c '^Done' <<<"$R")$(grep -o 'is not whole' <<<"$R")" '0is not whole'
rm -rf "$PROOF_DIR/copy" "$PROOF_DIR/flipped" "$PROOF_DIR/full"
rm -f "$PROOF_DIR/words" "$PROOF_DIR/wrong" "$PROOF_DIR/other"
env -u PHP_INI_SCAN_DIR "$UNPACK_PHP" "$(dirname "$UNPACK")/unpack-backup.test.php" | sed 's/^/  /'
check 'unpack: names and tables of an attacker' "${PIPESTATUS[0]}" 0
printf more >>"$U/deep/1.jpg"; rm "$U/deep/2.jpg"; sql "UPDATE wp_posts SET post_content = CONCAT(post_content, '!') WHERE post_title LIKE 'Proof%7'; DELETE FROM wp_proof_log WHERE id % 1000 = 0"
R=$(app a back-up "$SITE"); echo "second: $(last "$short" <<<"$R")"
same second "$PROOF_DIR/A" a
echo "checked: $(app a check-backup "$SITE" | last '{state, damaged, message, seconds, peak_mb}')"

# --- On its schedule: nothing before its hour, one at its hour, not a second one. Then only that day's is kept.
# shortcut: 23 hours on is still the same day between 0:00 and 1:00, so not then.
lists() { find "$PROOF_DIR/$1" -name '*.list' | wc -l; }
R=$(app a plan-backups "$SITE" "$(date -d '22 hours' +%-H)" 1); echo "schedule: $(last . <<<"$R")"
check 'before its hour nothing is backed up' "$(app a run-schedule "$SITE" | tail -1) $(lists A)" 'none was due 2'
sql "UPDATE wp_posts SET post_content = CONCAT(post_content, '?') WHERE post_title LIKE 'Proof%3'"; rm "$U/deep/3.jpg"
R=$(MONKS_CLOCK_AHEAD=23 app a run-schedule "$SITE"); echo "scheduled: $(last "$short" <<<"$R")"
check 'at its hour it is backed up' "$(last '[.state, .why, .odd_clock]' <<<"$R")" '["complete","schedule",false]'
check 'and only once' "$(MONKS_CLOCK_AHEAD=23 app a run-schedule "$SITE" | tail -1)" 'none was due'
check 'the two of the day before are gone, with one day to keep' "$(lists A)" 1
same scheduled "$PROOF_DIR/A" a

# --- Another computer: a data folder of its own, the backup folder and the recovery key, nothing else
app a recovery-key "$PROOF_DIR/words" >/dev/null
before=$(cd "$PROOF_DIR/A" && find . -printf '%p %s %T@ %m\n' | sort | sha256sum)
R=$(app d open-folder "$PROOF_DIR/A" "$PROOF_DIR/words"); echo "seen: $(last '[.sites[] | {opens, backups: (.backups|length)}]' <<<"$R")"
check 'another computer sees the backup with the key alone' "$(last '[.mine, .unreadable, (.sites[] | .opens, (.backups|length))]' <<<"$R")" '[false,0,true,1]'
check 'and changes nothing by looking' "$(cd "$PROOF_DIR/A" && find . -printf '%p %s %T@ %m\n' | sort | sha256sum)" "$before"
tr 0-9A-F 1-9A-F0 <"$PROOF_DIR/words" >"$PROOF_DIR/wrong"
check 'a wrong key opens nothing' "$(app d open-folder "$PROOF_DIR/A" "$PROOF_DIR/wrong" 2>&1)" "~key"
check 'and changes nothing either' "$(cd "$PROOF_DIR/A" && find . -printf '%p %s %T@ %m\n' | sort | sha256sum)" "$before"
check 'it takes the folder over' "$(app d open-folder "$PROOF_DIR/A" "$PROOF_DIR/words" take | last .backups)" 1
rm -f "$PROOF_DIR/words" "$PROOF_DIR/wrong"
same 'on the other computer' "$PROOF_DIR/A" d
add d
printf more >>"$U/deep/4.jpg"
R=$(app d back-up "$SITE"); echo "the other computer goes on: $(last "$short" <<<"$R")"
check 'and only copies what is new' "$(last '[.state, .new_bytes < .bytes / 4]' <<<"$R")" '["complete",true]'
same 'its own next one' "$PROOF_DIR/A" d

# --- Killed again and again. The site counts what it handed out and hands out no more than the next kill needs, so a fast
# computer can't be done before the last one.
# killed HOME FOLDER ANSWER...: a backup killed at each of these answers, then left to its end. The next one may need fewer
# answers than the unbroken one and be done before a kill. Such a kill is none: all of them are tried again on a new backup,
# each as far into the answers this one took. Only a backup that is complete was too fast; one that ends otherwise has failed.
HOMES=(a b c d e)
killed() {
    local home=$1 to=$PROOF_DIR/$2 whole=$WHOLE i n at job pid ended state late R try
    shift 2
    for try in 1 2 3 4; do
        add "$home"
        kills "$@"
        [[ -n $late ]] || break
        echo "  kill $i of $# came too late: the backup was done after $late of $whole answers. Again from the start"
        [[ $try != 4 ]] || break
        local all=("$@"); set --
        for at in "${all[@]}"; do set -- "$@" "$((1 + at * late / (whole + 1)))"; done
        rm -rf "$to"; whole=$late home=$home$try to=$to$try; HOMES+=("$home")
    done
    gate open 999999999
    R=$(app "$home" back-up "$SITE"); echo "after $n kills: $(last "$short" <<<"$R")"
    check 'it was killed that often' "$n" $#
    check 'killed on the way it still ends complete' "$(last .state <<<"$R")" '"complete"'
    check 'nothing half-done stays in the folder' "$(find "$to" -name '*.progress' -o -name '*.part' -o -name '*.tmp')" ''
    same "after $n kills" "$to" "$home"
    echo "  same content twice? $(du -sm "$to" | cut -f1) MB, unbroken $(du -sm "$PROOF_DIR/A" | cut -f1) MB with two backups"
}
# kills ANSWER...: for killed, which has the variables. n: how many landed. late: after how many answers it was done before one.
kills() {
    i=0 n=0 late=''
    for at in "$@"; do
        i=$((i + 1))
        gate "$i" "$at"
        app "$home" back-up "$SITE" "$to" >"$PROOF_DIR/run" 2>&1 & job=$!
        for _ in $(seq 6000); do
            [[ $(given) -ge $at ]] && break
            kill -0 "$job" 2>/dev/null || break
            sleep 0.01
        done
        # Now it works on that answer, or waits for the next.
        sleep "$(awk -v r="$RANDOM" 'BEGIN { printf "%.3f", 0.15 * r / 32768 }')"
        pid=$(pgrep -P "$job" -f "$ACCEPTANCE" || echo "$job")
        # shellcheck disable=SC2086 # may be several
        kill -KILL $pid 2>/dev/null
        wait "$job" 2>/dev/null; ended=$?
        # Killed, and it hadn't said that it is done: otherwise it ended by itself.
        state=$(grep '"state"' "$PROOF_DIR/run" | last .state)
        if [[ ${state:-$ended} != '"complete"' && ${state:-$ended} != 137 ]]; then
            cat "$PROOF_DIR/run"; check "it still ran at kill $i" "no, it ended by itself: ${state:-$ended}" yes; return
        fi
        # The list is the last thing a backup writes.
        if [[ -n $state || -n $(find "$to" -name '*.list' -print -quit) ]]; then late=$(given); return; fi
        n=$((n + 1))
        echo "  killed $i at answer $at of $whole: $(du -sm "$to" | cut -f1) MB in the folder"
    done
}
echo "  the unbroken one took $WHOLE answers with content"
# Each a random way into its own tenth, up to 95 %: what comes after the last answer is short.
mapfile -t WAYS < <(for i in $(seq "${KILLS:-10}"); do awk -v whole="$WHOLE" -v n="${KILLS:-10}" -v i="$i" -v r="$RANDOM" 'BEGIN { print 1 + int(0.95 * whole * (i - 1 + r / 32768) / n) }'; done)
killed b B "${WAYS[@]}"
# The last at 80 and 85 %, or later when the log of the tools isn't read by then: each kill can cost an answer.
echo "  the log of the tools was read before answer $LOGGED"
LAST=$((WHOLE * 85 / 100)); ((LAST > LOGGED + 4)) || LAST=$((LOGGED + 5))
killed e E $((WHOLE * 40 / 100)) $((WHOLE * 80 / 100)) "$LAST"
check 'and it went on after the log was read' "$((MORE > 0))" 1

# --- A full disk, then a folder that goes away
add c
export -f app; export PROOF_DIR ACCEPTANCE SITE
small() { # NAME SIZE [SMALLER]: back up onto a new disk of that size, which others fill up on the way down to SMALLER.
    mkdir "$PROOF_DIR/$1"
    unshare -rm bash -c 'at=$PROOF_DIR/$1; mount -t tmpfs -o size=$2 tmpfs "$at"; app c back-up "$SITE" "$at" & job=$!
        if [[ -n ${3:-} ]]; then
            while kill -0 $job && (($(du -sm "$at" | cut -f1) < 40)); do sleep 0.2; done
            mount -o "remount,size=$3" tmpfs "$at"
        fi
        wait $job; df -m "$at" | tail -1 >&2' - "$@" 2>"$PROOF_DIR/df"
}
R=$(small small 240m); echo "small disk: $(last '{state, message}' <<<"$R")"
check 'a disk that is too small is said before anything is read' "$(last '.state + ": " + .message' <<<"$R")" '~This backup needs up to'
R=$(small filling 2g 200m); echo "full disk: $(last '{state, message}' <<<"$R"); $(awk 'END { print $4 }' "$PROOF_DIR/df") MB left on it"
check 'a disk that fills up is a failure in words' "$(last '.state + ": " + .message' <<<"$R")" '~is full'
app c back-up "$SITE" "$PROOF_DIR/C" >"$PROOF_DIR/run" 2>&1 & job=$!
sleep 3; mv "$PROOF_DIR/C" "$PROOF_DIR/away"; wait "$job"
echo "folder gone: $(last '{state, message}' <"$PROOF_DIR/run")"
check 'a folder that goes away is a failure in words' "$(last '.state + ": " + .message' <"$PROOF_DIR/run")" '~failed: '
check 'nothing is made in its place' "$(ls "$PROOF_DIR/C" 2>&1)" '~No such file'
mv "$PROOF_DIR/away" "$PROOF_DIR/C"
R=$(app c back-up "$SITE"); echo "folder back: $(last "$short" <<<"$R")"
same 'after the folder came back' "$PROOF_DIR/C" c

# --- The clock a year on, then right again: nothing is deleted
app c plan-backups "$SITE" 0 1 >/dev/null
R=$(MONKS_CLOCK_AHEAD=8784 app c run-schedule "$SITE"); echo "a year on: $(last "$short" <<<"$R")"
check 'with the clock a year on it is backed up, marked, and nothing goes' "$(last '[.state, .odd_clock]' <<<"$R") $(lists C)" '["complete",true] 2'
R=$(app c run-schedule "$SITE"); echo "and back: $(last "$short" <<<"$R")"
check 'with the clock right again nothing whole goes either' "$(lists C)" 3

check 'the recovery key is in no log' "$(grep -rlE '[0-9A-Z]{4}(-[0-9A-Z]{4}){12}' "${HOMES[@]/#/$PROOF_DIR/}" "$SITE_ROOT/wp-content/debug.log" 2>/dev/null)" ''
for h in "${HOMES[@]}"; do app "$h" remove "$SITE" >/dev/null; done
mariadb_sql -e 'DROP DATABASE IF EXISTS wp_copy'
backup_done
