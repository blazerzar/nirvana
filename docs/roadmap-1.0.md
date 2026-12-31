# Roadmap to 1.0

Stage-by-stage checklist for 1.0. Decisions, design summary and analysis live
in [implementation-guide-1.0.md](implementation-guide-1.0.md).

Main goals that need to be achieved before shipping 1.0:

- rewrite and refactor core (async + SeaORM), introduce tests, new features,
- replace Tauri with Iced,
- add server-rendered Leptos with Alpine plus a REST API into the nirvana
  binary for the local web,
- have automatic releases and testing using CICD.

To achieve this, we will first start clearing old stuff, then we will modify
some and finally start adding. Each module will be worked on individually. We
must keep migration from v0.3.0-alpha to v1.0.0 fully compatible (DB and
config.toml).

We will replace some tools:

- Tombi with dprint (TOML, YAML, JSON),
- Justfile with Mise tasks (mise.toml already exists, cross platform),
- perhaps some more if we find more appropriate tools.

TUI is dropped for 1.0; the binary is CLI + GUI + local web server.

We will be coding this by hand, using an agent only for review, guidance and
question answering.

## Prep

- [x] Get CI going at least for tests (fmt, clippy, test on macOS, Windows, Linux).
- [x] Get git hooks using hk for linting and formatting.
- [x] Use conventional commits from now on (commit-msg check in hk, PR title
      check in CI).
- [x] Sign commits and tags with SSH key (commit.gpgsign, tag.gpgsign).
- [x] Set GitHub repository settings and rulesets for main and dev-1.0
      (implementation guide §12).
- [x] Move justfile recipes to mise tasks.
- [x] Use dprint for formatting.
- [x] Update AGENTS.md with new tooling.

## Cleanup

- [x] Remove not needed config files.
- [x] Remove GUI crate - idle detection will be taken from main later, tray and
      menu bar code will be rewritten.
- [x] Remove TUI stub with ratatui and crossterm.
- [x] Remove not needed git attributes.
- [x] Remove Zed local settings - we may introduce this back later.
- [x] Remove the agent.md pointer if not needed.
- [x] Update local deps.

## Logging

Created before we start changing code, so DB and settings migrations are
logged from the start.

- [x] Add logging module.

## Database

- [x] Capture 0.3.0-alpha fixtures: build the `v0.3.0-alpha` tag and create a
      DB (connections, plaintext credentials, tickets, closed, running and
      published slots, notes) and config.toml files (0.1 flat, 0.2 without
      `[idle]` and 0.3 sectioned). Check them into the repo, never edit them.
- [x] Make core async (tokio, async reqwest).
- [x] Add SeaORM and replace the raw SQL migration files with SeaORM
      migrations (0001 and 0002 rewritten as the baseline).
- [x] Adopt <= 0.3.0-alpha DBs: baseline migrations skip their work when
      user_version is 2 (every released 0.x DB). Back up the DB
      to `data_dir/backup` with `VACUUM INTO` before applying pending
      migrations. Log every step.
- [x] Add profiles table - single DB, existing data becomes one profile with
      all connections. Add profile_id to connections, unique name per profile.
      Deleting a profile cascades to its connections and tickets.
- [x] Add settings to connections - a settings table per connection kind
      (`jira_settings` with publish and squash), replacing global
      publish_squashed_worklogs. Credentials table and secret_store stay
      (plaintext support).
- [x] Add uuid to slots (needed for idempotent publishing to Karma).
- [x] Check entity attributes match the schema: ids use
      `auto_increment = false` on rowid primary keys.
- [x] Check the duplicate connection name inside the insert transaction,
      backed by a unique index so concurrent adds cannot create duplicates.
- [x] Add publish entries table (slot_id, connection_id, published_at, error)
      with slot link - covers multiple targets and per log errors. Published
      slots get a synthetic ok entry, then drop published_at.
- [x] Slots: add profile_id (deleting a profile cascades), drop
      connection_id (check it matches the ticket's first), one running slot
      per profile.
- [x] Tickets: add profile_id, title (from summary), synced_at,
      nullable connection_id, no unique key besides id, deleting a profile
      cascades.
- [x] Remove note column (decide if notes get exported first).
- [x] Add DB migration tests: fixture DB created by 0.3.0-alpha (connections,
      credentials, tickets, slots incl. running and published) migrates
      correctly to the new schema without data loss. A fresh DB ends with the
      same schema as a migrated one. A backup is created. Baseline
      migrations are skipped for user_version 2 and recorded as applied.
- [x] Keep these fixtures in the repo and run them in CI so every future
      migration is tested against today's data.

## Config

- [x] Move config into a `config/` module with one file per old format (0.3
      sectioned). Each only parses TOML and returns the latest config
      interface.
- [x] Detect an old config.toml (schema_version 1), back it up to
      `data_dir/backup` and migrate. Log every step.
- [x] Fail on parse errors instead of falling back to defaults and
      overwriting the config.
- [x] Bump schema_version to 2, one migration step per version.
- [x] Replace active_connection with active profile.
- [x] Remove publish_squashed_worklogs (moved into connections).
- [x] Save only non-default values and keys already present in config.toml.
- [x] Add `[log] level`.
- [x] Add config migration tests: 0.1 flat, 0.2 and 0.3.0-alpha sectioned
      config.toml fixtures migrate correctly (active connection dropped,
      machine settings kept, missing sections get defaults).
- [x] Add integration tests for nirvana-core (`crates/nirvana-core/tests/`,
      through the public API) opening a 0.3.0-alpha data dir (fixture DB and
      config.toml): the active profile resolves, and the migrated
      connections, tickets and slots (incl. the running one) are usable.

## Keychain

- [x] Move secret_store from connections to credentials (default plaintext,
      every 0.3 row is plaintext).
- [x] Add support for storing connection tokens in keychain (keyring-core),
      macOS, Windows, Linux. The credentials row holds the keyring account
      instead of the token. Show keyring availability in `nirvana info`.
- [x] Add keyring tests that are run manually on full machines (macOS,
      Windows, Linux with gnome-keyring and with KWallet).
- [x] Add tests with the `keyring_core` mock store for storing, reading and
      deleting keyring tokens, deleting the keyring entry when adding a
      connection fails and parsing `SecretStore`. The store must be injectable
      through a store factory (decision 19).
- [x] Build and test on Windows arm64 and Linux arm64 in CI
      (`windows-11-arm`, `ubuntu-26.04-arm`).

## Profiles and connections CLI

- [x] Rework the CLI for profiles and connections. The interactive picker
      offers Keyring only when the keyring is available.
- [x] Make `connections.identity` nullable: only Jira Cloud has one (the
      email). Do not ask for a username for Jira DC and set it to NULL for
      existing `jira-dc` rows.
- [x] Add the `linear` connection kind: host and token, no identity, no
      settings yet.
- [x] Let users move plaintext tokens into the keyring.
- [x] Add the `credential` command: `credential list`, `credential update`
      and `credential move`.
- [x] Add `connection edit` to change name, identity or host. It replaces
      `connection rename`.
- [x] Fix error messages of the errors these commands return (decision 21):
      no `{0}` in `#[from]` variants (config, I/O, DB, keyring), lowercase
      CLI messages (`connection '{query}' not found`).
- [x] Check there is correct and sufficient logging.
- [x] Add integration tests for nirvana-core (`crates/nirvana-core/tests/`,
      through the public API) covering the profile and connection flows.

## Settings, logs and config CLI

- [x] Add commands for reading and setting connection settings.
- [x] Add commands for reading and clearing logs.
- [x] Add commands for reading, setting and unsetting config.

## Tickets

- [x] Keep tickets unique per connection.
- [x] Add `ticket list`.
- [x] Add `ticket load`.
- [x] Add `ticket delete`.
- [x] Add `ticket sync`.
- [x] Add `nirvana profile create` - a fresh DB has no profile, so connections
      cannot be added until one is created.
- [x] Decide how owning connection is resolved when profile has multiple
      connections (proposal in the implementation guide).

## Tracking

- [x] Add a mise task that sets up a dev DB: a profile and jira-cloud,
      jira-dc and linear connections with credentials from Infisical
      (through the existing connect scripts).
- [x] Add a shared `parse_time` in `cli/time.rs`. Core rejects future times
      with `DomainError::FutureTime`.
- [x] Add `start <KEY> [--at <time>] [--connection <name>]`. A running slot
      is stopped and the new one started in a single transaction. A ticket
      that is not stored is loaded from the connections (`--connection`
      limits the lookup to one), `--connection` also selects among stored
      tickets with the same key. A backdated start must not overlap closed
      or published slots. The interactive picker returns on Esc instead of
      calling `std::process::exit`.
- [x] Add `stop [--at <time>]`.
- [x] Add `resume [--at <time>]`: starts the previous ticket while stopped.
- [x] Add `status`: check if we are tracking and which ticket
- [x] Add `switch [--at <time>]`: switches to the previous ticket while
      tracking, in a single transaction.
- [x] Add `list` with `--show-ids`.
- [x] Add `edit (<ID> | --at <time>) [--ticket <KEY>]
      [--connection <name>] [--start <time>]
      [--stop <time> | --duration <duration>]`: validate overlaps, published
      slots are read-only. `--stop ""` reopens the slot
      (one running slot per profile, no overlap). `--duration` sets the stop
      from the start.
- [x] Add `delete (<ID>|--at <time>) [-y]`: by ID (from `list --show-ids`) or by time (`--at`, the
      slot active at that time), with confirmation.
- [x] Add `add <KEY> --start <time> (--stop <time> | --duration <duration>)
      [--connection <name>]`. The ticket is resolved like in `start`.
- [x] Add integration tests for nirvana-core (`crates/nirvana-core/tests/`,
      through the public API) covering the tracking flows.

## Linear

- [x] Add scripts for obtaining Linear ticket information.
- [x] Rewrite scripts for JIRA and Linear and clean them up.
- [x] Add Linear integration - GraphQL, ticket title only. The connection
      host is the workspace URL (`linear.app/<workspace>`), used for issue
      URLs and for the API endpoint (`api.linear.app/graphql`).
- [x] Build HTTP clients with `reqwest::Client::builder()` (timeout set on the
      client instead of per request).

## Publishing

- [x] Add `linear_settings` (`publish`, `squash`, both off by default) with
      migration, entity and `settings get/set` support, created when a
      Linear connection is added.
- [x] Reimplement publishing: a slot is published to its ticket's
      connection when that connection has `publish` enabled. Jira as
      worklogs, Linear as comments (`Logged <duration>, started <date time offset>.`).
- [x] Squash per ticket per local day when `squash` is enabled. A slot
      belongs to the day it started on. The worklog or comment starts at
      the earliest slot start of the day and lasts the summed duration.
- [x] No rounding - Jira rejects worklogs under 60 s, so such entry fails
      a local check with error and stays unpublished.
- [x] Per log errors stored in publish entries. A publish claims its slots
      first (pending entries inserted with on conflict do nothing, failed
      entries reset to pending on retry) and sends only the claimed ones,
      so concurrent publishes do not post duplicates.
- [x] CLI: `publish [--target <name>] [--start <time>] [--stop <time>]
      [--all] [--retry]`, today by default. Slots started in the range are
      selected, like in `list`. Only unpublished slots are sent, failed ones
      only with `--retry`.
- [x] Fix error messages of the errors publishing returns (decision 21).
- [x] Derive slot publish state from publish entries: unpublished, pending,
      failed, published (see the implementation guide).
- [x] Show the publish state of each slot in `list` as a marker (published,
      pending, error), returned by core with the slots.
- [x] Allow deleting a stuck slot (pending entry claimed more than 60 s
      ago) after a confirmation.
- [x] Add a `show` command that shows one slot fully (publish state per
      target with errors).

## E2E tests

- [x] Refactor test helpers (factories) for unit tests.
- [x] Add linear connection to test service.
- [x] Add the `env` secret store for e2e tests: the credentials
      row holds the name of the environment variable with the token, which
      must start with `NIRVANA_`. Hidden from `--help` and the interactive
      picker, available in all builds.
- [x] Add e2e tests for nirvana: run the built release binary in CI against
      the real Jira and Linear APIs, with tokens from Infisical through
      the `env` secret store.
- [x] Add core integration tests for `ticket load` and `ticket sync` using
      mocks, for Linear and Jira. They pass the mock URL in directly. The
      wiremock mocks are shared with unit tests through `test-support`.
- [x] Add core integration tests for publishing using mocks, for Linear and
      Jira: publish state of sent and failed slots and retry.

## Nirvana API

- [x] Check for blocking calls inside async code (sync `std::fs` in config,
      storage and logs, `dialoguer` prompts).
- [x] Publishing: read the slots to publish inside the claim transaction,
      so a slot edited or deleted between the read and the claim is not
      sent with stale data and does not fail the whole publish.

## CICD

- [x] Release automatically: `mise run release` opens a PR that bumps the
      version (git-cliff from conventional commits), CI tags and releases
      after the merge (implementation guide §12.5).
- [x] Keep a `CHANGELOG.md`, updated in the release PR and used for the GitHub
      release notes (implementation guide §12.5).
- [x] Attest release builds in CICD (release tags stay unsigned).
- [ ] This is the first time we are having a full standalone result.

## Stage 1 review

This will be the first milestone: complete core and CLI. We will do a
thorough review to make sure we are not bringing any problems into the next stage.

## Design tokens

- [x] Single Rust source of v6 tokens (light, dark) used by Iced theme and
      generated web CSS variables.
- [x] Bundle JetBrains Mono and Inter fonts.

## API

- [x] Core: test a connection before saving it (`test_new_connection`),
      export `IntegrationError` and `SecretError`.
- [x] API base (error status mapping, JSON and query extractors, info as in
      `nirvana info`) and profile endpoints.
- [x] Connection and connection settings endpoints, including testing an
      unsaved connection.
- [x] Credential endpoints.
- [x] Tracking endpoints: status, start, stop, resume, switch.
- [x] Slot endpoints: list, add, show, edit, delete.
- [x] Ticket endpoints: list, load, sync, delete.
- [x] Ticket list pagination with `limit` and `offset`.
- [x] Publish endpoint.
- [x] Core: `edit_slot` takes a duration and computes the stop from the
      start read inside the edit transaction, so CLI and web do not read
      the start first.
- [ ] Core: `delete_slot` checks pending publish entries after the slot is
      found in the active profile, so a slot of another profile is not found
      instead of being published.
- [x] Analyze design if we should put it in nirvana or core: nirvana
      (implementation guide §3 #10).
- [x] Axum server bound to 127.0.0.1, Host and Origin checks, never return tokens.
- [x] Default port 5167, configurable.
- [x] Core: web key in `web.key` in the data dir (`0600`), created when
      missing, and `nirvana serve --key` and `--rotate-key` (implementation
      guide §3 #36).
- [x] Require the web key on `/api`, GUI and `nirvana serve` open the web
      with `#key=`, pages keep it in `localStorage`.

## GUI

- [x] Create a GUI application using Iced.
- [x] Check if we should rework the API interface of the core.
- [x] Core methods that change the config or profile take `&self`
      (implementation guide §3 #32).
- [x] `list` and `publish` select slots started in the range, and `list`
      also the running slot when the range reaches now (implementation
      guide §3 #34).
- [x] Return the issue URL from core with slots, so frontends do not fetch
      the active connection and build it themselves.
- [ ] Connection health checks (ping every 60 s, latency, auth status),
      shown as the connection status in the GUI.
- [x] Create `Nirvana` once in the GUI boot task, show the window when it is
      loaded (implementation guide §3 #32).
- [x] Change notification in core: broadcast channel, notify after every
      public write (implementation guide §3 #33).
- [x] Local socket from CLI to GUI: socket name in `AppPaths`, `listening`
      reloads the config before broadcasting (implementation guide §3 #33).
- [x] Reload the GUI views on a change notification.
- [x] Single instance through the change notification socket.
- [x] We need to support CLI and GUI in the same binary.
- [x] We need to make sure such binary works on macOS (.dmg).
- [x] We need to make sure such binary works on Windows.
- [ ] We need to make sure such binary works on Linux.
- [x] Start building screens: main (tracking, not tracking), start / switch
      form, publish modal, settings, first launch.
- [x] Overview screen: today, week and month cards and this week by day
      (implementation guide §6.2).
- [x] Listing pane: today by time (running row, publish marks, empty state).
- [x] Listing pane: by ticket view (segmented control).
- [x] Listing pane: unpublished scope with day headers.
- [x] Listing pane: footer (unpublished days and total, link to web).
- [x] Listing pane: expand to full width.
- [x] Listing pane: ticket keys open the issue in the browser, underlined on
      hover.
- [ ] Minimum size for the main window, so the listing pane (at least 400px)
      always fits.
- [x] Idle detection while tracking on macOS and Windows (take from main),
      shown as an empty idle modal.
- [x] Idle modal content (v6 design).
- [x] Idle modal preview strip.
- [ ] Idle detection on Linux.
- [ ] Not tracking reminder.
- [ ] GUI will have its own settings that are related to the GUI application.
- [ ] Update the ticket title when interacting with it (async), enabled by
      a setting.
- [x] Migrate `[gui]` and `[idle]` to desktop settings: remove unused keys
      (font_scale, show_tray_icon), map old themes to light / dark / system
      (new schema_version, backup, migration tests).

## Webserver

- [x] Create web page with server-rendered Leptos and Alpine, assets embedded
      in binary (implementation guide §3 #10).
- [x] `nirvana serve` runs the web server headless.
- [x] Make it possible to toggle it from the settings.
- [x] Setup: profile step, shared form components, a script and stylesheet
      per page.
- [x] Setup: connect and done steps.
- [x] Desktop setup opens web setup at its current step, setup redirects to
      home when the active profile has connections.
- [ ] Redirect to setup when there is no profile or connection.
- [x] Profiles page, sidebar nav links, new and delete profile modals.
- [x] List connections of any profile.
- [x] Connections on the profiles page: list, test, settings, add, remove.
      Connections of other profiles are read only.
- [x] Connection form on the profiles page: name, host, email, token, storage
      and settings saved together. Profile rename.
- [x] Timesheet header (`/timesheet/day`, `/timesheet/month`, `?date=`),
      unpublished total, day / month switch and period navigation.
- [x] Timesheet: add log button and drawer.
- [x] Timesheet: empty month view.
- [x] Timesheet: empty day view.
- [x] Timesheet: fill month view.
- [x] Timesheet: fill day view.
- [x] Timesheet: edit slot.
- [x] Timesheet: empty week view.
- [x] Timesheet: fill week view.
- [x] Timesheet: list layout of the day view, saved in the browser.
- [x] Theme toggle (system, light, dark) in the sidebar, saved in the
      browser.
- [ ] Start building screens: settings.
- [ ] Responsive layouts (below 1250 px and 720 px).
- [ ] Separate profile settings from machine settings.
- [ ] Add commands for reading and setting profile settings.
- [ ] Desktop overview uses the profile's expected hours per day, week start
      and weekends (fixed to 7h, Monday and Mon–Fri until then).

## CICD

- [ ] Continue with deployment goals.
- [ ] macOS signing and notarization, Windows signing, Linux artifact.

## Stage 2 review

This will be the second milestone: finished GUI and web page. We will do a
thorough review to make sure we are not bringing any problems into the next
stage.

## Stage 3: Karma

Karma is a standalone multi-user server for storing slots, built with Elixir
Phoenix, Ecto and Postgres (implementation guide §8). In Nirvana it is an
egress only integration next to Jira and Linear: slots are only published to
it. Karma sends no emails, links with one-time tokens are written to the
container logs or handed out by the admin instead.

### CI

- [x] Run the Rust jobs only when Rust code changes, keeping `ci-ok` as the
      single required check (implementation guide §8).
- [ ] Split CI into one reusable workflow per component (Rust, Karma), called
      from `ci.yml`.
- [ ] Add Karma jobs: format, lint, test, container build.

### Karma server

- [ ] Create the Phoenix project with Ecto and Postgres, containerized.
- [ ] Password login, without email flows.
- [ ] Bootstrap: when no admin exists, log a link with a one-time token that
      creates the admin account.
- [ ] Admin password reset: reset password logs a link with a one-time
      token.
- [ ] Admin console: list users, add and delete users, change roles.
- [ ] Admin resets a user's password: creates a reset link the admin sends to
      the user.
- [ ] Bulk add users: a CSV pasted into a text area (username, role, ...).
- [ ] Entra ID SSO login, linked to the account the admin created.
- [ ] Login method setting: password, Entra ID or both.
- [ ] IP allowlist for the admin console, required when Entra ID is enabled
      and password login is kept for the admin. Set by an environment
      variable or a file in the Karma config directory.
- [ ] API tokens: users create and revoke tokens Nirvana publishes with.
- [ ] Publish API: publish slots, idempotent by slot uuid. Slots cannot be
      edited.
- [ ] Main page: users see their published slots by month.
- [ ] Delete slots: a slot is fixed by deleting it and publishing a new one.
- [ ] Mark a month as finished: the month is frozen, the admin sees which
      months are finished, and only the admin can unfreeze it.
- [ ] Manager role: see the slots of the employees they oversee.
- [ ] Ticket report: time spent on a ticket by all reportees, a single one or
      a subset (HTML or PDF, maybe CSV).
- [ ] API contract as an OpenAPI spec.
- [ ] Tag days (vacation, sick), low priority, Karma only.

### Nirvana

- [ ] Add the `karma` connection kind: egress only (never owns tickets), host
      and API token.
- [ ] Publish slots to Karma connections with `publish` enabled, besides
      their ticket's connection.
- [ ] Do not publish slots of tickets without a connection to Karma.
- [ ] Add the partial publish state (published to some targets, see the
      implementation guide).

## Stage 4: GUI rewrite

Iced is not stable enough, so the GUI is rewritten with Rune, the Rust UI
framework OpenCode uses (implementation guide §3 #41).

- [ ] Rewrite the GUI with Rune.
- [ ] Launch at login.
- [ ] Minimize to the tray (Windows, Linux) and the menu bar (macOS).
- [ ] Tray and menu bar icon shows whether we are tracking and which ticket.
- [ ] Global shortcuts to open Nirvana.

## Nice to have

Not required for 1.0, picked up when there is time.

- [ ] Export slots to CSV and JSON.
- [ ] Rotate the log file.
- [ ] Publishing: stay under SQLite's bound variable limit with thousands
      of slots: claim slots in chunks in `publish --all`, and load the
      publish entries of `list` without binding every slot ID.
