---
id: EZ-008
title: Serve the landing page on Cloudflare Pages
milestone: M0
package: site
status: ready
size: S
depends_on: []
---

## Goal

The landing page in `site/` is live on Cloudflare Pages and shares well as a link.

## Files

- `site/404.html`: create. Same head, nav and footer as `index.html`; the body says the page does not exist and links home.
- `site/robots.txt`: create. Allow all; point at `sitemap.xml`.
- `site/sitemap.xml`: create. The home page only.

## Behaviour

- Cloudflare Pages deploys `site/` from `main` on every push, with no build step, to https://get-ezcode.pages.dev. Pull requests get preview deployments.
- `site/index.html` already sets `og:image`, `og:url` and the canonical link to that address.
- Cloudflare Pages serves `404.html` for any path that does not exist.
- The page works with JavaScript off: the ASCII objects are blank, everything else reads.

## Acceptance

- [ ] An unknown path on the Pages address serves `404.html` with a 404 status.
- [ ] `robots.txt` and `sitemap.xml` are served from the Pages address.
- [ ] The Pages address serves the page with no console errors.
- [ ] A link preview tool shows the title, description and image.
- [ ] Lighthouse accessibility and best-practice scores are at least 95 on mobile.

## Out of scope

- A custom domain, analytics, or any build step.
