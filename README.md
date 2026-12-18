# Fluffs and Rust

A small, Rust-first Discord bot starter. The bot connects to Discord, registers
a global `/ping` command that reports gateway, interaction round-trip, and
message-edit latency, plus the shard ID and execution time. Old bot and
dashboard features can be ported in gradually.

## Run the test bot

1. Install a current stable Rust toolchain.
2. Create a Discord application and add a bot user in the Discord Developer
   Portal.
3. Copy `.env.example` to `.env` and set `DISCORD_DEV_TOKEN` to the bot token.
4. Run `cargo run`. This starts the bot and the website on
   http://127.0.0.1:3000. Use `RUN_BOT=false cargo run` to start only the
   website, without connecting to Discord.

Keep the token private. Do not commit `.env` or paste the token into source
code. The bot requests the `GUILDS` and `GUILD_PRESENCES` intents
(turn on Presence Intent in the Developer Portal); message-based
features need additional gateway intents and the corresponding Developer
Portal settings. On startup, the bot registers a global `/ping` command; it
may take a short time to appear in servers where the bot is installed. Ensure
the bot was installed with the `applications.commands` OAuth2 scope.
The `/ping` embed shows gateway heartbeat latency, the timestamp delta from the
interaction to its deferred response message, and the time for an embed edit
request to return Discord's edited-message timestamp. The edit latency is
measured on the first update and shown in the final update; the final update
cannot measure itself. The footer execution time excludes that measured edit
request and the final embed update.

## Run on a Python-only host

The host doesn't need Rust. Build a static Linux binary on your own machine
(needs `zig`, `cargo install cargo-zigbuild`, and
`rustup target add x86_64-unknown-linux-musl`):

```sh
cargo zigbuild --release --target x86_64-unknown-linux-musl
```

Upload these into one folder on the host, and set its start command to
`python3 run_bot.py`:

- `target/x86_64-unknown-linux-musl/release/fluffs-and-rust` (as `fluffs-and-rust`)
- `run_bot.py`
- `www/`
- `data/` (`about_me.json`)
- `.env`, made on the host from `.env.example`

`run_bot.py` starts the binary from that folder, so it finds `.env`, `www/`,
and `data/`, and restarts it if it stops. Set `WEB_ADDR=0.0.0.0:<port>` in
`.env` to reach the website from outside. For an ARM host, use the
`aarch64-unknown-linux-musl` target.

Owner-only pages such as `/editor` open only for requests from the machine
running the server, and only when `LOCAL_ACCESS=true` (on by default for
`cargo run`, off for release builds). To edit the live site before login is
ported, set `LOCAL_ACCESS=true` on the host and open the site through an SSH
tunnel: `ssh -L 3000:127.0.0.1:<port> <host>`, then `http://localhost:3000/editor`.
Don't turn it on if a reverse proxy on the same host forwards requests
without adding `X-Forwarded-For`, because then every request looks local.

## Structure

```text
src/
  main.rs       # loads config, runs the bot and the website in one process
  core/         # shared config and services; no bot or web code
  bot/          # Discord bot: handler, commands/, context_menu/, events/
  web/          # furred.site server: router, pages, api/, middleware/, sites/
www/            # static HTML/CSS/JS for the website (see www/README.md)
tests/          # integration tests
data/           # runtime data (gitignored)
archived/       # read-only copy of the old Node.js project (gitignored)
```

Keep Discord and HTTP adapters thin. Put behavior that both the bot and the
website need in `src/core/services/`. Add persistence only when a ported
feature needs it (SQLite is a simple Rust-native starting point; the old
project used SQLite too).

## Website

The website is ported from the old `furreddotsite` design. A single server
picks a site from the `Host` header (`furred.site`, `bot.furred.site`,
`minecraft.furred.site`), serves only allowlisted files from `www/`, and
exposes versioned JSON APIs under `/v1/...`. It runs in the same process as
the bot so the two can share state without a separate API. Never expose the
bot token to the browser.

## Useful checks

```sh
cargo fmt --check
cargo check
cargo test
```
