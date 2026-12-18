# CLAUDE.md

Guidance for Claude Code in this repository. It is the only agent
instruction file; keep it current as features are ported.

## What this is

`fluffs-and-rust` is the Rust rewrite of an old Node.js project called
"Fluffingiously Dragooon", made to cut Node's memory use. Two parts run in
one process and share memory through `SharedState`:

- **bot**: a Discord bot built on serenity.
- **web**: the furred.site website, one hyper server for every subdomain.

**Current focus: porting the old website (furred.site and bot.furred.site)
from `archived/` into `www/` and `src/web`, one page at a time.** Bot
features are ported when a page needs them, or when asked.

## Rules

- `archived/` is **read-only**. Read it and port from it; never edit, move,
  or commit it. Don't open the files listed under
  [Do not open](#do-not-open).
- Don't bring back Node.js or the old JavaScript stack. Browser JS for pages
  is fine.
- Never read `.env`, and never hard-code, print, log, or commit tokens or
  other secrets. Settings come from the environment (see Configuration).
- Request only the Discord gateway intents a ported feature needs.
- `src/core` must not depend on `src/bot` or `src/web`.
- Add a dependency only when a ported feature needs it, and explain it in the
  change summary.
- Before finishing Rust changes, run `cargo fmt --check` and `cargo check`.
  Run `cargo test` when behavior changes. If a check can't run, say why
  instead of claiming it passed.
- Commit only when asked.

## Commands

```sh
cargo run                 # bot + website on http://127.0.0.1:3000 (needs DISCORD_DEV_TOKEN)
RUN_BOT=false cargo run   # website only; no Discord connection (profile and server list stay empty)
cargo fmt --check
cargo check
cargo zigbuild --release --target x86_64-unknown-linux-musl  # static Linux binary for the VPS
python3 run_bot.py        # VPS launcher: runs ./fluffs-and-rust, restarts it if it stops (README)
cargo test                # unit tests (web routing, route patterns, query strings, HTML helpers,
                          #   presence JSON, owner store, guild store, about-me edits, calendar
                          #   dates, channel themes (Default and Custom setups), theme switch
                          #   jobs, command settings, 404 page placeholders,
                          #   template slots, navigation.json, modal testing API,
                          #   local access, CORS, ETag caching, connection limits)
```

Run from the repo root; paths are relative to it. A subdomain site is at
`http://<name>.localhost:3000` (for example `bot.localhost:3000`). When a page
or file 404s, the server log says which allowlist blocked it.

## Porting status

### Website

Sources: `archived/latest server dashboard/src/dashboard/config/website_structure.json`
and `config/internal_api_allowlist.json`.

| Old route | Auth | Status |
| --- | --- | --- |
| furred.site `/` (about me) | none | **Ported** as `root` route `/`, redesigned: Discord-style profile popout, intro and scroll animations |
| furred.site `/edit` | owner | **Ported** as `root` route `editor` (`/editor`). Until login is ported it answers 501, except to requests from this machine when `LOCAL_ACCESS=true` |
| furred.site `/discordserver` | none | Not ported |
| furred.site and bot `/status` | none | Not ported |
| `/404` page | none | **Ported** to `www/shared/404page/` (`404.html`, `404.css`, `404.js`). `pages::not_found` serves it with status 404 on every site for a path not in that site's `routes.json`. An unknown subdomain still gets a plain-text 404, so the old excel.furred.site notice was left out |
| bot `/`, `/home`, `/dashboard`, `/maintenance`, `/tos`, `/privacypolicy`, `/rules` | none | Not ported. Until the home page is, `default_page` makes bot `/` show `/servers` |
| bot `/my_server` | user | **Replaced** by `/servers` (also the bot site's home page): search by name or ID, 50 servers a page per section; "Ready to configure" (servers the bot is in) and "Add the bot" (needs login, so empty for now, plus an invite link). Local viewers see every server the bot is in |
| bot `/my_server/:id` | guild_admin | **Replaced** by `/servers/{guild_id}/configs` (server, its commands, other configurations) and `/servers/{guild_id}/configs/{command}` (one command's settings form, built from its schema; `/theme` adds a theme panel with previews, an Apply button, and the Custom setup editor) |
| bot `/my_config` | user | Not ported |
| bot `/log_viewer`, `/sillydatabase`, `/admin_panel`, `/admin_panel/api`, `/admin_panel/details` | admin | Not ported |
| bot `/modaltesting`, `/temp/modaltesting` | none | **Ported** to the root site as `/modaltesting` only (template with every part, sidebar link "Modal Testing"). Tests every CustomModal dialog, toasts, standalone inputs, `createSwitch` (two-way, three-way, disabled, and one that turns into a dropdown when its box is narrowed), and server responses. Public, like the old one |
| bot `/template` | none | Test page; port only if asked |

minecraft.furred.site has no routes in the latest copy. Older ones are in
`fluffingiouslyDragooon copy/src/dashboard old/config/website_structure.json`.

| Old API (`/api/...`) | New API | Status |
| --- | --- | --- |
| `presence/owner` GET | `/v1/root/presence/owner` | **Ported**, data from the bot instead of Lanyard. `/v1/root/presence/owner/full` returns the raw Discord user and presence |
| `about_me/events` GET | `/v1/root/about_me/events` | **Ported** |
| `about_me/events` POST, `about_me/config` POST | `/v1/root/about_me/events`, `/v1/root/about_me/config` | **Ported**, owner only (403 except to local requests when `LOCAL_ACCESS=true`). Events: one add or delete per request instead of a whole day's list |
| | `/v1/root/about_me/calendar` GET, `/v1/root/about_me/config` GET | New: the editor's four-week calendar (built on the server, UTC+7) and the shown bio |
| `auth/login`, `auth/callback`, `auth/logout`, `auth/me` | | Not ported (Discord OAuth) |
| `user/guilds`, `user/config`, `user/connections-config`, `guild/config`, `site/config`, `status`, `minecraft/status` | | Not ported |
| `admin/*`, `sillydb/*` | | Not ported |
| | `/v1/root/modaltesting/respond` POST | New, for the modal testing page: answers the status code asked for (200, 201, 400, 403, 404, 429, 500, 503) after `delay_ms` (at most 3000) and echoes `value` |
| `user/guilds` GET (part) | `/v1/bot/servers?section=managed\|inviteable&q=&page=` | **Ported** for local viewers only (every server the bot is in, from `GuildStore`); `inviteable` answers `needs_login` until OAuth is ported. Auth `user` |
| `guild/config` (part) | `/v1/bot/servers/{guild_id}` GET, `/v1/bot/servers/{guild_id}/configs/{command}` GET and POST | New: a server's commands and features; one command's settings schema, values, and channels (POST `{ settings }` saves them, checked by `command_catalog`; for `/theme`, `theme_originals` also edits the names themed channels go back to). Auth `guild_admin`, local viewers only for now |
| | `/v1/bot/servers/{guild_id}/configs/theme/apply` POST | New: `{ theme: <id> \| "default" }` starts a `/theme` switch that the bot runs (`ThemeSwitcher`); answers 202 with the job, 409 if one is running, 429 during the rename cooldown, 503 without the bot. The page polls `GET .../configs/theme` for `theme.job` |
| | `/v1/bot/servers/{guild_id}/configs/theme/preview?theme=<id>` GET | New: every channel a switch to that theme would rename, with the saved settings (the config payload has only the first 8). The theme panel's "Show all changes" dialog uses it; it can copy the list or save it as `channels_name_changes.txt` |

### Bot

- **Ported:** `/ping`; owner profile and presence sync for the about-me page
  (`bot/events/owner_presence.rs`, replacing Lanyard and
  `aboutMeController.js`); the guild and channel list for the dashboard
  (`bot/events/guild_directory.rs` -> `GuildStore`).
- **New:** `/theme` (`commands/qol/theme.rs`, logic in
  `core::services::channel_theme`): `switch theme:<theme>` puts a seasonal
  emoji in every channel name (replacing a leading emoji, or adding one with a
  separator) and `theme:Original names` restores them; `config` links to
  `<DASHBOARD_URL>/servers/<id>/configs/theme`. Needs Manage Channels (member
  and bot). Original names are kept in `DATA_DIR/channel_themes.json`; a
  channel renamed by someone while a theme is on keeps its new name. At most
  two switches per server per 10 minutes (Discord's per-channel rename
  limit). Settings come from the dashboard, in one of two setups:
  - **Default:** emoji mode, separator, emoji mixing, categories, voice,
    excluded channels, the same for every theme.
  - **Custom** (`custom_themes`, checked by `channel_theme::validate_custom`):
    per theme a name, an emoji preset (each emoji can be turned off), a
    separator, categories and voice, and per channel on/off, an emoji
    (automatic, picked from any theme, dice-rolled, or none: `""`; an emoji
    turned off in the theme's preset is never used), and a new name. While a theme is on, the names and
    emojis it applied can't change (`keep_applied`), but the names channels
    go back to can (`set_originals`).

  A switch to another theme renames each channel once, straight from the
  old theme's name to the new one ("quick-apply"). Switches run one at a
  time per server through `core::services::theme_switcher`, from Discord or
  from the dashboard's Apply button (the bot registers a launcher at
  startup, so the website can start a switch without calling Discord).
- **Not ported:**
  - commands in `admin/`, `fun/`, `qol/`, `minecraftGame/`, and `help.js`;
  - context menus;
  - guild events (member add/remove, voice state, temp VCs);
  - message listeners from `bot.js` (levels, random replies, automod,
    achievements). These need the `GUILD_MESSAGES` and `MESSAGE_CONTENT`
    intents.
- The empty Rust modules have doc comments that list the archive files meant
  for them. Update those comments, and this section, as files are ported.

### Missing infrastructure

Most remaining pages need one or more of these first:

1. **Query strings: done.** `web::query::parse` (APIs get it as `query`).
   `api::read_json` reads JSON bodies (64 KiB at most).
2. **Storage.** SQLite from `backend/dbManager.js` (`users`,
   `minecraft_players` tables), plus the JSON files in the old `data/`.
   Small JSON files shared by bot and web go through
   `core::services::json_file` (atomic writes, never overwrites a broken
   file).
3. **Auth.** Discord OAuth and sessions (`server.js`, roughly lines
   980–1800), and the auth levels `none`, `user`, `admin`, `owner`,
   `web_dev`, `guild_admin`. This goes in `web::middleware`. The OAuth client
   id, secret, and redirect URL need new `AppConfig` settings. Until then
   `web::middleware::auth::Viewer` is a stand-in: `none` is open to
   everyone, and every level is open to requests from this machine when
   `LOCAL_ACCESS=true` (loopback peer address from the socket, one `Host`
   that names this machine, no proxy headers such as `X-Forwarded-For`, and
   a local `Origin` if any). Everything else is closed; closed pages answer
   501. Sessions will need `Viewer` to carry the user, and cookie login will
   need CSRF protection beyond the `Origin` check in `api::handle`.
   `Viewer::sees_every_guild` (local only) gates the server pages; with
   login it must become "servers this user shares with the bot where they
   have Manage Server" (old `checkGuildPermission` in `server.js`).
4. **Shared layout: done.** The old `public/components/template.html` is
   `www/shared/template/page/`, with the top navbar, sidebar, and footer in
   `www/shared/template/<part>/` (see [Page templates](#page-templates)).
   The bot status, account widget, and profile modal still need the status
   and auth APIs: the `ENDPOINTS` object at the top of `pagetemplate.js` is
   all `null` until those are ported, so the bot status is skipped and the
   login button is shown disabled.
5. **Path parameters: done.** A `{name}` segment in a `routes.json` key or
   an `api_allowlist.json` path matches one segment (`web::route_pattern`);
   exact paths win, then patterns with more literal segments. API handlers
   get the values as `Params` (raw, so parse and check them).

## Porting a page

| Old (`archived/latest server dashboard/src/dashboard/`) | New |
| --- | --- |
| `views/<area>/<page>.html` | `www/sites/<site>/pages/<page>/<page>.html` with no inline `<script>` or `on...=` attributes: a fragment with `"template": "page"` if the old route included `template.html`, else a full HTML document |
| `controllers/<area>/<page>.js` (browser) | `www/sites/<site>/pages/<page>/<page>.js`, one per page |
| `public/components/template.html`, `pagetemplate.js`, `root.css`, `components.css` | `www/shared/template/page/`; a page opts in with `"template": "page"` |
| `public/components/custommodal.html`, `custommodal.js`, the CustomModal and toast CSS | `www/shared/template/modal/modal.{html,js,css}`, on every page |
| `public/components/{topnavbar,sidebar,footer}.html` and their JS and CSS | `www/shared/template/<part>/<part>.{html,css,js}`; links come from the site's `config/navigation.json` |
| other `public/controllers/*.js`, `public/components/*.html` (shared) | `www/shared/js/`, `www/shared/components/` |
| `styles/<page>.css` | `www/sites/<site>/pages/<page>/<page>.css`; styles several pages of a site share in `www/sites/<site>/styles/`; styles shared by sites in `www/shared/css/` |
| host key (`furred.site`, `bot.furred.site`) + `"/route"` in `website_structure.json` | a site in `www/config/website_structure.json` (id, subdomain, folder) + `"/route"` in `<site folder>/config/routes.json` |
| `config/*_allowlist.json` | the same files in `www/config/`; values are paths relative to `www/` |
| `/api/<x>` in `internal_api_allowlist.json` | `/v1/<site>/<x>` in `api_allowlist.json` under `internal`; update the controller's `fetch` URLs |
| `server.js` handlers, `controllers/*Controller.js`, `models/*.js` | handler in `src/web/api/`, logic in `src/core/services/` |
| `data/<name>.json` | `DATA_DIR/<snake_name>.json`, loaded by a `core::services` module |
| calls to Lanyard or to the bot over HTTP | read `SharedState` directly |

Steps:

1. Read the old view, its controller, its CSS, and the `server.js` code for
   every API it calls. `GEMINI.md` in the same folder documents the old
   design system (Stitch Obsidian theme tokens, CSS scoping, the template).
2. Port the APIs first: add them to `api_allowlist.json`, add a match arm in
   `web::api::handle`, and put the handler in `src/web/api/`. Escape any
   outside text that a page inserts as HTML.
3. Make the page's folder, `www/sites/<site>/pages/<page>/`, and put its
   HTML, controller, and CSS in it as `<page>.html`, `<page>.js`, and
   `<page>.css` (like `www/shared/404page/`). The folder name is the page's
   name, not necessarily its URL: the about-me page is `pages/about_me/`
   and is served at `/`. Register the page under `pages`
   in the site's `config/routes.json` (`name`, `description`, `icon`,
   `html`, `auth`, optional `template` and `template_parts`,
   `components.css/controller/include`). The key is the URL
   path; its leading `/` is optional, and `/` (or `default_page`) is the
   site's home page. A key may have `{name}` segments
   (`servers/{guild_id}/configs`); the page's JS reads them from
   `location.pathname`. A new site also needs an entry in
   `www/config/website_structure.json` (`id`, `subdomain`, `path`) and its
   own `config/routes.json`.
4. Allowlist each script and stylesheet in `scripts_allowlist.json` or
   `styles_allowlist.json` under the site id (a page's own files as
   `/scripts/<page>.js` and `/styles/<page>.css`, pointing into its folder), and each image or font in
   `assets_allowlist.json`. A shared file is allowlisted under every site
   that uses it. Files that aren't allowlisted get a 404.
5. If the page needs a data file, ask the user before copying anything from
   the old `data/`. Leave out secrets, such as `editorToken`, which was left
   out of `about_me.json`. Never copy session or user data.
6. Test with `RUN_BOT=false cargo run`. Check the server log, and update the
   porting status above.

### Page templates

A page with `"template": "<name>"` in `routes.json` is an HTML fragment.
`pages.rs` (`wrap_in_template`) reads `www/shared/template/<name>/template.html`
and:

1. replaces each `<!-- SLOT <part> -->` with
   `www/shared/template/<part>/<part>.html` if the page shows that part, or
   with nothing. `"template_parts": ["topnavbar", "footer"]` picks parts;
   without it the page shows every part the template has a slot for. Each
   part shown also adds `/styles/<part>.css` and `/scripts/<part>.js`
   (before the page's own CSS and scripts), so those must be allowlisted;
2. fills the navigation placeholders (`{{NAV_TITLE}}`, `<!-- NAV_ITEMS -->`,
   `<!-- SIDEBAR_BRAND/LINKS/ACCOUNT/FOOTER -->`) from the site's
   `config/navigation.json` (`web::navigation`);
3. puts the fragment at `<!-- PAGE_CONTENT -->`.

After that the page is handled like any other: title from `name`, CSS before
`</head>`, `components.include` and scripts before `</body>`.

**Every page gets the modal.** `EVERY_PAGE_PARTS` in `pages.rs` (`modal`) is
added to every configured page, with or without a template:
`shared/template/modal/modal.html` (`#customModalRoot`, where toasts go)
before `</body>`, plus `/styles/modal.css` and `/scripts/modal.js`
(`window.CustomModal`: `alert`, `confirm`, `prompt`, `show`, `toast`,
`createDropdown`, `createPasswordInput`, `createSwitch`). The 404 page doesn't get it.
`createSwitch(target, { options, defaultValue, onChange, ariaLabel,
labelledBy, disabled, maxWidth, compact })` returns `{ element, mode,
getValue, setValue, setDisabled, destroy }`: two options flip on any click;
three or more are segments, and when they don't fit the target (give it a
width from its layout) it warns in the console and shows a dropdown until
they fit again.
`modal.css` sets its tokens on the modal's own elements and scopes its button
rules to `.custom-modal-footer`, so pages with their own look (about me,
editor) keep their tokens and their `.btn-primary` doesn't leak in. A
CustomModal `message` (and a string `html`) is inserted as HTML: put outside
text in an element passed as `html`, as `modaltesting.js` does with server
answers. Toast text is escaped.

Order of the added CSS: modal, the template parts, the page's
`components.css`. Scripts: the template's `pagetemplate.js`, then
`modal.js`, the parts' scripts, and the page's `components.controller`. A
script written into a page's HTML runs before `modal.js`, so a page that
calls CustomModal while loading must list its controller in `routes.json`.

The `page` template is the old dashboard layout (Stitch Obsidian): loading
overlay, profile modal, `root.css`, `components.css` (tokens, buttons, the
account widget), and `pagetemplate.js` (`window.PageTemplate`: endpoints, `getUser()`; fills every
`[data-account]` element with the login button or user card). It has slots for
`sidebar`, `topnavbar`, and `footer`. The template's and the parts' files are
allowlisted under `root` and `bot`; a new site that uses them needs the same
entries. Bot-site pages ported from the old dashboard should use it.

`navigation.json` (missing or empty file: all defaults; a typo in a field
name stops startup):

- `topnavbar`: `title` (default: the page's `name`), `search`
  (`enabled`, default `true`; `placeholder`), `links`, `account` (default
  `true`), `notifications` (default `true`). Order in the bar: search, links,
  account, notifications.
- `sidebar`: `brand` (`title`, `subtitle`, `href`, `image`, `bot_status`),
  `links`, `account` (default `false`, since the top navbar has one),
  `footer` (`text`, `link: { label, href }`).
- A link: `label`, `href` (`/...`, `#...`, or `http(s)://`), `icon` (a
  Material Symbols name), `external` (new tab), `primary` (top navbar
  style), `auth` (who sees it; checked with `middleware::auth::allows`, so
  `admin` links stay hidden until login is ported), `active_on` (more paths
  that mark it current; it is already current on its `href` and paths below).

The search bar sends a `navbarsearch` event (`detail.query`,
`detail.submitted`) on `document` for pages that want search. Notifications
are not ported; the button only shows a toast.

The about-me and editor pages have their own look (`styles/style.css` plus
their own `about_me.css` or `editor.css`), not Stitch Obsidian. `style.css` holds what
root pages share: theme tokens, header, cards, the calendar grid, buttons
(`.btn`, `.btn-primary`, `.btn-secondary`), and inputs (`.form-input`). Pages ported from the bot site should use the old theme
unless the user asks for a redesign.

## Configuration

- `.env.example` is the committed template. The user copies it to `.env`
  (gitignored).
- `core::config::AppConfig::load` reads every setting. A missing `.env` is
  fine; any other `.env` error stops startup.
  - `DISCORD_DEV_TOKEN`: required unless `RUN_BOT=false`.
  - `RUN_BOT` (default `true`).
  - `WEB_ADDR` (default `127.0.0.1:3000`).
  - `WEB_ROOT` (default `www`).
  - `DATA_DIR` (default `data`).
  - `OWNER_DISCORD_ID` (default: the site owner's id): whose profile the
    about-me page shows.
  - `DASHBOARD_URL` (default `https://bot.furred.site`): the bot dashboard
    address in links the bot sends (`/theme config`).
  - `LOCAL_ACCESS` (default `true` in debug builds, `false` in release
    builds): requests from this machine get every access level, so every
    page and feature (the editor included) works locally. Clients elsewhere
    can't pass as local (see `web::middleware::auth`). Keep it off on a host
    where a reverse proxy on the same machine forwards requests without
    adding `X-Forwarded-For` or `Forwarded`. To edit the live site, turn it on
    there and use an SSH tunnel (`ssh -L 3000:127.0.0.1:<port> host`).
    `EDITOR_WITHOUT_LOGIN` was removed; startup warns if it is still set.
- Each new setting gets a typed field on `AppConfig` and a line in
  `.env.example`.
- `data/` holds runtime data and is gitignored. It has `about_me.json`
  (`calendarEvents`, `profileConfig`: pronouns, bio, bannerUrl, theme,
  badges, clan), `channel_themes.json` (`/theme` state per server), and
  `guild_settings.json` (dashboard command settings per server).
- `raw_flies/` (gitignored) holds the user's reference files, such as a saved
  Discord profile popout. Use them as references; don't serve them.

## Layout

```text
src/
  main.rs                 # AppConfig + SharedState, then try_join!(bot::run, web::run) until Ctrl-C
  core/                   # shared by bot and web; must not import bot or web
    mod.rs                # AppError = Box<dyn Error + Send + Sync>
    config.rs             # AppConfig (env + .env)
    state.rs              # SharedState: data the bot writes and the web reads (owner, guilds, theme switches)
    services/
      owner.rs            # OwnerStore: owner profile + presence + raw Discord JSON (RwLock)
      guilds.rs           # GuildStore: the bot's servers and channels (RwLock), channel order, invite link
      command_catalog.rs  # every command's description, subcommands, settings schema; validation; FEATURES
      guild_settings.rs   # DATA_DIR/guild_settings.json: per-server command settings
      channel_theme.rs    # /theme: THEMES, Default/Custom naming rules, switch plan, custom checks, DATA_DIR/channel_themes.json
      theme_switcher.rs   # one /theme switch per server at a time, job progress, launcher the bot registers
      json_file.rs        # load/update small JSON files atomically
      about_me.rs         # DATA_DIR/about_me.json: load, plus checked edits (add/delete event, bio)
      calendar.rs         # Date: YYYY-MM-DD keys, labels, the editor's 4-week window (UTC+7)
  bot/
    mod.rs                # bot::run: Client with GUILDS | GUILD_PRESENCES
    handler.rs            # EventHandler (ready, guild_create, presence_update, interactions)
    commands/             # mod.rs: register_all() + dispatch(); fun/ping.rs; qol/theme.rs; admin/ minecraft/ empty
    context_menu/         # empty
    events/owner_presence.rs  # Discord user/presence -> OwnerStore; profile refetched every 10 min at most
    events/guild_directory.rs # READY, guild and channel events -> GuildStore
  web/
    mod.rs                # WebState + accept loop; connection timeouts (headers 10 s, body 10 s, 5 min max age)
    limits.rs             # connection caps: 1024 total, 32 per client (IPv4 address or IPv6 /64; loopback exempt)
    router.rs             # Host -> site (unknown: 404, APIs too) -> Viewer -> OPTIONS -> /v<N> API -> /scripts /styles -> assets -> pages (GET/HEAD); 304 on matching ETag
    config.rs             # loads www/config/*.json and each listed site's routes.json + navigation.json; Site::page, ApiAllowlist::find
    route_pattern.rs      # {name} segments in page routes and API paths -> Params
    query.rs              # ?query string parsing
    pages.rs              # page HTML (wrapped in its template and parts, if any) + title/meta/icon/css/includes/scripts; shared 404 page
    navigation.rs         # a site's navigation.json -> top navbar and sidebar HTML for template parts
    files.rs              # read_confined: serves files only from inside WEB_ROOT
    html.rs               # escape_html, insert before </head> or </body>, replace_title
    response.rs           # every response is built here: default headers, HTML headers, Cache-Control (no-store unless `cached`), ETag
    middleware/           # mod.rs: nosniff + Referrer-Policy on all, CSP + X-Frame-Options on HTML; cors.rs; auth.rs: Viewer (local access, stand-in until login)
    sites/                # subdomain_for_host: furred.site / api. / localhost -> "", <name>.furred.site / <name>.localhost -> <name>
    api/                  # allowlist check + dispatch + read_json; presence.rs, about_me.rs, modal_testing.rs, servers.rs
www/                      # static site files (see www/README.md)
  config/                 # api/assets/scripts/styles allowlists + website_structure.json (the site list)
  sites/<site>/config/    # routes.json (pages) and navigation.json (top navbar, sidebar) are read; config.json permission.json are not yet
  sites/<site>/pages/<page>/  # one folder per page: <page>.html, <page>.js (controller), <page>.css
  sites/root/             # pages/{about_me,editor,modaltesting}/; styles/style.css (shared by about_me and editor); assets/ components/
  sites/bot/              # pages/{servers,server_configs,command_config}/; services/dashboard.js (window.BotDashboard,
                          #   served as /scripts/dashboard.js); services/emoji_library.js (window.BotEmojiLibrary,
                          #   emoji by category for the /theme pickers); styles/style.css (shared by the server pages)
  shared/404page/         # the 404 page every site serves; its /styles/404.css and /scripts/404.js are allowlisted per site
  shared/template/page/   # master template: template.html, styles/ (root.css, components.css), scripts/pagetemplate.js
  shared/template/modal/  # CustomModal on every page: modal.html, modal.css, modal.js
  shared/template/{topnavbar,sidebar,footer}/  # template parts: <part>.html, <part>.css, <part>.js
  sites/minecraft/        # empty
```

## Adding a slash command

1. Add the command to `COMMANDS` in `core::services::command_catalog`
   (description, icon, subcommands, settings). The dashboard lists it on
   `/servers/<id>/configs`, and its `settings` become the form on
   `/servers/<id>/configs/<name>`. A command that needs its own dashboard
   panel adds one to `COMMAND_PANELS` in `command_config.js` (and its data
   to `web::api::servers`), as `/theme` does. Settings: `Toggle`, `Select`
   (`style: Switch` or `Dropdown`), `Channels`, and `Custom { editor }`
   (a JSON object edited by `SETTING_EDITORS[editor]` in
   `command_config.js`, checked in `SettingInfo::validate`). `visible_when`
   shows a setting only while a select setting has a value.
2. Create `src/bot/commands/<category>/<name>.rs` with
   `register(&Context)` and `run(Context, CommandInteraction, ...)`,
   following `fun/ping.rs` (or `qol/theme.rs` for subcommands, settings from
   `guild_settings::load_with_defaults`, and the catalog's descriptions).
3. Add `pub mod <name>;` to that category's `mod.rs`.
4. Add its `register` call to `register_all`, and a match arm to `dispatch`,
   in `src/bot/commands/mod.rs`.
5. Put logic the website might also need in `src/core/services/`.
6. Add any new gateway intents in `bot::run`. Privileged intents
   (`MESSAGE_CONTENT`, `GUILD_MEMBERS`, `GUILD_PRESENCES`) must also be
   turned on in the Discord Developer Portal.

## The archive (`archived/`)

- **`latest server dashboard/`** is the newest code, the version running on
  the server today, and almost fully working. **Use it first.** It has `src/`
  and the latest `data/` only.
  - `src/dashboard/`: the website. `server.js` (about 3k lines: routing,
    OAuth, sessions, every API), `structureManager.js` (template injection
    and auth levels), `config/`, `views/`, `controllers/`, `public/`,
    `styles/`, `models/`.
  - `src/bot.js`: client setup (7 intents) and event wiring. Bot code is in
    `src/commands/`, `contextMenu/`, `events/guild/`, `utils/`,
    `backend/dbManager.js`, and `leveling.js`.
  - `data/minecraft/core/*.json`: game data for the Minecraft game.
  - `src/excel/`: a separate expense-tracker app; maybe a later site.
- **`fluffingiouslyDragooon copy/`** is an older, damaged copy (some files
  were lost to `git clean -fd`). Use it only for what the latest copy lacks:
  - `GEMINI.md`: the old bot's architecture guide.
  - `src/furreddotsite/`: an unfinished redesign. `platform/src/main.rs` was
    the starting point for `src/web`, and `structure.txt` describes the
    `www/` layout.
  - `src/dashboard old/`: the pre-redesign dashboard, with the minecraft and
    journal site routes.

### Do not open

These hold secrets or user data. Don't open them, print them, or copy them
out:

- `.env` and `.git/` in either copy.
- SQLite files (`*.db`, `*.db-shm`, `*.db-wal`).
- `sessions.json` (in `data/` and in `src/dashboard/data/`).
- `data/logs/` and `src/dashboard/data/logs/`. The API logs record cookies.
- `src/dashboard/.archived/aipass.txt`.

Other `data/*.json` files may be read to learn their shape, but don't copy
user data into the repo.

## Conventions

- Handlers log errors with `eprintln!` and return early. Handlers don't
  panic. Top-level functions return `Result<_, AppError>`.
- Inside this crate, refer to `src/core` as `crate::core::...`, because Rust's
  built-in library is also called `core`.
- Keep adapters thin: Discord logic in `bot`, HTTP logic in `web`, and
  behavior both need in `core::services`. Read bot state through
  `SharedState`, never through an internal HTTP API.
- Dependencies today:
  - web: hyper, hyper-util, http-body-util, bytes, mime_guess;
  - both: serde and serde_json; dotenvy for `.env`; tokio (`time` is for
    connection and body timeouts and the modal testing API's delayed answer);
  - bot: serenity without its `cache` feature. Keep only the data a feature
    needs, as `OwnerStore` does.
- Pages: one folder per page (`pages/<page>/` with `<page>.html`,
  `<page>.js`, `<page>.css`), one controller per page, no inline scripts. `pages.rs` won't
  inject a stylesheet or script twice if the HTML already links it.
- HTML responses carry a Content Security Policy (`middleware/mod.rs`):
  scripts only from this site, styles from this site and Google Fonts
  (inline styles allowed), images from any https URL, `fetch` only to this
  site and api.furred.site. A page that needs another source must add it
  there.
- CORS (`middleware/cors.rs`): API `GET`s are readable from any origin;
  preflights and `POST`s only from furred.site, its subdomains, and this
  machine. `api::handle` refuses non-GET requests whose `Origin` is another
  website.
- Caching: pages, scripts, and styles are `no-cache` with an `ETag` (a repeat
  visit gets a 304); assets are cached for a day; APIs, errors, and the 404
  page are `no-store`. Asset URLs carry no version, so give a changed image
  a new name.
- Insert outside HTML only through an allowlist that builds new elements,
  never by cleaning a string and assigning `innerHTML` (see `buildBio` in
  `about_me.js`).
- Respect `prefers-reduced-motion` in page animations, as `about_me.js`
  does.
