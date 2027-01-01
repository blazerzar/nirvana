# Nirvana 1.0 - implementation guide

Companion to [roadmap-1.0.md](roadmap-1.0.md) (the checklist). This file holds
the context, decisions, design summary and analysis needed to implement 1.0
across many sessions. Keep both files up to date as decisions change.

## 1. Working mode

- The maintainer writes the code by hand. Agents review, guide, answer
  questions and keep this file and the roadmap current. Agents do not write
  implementation code unless explicitly asked.
- Each module is worked on individually, in roadmap order.
- Migration from `v0.3.0-alpha` to `v1.0.0` must stay fully compatible (DB and
  `config.toml`).
- Conventional commits from Prep onward.
- All commits and tags are signed (SSH key, `commit.gpgsign` and
  `tag.gpgsign` on). Never create unsigned commits. Release tags are the
  exception: CI creates them unsigned with the release, and the build
  provenance attestations cover the released files (§12.5).

## 2. Target shape of 1.0

One `nirvana` binary:

- **CLI** (clap): start, stop, resume, switch, edit, delete, list, publish,
  export, connections, profiles.
- **Desktop GUI** (Iced): a small tracker (960×540). It only does start, stop,
  resume, switch, publish, overview and its own machine settings. Everything
  else opens in the browser.
- **Local web** (Leptos) at `127.0.0.1:5167`, served by an embedded axum
  server. It covers timesheets, editing logs, profiles, connections, profile
  settings and first-run setup.
- No TUI in 1.0.

Later: **Karma** (stage 3), a standalone multi-user server for storing slots
(§8), then the **GUI rewrite** (stage 4) away from Iced.

## 3. Decisions

| # | Decision | Why |
|---|---|---|
| 1 | **Single SQLite DB with a `profiles` table.** Every profile-scoped table gets `profile_id`. | Maintainer's choice. Departs from the design, which shows one `.db` file per profile: the web profile card cannot show a per-profile DB path, so show the shared DB path in Settings → data instead. |
| 2 | **0.3 migration: the existing DB becomes one profile** (e.g. `default`) holding all existing connections. Tickets keep their `connection_id`; a slot's connection comes from its ticket (verify `slots.connection_id` always matches before dropping it). In 0.3 slots of different connections can overlap, so the web lets users remove a connection with all its tickets and their slots (Webserver stage). | Simple, lossless. Splitting into more profiles can be done by hand later. Most users have a single connection, so one profile changes nothing for them. |
| 3 | **Async core on tokio + SeaORM**, async reqwest. Use SeaORM as much as possible: the raw SQL migration files are replaced by SeaORM migrations, with `0001` and `0002` rewritten as the baseline. | axum, Leptos and Iced tasks are async anyway, and SeaORM is async-only. |
| 4 | **TUI dropped for 1.0.** Remove the ratatui stub and the ratatui/crossterm deps. | No TUI tasks or v6 screens exist. Can come back after 1.0. |
| 5 | **A ticket is owned by its profile and sourced from a connection.** `connection_id` is the connection the ticket was obtained from. Deleting the connection keeps the ticket with `connection_id` NULL (disconnected), unless its tickets are deleted too. Tickets are unique per connection: `unique (connection_id, ticket_key)`. | |
| 6 | **No rounding anywhere.** Jira rejects worklogs under 60 s, so a sub-minute entry **fails that entry with a visible error** and stays unpublished. | Design product rule: never silently alter time. |
| 7 | Git hooks with **hk** (+ mise). **Mise tasks** replace the justfile. **dprint** (TOML, YAML, JSON) replaces Tombi and sql-formatter, so Node is no longer needed. Tool versions are pinned in `mise.toml`. | Cross-platform, one tool manager, one formatter. |
| 8 | **Idle detection** is restored from `main` (`crates/nirvana-gui/src-tauri/src/idle/{mod,macos,windows}.rs`) when the Iced app needs it. **Tray and menu-bar code is rewritten** for Iced. The GUI crate can be deleted without porting anything first. | |
| 9 | **Karma stack: Elixir Phoenix with Ecto and Postgres** (see §8). Karma is an egress only integration in Nirvana: slots are only published to it. Karma sends no emails. | Maintainer's choice. Replaces the Leptos vs Phoenix analysis of the former Portal. |
| 10 | Local web: **server-rendered Leptos + Alpine.js + axum REST API in the `nirvana` binary.** No WebAssembly. The server renders HTML with Leptos `view!` components and `.to_html()`, using only the `ssr` feature, with no hydration and no `leptos_axum`. Alpine.js handles state in the browser. It is vendored at a pinned version and calls the API with `fetch`. The API is an axum REST API under `/api` with plain JSON bodies, not the JSON:API spec. It is the only way into nirvana: the web page uses it, and browser extensions can later. Errors are the HTTP status plus `{ "error": "<message>" }`. The server lives in the `nirvana` binary, in `src/web/`, and core stays free of HTTP. It runs inside the GUI when `gui.server` is on, and headless with `nirvana serve`, both on port `core.port` (default 5167). Security: it binds only to `127.0.0.1` and checks `Host` on every request. It accepts only `127.0.0.1:<port>` as `Host`, not `localhost`, so the web has a single origin. An `/api` request needs the web key (#36). A mutating request needs `Content-Type: application/json`, and its `Origin`, when present, must be `http://127.0.0.1:<port>`. Responses come only from response types (DTOs), so tokens are never returned. The first pages are an empty home page, then `/setup`. | |
| 11 | **Migration tests are mandatory**: 0.3.0-alpha DB and config fixtures are checked in, never edited, and run in CI (§5). | Guarantees the compatibility promise. |
| 12 | **Linear history only, no merge commits.** Feature PRs are squash-merged into `main`. Code review is done by agents on the PR (§12). | |
| 13 | **Logging with `tracing`** to a single `nirvana.log`, **no rotation**. On macOS the log lives in `~/Library/Logs/nirvana/` (other locations in `paths.rs` module docs). Levels: `info` for user issued commands (start, stop, publish, config `X` changed from `a` to `b`) and DB and config migrations, `warn`, `error`, `debug` for everything else, `trace` for dev only logs (compiled out in release with `release_max_level_debug`). Only our crates are logged, at `info` by default (`trace` in dev mode). `[log] level` in `config.toml` (new in schema version 2, written only when set) sets the level for our crates only and overrides the dev mode default. `NIRVANA_LOG` (full filter directive) overrides both and is the only way to log dependencies (sqlx, sea-orm). Each frontend logs the commands it runs at `info` after they succeed, with the names the user chose. `nirvana-core` logs at `debug`, except DB and config migrations at `info` and `warn` and `error` events. `nirvana-core` owns the log file, format and filters and exposes them as a `Layer` (`logging::file_layer`). The `nirvana` binary only installs it and sets the max level feature, as `tracing` recommends for libraries. Stdout output for GUI dev comes later. | macOS convention. Level scheme follows `tracing` verbosity order. |
| 14 | **One running slot per profile**, enforced by `unique (profile_id) where stopped_at is null`. Getting, starting and stopping the running slot works on the active profile. | Easier to show the state to the user than one running slot across profiles. |
| 15 | **Legacy detection + backup.** Before applying pending migrations to an existing DB, the DB is copied to `data_dir/backup` with `VACUUM INTO`, a consistent single-file snapshot that includes rows still in the `-wal` file. The baseline migrations `m0001` and `m0002` skip their work when `user_version` is 2, which every released 0.x DB has. Every step is logged. The config does the same in the Config stage. | Never lose user data on upgrade. |
| 16 | **Plaintext credentials stay supported** (probably needed on Linux). The `credentials` table and `connections.secret_store` stay in the Database stage. The keyring comes in the Keychain stage. | |
| 17 | **Canonical SeaORM layout in two crates**: `nirvana-entity` (one file per table in the 2.0 `#[sea_orm::model]` format, plus `prelude.rs`) and `nirvana-migration` (`Migrator`, one file per migration, no `cli` feature or binary). `nirvana-core` depends on both and owns opening the DB, the backup and running `Migrator::up`. `nirvana` depends only on `nirvana-core`. No repository layer: services call entities directly. Table rows are entity `Model`s, which `nirvana-core` re-exports as `nirvana_core::entity`. `domain/` holds only types that are not a table row (inputs, results, `Change<T>`, `Connection`, `Slot`), one file per area (`connection.rs`, `profile.rs`, `slot.rs`) re-exported from `domain/mod.rs`. Connections are exposed as `domain::Connection`: the `connections` row plus `Kind`, which interprets the `kind` column, and `Settings`, with one variant per settings table (`Jira` for `jira-cloud` and `jira-dc`). Slot services return `domain::Slot` (the `slots` row as `model` plus its `ticket`). `list_slots` and `list_unpublished_slots` return `domain::LinkedSlot` (the `Slot` plus the `issue_url` built from the ticket's connection, `None` for a ticket without one), so frontends do not build the issue link themselves. Writes and publishing return a plain `Slot` and do not load the connection. Shared queries are entity methods that return a `Select`, and timestamps are set in `ActiveModelBehavior::before_save`. | Matches SeaORM's canonical layout. Migrations are only run by the application, never from a CLI. |
| 18 | **`profile_id` columns are `not null references profiles(id)` with no default, added with a table rebuild.** The migration returns `use_transaction() -> Some(false)` and skips itself when its work is already done. It turns `PRAGMA foreign_keys` off, then in one transaction: creates `<table>_new`, copies the rows with the `default` profile id, drops the old table, renames `<table>_new` to `<table>`, recreates the indexes and fails if `PRAGMA foreign_key_check` returns rows. After the commit (and on error) it turns `foreign_keys` back on. Tests check that the rows of every child table survive. | SQLite cannot add a `NOT NULL` column without a default, nor a `REFERENCES` column with a non-NULL default. A default would silently put rows in one profile. `PRAGMA foreign_keys` is ignored inside a transaction, and with it on `DROP TABLE` deletes the rows first, which fails on `tickets` and `slots` and cascades into `credentials`. This is the procedure from sqlite.org/lang_altertable.html. |
| 19 | **Keychain.** `secret_store` moves from `connections` to `credentials` (`not null default 'plaintext'`) and is `plaintext`, `keyring` or `env`. `credentials.credential` holds the token for `plaintext`, the keyring account `nirvana_<profile>_<connection>_<key>` with a random 8 hex digit key for `keyring` and the name of the environment variable holding the token for `env`. The token input is required for every store, and core rejects an empty or whitespace-only token when adding a connection and updating a credential, and an empty host when adding, editing or testing a connection. For `env` the token is the variable name, which must be `NIRVANA_` followed by uppercase letters, digits and underscores. An empty variable counts as not set. Core rejects other names when adding and when reading a connection, so a foreign DB cannot send an arbitrary environment variable to its host. `keyring` stores the token under service `nirvana` and that account, through `keyring-core` with `apple-native-keyring-store` (macOS), `windows-native-keyring-store` (Windows) and `zbus-secret-service-keyring-store` with `rt-tokio-crypto-rust` (Linux, Secret Service: gnome-keyring, KWallet on Plasma 6, KeePassXC). `env` is for e2e tests, which run the built release binary with Jira and Linear tokens from Infisical, so the tokens never reach the DB. It is available in all builds and hidden from `--help` and the interactive picker. `nirvana info` creates the keyring store without touching any item and shows the backend or why it is unavailable. Plaintext tokens are not migrated: users move them into the keyring themselves. A move to the keyring saves the token under a new account built from the current profile and connection names, then updates the row (store and account). If the row update fails, the new entry is deleted. A move to plaintext reads the token from the keyring, updates the row (store and token), then deletes the old entry (a failed delete is only logged). The keyring call comes before the row update, so the row is left untouched when the keyring is unavailable. Updating a keyring token keeps its account. Moving to the store the token is already in, and moving from or to `env`, are rejected. Tokens are `secrecy::SecretString`, keyring calls run in `spawn_blocking`. Core takes the store as a factory, called inside every `spawn_blocking` keyring call. Tests use a factory that returns one shared `keyring_core` mock store, and `#[ignore]` tests against the real keyring are run manually on full machines. | The store and the credential are read together, and moving a token updates one row. The profile and connection names make entries readable in the keyring UI, and the random key keeps dev and production DBs apart in one keyring. The account is stored, not rebuilt from names, so renaming does not break reading. The Secret Service covers both GNOME and KDE. `keyring-core` is synchronous and providers can show unlock dialogs. The store uses the zbus blocking API, and with `rt-tokio` zbus runs it on its own tokio runtime, so creating, using or dropping the store from inside our runtime panics. Every store call, including creating and dropping it, runs in `spawn_blocking`, so `Nirvana` cannot hold the store and holds the factory instead. A new mock store is empty, so the test factory returns clones of one store to keep entries between calls. |
| 20 | **`connections.identity` is nullable.** It holds the Jira Cloud email, used for basic auth. Jira DC authenticates with the PAT alone, so it has no identity and the CLI does not ask for a username. The profiles migration, which already rebuilds `connections`, creates `identity` as nullable and sets it to NULL for `jira-dc` rows. | A username that is never used for auth is not semantically an identity. |
| 21 | **Errors: `thiserror` in `nirvana-core`, `anyhow::Result` in the `nirvana` CLI.** `main` prints the whole chain with `{e:#}`, so a `#[from]` variant does not repeat its source with `{0}` in its message (or is `#[error(transparent)]`). Domain rules and their errors (future times, missing active connection) live in core, not in the CLI. CLI errors are fixed command by command, when that command is reworked. | The CLI only displays errors and never matches on them. A source printed in the message and again by the chain shows up several times. Rules in core apply to every frontend. |
| 22 | **Deleting a connection** deletes its credential, settings and publish entries (the worklogs stay in the backend) and removes its keyring entry. The caller chooses whether its tickets are deleted with their slots or kept with `connection_id` NULL. `connection list` shows each connection's secret store. Tokens are updated and moved between secret stores with the `credential` command. `credential list` shows where each token is stored (the store and the keyring account) and never reveals a token. | A connection can be removed without losing local history, and stale publish entries do not block the delete. |
| 23 | **Settings CLI**: `settings get --connection <name> [<key>]` shows all settings of the connection as a table, or one value, and `settings set --connection <name> <key> <value>` changes one. Keys are the settings of the connection's kind (Jira and Linear: `publish`, `squash`). Core takes a `SettingsEdit` with one variant per settings table and rejects a variant that does not match the connection's kind. | One command for every kind of setting. Profile settings will be selected by leaving out `--connection`. |
| 24 | **Config CLI**: `config get [<section>|<section.key>] [--show-unset] [--show-default]` shows the set keys of the whole config or a section as a table with their defaults (value empty if not set), or one value (its default with `--show-default`), `config set <section.key> <value>` changes one and `config unset <section.key>` removes it from `config.toml`, restoring its default. `core.profile` cannot be unset. The default of `log.level` is shown as `info` (`trace` in dev mode). A key is set if saving writes it (non-default or already in `config.toml`). The value is read as TOML, or as a string if it is not valid TOML. `core.profile` switches the active profile. `Nirvana::get_config`, `Nirvana::set_config` and `Nirvana::unset_config` live in core, and `set_config` and `unset_config` save on every change, so the GUI can use them too. | One key-based API for every frontend. |
| 25 | **`ticket load <KEY> [--connection <name>]`** fetches the ticket from all connections that support ingress (currently all of them, Jira and Linear), queried concurrently, and stores it. If more than one connection finds the ticket, it fails with an ambiguity error. `--connection` limits the lookup to one connection. Connections that fail (unreadable token, auth, network) are skipped when exactly one connection finds the ticket. When none finds it, the first failure is returned, or "ticket not found" if every connection answered that it does not exist. Loading a stored ticket updates its title and `synced_at`. | `--connection` is needed to load a ticket whose key exists in more than one connection. |
| 26 | **`ticket sync <KEY> [--connection <name>]`** syncs one stored ticket, found by key like `ticket delete` finds it, from the ticket's own connection. It updates only `title` and `synced_at`, by ticket id, so a key returned by the backend never adds a row. It fails when no ticket or more than one ticket matches, or the ticket has no connection. | Unlike `ticket load`, it never queries other connections and never inserts a ticket. |
| 27 | **Tracking commands.** `start <KEY>` stops the running slot and starts the new one in one transaction. `switch` (no argument) switches to the previous ticket while tracking. `resume` (no argument) starts the previous ticket while stopped. `start --connection <name>` limits loading a ticket that is not stored to one connection and selects among stored tickets with the same key. Offline mode is not supported: starting on a ticket that cannot be loaded fails. `edit` takes a slot ID or a time (`--at`), like `delete`. `edit --stop ""` reopens a slot, checked against the one running slot rule and overlaps. `edit --start` and `edit --stop` times without a date keep the slot's start and stop dates (a running slot's stop takes the start date). `edit --duration` sets the stop from `--start`, or from the slot's current start. `edit --connection` requires `--ticket`. `delete` asks for confirmation and takes a slot ID (from `list --show-ids`) or a time (`--at`), which deletes the slot active at that time. `add <KEY>` adds a stopped slot with the ticket resolved like in `start`. It must not overlap any slot, including the running one. Tracking commands only move a ticket's `last_worked_at` forward. In `add`, a `--stop` time without a date is on the start date. | |
| 28 | **Publishing.** A slot is published to its ticket's connection when that connection has `publish` enabled: Jira as worklogs, Linear as comments. Every connection kind has `publish` and `squash` settings, so publishing can be turned off (e.g. clients that switch to local storage). Linear defaults to both off. No markers and no remote IDs are stored, so Jira and Linear publishing is not idempotent. Only Karma is (idempotent by slot uuid). `publish` sends only unpublished slots, and failed ones are retried explicitly, with `--retry` or from the desktop publish modal. A failed slot stores a short error: `couldn't reach <host>` (DNS, refused, unreachable), `<host> timed out`, `lost the connection to <host>`, `couldn't read the response of <host>` and `the token was rejected (<reason>)`. A Jira error body is cut to its messages. Other errors store their whole chain. The integration logs the full error of each failed request at debug, a publish logs one warn with the number of failed slots, and an error when a result cannot be stored. Frontends log only the publish itself at info. A Linear comment reads `Logged <duration>, started <date time offset>.`. A squashed worklog or comment starts at the earliest slot start of the day it groups and lasts the summed duration. A slot belongs to the day it started on. A publish reads and claims its slots in one immediate transaction, so a slot edited or deleted meanwhile is not sent stale and does not fail the publish. It claims them by inserting pending entries (on conflict do nothing) or resetting failed and stuck ones to pending on retry, and sends only the claimed ones. Each claim records `claimed_at`. A pending entry claimed more than 60 s ago is stuck (left by an interrupted publish). A slot with a pending entry cannot be edited, and cannot be deleted unless the entry is stuck, and a slot with any entry cannot change its ticket. Worklogs under 60 s fail a local check for Jira. `publish` selects slots started in the range, like `list`, today by default, all with `--all`. | A retry to Jira or Linear can post a duplicate, so it is never done implicitly. |
| 29 | **Testing against Jira and Linear.** E2E tests (`crates/nirvana/tests/e2e`, `#[ignore]`) run the built release binary, given in `NIRVANA_E2E_BIN` and driven with `assert_cmd`, against the real Jira Cloud and Linear APIs covering every command, in one file per command group: `profile.rs` (create, list, switch, rename, delete), `connection.rs` (add, list, test, edit, delete), `credential.rs` (list, `env` credentials rejected by update and move), `ticket.rs` (load, list with filters and sorting, sync of renamed issues, delete), `tracking.rs` (start, stop, resume, switch, add, edit, delete, list, show, `--connection`), `publish.rs` (ranges, `--target`, squash per ticket and day), `settings.rs` (publish settings per connection), `config.rs`, `logs.rs`, `info.rs` and `serve.rs` (web and API, printing and rotating the web key). Most tests start from a profile with a Jira and a Linear connection. Each run creates its own `[e2e]` issues on every platform, so tests and CI platforms never share an issue. The tokens, the Jira project and the Linear team and workspace come from the Infisical `/e2e` folder, through `infisical run` locally (`mise run test-e2e`) and the Infisical action with GitHub OIDC in the `e2e` CI job, which runs on every platform with the release binary downloaded from the `build` job, and reach nirvana through the `env` secret store. Integration tests mock them with wiremock. Service tests mock them through the test service, which points the connection host to its wiremock server. Both share the request mocks of `nirvana_core::mock` (feature `test-support`). A host starting with `http://` is reached over HTTP, other hosts over HTTPS. The Linear API URL is built from the host: `linear.app` becomes `api.linear.app`, other domains are kept, and the path is `/graphql`. | Core integrations take the API URL directly, so mocks need no host or environment override in the CLI. Service tests use the same host rules as production instead of a test-only override. |
| 30 | **Blocking calls.** Core reads and writes `config.toml`, creates the DB and backup directories and checks whether the DB exists with `tokio::fs`. `config::log_level`, `config::renderer` and the log file layer stay on `std::fs`, and log events are written synchronously. `dialoguer` prompts block the CLI runtime. | Core is the API for the GUI and webserver, which run concurrent tasks. The log file layer is built by a sync function once at startup, before any async work, and log events are small appends. The CLI runs a `current_thread` runtime with no other tasks, and it prompts only between core calls, never inside a transaction. |
| 31 | **One binary for CLI and GUI.** `nirvana` without arguments opens the Iced window, any argument runs the CLI. `main` is sync: the GUI runs on the main thread with Iced's own tokio executor, the CLI runs on a `current_thread` tokio runtime built in `main`. Iced uses the renderer set by `gui.renderer` (#40). | Iced must own the main thread (winit on macOS) and cannot be started inside a tokio runtime. |
| 32 | **One `Nirvana` per GUI process.** The GUI runs as an Iced daemon, creates `Nirvana` once, in the boot task, and keeps it in its state. The daemon opens no window on start, the main window is opened once `Nirvana` is loaded, so the first frame already uses the configured theme. If loading fails, the main window shows the error. `set_config`, `unset_config`, `switch_profile`, `rename_profile`, `delete_profile`, `set_theme`, `set_idle`, `set_server` and `set_port` take `&self`, so the GUI and the web server share a plain `Arc<Nirvana>`. The config sits behind a `tokio::sync::RwLock` inside `Nirvana`. A change holds the write guard until the changed config is saved, so concurrent changes are not lost, and the held config changes only after a successful save. Reads are async. The GUI reads all desktop settings (`theme`, `server`, `port`, `idle`) with one `desktop_settings` call in the boot task, and saves each one with its own setter (`set_theme`, `set_idle`, `set_server`, `set_port`). A failed save reads `desktop_settings` again and shows the saved values. | `Nirvana` holds the DB pool, which is tied to the tokio runtime that created it, so it must be created on Iced's runtime, not on a runtime built before Iced starts. Iced tasks need owned data. One read gives a consistent snapshot and one place to reload on a change notification. Saving per setting changes only what the user touched, so a stale page never overwrites a change made elsewhere. |
| 33 | **Change notification.** Core notifies after every successful write. Inside a process it sends on a `tokio::sync::broadcast` channel (GUI and web server). Across processes the CLI connects to a local socket the GUI listens on (Unix domain socket on macOS and Linux, named pipe on Windows, through `interprocess`), sends `changed` and disconnects. A failed connect means the GUI is not running and is ignored. The socket name comes from `AppPaths` (`nirvana.sock` in the data dir on Unix, a pipe name derived from the data dir on Windows, so dev, release and `NIRVANA_DATA_DIR` setups do not share it). Core notifies once per public write method, after it succeeds. The connect is bounded by a short timeout and every error is ignored. The protocol is one line per message (`changed`, `show`), unknown lines are ignored. `Nirvana::listening` (GUI boot task) binds the socket before opening the database, and when it is taken by a process that no longer listens, removes the stale socket file and binds again. When the bind fails, it sends `show`: if that succeeds another GUI is running, and the new GUI exits without opening the database or a window. The running GUI receives `show` on a separate broadcast channel (`show_requests`), without reloading the config, and opens or restores and focuses its main window. A bound socket spawns a task that reloads `config.toml` into the held config and then sends on the broadcast channel, so in-process subscribers (GUI subscription, web server) only read the broadcast and never see the old config. A config that failed to load stays unavailable until the app restarts, and a reload that fails keeps the held config and logs a warning. The listening process does not notify its own socket. A failed bind is logged as a warning and does not stop the GUI. The GUI re-queries the DB on a message, and treats a lagged receiver as a change. Writes that bypass core (`sqlite3`, older binaries) are not noticed. | Instant updates without polling. The GUI saves its whole held config on a change, so without the reload a GUI change would revert a CLI `config set` or `profile switch`. Connecting before removing the socket keeps a second GUI from taking the socket of a running one. Notifying in core means no command can forget it. The same socket gives single instance detection (needed for close to menu bar and launch at login) and can carry more commands later, such as showing the window. `PRAGMA data_version` only reports changes from other connections on the same connection, so polling it through the pool is wrong. |
| 34 | **Day of a slot.** A slot belongs to the local day it started on. A range selects the slots started in it (start inclusive, end exclusive), in `list` and `publish`. `list` also shows the running slot when the range reaches now (no end, or an end after now). Day totals sum whole slots by the day they started on, and week and month totals sum day totals. Overlap checks of `add`, `edit`, `start` and `show --at` keep checking overlaps. | Day totals match what is published (worklogs and squash use the start day), each slot counts in exactly one day, and a forgotten timer does not inflate today. |
| 35 | **REST API conventions.** The API has the same operations and options as the CLI and calls the same core methods. Options the CLI parses from text are typed JSON fields: times (`--at`, `--start`, `--stop`, `--from`, `--to`) are Unix seconds, `--duration` is seconds (exclusive with the stop time, the stop is the start plus the duration), and `--credential` is `identity` and `token`. Prompts and `--yes` are left out. Display options (`--show-unset`, `--show-default`) and defaults the CLI computes from the clock (publish today) are left to the client. `logs view --follow` is left out until the web needs it (SSE). The ticket list also takes `limit` and `offset` (which requires `limit`), a page over the full sort order. It returns `{ "tickets": [...], "total": <n> }`, where `total` is the number of all listed tickets, counted in the same transaction as the page. Without `limit` it returns every ticket. Tokens are request fields only. Adding a connection without `storage` uses the keyring when it is available and plaintext otherwise, the same as the CLI picker, and the response gives the store used. Statuses: not found 404, conflicts with the current state (exists, no active profile, tracking, overlap, published, ambiguous) 409, invalid input 400, failed requests to Jira or Linear including a rejected token 502 (a missing remote ticket is 404), an unavailable keyring 503, everything else 500. The mapping matches every error variant without a wildcard. Integration errors use `IntegrationError::reason()` as the message, other errors the error chain. | The API stays similar to the CLI. A rejected Jira or Linear token is a failure of the backend request, not of nirvana's own auth, and gets the same status on every route. |
| 36 | **Web key.** Every `/api` request needs `Authorization: Bearer <key>`, otherwise it gets 401. The key is 32 random bytes as hex, in `web.key` in the data dir (`AppPaths`), created with `0600` on Unix (Windows: the user's `AppData` ACL). Core reads it and creates it when missing, by writing a temporary file and hard linking it to `web.key`, so concurrent starts agree and the file never exists without its key. A rotation writes a temporary file and renames it over `web.key`, and a file holding an invalid key is replaced the same way. Starting the server creates it. The server reads the key when it starts and the guard holds it in memory and compares in constant time, so a rotation applies when the server starts again, and a key that cannot be read stops the server from starting. `nirvana serve --key` prints the key and `nirvana serve --rotate-key` replaces it and prints the new one, both without serving. Scripts read it with `nirvana serve --key` or from the file and send it as the bearer header. The browser gets it in the URL fragment, `http://127.0.0.1:<port>/#key=<key>`, which is never sent to the server: the page saves it in `localStorage`, removes the fragment with `history.replaceState`, and every `fetch` sends it as the bearer header. The page checks the key with `/api/info` on load. A 401 clears the stored key and shows "Open nirvana web from the app or with nirvana serve." `nirvana serve` prints the URL without the key, and with it when given `--with-key`. The GUI reads the key on every open, writes a page that redirects to the URL with the key (`<meta http-equiv="refresh">`) to `web.html` in the data dir, created with `0600` on Unix like `web.key`, and opens that file. Pages and assets need no key, so pages render no user data, and all data comes from `/api`. The key is never logged: the startup log keeps the URL without it. The `Origin` check stays for browsers but is skipped when `Origin` is absent, so scripts need only the key and the JSON content type. | Other OS users on the machine can reach `127.0.0.1` and set any `Host` and `Origin`, and file permissions are what keep them out. TLS would add nothing on loopback. Cookies on `127.0.0.1` are sent to every port, so any other local server the browser visits would get them, while `localStorage` is scoped to the origin, port included. A fragment never reaches the server or its logs. A URL passed to `opener` is a process argument other users can see in `ps`, and on Linux it stays in the browser's command line when `xdg-open` starts the browser, so the GUI passes only the path of the redirect page, which file permissions protect. A one-time code in the URL would still be in `ps` for another user to redeem first. Browser extensions use the same key, pasted into their options. |
| 37 | **Busy controls keep their look.** While a web action saves, its controls ignore clicks and submits instead of being disabled, so they do not re-render. `disabled` is only for controls that cannot be used (e.g. invalid input, squash without publish). | Disabling toggles and buttons for the length of a request makes them flash. |
| 38 | **Packaging.** The app is named Nirvana (`Nirvana.app`, install folder, Start menu, Dock) and the binary `nirvana`. macOS bundle identifier `io.github.blazerzar.nirvana`, Windows publisher Blaž Erzar. `mise run package` builds one installer per architecture into `target/package` (`Nirvana-<version>-macos-<arch>.dmg`, `Nirvana-<version>-windows-<arch>-setup.exe`). The macOS app is ad-hoc signed until Stage 2 (Developer ID signing and notarization). | Maintainer's choice. |
| 39 | **Releases.** `mise run release [version]` opens a PR that only bumps the workspace version and prepends the release to `CHANGELOG.md`. The version is computed with git-cliff from the conventional commits since the last `v*` tag unless given. After the merge, CI on `main` sees a version without a tag and creates the GitHub release, and with it the tag, with the installers, Linux binaries, `SHA256SUMS`, build provenance attestations and notes from its section in `CHANGELOG.md`: an optional summary written by hand in the release PR, followed by the list generated by git-cliff (breaking changes, added from `feat` and fixed from `fix` and `perf`, each with PR and commit links and the issues closed by a keyword such as `Fixes #49` in the commit message). The released files are the ones the e2e tests ran on. `CHANGELOG.md` starts at 0.4.0. | No release-plz and no GitHub App: a PR opened by the maintainer runs CI, and the release and its tag are created in the same run, so no other workflow needs to be triggered. No signed tags: a key in CI proves no more than the tag ruleset and immutable releases, and the attestations tie the files to the workflow and commit. |
| 40 | **Renderer.** `[gui] renderer` in `config.toml` is `auto` (default) or `software`. `auto` draws on the GPU (wgpu) and falls back to the CPU (tiny-skia) only when no GPU is available at startup. `software` always draws on the CPU. It is read before Iced starts and passed in `ICED_BACKEND`, which takes precedence when already set, so a change applies at the next start. The GUI logs the renderer in use at `info` when it starts. | Iced 0.14 does not recreate a GPU device lost while running, which can freeze the GUI (issue #56). Iced has no setting for the backend other than the variable. |
| 41 | **GUI rewrite with Rune** (stage 4): the Rust GPU-rendered UI framework OpenCode's desktop app uses, replacing Iced. | Iced is not stable enough. |
| 42 | **Karma lives in this repository**, in the `karma/` directory at the root next to `crates/`, sharing mise, hk and CI (§8). | Maintainer's choice. |
| 43 | **Karma API tokens are random opaque tokens stored as a SHA-256 hash**, like GitHub tokens (§8). | A DB leak exposes nothing usable, and the token fits the existing `credentials` and keyring storage. |
| 44 | **Karma managers oversee direct reports.** Each user can be set to report to a manager, and a manager sees the list of their employees and their slots (§8). | Maintainer's choice. |
| 45 | **Entra ID settings are editable in the Karma admin console** (§8). | Maintainer's choice. |
| 46 | **Fixing a slot published to Karma**: the user deletes it in Karma and in Nirvana, then adds a new slot and publishes it. This is not a usual flow. | Slots cannot be edited in Karma, and Nirvana needs no remote delete. |
| 47 | **Tagged days** (vacation, sick) stay in scope with low priority. They only change Karma and its web, nothing in Nirvana. | |
| 48 | **Karma months follow the slot's local offset.** Nirvana sends start and stop with the computer's offset at publish time. Karma stores the UTC instant, the offset and the start's `local_date`, and months, freezing and reports use `local_date` (§8). | Users may be in different time zones, and Karma then agrees with the day Nirvana shows. |
| 49 | **Karma tickets are shared between users**, unique on `(source_host, ticket_key)`, with the source kind, title and URL updated on every publish, and slots referencing them. Connection names do not matter. | A manager can see the total time all their reportees spent on one ticket, and the same key on different instances stays apart. |
| 50 | **Karma ticket report first**: time spent on a ticket by a group of employees (all reportees of a manager, a single one or a subset). Reports are probably HTML or PDF, maybe CSV. The rest of the report structure is decided later. | The most important report for managers. |
| 51 | **Admin password backup under SSO needs an IP allowlist.** When Entra ID is enabled and password login is kept for the admin, an IP allowlist (IPs or ranges the admin console is reachable from) is required. It is set outside the DB: an environment variable or a file in the Karma config directory. | Keeps a way into the admin console when Entra ID fails, without exposing password login to everyone. |
| 52 | **No Karma publishing for tickets without a host.** A ticket whose connection was deleted (`connection_id` NULL) is not published to Karma. | A deleted connection is no longer active. Deleted connections may need more work in Nirvana too. |
| 53 | **Karma uses the Phoenix default primary keys** (`bigint`), not `--binary-id`. Slots keep the Nirvana uuid in their own column (§8). | The default and best practice for Postgres. |
| 54 | **Postgres is never installed locally for Karma development.** It runs in a Docker container from `karma/compose.yaml` (`docker compose up -d --wait`). | Maintainer's choice. |
| 55 | **No Karma releases for now.** Later maybe with tags and container images. | GitHub releases cannot hold two projects in one repository. |
| 56 | **Karma web pages are server-rendered, without LiveView.** The project is generated with `mix phx.new --no-live` and auth with `mix phx.gen.auth --no-live`. A single page can still become a LiveView later. | The pages are forms, lists and downloads, with nothing changing live. The IP allowlist stays one plug, and reverse proxies need no WebSocket support. |
| 57 | **Karma is English only, without gettext.** | Nothing asks for more than one language, and Nirvana is English only. gettext can be added back if needed. |

## 4. Current codebase (0.3.0-alpha) - what exists

- Workspace: `crates/nirvana` (CLI + TUI stub), `crates/nirvana-core`,
  `crates/nirvana-gui` (Tauri v2 + Vue 3, to be removed).
- `nirvana-core`: sync `rusqlite`, blocking reqwest. `Nirvana { paths, config, db }`
  in `src/service/mod.rs`. Modules: `service/` (tracking, publish, edit, delete, slots,
  connection, settings, info), `storage/` (connection, ticket and slot repos;
  migrations `0001_init.sql`, `0002_tickets_slots.sql` run via `user_version`),
  `integration/` (Jira cloud/dc via `kind` = `jira-cloud`/`jira-dc`, REST v2),
  `credentials/` (**tokens stored in plaintext in the `credentials` table**),
  `config.rs` (sectioned `config.toml` with `[core] active_connection,
  publish_squashed_worklogs`, `[gui] font_scale, theme, show_tray_icon`,
  `[idle] enabled, methods, threshold_secs`, plus the 0.1 flat format),
  `paths.rs` (platform dirs via `directories`, `NIRVANA_*_DIR` overrides,
  dev mode = exe dir).
- Schema today: `connections(id, name, kind, host, identity, secret_store,
  created_at, updated_at)`, `credentials(connection_id, credential)`,
  `tickets(id, ticket_key, summary, connection_id, last_worked_at)`,
  `slots(id, ticket_id, connection_id, note, started_at, stopped_at,
  published_at)` with a unique index enforcing one running slot.
- Publishing: squash per ticket per local day (global flag), Jira worklog POST,
  no stored worklog id, a single `published_at`.
- `scripts/`: manual API exploration scripts, run as mise tasks with secrets
  from Infisical (`scripts/README.md`).

## 5. Target data model (sketch, refine in the Database stage)

```
profiles(id, name unique, created_at, updated_at)
profile_settings(profile_id, week_start, clock_24h, workday_start, workday_end,
                 expected_minutes_per_day, show_weekends)
connections(id, profile_id, name, kind {jira-cloud, jira-dc, linear}, host,
            identity NULL, created_at, updated_at)
            -- identity: the Jira Cloud email, NULL for jira-dc
            -- host: the Jira host, or the Linear workspace URL
            -- (linear.app/<workspace>), over HTTP when it starts
            -- with http://
            -- unique (profile_id, name)
            -- deleting a profile cascades
credentials(connection_id, secret_store {plaintext, keyring, env},
            credential)
            -- plaintext: the token, keyring: nirvana_<profile>_<connection>_<key>,
            -- env: the environment variable name
jira_settings(connection_id, publish bool default true,
              squash bool default false)
linear_settings(connection_id, publish bool default false,
                squash bool default false)
            -- one settings table per connection kind
tickets(id, profile_id, connection_id NULL, ticket_key, title,
        last_worked_at, synced_at)   -- NULL = source connection deleted
            -- unique (connection_id, ticket_key)
            -- deleting a profile cascades
slots(id, uuid, profile_id, ticket_id, started_at, stopped_at)
            -- one running slot per profile
publish_entries(slot_id, connection_id, published_at NULL, error NULL,
                claimed_at)
            -- primary key (slot_id, connection_id), one row per slot per target
            -- pending: both NULL, ok: published_at set, failed: error set
            -- claimed_at: when a publish last claimed it, stuck when pending
            -- and older than 60 s
            -- deleting a slot cascades, deleting a connection deletes its
            -- entries in core (decision 22)
            -- a Karma connection is one more target
```

- The machine config (`config.toml`) keeps machine-only state: active profile,
  desktop settings (launch at login, close to menu bar, idle, reminder,
  shortcuts, web server on/off + port, theme light/dark/system), log level.
- 0.3 DB migration (Database stage): back up the DB to `data_dir/backup`,
  create profile `default`. Set every connection's `profile_id` and give
  every Jira connection a `jira_settings` row with `publish = true` and
  `squash = true`. New Jira connections get the column defaults
  (`publish = true`, `squash = false`). Add a uuid to every slot (rebuild
  `slots` with a NOT NULL `uuid` BLOB column and a unique `slots_by_uuid`
  index). For slots that already have `published_at`, create an ok
  `publish_entries` row with the slot's `connection_id` and `published_at`.
  Fail if a slot's `connection_id` differs from its ticket's, then replace it
  with the ticket's `profile_id`. Changing a slot's ticket uses the connection
  of the slot's current ticket and fails if that ticket has none.
  `credentials` and `secret_store` stay (plaintext support).
- Config migration (Config stage): back up `config.toml` to
  `data_dir/backup`. `core.active_connection` and
  `core.publish_squashed_worklogs` are dropped, missing sections (0.2.x has
  no `[idle]`) get the 0.3 defaults,
  `[log]` is not written, since its default `level` is unset. A parse error
  fails instead of falling back to defaults. The `config/` module has one
  file per old format (0.3 sectioned). Each only parses TOML and returns the
  latest config interface.
  A flat file (no sections) without `schema_version` is 0.1 and is replaced
  with the defaults. An empty file gives the defaults and is not rewritten. A
  file with sections but no `schema_version` fails.
  Every file older than the current schema (0.1 included) is backed up and
  rewritten on load with only non-default values, through a temporary file
  renamed over `config.toml`. Every migration step is logged at info. A
  missing file is not written. A failed backup or rewrite returns an error. Saving the config
  and using a profile fail on it, every other command only warns.
- Desktop settings migration (GUI stage): the 0.3 `gui.*` and `idle.*`
  settings map to the new machine settings where an equivalent exists, unused
  keys (font scale, tray icon) are removed, old theme names map to
  light/dark/system.
- Keychain stage: plaintext tokens stay where they are. Users move them into
  the keyring themselves (decision 19).
- The note column is dropped (no UI uses it). Notes are dropped without an
  export, and the pre-migration backup keeps them.
- **Migration tests** (required before the Stage 1 review), run in CI:
  - DB: a fixture `nirvana.db` produced by 0.3.0-alpha (`user_version` 2) with
    several connections, credentials, tickets, closed, running and published
    slots. It must migrate to the latest schema with no data loss: one
    `default` profile, connection settings set, uuids assigned, publish
    entries created for published slots, backup created. Also cover a fresh
    DB, and check that a fresh DB and a migrated one end with the same
    schema.
  - Config: a fixture for the 0.3.0-alpha sectioned
    format (`[core]`, `[gui]`, `[idle]`). Check that `active_connection` is
    dropped and machine/idle settings are kept. A 0.2.x fixture (no
    `[idle]`) gets the 0.3 idle defaults, a 0.1 flat fixture gives the
    defaults.
  - Fixtures are checked into the repo and never edited. Each new migration
    adds tests on top of them.

## 6. Design summary (claude.ai design project "Nirvana v6")

Source: project `019de3df-d808-77cf-9f0f-bf2e8f5860a1`, main file
`Nirvana v6.html`. Fetch files with the DesignSync tool (`get_file`). Relevant
files: `v6-theme.jsx` (tokens, logo, press states), `v6-desktop.jsx`,
`v6-web.jsx`, `v6-web-pages.jsx`, `v6-web-narrow.jsx`, `v6-web-setup.jsx`,
`v6-states.jsx`, `v6-canvas.jsx` (artboard list = screen inventory),
`v6-data.js` (sample data), `v4-theme.jsx` (font stacks only), and
`nv-tokens.js`, `nv-type.js`, `nv-spacing.js` (token, type and spacing
sources). `legacy/` is frozen and ignored. `uploads/nirvana-spec.md` is an old
TUI-era spec: useful background, but superseded wherever it conflicts with the
decisions here (rounding, single active connection, …).

### 6.1 Product rules (from the design project's CLAUDE.md)

- A profile has multiple connections, all active. Never name "the" connection
  in profile UI.
- A Jira or Linear connection is required (ticket names + descriptions).
- No rounding anywhere.
- Publishing is a per-connection setting. Each connection kind has its own
  settings (Jira and Linear: `publish`, `squash`).
  Nirvana server publishing has its own toggle + url in web settings.
- Default port **5167**.
- Linear has no worklogs, so time is posted as a comment on the issue.
- Tokens and keys live in the OS keyring, never in the DB.
- Publishing happens from the desktop app (and CLI). The web only edits.
- Published logs are read-only.

### 6.2 Desktop screens (960×540)

- **Header**: logo + "nirvana", profile pill (status dot + name), buttons
  `[v] overview`, `[o] open web ↗`, `[,] settings`. The pill shows the active
  profile, or "no profile yet" with a dashed border when no profile is active.
  Every connection is tested when the GUI opens. The dot is neutral while
  testing and when the profile has no connections, success when no test
  fails, warning when some fail and danger when all fail.
- **Main left pane**: when tracking, shows "tracking · since HH:MM" with a
  pulse dot, the ticket key (40px, accent), the ticket title (or "ticket name
  loads on next sync"), a big h:mm:ss timer (68px), and "today Xh · ⌃⌥X stops
  from anywhere". When not tracking, it shows 0:00:00 dimmed, the last ticket +
  stopped time, recent-ticket chips, and the copy "logs stay on this machine
  until you publish".
- **Start / switch form** (replaces the left pane): ticket input with a `›`
  prefix, a recent list (key + title), and for a switch a dashed row "current
  ticket · stops at HH:MM · elapsed". Buttons `[esc] cancel`, `[↵] start` /
  `stop & start`. With more than one connection, a connection select sits
  right of the input, "all connections" by default. The recent list shows
  as many of the most recent tickets that match the input fuzzily (key
  characters in order, or part of the title) as fit the window, up to 9,
  without scrolling. Picking a recent ticket, by click or
  `⌘1`–`⌘9` (`^1`–`^9`, Ctrl, off macOS), fills in its key and connection.
  Typing a key never picks a ticket by itself. A key found in more than one connection
  shows an error toast.
- **Right panel (400px)**: scope segmented control (today / unpublished · N
  slots) and view segmented control (by time / by ticket). The count loads
  with today's slots, the unpublished slots only while their scope is shown.
  The list rows are:
  a `►` running row, then `●` unpublished / `✓` published marks (`○` pending
  in statusWarning and `×` failed in statusDanger, like `nirvana list`), time
  range, key + title, duration. "By ticket" groups rows by ticket with a
  slot count, the running ticket first, then the others by total, rows
  newest first. Unpublished scope shows day headers, newest first, under a
  border below the pane header. The design's sticky headers are not
  possible in iced 0.14. Footer: "unpublished · days · total" and "edit logs
  and see your week in nirvana web ↗". A `«`/`»` control before the pane label
  expands the list to full width. The start form still shows next to the
  list while it is open.
- **Bottom bar**: `[s] start`, `[x] stop`, `[r] resume <key>`,
  `[w] switch ⇄ <prevKey>`, spacer, `[p] publish <unpub total>`. Disabled
  states follow availability.
- **Publish modal** (640px): targets + slot count + days, a table ticket /
  slots / logged, the total in accent, the note "X is still running and
  won't be published", `[esc] cancel`, `[↵] publish Xh`. It lists the slots
  a publish with retry would send (`list_publishable_slots`: connections
  with `publish` enabled, unpublished, failed or stuck) by ticket and
  publishes them with retry. While publishing, every ticket shows "sending"
  and Esc does nothing. Then the modal stays open on the results: ✓ sent,
  ◐ partial (statusWarning, some slots sent) or × failed (none sent) per
  ticket with the error of a failed slot, the sent total, "sent slots won't be sent again" and `[esc] close`.
  The title is "published N slots · Xh", "nothing to publish", or
  "published X of Y slots · Z failed" with a note and `[↵] retry Z failed`.
  Closing it shows the title as a toast (success, or warning when nothing
  was sent or some failed). The modal sits over the whole window with a
  16px margin, above the toast, blocks the mouse to the window and all
  shortcuts but Esc and Return, and only its body scrolls. The targets are
  not shown yet.
- **Idle modal** (720px), shown when the user is back after the idle
  threshold while a slot runs. Warning icon, "you were away for Xm" and "no
  input from A to B while K was running". Two radio groups: what were you
  doing (working on K / something else / on a break) and what are you doing
  now (continue K / something else / nothing · stop tracking). Something
  else picks one of 4 recent tickets (the key on a chip, accent fill when
  picked) or takes a typed key, with the title or "not a recent ticket ·
  checked when saved" below. Footer: "asks after
  X without input · change it in settings", `[esc] keep as is` and `[↵]
  save`, disabled until something else has a ticket. Saving stops the slot
  at A unless working, adds a slot on the other ticket from A to B, and
  starts the chosen ticket at B (or stops at B when working and stopping).
  When something else has the same ticket for both, it is one slot started
  at A instead ("tracking X from A"). The away time starts at the earliest
  when the slot started. When it starts
  with the slot, nothing is left before it: something else moves the slot to
  the other ticket and stops it at B, a break deletes it. Typed keys are
  loaded before any slot changes. Saving fails when a typed ticket is not
  found or another slot runs by then, and the modal stays open with an
  error toast above it. A success toast tells what was saved
  ("logged 16m to X · now tracking K", or "continuing tracking K" when
  nothing changes). Esc changes nothing and shows no toast, only an info
  log. A preview strip below the title shows the slots as they are once
  saved: the slot before A (left out when the slot started at A), A to B
  and the time from B, 6 to 16 to 7 wide as in the design, whatever the
  times. Parts that stay one slot are
  joined and as wide as the parts they cover: working joins the slot
  through B, the same other ticket for both shows it running from A,
  working and continuing shows
  one running slot, and a break and stopping shows one untracked part from
  A. Kept or logged time is accent subtle,
  the ticket from B is accent, a missing ticket is "pick a ticket" with a
  dashed warning border, and untracked time ("away · not logged",
  "stopped") has a dashed neutral border. The design's hatch is dropped.
- **Toast** (`v6-toasts.jsx`) after stop, switch and publish, and for errors.
  Success, warning and error share one surface (raised bg, default border,
  3px status marker on the left, 16px status icon, message, optional detail
  line, close ×). Centred 76 above the window bottom, 300–500 wide, one at a
  time. Success hides after 4 s, warning after 8 s, error stays until
  dismissed. No actions and no animation for now. Each window shows its own
  toast. An error toast shows a short message and, when core tells why, a
  one-line reason (`gui/failure.rs`). The full error goes to the log.
- **Overview**: 3 stat cards (today, week, month against a target derived from
  the profile's expected hours per day; the design shows 8h / 40h / 21×8h), each
  with a published (neutral) / unpublished (accent) bar, then a this-week
  bar chart by day with a 7h dashed line, and a link to web. Until profile
  settings exist the targets are fixed: 7h per day, weeks start on Monday and
  the month target counts Mon–Fri. Totals follow §3 #34 (slots by the day they
  started on). Pending and failed slots count as unpublished, and the running
  slot is added live as unpublished. Durations use the CLI format without
  padded minutes (`1h 5m`).
- **Desktop settings** ("this machine only"). Window: launch at login
  (no/yes/minimized), close to menu bar. Tracking: detect idle time, idle
  after (1–30 min), detect by (lock / sleep / no input), remind me when not
  tracking (every 15/30/60 min) + toggle. Global shortcuts: ⌃⌥S start/switch,
  ⌃⌥X stop, ⌃⌥O open web. Local web server: run toggle (status) and port.
- **First launch** (no profile): welcome copy, `[↵] open nirvana web ↗`, then
  a waiting state ("waiting for nirvana web…") with `open again`. A 3-step
  side panel (create profile, connect Jira or Linear, start tracking). The
  start/stop buttons stay disabled until a profile is connected. The desktop
  picks up the new profile by itself. A connection created while the setup is
  shown moves it to the start tracking step, where start is enabled, until the
  first slot is tracked. On launch, a profile with a connection skips the
  setup.

### 6.3 Web screens (127.0.0.1:5167)

- **Shell**: sidebar 232px (≥1250px). Logo, profile switcher (avatar letter,
  name, status dot + first host; the dropdown has a checkmark, connection
  count and "+ new profile"), nav (Timesheet, Profiles,
  Settings), a "desktop app" card showing the running ticket + minutes, and
  a theme toggle (system, light, dark) saved in the browser's local storage.
  Under 1250px it becomes a top bar with nav + profile dropdown. Under 720px
  it becomes a top bar with ☰, and the menu opens as a full-height sheet.
- **Timesheet week** (`/timesheet/week`): page head with "profile X ·
  publishes to <conn> ●" and "● Xh unpublished · publish from the desktop
  app", plus `+ add log`. Controls: week/month segmented, ‹ label ›, today,
  and a legend (published / unpublished / running). The grid has 52px hour
  gutter + 7 day columns, 08:00–20:00 at 38px/hour, and workday shading
  09:00–17:00 on weekdays. Each day header shows its total and "●
  unpublished" or ✓. Block styles: published = neutral fill; unpublished =
  accent-subtle with a 3px accent left border; running = accent fill. A red
  now-line runs across. Hovering empty space shows a dashed ghost "+ HH:00",
  and clicking it opens the add drawer. Clicking a block opens the edit drawer.
- **Day** (`/timesheet/day`): a week strip, the shown day and a summary rail.
  A timeline / list toggle before the legend switches the layout of the day,
  saved in the browser's local storage (`nirvana.dayLayout`). The list shows
  a card per log, running first then newest first, with the time range,
  publish state, duration, key and title. Untracked gaps of 15 min or more
  sit between cards as a dashed line ("45m untracked · + add") that opens
  the add drawer. An empty day shows "nothing logged on <day>".
- **Edit/add drawer** (400px, full width on small screens): "log #id" or "add
  log", the date, fields ticket (uppercase, hint = title or "not a recent
  ticket · checked when published"), day select, start, stop, and the
  computed duration. Validation: "use hh:mm", "stop must be after start".
  Actions: delete log, cancel, save / add log. A published log shows "✓
  published to <conn>. published logs are read-only" and close.
- **Month** (`/timesheet/month`): 5×7 cells + a week-total column. Each cell
  has its date (today highlighted), a ● unpublished dot, the total, and a
  bar against 7h. Footer shows the month total. Clicking a cell goes to that
  week. Small screens get a compact month and a day list (day chips + cards +
  "+ add log to <day>").
- **Profiles** (`/profiles`): profile list (active badge) +
  detail ("active on this machine" or "switch to this profile"). Connections
  are listed with "status checked every 60 s" and "+ add connection". A
  connection card shows the name + provider tag, host · user · auth, a
  status badge (ok "connected · 142 ms", slow "slow · 2.4 s", checking,
  offline "unreachable · retrying in 30 s", auth "token rejected (401) ·
  update it to publish"), and the mode ("publishing · squashed per day" /
  "one per slot" / "ticket names only · not publishing"). Buttons: settings
  ▾ (expands the publish + squash toggles), test (or "update token" on
  auth), remove. Test results: testing… → "✓ signed in as … · can read
  issues and add worklogs · 135 ms" or "× couldn't reach … timed out after
  10 s".
- **Add connection modal**: service Jira/Linear. Jira fields: name, auth (API
  token · cloud / PAT · server), base url, email/username, token. Linear
  fields: name, personal API key (the workspace and user are detected from
  the key). Connection settings toggles (default: Jira publish on, Linear
  publish and squash off). Test, then save. The note says "tokens and
  keys are stored in your OS keyring, never in the database".
- **New profile modal**: name (any case, unique) and "start with" (default
  settings / copy settings from <active>).
- **Settings** (per profile). Timesheet: week starts on (Mon/Sun), time format
  (14:30 / 2:30 pm), workday start–end, expected hours per day, show
  weekends. Publishing: publish to nirvana server toggle + server url. Data:
  database path + log count (reveal), export CSV/JSON.
- **Setup** (`/setup`): 3-step wizard. Create profile, then connect (required;
  "save and continue" only enabled after a passing test), then done ("open
  timesheet", "add another connection").

### 6.4 Theme tokens (from `v6-theme.jsx`)

Brand `#FFCB50`. Letter spacing: caps `0.12em`, heading `-0.02em`, display
`-0.03em`, everything else 0.

| token | light | dark |
|---|---|---|
| accent | #BE7E12 | #F0B33A |
| bgDefault | #FFFCF7 | #181715 |
| bgSubtle | #FBF7F0 | #1C1B19 |
| bgMuted | #F3EDE3 | #272522 |
| bgFrame | #F5F0E8 | #121110 |
| bgRaised | #FFFFFF | #211F1C |
| bgInverse | #1F1A14 | #F2EFEA |
| textPrimary | #1F1A14 | #F2EFEA |
| textSecondary | #57534C | #BDB8B0 |
| textTertiary | #706B63 | #A09B93 |
| textDisabled | #BEB8AE | #4F4B45 |
| textAccent | #A35300 | #FFCB50 |
| textOnAccent | #1F1A14 | #FFCB50 |
| textInverse | #FFFCF7 | #181715 |
| borderDefault | #E6E0D6 | #34312C |
| borderAccent | #F0BF4B | #77612C |
| fillAccent | #FFDB85 | #45391C |
| fillAccentSubtle | #FDF1D3 | #3A311C |
| fillNeutral | #F1ECE3 | #2A2825 |
| fillNeutralStrong | #969188 | #6E6A62 |
| fillHover | #F3EDE3 | #272522 |
| fillPressed | #E6E0D6 | #34312C |
| fillAccentHover | #FFCB50 | #52431F |
| fillAccentPressed | #F0BF4B | #5E4D23 |
| statusSuccess | #2F7A3F | #8FCB7A |
| statusWarning | #9A5F08 | #F0B86E |
| statusDanger | #B03A22 | #E66C5C |
| bgOverlay | rgba(31,26,20,.18) | rgba(18,17,16,.6) |
| shadowSm | 0 1px 2px rgba(40,30,20,.08) | 0 1px 2px rgba(0,0,0,.3) |
| shadowLg | 0 12px 32px rgba(40,30,20,.10), 0 2px 6px rgba(40,30,20,.06) | 0 16px 40px rgba(0,0,0,.40), 0 3px 10px rgba(0,0,0,.25) |

borderFocus = accent. The app keeps only the first shadowLg layer, since iced
draws one shadow per container. The logo is a flat sun/stopwatch SVG (6 rays,
crown, button), drawn in brand color. Geometry is in `V4Logo` in `v6-theme.jsx`.

### 6.5 Type, spacing, states

- Fonts: **JetBrains Mono** (UI, the default 13px) and **Inter** (headings and
  the wordmark, weight 700). Bundle both. Do not load them from Google Fonts at
  runtime.
- Sizes in use: 68, 40, 30, 24, 18, 16, 14, 13, 12, 11, 10.
- Line heights are unitless tokens: none 1, tight 1.25, snug 1.4, default 1.5,
  relaxed 1.6. They follow size: 68–30 → none, Inter headings → tight, 16–14 →
  snug, 13–12 → default, 11–10 → snug. Only paragraphs (relaxed) and kbd
  (default) differ. Every text element sets its line height explicitly.
- Tabular numbers for all times and durations. Labels are 10px uppercase with
  caps tracking.
- Radii: 4 (inputs, chips, small), 6 (buttons, cards), 8 (panels, modals), 10
  (window), 9999 (pills).
- Buttons: 38px tall (30 small). Desktop selects are 26px, web selects 30px.
  Inputs are 36px tall.
- Interaction: hover and pressed change only the fill (fillHover/fillPressed;
  for primary, fillAccentHover/fillAccentPressed). Size, border and text stay
  put. Timeline blocks get a 1px accent ring on hover and 2px when pressed or
  selected. Focus is a 2px accent outline at offset 2, keyboard only.
  Disabled is 38% opacity in light and 28% in dark, with the arrow cursor.
  Every pressable uses the pointing-hand cursor.
- Key hint chips (`[s]`) use the accent-subtle fill with borderAccent and
  textAccent.
- Scrollbar: a thin thumb in a 10px gutter, no track. The thumb is 6px wide
  (inset 2, radius full) in textDisabled, 8px (inset 1) in fillNeutralStrong
  on hover and in textTertiary while dragging. The inset is a transparent
  border on the scroller. The design's 32px minimum thumb length is not
  possible in iced 0.14 (2px minimum).

### 6.6 Keyboard

Desktop: `s` start (switch while tracking), `x` stop, `r` resume, `w` switch
back, `p` publish, `v` overview, `o` open web, `,` settings, `esc` cancel /
done, `↵` confirm. Global: ⌃⌥S start/switch, ⌃⌥X stop, ⌃⌥O open web.

## 7. Analysis: slot publish state

**Model.** A slot is published per *target*. A target is the slot's ticket
connection when it has `publish = true`, plus every Karma connection with
`publish = true`. The slot's state is **derived** from `publish_entries`, never stored:

| Entries of the slot | State |
|---|---|
| none | **unpublished** |
| at least one pending, claimed in the last 60 s | **pending** |
| no ok entry, at least one failed or stuck | **failed** |
| every entry ok | **published** |
| some ok, some failed or stuck | **partial** (Karma stage) |

- A pending entry (both NULL) is being published. Once it is stuck
  (claimed more than 60 s ago, e.g. after an interrupted publish) it counts
  as failed, because the backend may have received it, and it is retried
  with `--retry`.
- The CLI `list` has a PUBLISHED column that marks published slots with
  `✓`, pending with `○` and failed with `×`. Unpublished slots get no
  marker.
- The CLI `show` takes a slot ID or a time (`--at`), like `delete`, and
  shows the slot with a row per target: connection, state (pending,
  published, failed or stuck), publish time and error, cut to 50
  characters. `--show-errors` lists the full errors under the table.
- Whether an unpublished slot is sent depends on its connection's `publish`
  setting at publish time, not on its state. Unpublished counts (footer,
  publish button, week header) come from the same selection publish uses,
  so slots of connections with `publish = false` are not counted.
- Turning `publish` off later keeps published slots published and
  read-only.
- Partial needs more than one target per slot, so it is added with the
  Karma connection kind. Until then a slot has one target, its ticket's
  connection, and the state is unpublished, failed or published.

When a publish starts, the in-scope targets are snapshotted as `pending`
entries. Turning on a new target later (e.g. a Karma connection) therefore doesn't
mark the whole history partial. Backfilling old logs to a new target is a
separate, explicit action ("send history to Karma").

**Showing it (existing tokens only):**

- Markers: `●` accent = unpublished, `✓` statusSuccess = published,
  **`◐` statusWarning = partial**.
- Desktop lists and web day cards: ◐ plus "partially published". The footer
  and the publish button count partial slots as pending
  (`publish · 2 retry`).
- Week grid block: published styling with a statusWarning left border.
- Edit drawer: a per-target list, e.g. `✓ acme · Jira` and
  `× nirvana server · unreachable`. A slot becomes **read-only as soon as any
  external target is ok**. Deleting a published slot is allowed, and the
  frontend warns before it.
- Publish modal: one section per target. Partial slots are listed only under
  the targets they're missing. If a target's health check is failing, the
  modal warns before publishing ("nirvana server unreachable: these logs stay
  partial") and still allows publishing to the rest.

**Publishing again.** `publish` only sends unpublished slots. Failed slots
(and the missing targets of partial slots) are sent only with `--retry`.
CLI: `nirvana publish [--target <name>] [--retry]`.

- Jira and Linear: no markers and no remote IDs are stored, so a retry after
  a timeout or unknown result can post a duplicate. Retries stay manual.
- Karma: send raw slots keyed by `slots.uuid`, and Karma is idempotent on it.
  Retries are safe. Optionally, the desktop retries
  Karma-only failures in the background once the health check recovers.
- Squash + retry: rebuild the entry from that ticket and day's slots that
  have no ok entry for that target. Slots added to an already-published day
  create a new worklog or comment. Never merge them into an existing one.

## 8. Karma

Karma is a standalone multi-user server for storing slots, built with Elixir
Phoenix, Ecto and Postgres (decision 9). In Nirvana it is an egress only
integration next to Jira and Linear: slots are only published to it. It is
deployed as a container.

**Requirements.**

- No emails. Links with one-time tokens are written to the container logs or
  handed out by the admin.
- Bootstrap: when the admin deploys Karma, the logs contain a link with a
  token that creates the admin account.
- Admin password reset: reset password writes a link with a token to the
  logs.
- Every other account is created by the admin in the admin console. When a
  user forgets their password, the admin resets it and sends them a link to
  set a new one.
- Admin console: list users, add and delete users, change roles, and bulk add
  users from a CSV pasted into a text area (columns like username, role).
- Login: password, Entra ID (Microsoft SSO) or both, switched by the admin. An
  Entra ID login is linked to the account the admin created.
- API tokens: a logged-in user creates a token, used by Nirvana to publish.
- Main page: a user without a special role sees their published slots by
  month and can mark a month as finished. A finished month is frozen, and only
  the admin can unfreeze it. The admin sees which users finished which months.
- Slots cannot be edited. A slot is fixed by deleting it and publishing a new
  one.
- Manager role: sees the slots of the employees they oversee and exports
  reports.
- API: publish slots (public API), and for the web page login, deleting slots
  and reports.

**Proposed design (not decided yet, see §9).**

- API: JSON REST under `/api/v1` with an OpenAPI spec (`open_api_spex`),
  not GraphQL. The public API is one resource (slots) and a token check, so
  Absinthe adds a schema layer and a second error model for no gain.
- Web: server-rendered pages (controllers and HEEx templates, no LiveView,
  decision 56) calling the same contexts as the API controllers
  (`Accounts`, `Timesheets`, `Reports`, `Settings`), so both entry points
  share one implementation.
- Password login from `mix phx.gen.auth --no-live` with the email flows
  (magic link, confirmation) removed. One-time tokens (bootstrap, reset,
  invite) are stored hashed in `users_tokens` and expire. The reset button is
  rate limited and does not reveal whether the account exists.
- Bulk add: parse with NimbleCSV, validate every row, insert in one
  `Ecto.Multi`. Any invalid row fails the whole import with per-row errors.
  The result lists the invite links.
- Entra ID: OIDC through `assent`, with a tenant-specific authority (not
  `/common`) and a `tid` check. Users are never created on login. The first
  login matches the pre-created user by UPN (`preferred_username`) within the
  tenant and stores the immutable `oid`. Later logins match only on `oid`.
  The tenant, client ID and client secret are set in the admin console
  (decision 45), with the client secret encrypted at rest.
- Managers (decision 44): a nullable `users.manager_id`.
- IP allowlist (decision 51): behind a reverse proxy the client IP comes
  from `X-Forwarded-For`, trusted only from the proxy's address.
- Tickets (decision 49): `tickets(id, source_kind, source_host, ticket_key,
  title, url)`, unique on `(source_host, ticket_key)`, shared by all users.
  Nirvana already stores hosts normalized (`normalize_host`), so the same
  site has one spelling. A Jira issue moved to another project gets a new
  key and becomes a second ticket. That is left to the user, who can change
  the key.
- API tokens (decision 43): random opaque tokens (`karma_<random>`),
  stored as SHA-256, shown once, with a name, `last_used_at`, optional
  expiry, revocation and a publish scope.
- Publish: `POST /api/v1/slots` with a batch, keyed by `(user_id, uuid)`. A
  new uuid is inserted, the same uuid with the same data is ok (retries are
  safe), the same uuid with different data is a conflict, and a slot in a
  finished month is rejected. The error is stored in the Nirvana publish
  entry. Running slots are never sent. A slot carries its uuid, start (RFC
  3339 with offset), stop, ticket key, title and URL, and the kind and host
  of its source connection.
- Month closures: `month_closures(user_id, month, closed_at, reopened_at,
  reopened_by)`.
- Month boundary (decision 48): Nirvana stores `started_at` as a UTC instant
  and finds the local day with the computer's time zone (as squashing does).
  At publish it sends start and stop with that offset (DST included), e.g.
  `2026-02-01T00:30:00+01:00`, with no Nirvana schema change. Karma stores
  the UTC instant, the offset and `local_date`, indexed by
  `(user_id, local_date)`.
  - A slot belongs to the day and month it started on, so a slot from
    31 January 23:00 to 1 February 01:00 counts in January.
  - Publishing or deleting a slot whose `local_date` is in a frozen month is
    rejected.
  - Times are shown in the slot's own offset, not the viewer's time zone.
  - A retry compares the UTC instants and the ticket, not the offset, so a
    retry from another time zone does not conflict.
  - Karma checks the offset is within ±14 h and stop is after start.
  - The offset is where the computer is at publish time, not where the work
    was done, so publishing later from another time zone can move slots near
    midnight by a day. If that matters, Nirvana can store the offset when a
    slot starts (new column and migration).
  - Company-wide reports mix local days of users in different time zones.
- Container: `mix phx.gen.release --docker`, configured by environment
  (`DATABASE_URL`, `SECRET_KEY_BASE`, `PHX_HOST`, Entra ID settings).
- Development: Postgres runs in a container (decision 54). Primary keys are
  the Phoenix default (decision 53). No releases yet (decision 55).

**Nirvana side.** The `karma` connection kind has a host and an API token. It
never loads, syncs or owns tickets, so ticket resolution skips it. Testing it
calls an authenticated endpoint (e.g. `GET /api/v1/me`). It has a `publish`
setting and no `squash`, since Karma stores raw slots. A slot is published to
its ticket's connection and to every Karma connection of its profile with
`publish` enabled, which brings in the partial state (§7).

**CI.** `ci.yml` is Nirvana's workflow. A `changes` job filters by path,
so its jobs run only on Nirvana changes, and `ci-ok` passes when the filter
skipped them. Karma gets its own workflow, `karma.yml`, with no code shared
between the two. The CI work is one PR, with one commit per step.

- `ci.yml` keeps its jobs as they are, including `e2e` and `coverage`
  outside `ci-ok`, and release stays there, Nirvana only.
- `karma.yml` runs on every PR and push to `main`, with its own `changes`
  job for `karma/**` and its own `karma-ok` required check, which passes
  when the filter skipped the Karma jobs. Workflow-level `paths:` filters
  are not used, because a skipped required check stays pending and blocks
  the merge.
- `karma.yml` jobs: `build` (`mix format --check-formatted`,
  `mix deps.unlock --check-unused`, `mix compile --warnings-as-errors`, in
  one job because the HEEx formatter plugin needs the deps) and `test`
  (`mix test` with a Postgres service container). `deps` and `_build` are
  cached, keyed on the runner, `mise.toml` and `mix.lock`. A `container`
  job (`docker build`, no push, decision 55) comes with the release
  container, which is skipped for now.
- The `lint` job in `ci.yml` installs only the tools hk uses, so it needs
  no Elixir.
- Commits:
  1. `ci: run rust jobs only when rust code changes`
  2. `build(karma): add erlang and elixir to mise`
  3. `feat(karma): create the phoenix project`
  4. `ci(karma): add build and test jobs`

## 9. Open questions

1. The per-profile DB path in the design versus the single-DB decision:
   adjust the copy on the profile card, Settings → data and setup ("logs are
   stored in …").
2. The web server runs inside the desktop app and headless with
   `nirvana serve` (§3 #10). How does the desktop detect profile creation
   done in web (shared process, or DB change notification)?
3. Notes: export them before dropping the column?
4. Linux packaging format (AppImage / deb / Flatpak) and Linux tray support
   (AppIndicator / StatusNotifierItem, not shown on GNOME without an
   extension). Global shortcuts on Wayland need the XDG GlobalShortcuts
   portal.
5. Logging to the terminal when running with `cargo run` (dev mode): stdout
   or stderr, and should it replace or add to the log file?
6. Release boundary: the first standalone release (Stage 1 CICD) freezes the
   DB and config schema it ships. Later changes then need migrations and
   fixtures from that release too. Until then, 1.0 migrations can still be
   edited.
7. Deleted connections in Nirvana (decision 52), for later: a few current
   behaviors around them are odd, e.g. how their slots show up when
   publishing to Karma.
8. End-to-end tests between Nirvana and Karma, for later. Not important
   yet.

## 10. Security notes

- The local server manages tokens, so: bind to `127.0.0.1` only, validate the
  `Host` header against `127.0.0.1:<port>` (against DNS rebinding), and never
  return tokens over the API. A mutating request needs
  `Content-Type: application/json` and an `Origin` of
  `http://127.0.0.1:<port>` when `Origin` is present. Every `/api` request
  needs the web key (§3 #36) as a bearer header, which keeps out other OS
  users, who can reach `127.0.0.1` and set any header. No TLS: loopback
  traffic never leaves the machine. Browser extensions will later need an
  origin allowlist and use the same key.
- Keyring: service `nirvana`, account =
  `nirvana_<profile>_<connection>_<key>` stored in `credentials`. The key is
  random so a dev and a production DB never overwrite each other's entries. The `env` store reads
  the token from the `NIRVANA_` environment variable named in `credentials`.
  Without a stable macOS Developer ID signature the keychain prompts after
  every update, so signing is part of CICD.
- Tokens in memory: `secrecy::SecretString`. Redact them in logs.

## 11. Stage order (details in the roadmap)

1. **Prep**: CI, hk hooks, conventional commits, GitHub settings (§12),
   mise tasks, dprint.
2. **Cleanup**: remove the GUI crate, TUI stub, Zed settings, unneeded
   configs/attributes. Update deps and AGENTS.md.
3. **Logging**: logging module, in place before any code changes so DB and
   settings migrations are logged.
4. **Database**: 0.3 fixtures, async + SeaORM, 0.3 detection + backup +
   baseline, profiles, connection settings, publish entries, uuid, slots and
   tickets changes, drop notes, migration tests.
5. **Config**: 0.3 detection + backup, schema_version 2, active profile,
   `[log] level`, migration tests.
6. **Keychain**: `secret_store` moved to `credentials`, keyring on macOS,
   Windows and Linux, injectable store with mock tests, manual keyring
   tests, Windows and Linux arm64 CI.
7. **Profiles and connections CLI**: CLI rework, nullable identity,
   user-driven token move, `env` store.
8. **Tickets**: commands + tests, async title/description
   sync.
9. **Linear** integration.
10. **Publishing**: fan-out, squash, per-entry errors, retry, sub-minute rule,
    ranges.
11. **Core API review**, then **CICD** (first standalone release). Then the
    **Stage 1 review**.
12. **Design tokens**, then the **local API server**, then the **Iced
    desktop**, then the **Leptos web**, then **CICD** (signed bundles). Then
    the **Stage 2 review**.
13. **Karma** (stage 3), starting with the CI split.
14. **GUI rewrite** (stage 4).

## 12. Git and GitHub workflow

History is linear everywhere. There are no merge commits.

### 12.1 Branches

- `main` is the integration branch. Changes land only through PRs. Releases
  are the `v*` tags on `main`.
- Feature branches come off `main`, one per roadmap item, named
  `<stage>/<topic>` (e.g. `prep/ci`, `cleanup/remove-gui`). They are
  short-lived and deleted after merge.

### 12.2 Pull requests

- One roadmap checkbox per PR. The PR ticks its checkbox in the roadmap.
- Open PRs as drafts early so CI runs. Mark ready when it is ready for review.
- The PR title is a conventional commit (`feat(core): ...`). It becomes the
  squash commit message, so CI checks the PR title. Commits on the feature
  branch do not need to be clean.
- Keep the feature branch up to date by rebasing on `main` and force
  pushing the feature branch (never `main`).
- What a review checks is listed in `AGENTS.md` (Reviewing PRs).

### 12.3 Code review

GitHub does not allow approving your own PR, so required approvals are 0 and
reviews come from agents:

1. Before marking ready: `/code-review` locally on the branch.
2. On the PR: `/code-review <PR#> --comment` posts findings as inline
   comments. Each comment is fixed or answered, then resolved. Unresolved
   comments block the merge.
3. Stage 1 and Stage 2 reviews: `/code-review ultra` on `main`, plus a
   manual read of the diff since the previous stage.

### 12.4 Merging

- Feature branch into `main`: **squash merge** in the GitHub UI. GitHub
  signs the squash commit with its own key, which shows as Verified.

### 12.5 Releases

1. On an up to date `main` with a clean working tree, run
   `mise run release [version]`. Without a version it is computed with
   git-cliff from the commits since the last `v*` tag (`cliff.toml`, breaking
   changes bump the minor version while on 0.x). From a pre-release tag
   git-cliff only bumps the pre-release, so give the version explicitly.
2. The task shows the release notes, commits the version bump to
   `Cargo.toml` and `Cargo.lock` and the new section in `CHANGELOG.md` on a
   detached `HEAD`, pushes it as `release/v<version>` and opens the PR
   `chore(release): v<version>` with the notes as its body. No local branch
   is created.
3. Optionally add a summary below the version heading in `CHANGELOG.md` on
   the release branch. Squash-merge the PR once `ci-ok` and `pr-title` pass.
4. CI on the push to `main` runs the `version` job: the pushed commit changes
   the workspace version and it has no tag yet, so the `release` job runs
   after `ci-ok` and the e2e tests
   pass. It takes the installers and Linux binaries from the same run, or
   from the PR run when the push is skipped as already tested, packages the
   Linux binaries as `Nirvana-<version>-linux-<arch>.tar.gz`, writes
   `SHA256SUMS`, attests the build provenance and creates the release
   `Nirvana <version>` with the notes from its section in
   `CHANGELOG.md`. `gh release create`
   creates the tag `v<version>` on the pushed commit. Versions with a
   pre-release part are marked as pre-releases.

A failed `release` job can be re-run with **Re-run failed jobs**. The tag
is created only when the release is published, so a failed job leaves no
tag behind, at most a draft release to delete.

If another PR merges right after the release PR, the queued run of the
release PR can be cancelled and the next run does not release, because its
commit does not change the version. Re-run the cancelled run to release.

### 12.6 GitHub settings

Account (Settings → SSH and GPG keys):

- The SSH signing key is added as a **Signing key** (not only as an
  authentication key), otherwise commits do not show as Verified.

Repository → Settings → General:

- Pull Requests:
  - Allow merge commits: **off**.
  - Allow squash merging: **on**, default commit message **Pull request
    title**.
  - Allow rebase merging: **off**.
  - Always suggest updating pull request branches: **on**.
  - Allow auto-merge: **on** (used by the release PR).
  - Automatically delete head branches: **on**.
- Releases: Enable release immutability: **on**.

Repository → Settings → Actions → General:

- Workflow permissions: **Read repository contents and packages permissions**.

Repository → Settings → Environments → **`release`**:

- Deployment branches and tags: **Selected branches**, `main`.

Repository → Settings → Rules → Rulesets → New branch ruleset **`main`**:

- Enforcement status: **Active**. Target branches: `main`. Bypass list:
  empty.
- Restrict deletions: **on**.
- Require linear history: **on**.
- Require signed commits: **on**.
- Require a pull request before merging: **on**
  - Required approvals: **0**.
  - Require conversation resolution before merging: **on**.
  - Allowed merge methods: **Squash** only.
- Require status checks to pass: **on**
  - Require branches to be up to date before merging: **on**.
  - Status checks: **`ci-ok`**, **`karma-ok`** (once `karma.yml` exists)
    and **`pr-title`**.
- Block force pushes: **on**.

Repository → Settings → Rules → Rulesets → New tag ruleset **`releases`**:

- Enforcement status: **Active**. Target tags: `v*`. Bypass list: empty.
- Restrict updates: **on**.
- Restrict deletions: **on**.
- Block force pushes: **on**.

Tag creation stays open, so the CI token can create release tags.
