# The qxp project page

What `about.qxp.chat` serves: a static page that explains the qxp protocol,
says what `qxp.chat` is, and shows how to install the app. Plain HTML and CSS,
no scripts, no build step, no relay.

```text
index.html   the page
styles.css   its styles
icon.svg     the logomark, in the colors the page uses
```

The colors are the [everforest](https://github.com/sainnhe/everforest) dark
palette; the layout follows unifimcp.com. Copy the text from `SPEC.md`, which
is normative: change the specification first, then this page.

## Deploy

```sh
scripts/deploy-about.sh <host> <user>
```

Uploads this folder to `/var/www/qxp-about` on the server and puts the site
block in `/etc/caddy/sites.d/about.qxp.chat.Caddyfile`, which the main
Caddyfile imports. `about.qxp.chat` must resolve to the server. It changes only
what differs, and it never touches the relay.

## Look at it locally

```sh
python3 -m http.server -d site 8000
```