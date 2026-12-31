#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The proof of a restore: a throwaway WordPress is backed up by the app's own code, changed and damaged in many ways, restored,
# and compared with what it was: every file, folder and link, every table and row. Then undone, and compared with the damaged
# one. Then the app is killed at random moments of all of it, and goes on or puts everything back. Then the same for a site
# that is down: without a file and a table, without its database, without its files, with a fresh WordPress in its place, in
# another database, and from another computer. There the app's restore file is put on the site, as a person would do it.
#
#   cargo build --release -p monks-core --example acceptance
#   PLUGIN=<checkout of the plugin> ACCEPTANCE=<target>/release/examples/acceptance scripts/restore-proof.sh
#
# The plugin's tests/mcp/ci.sh makes the site and stops it; this removes it. CM_DB=mysql: on MySQL 8.4 instead of MariaDB.
# CM_PHP_INI="-d memory_limit=64M -d max_execution_time=30": on a small host. PROOF_MB: of uploads (60).
# KILLS: how often the app is killed anywhere (8), and as often again in the switch, half of those in the undo too.
# CM_MULTISITE=1: on a network. PART=asked or PART=hand: only the site that answers, or only the one that is down.
# PHP itself being killed is proven by the plugin's restore-kill suite, before every single change of the switch.
# shellcheck disable=SC1091 # the plugin's files are elsewhere
set -u
if [[ -z ${PROOF_INSIDE:-} ]]; then
    : "${PLUGIN:?the checkout of the plugin}" "${ACCEPTANCE:?the built acceptance example}"
    "$(dirname "${BASH_SOURCE[0]}")/restore-file.sh" "$PLUGIN" --check || exit 1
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
# OTHERS: also the tables with this prefix.
differs() {
    rs differs "$WORK/$1" "$WORK/$2" | jq -r --arg but "^(wp_(cm_ai_log|cm_mcp_oauth_tokens|options|usermeta)${OTHERS:+|$OTHERS.*})$" '
        [.[] | if startswith("structure: ") then "structure: " + (.[11:] | split(", ") | map(select(test($but) | not)) | join(", ")) | select(. != "structure: ") else select(test($but) | not) end] | join(" ")'
    diff "$WORK/$1.rows" "$WORK/$2.rows"
}
rows() {
    sql "SELECT option_name, MD5(option_value) FROM wp_options WHERE option_name NOT LIKE '%\\_transient\\_%' AND option_name NOT LIKE 'cm\\_ai\\_%' AND option_name NOT LIKE 'cm\\_mcp\\_%' AND option_name NOT LIKE 'wpshq\\_%' AND option_name <> 'cron' ORDER BY 1"
    sql "SELECT user_id, meta_key, MD5(meta_value) FROM wp_usermeta WHERE meta_key NOT LIKE 'cm\\_mcp\\_%' AND meta_key <> 'session_tokens' ORDER BY 1, 2, 3"
}
# The first visit clears the caches of the other database.
snap() { curl -s "$SITE/" >/dev/null; rs snapshot "$SITE_ROOT" "$WORK/$1" >/dev/null; rows >"$WORK/$1.rows"; }
leftover() { find "$SITE_ROOT" -name 'wpshq-restore-*' -o -name .maintenance; sql 'SHOW TABLES' | grep wpshq; }
# What the .user.ini and the .htaccess of the damaged site name: PHP may remember them, so it stays until the restore is kept.
NAMED='cm-new-waf.php wp-content/cm-waf-log wp-content/cm-waf-log/run.php'
# The caches are cleared again some minutes after a restore, and a note waits for that. Here its time comes at once: it takes
# two steps after the first visit, and then the note has to be gone by itself.
minutes_later() {
    local note=$CONTENT/wpshq-restore-done.php
    for _ in 1 2 3; do
        [[ -e $note ]] || return 0
        touch -d '1 minute ago' "$note"; curl -s "$SITE/" >/dev/null
    done
}
is() { # WHAT SNAPSHOT [open]: the site is exactly as in it, it answers, and unless the restore is open nothing is left of it
    snap now
    check "$1: every file, folder, link, table and row" "$(differs "$2" now)" "${3:+$NAMED}"
    [[ -n ${3:-} ]] || minutes_later
    check "$1: the site answers ${3:-and nothing is left}" "$(code "$SITE/") $(if [[ -n ${3:-} ]]; then ls "$SITE_ROOT/.maintenance" 2>/dev/null; else leftover; fi)" '200 '
}

# --- The site on the day of the backup
rs_site
U=$CONTENT/uploads/proof; mkdir -p "$U/deep"
MB=${PROOF_MB:-60}
new_site() { [[ -z ${CM_MULTISITE:-} ]] || (cd "$SITE_ROOT" && $WP_CMD site create --slug="$1" --quiet); }
new_site second
head -c "$((MB * 1048576 / 2))" /dev/urandom >"$U/big.bin"
for i in $(seq "$((MB / 2))"); do head -c 1048576 /dev/urandom >"$U/deep/$i.jpg"; done
sql "CREATE TABLE wp_proof_log (id bigint unsigned NOT NULL AUTO_INCREMENT PRIMARY KEY, at datetime NOT NULL, body text) AS SELECT seq id, '2026-01-02 03:04:05' + INTERVAL seq SECOND at, REPEAT(MD5(seq), 40) body FROM seq_1_to_30000"
check 'a site elsewhere is refused' "$(app restore https://example.com start everything)" '~is not on this computer'
app connect-oauth "$SITE" "$SITE_ROOT" | grep -q '^added' || { echo 'FAIL the app could not connect'; exit 1; }
curl -s "$SITE/" >/dev/null
# Every file is compared, so nothing is left out. scripts/leave-out-proof.sh has the lists, and what they say of the link below.
app leave-out all '{}' >/dev/null
R=$(app back-up "$SITE" "$PROOF_DIR/backups" | tail -1); echo "backed up: $(said '{state, files, tables, rows, mb: (.bytes/1048576|floor), seconds}')"
check 'the backup is complete' "$(said .state)" '"complete"'
snap original; sleep 1.1

if [[ ${PART:-} != hand ]]; then # --- A week later
damage() {
    rs_damage; new_site later # Made since the backup, so it goes.
    rm "$U"/deep/{1,2,3}.jpg; printf more >>"$U/deep/4.jpg"; head -c 9000000 /dev/urandom >"$U/new.bin"
    sql "DELETE FROM wp_proof_log WHERE id % 7 = 0; UPDATE wp_proof_log SET body = 'changed' WHERE id % 5 = 0"
}
damage; snap damaged
[[ -z ${CM_MULTISITE:-} ]] || check 'a network says so' "$(app restore "$SITE" look | tail -1 | jq .network)" 2
echo "damaged: $(rs differs "$WORK/original" "$WORK/damaged" | jq length) files, folders, links and tables are other than they were"
R=$(restore look); echo "look: $(said .)"
check 'what it got since is counted before anything is sent' "$(said '.gained | [.posts, .changed, .comments, .orders, .users]')" "$([[ -z ${CM_MULTISITE:-} ]] && echo '[1,1,1,0,1]' || echo '[3,1,2,0,1]')" # The site made since brings two posts and a comment.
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
snap now; check 'only the files: they are the ones of the backup, and no table changed' "$(rs differs "$WORK/original" "$WORK/now" | jq -r '.[]' | grep -v '^wp_[a-z0-9_]*$\|^structure') $(rs differs "$WORK/damaged" "$WORK/now" | jq -r '.[]' | grep '^wp_cm_\(order\|line\|old\)\|^wp_p')" "${NAMED// /$'\n'} "
R=$(restore undo); is 'only the files, undone' damaged
R=$(restore start everything); R=$(restore keep); check 'it is kept' "$(said .state)" '"kept"'
is kept original
R=$(app back-up "$SITE" | tail -1); check 'the app needs no new sign-in for the next backup' "$(said .state)" '"complete"'

fi

# --- The app is killed, again and again. Each time the site is the damaged one before it, and has to be again after it.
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
if [[ ${PART:-} != hand ]]; then
damage; snap damaged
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
check 'the address and the secret of a restore are not in what the app says' "$(grep -c 'wpshq-restore-\|secret' "$RUN")" 0
R=$(restore start everything); R=$(restore keep); is 'after all of it' original
fi

if [[ ${PART:-} != asked ]]; then # --- The site is down
KEPT=$PROOF_DIR/kept
mkdir "$KEPT"; cp -a "$SITE_ROOT" "$KEPT/site"
"$DB_BASE/bin/$DB_CLIENT-dump" --no-defaults --socket="$DB_SOCK" -uroot wp >"$KEPT/wp.sql"
empty_db() { mariadb_sql -e "DROP DATABASE IF EXISTS wp; CREATE DATABASE wp CHARACTER SET utf8mb4"; }
no_files() { chmod -R u+rwX "$SITE_ROOT"; find "$SITE_ROOT" -mindepth 1 -delete; }
dead() { no_files; empty_db; }
revive() { dead; cp -a "$KEPT/site/." "$SITE_ROOT/"; mariadb_sql wp <"$KEPT/wp.sql"; }
hand() { app restore "$SITE" by-hand "$1" "$SITE_ROOT" "${@:2}" >"$RUN"; R=$(tail -1 "$RUN"); }
found() { grep '"others"' "$RUN" | tail -1 | jq -c "$1"; }
ready() { check "$1: it is restored, for a person to look at" "$(said '[.state, .step]') $(said .message)" '["ready","check"] ""'; }
like() { # WHAT SNAPSHOT [but these files]
    snap now
    check "$1: every file, folder, link, table and row" "$(differs "$2" now 2>/dev/null)" "${3:-}"
}
back_to() { # WHAT SNAPSHOT: undone, and nothing of it is left
    like "$1" "$2"
    check "$1: nothing of the restore is left, nor on this computer" "$(said .state) $(leftover)$(ls -A "$MONKS_HOME/saved")" '"undone" '
}

# What a restore by hand gives: the day of the backup without its sign-ins, application passwords too.
cp "$WORK/original" "$WORK/that_day"; grep -v $'\t_application_passwords\t' "$WORK/original.rows" >"$WORK/that_day.rows"

dead; snap down
hand everything; echo "from nothing: $(head -1 "$RUN") $(said '{state, steps, seconds, peak_mb, message}')"; TOOK=$(said .seconds)
check 'from nothing: why the site is not asked' "$(head -1 "$RUN")" '~"by_hand":true'
check 'from nothing: the database is the one of the backup, and empty' "$(found '[.database.which, .database.config, .tables, .outside]')" '["backup","backup",0,[]]'
ready 'from nothing'
like 'from nothing' that_day
check 'from nothing: the site answers' "$(code "$SITE/")" 200
hand undo; back_to 'from nothing, undone' down
hand everything; ready 'from nothing again'
check 'the app signs in again while the restore is open' "$(app sign-in-again "$SITE" "$SITE_ROOT")" '~added'
hand keep; minutes_later; check 'from nothing, kept' "$(said .state) $(leftover)$(ls -A "$MONKS_HOME/saved")" '"kept" '
like 'from nothing, kept' that_day
R=$(app back-up "$SITE" | tail -1); check 'and the next backup works' "$(said .state)" '"complete"'

revive; empty_db; snap down
hand everything; echo "without its database: $(head -1 "$RUN")"
check 'without its database: its own wp-config.php stays' "$(found '[.database.which, .database.config, .tables]')" '["site","keep",0]'
ready 'without its database'; like 'without its database' that_day
hand undo; back_to 'without its database, undone' down

revive; no_files; snap down
hand files; echo "without its files: $(head -1 "$RUN")"
check 'without its files: the tables are there' "$(found '.tables > 10')" true
ready 'without its files'; like 'without its files' original
hand undo; back_to 'without its files, undone' down

fresh() { # PREFIX: a host's or a person's new WordPress where the site was
    dead
    rsync -a --exclude=wp-content --exclude=wp-config.php --exclude='/cm-*' --exclude=.user.ini --exclude=.htaccess "$KEPT/site/" "$SITE_ROOT/"
    mkdir "$CONTENT"; cp -a "$KEPT/site/wp-content/themes" "$KEPT/site/wp-content/index.php" "$CONTENT/"
    (cd "$SITE_ROOT" && $WP_CMD config create --dbname=wp --dbuser=wp --dbpass=wp --dbhost="127.0.0.1:$DB_PORT" --dbprefix="$1" --skip-check --quiet &&
        $WP_CMD config set DISABLE_WP_CRON true --raw --quiet && # What cron does isn't the restore's.
        $WP_CMD core install --url="$SITE" --title=New --admin_user=new --admin_password=new --admin_email=new@example.com --skip-email --quiet)
}
for prefix in wp_ new_; do
    # The wp-config.php of one site doesn't fit a network, so there it is replaced.
    [[ $prefix == wp_ && -z ${CM_MULTISITE:-} ]] && stays=1 || stays=
    fresh "$prefix"; curl -s "$SITE/" >/dev/null; snap down
    hand everything; echo "a fresh WordPress, $prefix: $(head -1 "$RUN")"
    check "a fresh WordPress, $prefix: what is known of it" "$(found '[.database.config, .tables > 10, (.others | length > 10)]')" "$([[ $prefix == wp_ ]] && echo "[\"$([[ -n $stays ]] && echo keep || echo backup)\",true,false]" || echo '["backup",false,true]')"
    ready "a fresh WordPress, $prefix" # Its own tables stay beside those of the backup.
    OTHERS=${prefix#wp_} like "a fresh WordPress, $prefix" that_day "${stays:+wp-config.php}"
    hand undo; back_to "a fresh WordPress, $prefix, undone" down
    check "a fresh WordPress, $prefix, undone: it answers" "$(code "$SITE/")" 200
done

dead; mariadb_sql -e "DROP DATABASE wp; DROP DATABASE IF EXISTS elsewhere; CREATE DATABASE elsewhere CHARACTER SET utf8mb4; CREATE USER mover@'127.0.0.1' IDENTIFIED BY 'typed by a person'; GRANT ALL ON elsewhere.* TO mover@'127.0.0.1'"
printf '{"name": "elsewhere", "user": "mover", "password": "typed by a person", "host": "127.0.0.1:%s"}' "$DB_PORT" >"$PROOF_DIR/login"
hand everything; check 'another database: none opens before its login is typed' "$(said '[.state, .waits]') $(found '[.backup.opens, .database]')" '["waiting","confirm"] [false,null]'
hand continue "$PROOF_DIR/login"; check 'another database: the wp-config.php of the backup gets that login' "$(found '[.database.which, .database.config]')" '["typed","changed"]'
ready 'another database'
check 'another database: the site answers, on that one' "$(code "$SITE/") $(grep -c "'elsewhere'" "$SITE_ROOT/wp-config.php")" '200 1'
mariadb_sql -e 'CREATE DATABASE wp CHARACTER SET utf8mb4'; mariadb_sql wp <"$KEPT/wp.sql"
check 'another database: every table and row' "$(BUT='wp_cm_mcp_oauth_tokens wp_cm_ai_log wp_options wp_usermeta' compare_db elsewhere | grep -v ' tables$')" ''
snap now; check 'another database: every file, but for the login' "$(differs original now | xargs -n1 | grep -v '^wp_\|^structure' | grep '[/.]' | xargs)" wp-config.php
hand undo; check 'another database: after a restart the password is asked for again' "$(said '[.state, .waits]')" '["waiting","login"]'
hand continue "$PROOF_DIR/login"; check 'another database, undone' "$(said .state) $(ls -A "$SITE_ROOT") $(mariadb_sql -N elsewhere -e 'SHOW TABLES')" '"undone"  '
check 'the password is nowhere in the data of the app' "$(grep -rlaF 'typed by a person' "$MONKS_HOME" "$RUN")" ''
mariadb_sql -e "DROP DATABASE elsewhere; DROP USER mover@'127.0.0.1'"; rm "$PROOF_DIR/login"

dead; snap down
app recovery-key "$PROOF_DIR/words" >/dev/null
OWN_HOME=$MONKS_HOME; export MONKS_HOME=$PROOF_DIR/home2 MONKS_KEY_FILE=$PROOF_DIR/key2
app open-folder "$PROOF_DIR/backups" "$PROOF_DIR/words" take >/dev/null; rm "$PROOF_DIR/words"
check 'on another computer: no site is in the app' "$(app list | grep -c "$SITE")" 0
hand everything; ready 'on another computer, with the recovery key alone'
like 'on another computer' that_day
check 'on another computer: the site is in the app now' "$(app list | grep -c "$SITE")" 1
hand undo; back_to 'on another computer, undone' down
export MONKS_HOME=$OWN_HOME MONKS_KEY_FILE=$PROOF_DIR/key

# --- The app is killed while a site comes back from nothing
KILLED=0; AT=()
hand_back() {
    R=$(restore show)
    if [[ $(said .ended_at) == null ]]; then case $(said .step) in
        '"begin"' | '"look"' | '"compare"' | '"send"' | '"load"') hand discard ;;
        *) hand undo ;;
    esac; fi
    check "$1: it goes back" "$(said 'if .state == "undone" or .state == "discarded" then "yes" else . end')" '"yes"'
    like "$1, put back" down
    check "$1, put back: nothing of the restore is left" "$(leftover)" ''
}
hand_on() { hand continue; ready "$1, continued"; like "$1, continued" that_day; check "$1: the site answers" "$(code "$SITE/")" 200; }
for i in $(seq "$N"); do
    killed began "$(part "$TOOK" "$N" "$i")" by-hand everything "$SITE_ROOT"; echo "  by hand, killed $i: at $STEP"
    if ((i % 2)); then
        killed began "$(part "$TOOK" "$N" 1)" by-hand continue "$SITE_ROOT"; echo "    going on, killed again: at $STEP"
        hand_on "by hand, kill $i"
    fi
    hand_back "by hand, kill $i"
done
for i in $(seq "$N"); do
    killed page "$(part 0.4 "$N" "$i")" by-hand everything "$SITE_ROOT"; echo "  by hand, killed in the switch $i: at $STEP"
    if ((i % 2)); then
        hand_on "by hand, switch $i"
        killed page "$(part 0.4 "$N" "$i")" by-hand undo "$SITE_ROOT"; echo "    and in its undo: at $STEP"
        hand continue; R=$(restore show); check "by hand, undo $i: it goes on" "$(said .state)" '"undone"'
        like "by hand, undo $i, continued" down
    else
        hand_back "by hand, switch $i"
    fi
done
echo "by hand, killed $KILLED times: $(for k in "${!AT[@]}"; do printf '%s %s, ' "$k" "${AT[$k]}"; done | sed 's/, $//')"
check 'by hand, the secret of a restore is not in what the app says' "$(grep -c secret "$RUN")" 0
check 'by hand, it was killed that often' "$((KILLED >= N * 2))" 1
revive
fi

app remove "$SITE" >/dev/null 2>&1
rm -rf "${U:?}"; rs_clean; backup_done
