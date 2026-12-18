---
id: EZ-008
title: Serve the landing page on GitHub Pages
milestone: M0
package: site
status: ready
size: S
depends_on: []
---

## Goal

The landing page in `site/` is live on GitHub Pages and shares well as a link.

## Files

- `site/index.html`: change. Add `og:url` and a canonical link for the Pages URL (`og:image` is already absolute).
- `site/404.html`: create. Same head, nav and footer as `index.html`; the body says the page does not exist and links home.
- `site/robots.txt`: create. Allow all; point at `sitemap.xml`.
- `site/sitemap.xml`: create. The home page only.

## Behaviour

- `.github/workflows/pages.yml` already deploys `site/` on pushes to `main`. A maintainer turns on Pages with "GitHub Actions" as the source.
- The page works with JavaScript off: the ASCII objects are blank, everything else reads.

## Acceptance

- [ ] The Pages URL serves the page with no console errors.
- [ ] A link preview tool shows the title, description and image.
- [ ] Lighthouse accessibility and best-practice scores are at least 95 on mobile.

## Out of scope

- A custom domain, analytics, or any build step.
