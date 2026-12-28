#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The proof of a restore: a throwaway WordPress is backed up by the app's own code, changed and damaged in many ways, restored,
# and compared with what it was: every file, folder and link, every table and row. Then undone, and compared with the damaged
# one. Then the app is killed at random moments of all of it, and goes on or puts everything back.
#
#   cargo build --release -p monks-core --example acceptance
#   PLUGIN=<checkout of the plugin> ACCEPTANCE=<target>/release/examples/acceptance scripts/restore-proof.sh
#
# The plugin's tests/mcp/ci.sh makes the site and stops it; this removes it. CM_DB=mysql: on MySQL 8.4 instead of MariaDB.
# CM_PHP_INI="-d memory_limit=64M -d max_execution_time=30": on a small host. PROOF_MB: of uploads (60).
# KILLS: how often the app is killed anywhere (8), and as often again in the switch, half of those in the undo too.
# PHP itself being killed is proven by the plugin's restore-kill suite, before every single change of the switch.
# shellcheck disable=SC1091 # the plugin's files are elsewhere
set -u
if [[ -z ${PROOF_INSIDE:-} ]]; then
    : "${PLUGIN:?the checkout of the plugin}" "${ACCEPTANCE:?the built acceptance example}"
    PLUGIN=$(realpath "$PLUGIN") ACCEPTANCE=$(realpath "$ACCEPTANCE") PROOF_INSIDE=1 PROOF_DIR=$(mktemp -d)
    export PLUGIN ACCEPTANCE PROOF_INSIDE PROOF_DIR CM_DB=${CM_DB:-mariadb} CM_SITE_ROOT=$PROOF_DIR/site
    me=$(realpath --relative-to="$PLUGIN/tests/mcp" "${BASH_SOURCE[0]}")
    mkdir "$CM_SITE_ROOT"
    trap 'chmod -R u+rwX "${PROOF_DIR:?}"; rm -rf "${PROOF_DIR:?}"' EXIT
    bash "$PLUGIN/tests/mcp/ci.sh" "${me%.sh}"
    exit
fi
[[ ${CM_SITE:-} =~ ^http://127\.0\.0\.1:[0-9]+$ ]] || { echo "refused: ${CM_SITE:-no site} is not on this computer"; exit 1; }
. "$PLUGIN/tests/mcp/lib.sh"
. "$PLUGIN/tests/mcp/backup-lib.sh"
. "$PLUGIN/tests/mcp/restore-lib.sh"
export MONKS_WP=$CM_WP MONKS_HOME=$PROOF_DIR/home MONKS_KEY_FILE=$PROOF_DIR/key
RUN=$PROOF_DIR/run

app() { "$ACCEPTANCE" "$@" 2>&1; }
restore() { app restore "$SITE" "$@" | tail -1; }
said() { jq -c "$1" <<<"$R" 2>/dev/null || echo "$R"; }
# What differs, but for the tables that every request or the app's own tools write into; `rows` looks into two of those.
differs() { rs differs "$WORK/$1" "$WORK/$2" | jq -r '[.[] | select(test("^(structure: )?wp_(cm_ai_log|cm_mcp_oauth_tokens|options|usermeta)$") | not)] | join(" ")'; diff "$WORK/$1.rows" "$WORK/$2.rows"; }
rows() {
    sql "SELECT option_name, MD5(option_value) FROM wp_options WHERE option_name NOT LIKE '%\\_transient\\_%' AND option_name NOT LIKE 'cm\\_ai\\_%' AND option_name NOT LIKE 'cm\\_mcp\\_%' AND option_name NOT LIKE 'wpshq\\_%' AND option_name <> 'cron' ORDER BY 1"
    sql "SELECT user_id, meta_key, MD5(meta_value) FROM wp_usermeta WHERE meta_key NOT LIKE 'cm\\_mcp\\_%' AND meta_key <> 'session_tokens' ORDER BY 1, 2, 3"
}
# The first visit clears the caches of the other database.
snap() { curl -s "$SITE/" >/dev/null; rs snapshot "$SITE_ROOT" "$WORK/$1" >/dev/null; rows >"$WORK/$1.rows"; }
leftover() { find "$SITE_ROOT" -name 'wpshq-restore-*' -o -name .maintenance; sql 'SHOW TABLES' | grep wpshq; }
# What the .user.ini and the .htaccess of the damaged site name: PHP may remember them, so it stays until the restore is kept.
NAMED='cm-new-waf.php wp-content/cm-waf-log wp-content/cm-waf-log/run.php'
is() { # WHAT SNAPSHOT [open]: the site is exactly as in it, it answers, and unless the restore is open nothing is left of it
    snap now
    check "$1: every file, folder, link, table and row" "$(differs "$2" now)" "${3:+$NAMED}"
    check "$1: the site answers ${3:-and nothing is left}" "$(code "$SITE/") $(if [[ -n ${3:-} ]]; then ls "$SITE_ROOT/.maintenance" 2>/dev/null; else leftover; fi)" '200 '
}

# --- The site on the day of the backup
rs_site
U=$CONTENT/uploads/proof; mkdir -p "$U/deep"
MB=${PROOF_MB:-60}
head -c "$((MB * 1048576 / 2))" /dev/urandom >"$U/big.bin"
for i in $(seq "$((MB / 2))"); do head -c 1048576 /dev/urandom >"$U/deep/$i.jpg"; done
sql "CREATE TABLE wp_proof_log (id bigint unsigned NOT NULL AUTO_INCREMENT PRIMARY KEY, at datetime NOT NULL, body text) AS SELECT seq id, '2026-01-02 03:04:05' + INTERVAL seq SECOND at, REPEAT(MD5(seq), 40) body FROM seq_1_to_30000"
check 'a site elsewhere is refused' "$(app restore https://example.com start everything)" '~is not on this computer'
app connect-oauth "$SITE" "$SITE_ROOT" | grep -q '^added' || { echo 'FAIL the app could not connect'; exit 1; }
curl -s "$SITE/" >/dev/null
R=$(app back-up "$SITE" "$PROOF_DIR/backups" | tail -1); echo "backed up: $(said '{state, files, tables, rows, mb: (.bytes/1048576|floor), seconds}')"
check 'the backup is complete' "$(said .state)" '"complete"'
snap original; sleep 1.1

# --- A week later
damage() {
    rs_damage
    rm "$U"/deep/{1,2,3}.jpg; printf more >>"$U/deep/4.jpg"; head -c 9000000 /dev/urandom >"$U/new.bin"
    sql "DELETE FROM wp_proof_log WHERE id % 7 = 0; UPDATE wp_proof_log SET body = 'changed' WHERE id % 5 = 0"
}
damage; snap damaged
echo "damaged: $(rs differs "$WORK/original" "$WORK/damaged" | jq length) files, folders, links and tables are other than they were"
R=$(restore look); echo "look: $(said .)"
check 'what it got since is counted before anything is sent' "$(said '.gained | [.posts, .changed, .comments, .orders, .users]')" '[1,1,1,0,1]'
check 'who is an administrator again is named' "$(said '.returning | type')" '"array"'
check 'and nothing is there yet' "$(leftover)" ''

# --- Restored, undone, restored and kept
R=$(restore start everything); echo "restored: $(said '{state, steps, seconds, peak_mb, message}')"; TOOK=$(said .seconds)
check 'it is restored, for a person to look at' "$(said .state)" '"ready"'
is restored original 'without a maintenance page'
check 'a backup waits until the restore is finished' "$(app back-up "$SITE")" "~isn't finished yet"
wpe "wp_insert_comment(['comment_post_ID' => 1, 'comment_content' => 'since the switch']);" >/dev/null
echo '<?php // newer' >"$CONTENT/plugins/proof-updated.php"
R=$(restore undo-look); check 'what is new since the switch is named before an undo' "$(said '.gained | [.posts, .changed, .comments, .orders, .users]')" '[0,0,1,0,0]'
check 'and what it leaves as it is' "$(said .changed)" '["the plugin proof-updated.php"]'
rm "$CONTENT/plugins/proof-updated.php"
R=$(restore undo); echo "undone: $(said '{state, steps, seconds, message}')"
check 'it is undone' "$(said .state)" '"undone"'
is undone damaged
R=$(restore start files); check 'only the files' "$(said .state)" '"ready"'
snap now; check 'only the files: they are the ones of the backup, and no table changed' "$(rs differs "$WORK/original" "$WORK/now" | jq -r '.[]' | grep -v '^wp_[a-z_]*$\|^structure') $(rs differs "$WORK/damaged" "$WORK/now" | jq -r '.[]' | grep '^wp_cm_\(order\|line\|old\)\|^wp_p')" "${NAMED// /$'\n'} "
R=$(restore undo); is 'only the files, undone' damaged
R=$(restore start everything); R=$(restore keep); check 'it is kept' "$(said .state)" '"kept"'
is kept original
R=$(app back-up "$SITE" | tail -1); check 'the app needs no new sign-in for the next backup' "$(said .state)" '"complete"'

# --- The app is killed, again and again. Each time the site is the damaged one before it, and has to be again after it.
damage; snap damaged
run() { exec "$ACCEPTANCE" restore "$SITE" "$@" >"$RUN" 2>&1; }
KILLED=0
declare -A AT=()
# killed WHEN DELAY COMMAND...: killed so long after it began, or after the maintenance page came. STEP: where it was.
killed() {
    local when=$1 delay=$2 job; shift 2
    : >"$RUN"; run "$@" & job=$!
    until grep -q began "$RUN" || ! kill -0 "$job" 2>/dev/null; do sleep 0.01; done
    if [[ $when == page ]]; then until [[ -e $SITE_ROOT/.maintenance ]] || ! kill -0 "$job" 2>/dev/null; do sleep 0.002; done; fi
    sleep "$delay"
    kill -KILL "$job" 2>/dev/null; wait "$job" 2>/dev/null
    R=$(restore show); STEP=$(said .step | tr -d '"')
    grep -q '"steps"' "$RUN" && { STEP+=' (it was done)'; return; }
    KILLED=$((KILLED + 1)) AT[$STEP]=$((${AT[$STEP]:-0} + 1))
}
part() { awk -v t="$1" -v n="$2" -v i="$3" -v r="$RANDOM" 'BEGIN { printf "%.3f", t * (i - 1 + r / 32768) / n }'; }
back() { # WHAT: the way back from wherever it is
    R=$(restore show)
    [[ $(said .ended_at) != null ]] || case $(said .step) in
        '"begin"' | '"look"' | '"compare"' | '"send"' | '"load"') R=$(restore discard) ;;
        *) R=$(restore undo) ;;
    esac
    check "$1: it goes back" "$(said 'if .state == "undone" or .state == "discarded" then "yes" else . end')" '"yes"'
    is "$1, put back" damaged
}
on() { # WHAT
    R=$(restore continue); check "$1: it goes on" "$(said '[.state, .step]')" '["ready","check"]'
    is "$1, continued" original 'without a maintenance page'
}
N=${KILLS:-8}
for i in $(seq "$N"); do
    killed began "$(part "$TOOK" "$N" "$i")" start everything; echo "  killed $i: at $STEP"
    if ((i % 2)); then
        killed began "$(part "$TOOK" "$N" 1)" continue; echo "    going on, killed again: at $STEP"
        on "kill $i"
    fi
    back "kill $i"
done
for i in $(seq "$N"); do
    killed page "$(part 0.4 "$N" "$i")" start everything; echo "  killed in the switch $i: at $STEP"
    if ((i % 2)); then
        on "switch $i"
        killed page "$(part 0.4 "$N" "$i")" undo; echo "    and in its undo: at $STEP"
        R=$(restore continue); R=$(restore show); check "undo $i: it goes on" "$(said .state)" '"undone"'
        is "undo $i, continued" damaged
    else
        back "switch $i"
    fi
done
echo "killed $KILLED times: $(for k in "${!AT[@]}"; do printf '%s %s, ' "$k" "${AT[$k]}"; done | sed 's/, $//')"
check 'it was killed that often' "$((KILLED >= N * 2))" 1
check 'also in the switch and in the undo' "$((${AT[switch]:-0} > 0 && ${AT[undo]:-0} > 0))" 1
R=$(restore start everything); R=$(restore keep); is 'after all of it' original

check 'the address and the secret of a restore are not in what the app says' "$(grep -c 'wpshq-restore-\|secret' "$RUN")" 0
app remove "$SITE" >/dev/null
rm -rf "${U:?}"; rs_clean; backup_done
