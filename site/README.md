# ROVE / SZYK website (szyk.fi)

Static, single-page campaign site, hosted at Zoner (it used to be the `szyk/rove-site`
Vercel project). `index.html` is self-contained: inline logos, inline styles, no JavaScript. Content comes from the 10 Nov 2026 Indiegogo deck (launch Jan 2027,
production Mar 2027, shipping May 2027; early birds 200 / 500 / 1000).

## Removed on 23 Nov 2026
The in-browser simulator (device shell, WebAssembly apps, `showcase.html`, `js/`,
`assets/native`, `assets/norns`, `assets/dx7`, `assets/showcase`) was taken out of the
site because it ran too slowly. It is still in git history (last commit before the
removal: see `git log -- site/js`) and can be brought back or rebuilt later.

## Hosting
Server rules (clean URLs, cache and security headers) live in `.htaccess` (Apache).
Deploy with `site/deploy.sh backup`, then `upload` (no dry-run: lftp's did not work, see the script header) (FTPS via lftp; the
password comes from the macOS Keychain, see the header of the script; nothing secret is
stored in the repo). `.deployignore` lists what is not uploaded.

## Open items
The "Back it on Indiegogo" buttons jump to the page's own #back section; there is no
Indiegogo URL yet. The page loads its fonts from Google Fonts; self-hosting them would
avoid sending visitors' IP addresses to Google (a GDPR point for EU visitors).
