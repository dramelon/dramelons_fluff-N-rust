# www

Static files for the furred.site web server (`src/web`). Rust code does not go
here.

```text
www/
  config/            # site list (website_structure.json) and allowlists (*_allowlist.json)
  shared/            # files used by more than one site
    404page/         #   the 404 page (404.html, 404.css, 404.js) for paths not in a site's routes.json
    template/page/   #   master template that pages put their HTML into
    template/topnavbar/ template/sidebar/ template/footer/   # its parts: <part>.html/.css/.js
    template/modal/  #   CustomModal (dialogs, toasts): added to every page
    components/      #   HTML partials: navbar, sidebar, footer, modal, master layout
    css/             #   design tokens and global styles
    js/              #   browser scripts shared across sites
    assets/          #   fonts, icons, favicons
  sites/
    root/            # furred.site
    bot/             # bot.furred.site
    minecraft/       # minecraft.furred.site
```

Each site folder can have:

- `pages/<page>/`: one folder per page, holding everything that page alone
  uses, like `shared/404page/`:
  - `<page>.html`: the page HTML. There is no inline `<script>`.
  - `<page>.js`: the page's controller, served as `/scripts/<page>.js`. It
    does its work through `/v1/...` API calls.
  - `<page>.css`: the page's styles, served as `/styles/<page>.css`.

  The folder name is the page's name, not its URL: `routes.json` maps the
  URL to the HTML (the root site's `/` is `pages/about_me/about_me.html`).
- `styles/`: CSS shared by several pages of the site (the root site's
  `style.css`, used by about me and the editor).
- `assets/`: images, fonts.
- `components/`: HTML partials used only by that site.
- `config/`: site settings JSON. `routes.json` lists the site's pages.
- `services/`: browser-side helpers. Unused so far.

## Sites and routes

`config/website_structure.json` lists every site: its `id` (used in the
allowlists and in `/v1/<id>/...` APIs), its `subdomain` (`""` for furred.site
itself, which also answers on localhost and api.furred.site), and its folder:

```json
{ "sites": [ { "id": "root", "subdomain": "", "path": "sites/root" } ] }
```

The server reads `<path>/config/routes.json` for each listed site. It has the
site's pages and the page served at `/`:

```json
{
  "default_page": "/",
  "pages": {
    "/": { "name": "...", "description": "...", "icon": "/favicon.svg",
           "html": "sites/root/pages/about_me/about_me.html", "auth": "none",
           "components": { "css": ["/styles/style.css", "/styles/about_me.css"],
                           "controller": ["/scripts/about_me.js"], "include": [] } }
  }
}
```

Add `"template": "page"` to a page to make its `html` a fragment that goes
into `shared/template/page/template.html` at `<!-- PAGE_CONTENT -->`. Without
`template`, `html` is a whole document. The template's
`<!-- SLOT topnavbar -->`, `<!-- SLOT sidebar -->`, and `<!-- SLOT footer -->`
take `shared/template/<part>/<part>.html`, with `/styles/<part>.css` and
`/scripts/<part>.js`. A page shows every part unless it lists some:

```json
"template": "page",
"template_parts": ["topnavbar", "footer"]
```

The top navbar's and sidebar's buttons come from the site's
`config/navigation.json`. Without one, the top navbar has a search bar, the
login button (or the user's profile once login is ported), and
notifications, and the sidebar is empty. Example:

```json
{
  "topnavbar": {
    "search": { "enabled": true, "placeholder": "Search..." },
    "links": [ { "label": "Dashboard", "icon": "dashboard", "href": "/dashboard", "primary": true } ],
    "account": true,
    "notifications": true
  },
  "sidebar": {
    "brand": { "title": "Fluffingiously", "subtitle": "Discord Bot", "href": "/dashboard", "bot_status": true },
    "links": [
      { "label": "Dashboard", "icon": "dashboard", "href": "/dashboard", "active_on": ["/"] },
      { "label": "Admin Panel", "icon": "shield", "href": "/admin_panel", "auth": "admin" }
    ],
    "account": false,
    "footer": { "text": "Website:", "link": { "label": "furred.site", "href": "https://furred.site" } }
  }
}
```

Every page, with a template or not, also gets `shared/template/modal/`:
`window.CustomModal` for dialogs, prompts, toasts, dropdowns, and switches
(`createSwitch`). `/modaltesting` on the root site tries all of them,
including how they show server responses.

The current page's link is highlighted. A link with `auth` is only shown to
visitors with that access level. CLAUDE.md lists every field.

A route key is the URL path, and its leading `/` is optional (`"editor"` and
`"/editor"` are the same route). A key may have `{name}` segments, each matching one
path segment: `"/servers/{guild_id}/configs"` serves
`/servers/123/configs`. A path listed exactly wins over a pattern, and the
page's script reads the values from `location.pathname`. API paths in
`api_allowlist.json` may use `{name}` segments the same way. `html` is relative to `www/`; `include`
files come from `<path>/components/`. A subdomain that isn't listed answers
404. A missing `routes.json`, a route listed twice, or a `default_page` that
isn't one of the pages stops the server at startup, and so does a
`navigation.json` with a bad link or an unknown field. `config.json` and
`permission.json` are not read yet.

A path that isn't a route gets `shared/404page/404.html` with status 404.
The server fills in its `{{REQUESTED_PATH}}` and `{{CURRENT_HOST}}`
placeholders (escaped). Its `/styles/404.css` and `/scripts/404.js` must be
allowlisted under every site.

A file is only served if `www/config/` allowlists it. A page's own script
and stylesheet point into its folder, for example
`"/scripts/about_me.js": "sites/root/pages/about_me/about_me.js"` in
`scripts_allowlist.json`. The layout comes from
`archived/fluffingiouslyDragooon copy/src/furreddotsite/structure.txt`.
