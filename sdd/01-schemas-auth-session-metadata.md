# 01 — Schemas, Auth, Config, Session State & Metadata (`freehand-core`)

## 1. Scope & Upstream Traceability

- **Pinned Commit**: `200c7d95865d81901c6dc2d9a33a64de433e7803` (`0.1.6`)
- **Upstream Source Files & Graphify Node IDs**:
  - `src/freehand/__init__.py` (`src_freehand_init` [C39])
  - `src/freehand/runtime/__init__.py` (`src_freehand_runtime_init` [C22])
  - `src/freehand/safepath.py` (`src_freehand_safepath`, `src_freehand_safepath_check_within`, `src_freehand_safepath_write_bytes`, `src_freehand_safepath_remove` [C84])
  - `src/freehand/runtime/auth.py` (`src_freehand_runtime_auth`, `src_freehand_runtime_auth_home` [C9], `src_freehand_runtime_auth_store` [C8], `src_freehand_runtime_auth_login` [C8])
  - `src/freehand/runtime/tcp.py` (`src_freehand_runtime_tcp`, `src_freehand_runtime_tcp_connect_tcp`, `src_freehand_runtime_tcp_interleave` [C28])
  - `src/freehand/runtime/shellenv.py` (`src_freehand_runtime_shellenv`, `src_freehand_runtime_shellenv_filter_env` [C201])
  - `src/freehand/runtime/pylaunch.py` (`src_freehand_runtime_pylaunch`, `src_freehand_runtime_pylaunch_module_command`, `src_freehand_runtime_pylaunch_child_env` [C32])
  - `src/freehand/runtime/imagefiles.py` (`src_freehand_runtime_imagefiles`, `src_freehand_runtime_imagefiles_image_mime`, `src_freehand_runtime_imagefiles_outgoing` [C116], `src_freehand_runtime_imagefiles_capture` [C7])
  - `src/freehand/runtime/calltrace.py` (`src_freehand_runtime_calltrace`, `src_freehand_runtime_calltrace_trace`, `src_freehand_runtime_calltrace_trace_dir` [C12, C92])
  - `src/freehand/session.py` (`src_freehand_session` [C9], `src_freehand_session_load_settings` [C4], `src_freehand_session_read_settings` [C40], `src_freehand_session_credentials_problem` [C40])
  - `src/freehand/connections.py` (`src_freehand_connections`, `src_freehand_connections_mutate`, `src_freehand_connections_picker_config`, `src_freehand_connections_credential` [C40])
  - `src/freehand/modelmetadata.py` (`src_freehand_modelmetadata`, `src_freehand_modelmetadata_clean`, `src_freehand_modelmetadata_lookup`, `src_freehand_modelmetadata_build` [C77])
  - `src/freehand/modelicons.py` (`src_freehand_modelicons`, `src_freehand_modelicons_icon_for`, `src_freehand_modelicons_norm`, `src_freehand_modelicons_index` [C28])
  - `src/freehand/attachments.py` (`src_freehand_attachments`, `src_freehand_attachments_prepare` [C18], `src_freehand_attachments_budget` [C62])
  - `src/freehand/inputs.py` (`src_freehand_inputs`, `src_freehand_inputs_fileindex`, `src_freehand_inputs_run_shell`, `src_freehand_inputs_image_file` [C18])
  - `src/freehand/usercommands.py` (`src_freehand_usercommands`, `src_freehand_usercommands_expand`, `src_freehand_usercommands_available`, `src_freehand_usercommands_expand_inline` [C125])
  - `src/freehand/stats.py` (`src_freehand_stats`, `src_freehand_stats_totals`, `src_freehand_stats_collect` [C128])
  - `src/freehand/workbench_state.py` (`src_freehand_workbench_state`, `src_freehand_workbench_state_connect`, `src_freehand_workbench_state_patch` [C174])
  - `src/freehand/limits.py` (`src_freehand_limits`, `src_freehand_limits_rpc`, `src_freehand_limits_chatgpt` [C29])
  - `src/freehand/meter.py` (`src_freehand_meter`, `src_freehand_meter_slam`, `src_freehand_meter_bar` [C47]), `src/freehand/brand.py` (`src_freehand_brand` [C171]), `src/freehand/style.py` (`src_freehand_style` [C139]), `src/freehand/terminal_theme.py` (`src_freehand_terminal_theme_terminaltheme` [C124], `src_freehand_terminal_theme_colorparser` [C27])
- **Graphify Communities**: `C8, C9, C18, C22, C27, C28, C29, C32, C39, C40, C47, C62, C77, C84, C92, C116, C124, C125, C128, C139, C171, C174, C189, C201`
- **Upstream Docs Covered**: `docs/config.md`, `docs/security.md`, `AGENTS.md`

## 2. Behavioral Requirements

- **`REQ-01-001` (Home Directory & Permissions)**: The runtime MUST resolve the Freehand home directory from `FREEHAND_HOME` if set and non-empty, else `$HOME/.freehand`. On POSIX, it MUST create the directory with mode `0o700` and tighten an existing owned directory whose mode has group/other bits (`st_mode & 0o077 != 0`) to `0o700`.
- **`REQ-01-002` (Private Atomic Auth Storage)**: `auth.json` and `host_id` MUST be written atomically via temp file + `fsync` + `rename` with mode `0o600`, serialized across processes by `flock(LOCK_EX)` on `auth.lock`. `host_id` MUST persist an opaque `urn:uuid:<uuid4>` string.
- **`REQ-01-003` (User Config Strict Validation)**: Reading `~/.freehand/config.json` MUST parse a JSON object (`{}`) and validate `compaction` settings (`enabled`, `threshold_tokens`, `reserve_tokens`, `keep_recent_tokens`, `model_overrides`). Malformed JSON, non-object roots, or invalid `compaction` schemas MUST return a typed `SettingsError` and MUST NOT silently overwrite `config.json`. Writes MUST use atomic temp-file replacement under `config.lock`.
- **`REQ-01-004` (Key-Stays-With-Its-Service & Credential Precedence)**:
  - Explicit `cfg.api_key_env` MUST take precedence; otherwise the provider's default env var (`OPENAI_API_KEY` or `ANTHROPIC_API_KEY`) MUST be used **only** when `cfg.api_base` (trimmed of trailing `/`) matches the provider's canonical `api_base`. Custom endpoints MUST NOT inherit default keys.
  - API key lookup MUST check process environment variables first, then saved `auth.json["api_keys"]`. Selected keys MUST be ASCII and printable; non-ASCII/non-printable keys MUST be rejected before HTTP header construction.
  - Runtime credential resolution MUST follow: (1) `copilot`, (2) `google` ADC token, (3) `chatgpt` OAuth access token (when `provider == "openai-responses"` and official `api_base` and `has_login()`, auto-refreshing within `300s` of expiry under `auth.lock`), (4) `api_key`, (5) `none`.
- **`REQ-01-005` (Named Connection Profiles & Sync)**: `connections` in `config.json` MUST support up to 100 named profiles (`[A-Za-z0-9_-]{1,80}`, name 1..80 chars, config JSON `<= 100,000` chars, optional `models` list `<= 1,000` IDs). Custom connections without an explicit `api_key_env` MUST be assigned `FREEHAND_CONNECTION_<CID_UPPER>_API_KEY`. Mutations to top-level `CONNECTION_SETTINGS` MUST sync back into `connections[active_connection].config`. Third-party discovery error messages MUST NOT echo response body text.
- **`REQ-01-006` (Folder Trust & Instruction/Skill/Command Gating)**: Folder trust MUST be keyed by `git_root(cwd.resolve())` (if inside a git repository) or `cwd.resolve()`, stored in `config.json["projects"]` as `"trusted"` or `"untrusted"`. Repository `AGENTS.md`, `instruction_fallbacks` (plain visible filenames only), project skills (`.agents/skills`, `.freehand/skills`), and project slash commands (`.freehand/commands`) MUST load **only** when the folder is `"trusted"`.
- **`REQ-01-007` (Path Containment & Symlink Safety)**: `safepath::check_within(root, path, allow_root)` MUST reject lexical `..` escapes, resolve `root` once, walk every intermediate component with `lstat`, and reject any symlink or non-directory intermediate component with `OutsideRoot`. `write_bytes` MUST open with `O_NOFOLLOW` (replacing existing symlinks rather than writing through them), and `remove` MUST unlink symlinks without traversing targets.
- **`REQ-01-008` (Shell Environment Policy Filtering)**: `shellenv::filter_env(env, policy)` MUST support `inherit` (`all` | `core` | `none`), `ignore_default_excludes` (default `true`; when `false`, drops `*KEY*`, `*SECRET*`, `*TOKEN*` case-insensitively), case-insensitive glob `exclude` and `include_only`, and final `set` overrides.
- **`REQ-01-009` (Image Sniffing, Validation & Content-Addressed Freezing)**: `imagefiles` MUST sniff PNG, JPEG, GIF, and WEBP by magic bytes and verify structural completeness (PNG chunk lengths + CRC32 + `IDAT` + `IEND`, JPEG `SOS`+`EOI`, GIF descriptor+trailer, WEBP RIFF length + `VP8`/`VP8L`/`VP8X`). Local images referenced in user messages MUST be restricted to `workdir`, temp dir, or `session/images`, capped at `min(image_max_bytes, 20_000_000)`, stored atomically under `<session>/image-blobs/<sha256>` as `freehand-image:<64-hex>`, and expanded to base64 data URLs only on outgoing requests after verifying no symlinks and SHA-256 match.
- **`REQ-01-010` (Model Metadata, Effort Fitting & Brand Icons)**: Model capability lookup MUST resolve `models.json` cache (24h TTL) -> built-in `CONTEXT_WINDOWS` -> bundled `assets/model-metadata.json`. Effort levels MUST map by API hostname + model ID, defaulting to `(low, medium, high, xhigh, max)` when unknown; `fit_effort` MUST pick the nearest supported level in `(none, low, medium, high, xhigh, max)` preferring higher on ties and never picking `none` when a non-`none` option exists. Brand icons MUST load offline from `assets/model-icons.json` and validate slugs against `^[a-z0-9][a-z0-9-]{0,60}$`.
- **`REQ-01-011` (Lossless Deduplicated Calltrace)**: `calltrace` MUST store traces outside the session tree (`$FREEHAND_HOME/trace/<sid>/`) as `blobs.jsonl` (content-addressed by SHA-256 of compact JSON preserving key order) and `requests.jsonl` (`request`, `response`, `edit`, `note` records), supporting lossless request reconstruction and SHA-256 verification.
- **`REQ-01-012` (Cost Accounting & Usage Stats)**: Token cost calculation MUST resolve rates from `cfg.pricing_per_token` -> built-in `PRICING` -> `models.json` cache, applying long-context rates when `input_tokens > long_above` (default `272,000`), setting `cost_known = false` when no rate exists. `stats` MUST aggregate usage across Freehand (`meta.json`), Codex (`~/.codex/sessions`), and Claude Code (`~/.claude/projects`).
- **`REQ-01-013` (Workbench SQLite UI State)**: `workbench.sqlite3` (mode `0o600`) MUST store allowed UI keys (`freehand.*` or allowlisted layout keys, max key 200 chars, max 100 keys/patch, per-key `<= 48 MB`, total `<= 96 MB`) with per-client monotonic sequence numbers (`revisions` table) ignoring stale updates (`seq <= old`).
- **`REQ-01-014` (Session Creation, Locking, Recovery & Soft-Delete)**: Session IDs MUST match `%Y%m%d-%H%M%S-<6-hex>`. Advisory locks (`.state/session.lock`, `.state/checkpoint.lock`) MUST open with `O_NOFOLLOW` and `0o600` after `safepath::check_within`. Missing/corrupt `meta.json` or `transcript.json` MUST recover turn numbers from `log/outputs/` + `log/journal.jsonl` and fall back to `.state/transcript.last_good.json`. Soft-delete MUST touch `.trashed-at` and move sessions to `trash/<sid>`.

## 3. Data & Wire Contracts

- **JSON Schemas**:
  - `sdd/schemas/auth.schema.json` — `$FREEHAND_HOME/auth.json`
  - `sdd/schemas/config.schema.json` — `$FREEHAND_HOME/config.json` & per-session `config.json`
  - `sdd/schemas/session-meta.schema.json` — `<session>/.state/meta.json` & `<session>/session.json`
  - `sdd/schemas/transcript.schema.json` — `<session>/transcript.json`
- **Cross-Slice Contracts Provided**:
  - To **Slice 02 (`freehand-engine`)**: `HomePaths`, `AuthStore`, `SessionConfig`, `CompactionSettings`, `SessionMeta`, `SafePath`, `ShellEnvFilter`, `ImageBlobStore`, `CallTrace`, `PricingTable`.
  - To **Slice 03 (`freehand-adapters`)**: `AuthStore`, `CredentialResolver`, `ConnectionProfile`, `ModelMetadata`, `SafePath`, `HappyEyeballsTcp`, `PyLaunchEnv`, `WorkbenchStateDb`.
  - To **Slice 04 (`freehand-app`)**: `SessionStore`, `UserCommands`, `FileIndex`, `AttachmentPreparer`, `UsageStats`, `PlanLimitsClient`, `ModelIcons`.
- **On-Disk SQLite Schema (`workbench.sqlite3`)**:
  - `CREATE TABLE IF NOT EXISTS ui (key TEXT PRIMARY KEY, value TEXT NOT NULL)`
  - `CREATE TABLE IF NOT EXISTS revisions (key TEXT, client TEXT, seq INTEGER, PRIMARY KEY (key, client))`

## 4. Runtime & Edge-Case Semantics

- **Concurrency & Locking**: `auth.lock` and `config.lock` use `fcntl.flock(LOCK_EX)`. OAuth token refresh double-checks expiry after acquiring `auth.lock` so concurrent processes share a single refresh. `workbench.sqlite3` uses `BEGIN IMMEDIATE` transactions with a 10s busy timeout.
- **No-Redirect HTTP**: `auth.py` disables all HTTP 3xx redirects (`_NoRedirect`) so OAuth tokens and API keys are never forwarded across hosts.
- **Atomic Writes & Crash Recovery**: Truncated JSONL lines in `journal.jsonl`, `blobs.jsonl`, and `requests.jsonl` MUST be skipped without failing readers. Missing `cost_usd` on a non-empty transcript sets `cost_known = false`.
- **Secret Hygiene**: `connections.overview()` MUST return only `{source, variable, ready, saved}` — never key values. Template parameters in `api_base` (`region`, `resource`, `project`) MUST be validated against strict regexes (`session.PLACES`) to prevent host injection.
- **OS Differences**: POSIX-only (`macOS`, `Linux`, `WSL2`). `O_NOFOLLOW` and `0o600`/`0o700` permissions are mandatory on POSIX.

## 5. Explicit Non-Goals

- Terminal animation rendering (`meter.py:Slam`, `brand.py`, `style.py`, `terminal_theme.py`) is UI-only and deferred to Slice 05 (`--features tui`); only pure data types/constants live in `freehand-core`.
- Native Windows (`win32`) DPAPI/reparse-point support is out of scope (matching upstream's WSL2-only stance).
- Live network calls to `models.dev` or `codex app-server` are never executed in offline tests; both are injected via traits.

## 6. Acceptance Criteria & Fixture Mapping

| Requirement | Golden Fixture(s) |
| :--- | :--- |
| `REQ-01-001` | `fixtures/io/home_permissions.json` |
| `REQ-01-002` | `fixtures/data/auth_valid.json` |
| `REQ-01-003` | `fixtures/data/config_valid.json`, `fixtures/data/config_invalid_compaction.json` |
| `REQ-01-004` | `fixtures/data/credential_precedence.json` |
| `REQ-01-005` | `fixtures/data/connections_profiles.json` |
| `REQ-01-006` | `fixtures/io/trust_boundaries.json` |
| `REQ-01-007` | `fixtures/io/safepath_cases.json` |
| `REQ-01-008` | `fixtures/io/shellenv_policy.json` |
| `REQ-01-009` | `fixtures/data/image_validation.json` |
| `REQ-01-010` | `fixtures/data/model_efforts.json` |
| `REQ-01-011` | `fixtures/data/calltrace_roundtrip.json` |
| `REQ-01-012` | `fixtures/data/pricing_cases.json` |
| `REQ-01-013` | `fixtures/data/workbench_state_patch.json` |
| `REQ-01-014` | `fixtures/data/session_meta_recovery.json` |
