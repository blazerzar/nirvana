#!/usr/bin/env bash
#MISE description="Open the GUI in each error state, one after another"
#USAGE arg "[case]" help="Run only this case (default: all)" {
#USAGE   choices "garbage-db" "db-is-dir" "bad-config" "connections-down" "publishable-unloadable" "logs-unopenable"
#USAGE }
#USAGE flag "--bin <bin>" default="cargo run --quiet --" help="Nirvana command, e.g. target/release/nirvana"
set -euo pipefail

read -ra bin <<<"${usage_bin:?}"
root=$(mktemp -d)
trap 'chmod -R u+w "$root"; rm -rf "$root"' EXIT

nirvana() {
    local dir=$root/$1
    shift
    NIRVANA_DEV=0 NIRVANA_CONFIG_DIR=$dir NIRVANA_DATA_DIR=$dir NIRVANA_LOG_DIR=$dir/logs "${bin[@]}" "$@"
}

explain() {
    printf '\n\033[1m%s\033[0m\n' "$1"
    shift
    printf '  - %s\n' "$@" "close the window to continue"
}

garbage_db() {
    mkdir -p "$root/garbage-db"
    echo garbage >"$root/garbage-db/nirvana.db"
    explain "garbage-db: the database file is not SQLite" \
        "\"couldn't open the database\" error toast in the main window" \
        "click the logo 5 times: the info window shows the same toast"
    nirvana garbage-db
}

db_is_dir() {
    mkdir -p "$root/db-is-dir/nirvana.db"
    explain "db-is-dir: the database path is a directory" \
        "\"couldn't open the database\" error toast in the main window"
    nirvana db-is-dir
}

bad_config() {
    mkdir -p "$root/bad-config"
    echo 'not toml [' >"$root/bad-config/config.toml"
    explain "bad-config: config.toml is not valid TOML" \
        "\"couldn't read the config file\" error toast" \
        "no profile chip in the header"
    nirvana bad-config
}

connections_down() {
    nirvana connections-down profile create work --switch
    nirvana connections-down connection add unreachable \
        --kind jira-dc \
        --host https://jira.invalid \
        --credential token \
        --storage plaintext
    explain "connections-down: the only connection points to an unreachable host" \
        "profile chip \"work\" starts with a grey dot while the connection is tested" \
        "the dot turns red once the test fails"
    nirvana connections-down
}

publishable_unloadable() {
    local started=$(($(date +%s) - 400 * 86400))
    nirvana publishable-unloadable profile create work --switch
    nirvana publishable-unloadable connection add unreachable \
        --kind jira-dc \
        --host https://jira.invalid \
        --credential token \
        --storage plaintext
    sqlite3 "$root/publishable-unloadable/nirvana.db" "
        insert into tickets (profile_id, connection_id, ticket_key, title, synced_at)
            select profile_id, id, 'NIR-1', 'Slot with an invalid uuid', 0 from connections;
        insert into tickets (profile_id, ticket_key, title, synced_at)
            select profile_id, 'LOCAL-1', 'Valid slot', 0 from connections;
        insert into slots (ticket_id, profile_id, started_at, stopped_at, uuid)
            select id, profile_id, $started, $started + 3600, x'00'
            from tickets where ticket_key = 'NIR-1';
        insert into slots (ticket_id, profile_id, started_at, stopped_at, uuid)
            select id, profile_id, $started + 7200, $started + 10800, randomblob(16)
            from tickets where ticket_key = 'LOCAL-1';"
    explain "publishable-unloadable: a publishable slot has an invalid uuid" \
        "\"couldn't load the slots to publish\" error toast" \
        "the unpublished footer still shows 2h" \
        "the publish button is disabled" \
        "the profile dot turns red once the connection test fails, which is expected"
    nirvana publishable-unloadable
}

logs_unopenable() {
    mkdir -p "$root/logs-unopenable/logs"
    chmod a-w "$root/logs-unopenable/logs"
    explain "logs-unopenable: the log file cannot be created, so it does not exist" \
        "the terminal prints \"logging disabled\", which is expected" \
        "click the logo 5 times, then click Show logs" \
        "\"couldn't open the log file\" error toast with \"the file doesn't exist\""
    nirvana logs-unopenable
}

if [[ -n ${usage_case:-} ]]; then
    cases=("$usage_case")
else
    cases=(garbage-db db-is-dir bad-config connections-down publishable-unloadable logs-unopenable)
fi
for case in "${cases[@]}"; do
    "${case//-/_}"
done
