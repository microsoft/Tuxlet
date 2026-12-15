# Contributing to Tuxlet

Thank you for your interest in contributing to Tuxlet! We are currently designing the product.

## How to interact with and create design artifacts

- [docs/adr](docs/adr/README.md): human-owned architectural decisions and rationale.
- [docs/internal](docs/internal/README.md): human-oriented designs, exploration, and notes.
- [docs/specs](docs/specs/README.md): AI-maintained, human-reviewed behavioral specifications.
- [docs/internal/plans](docs/internal/plans/README.md): optional AI-maintained implementation plans.

Write designs and ADRs for people. Use the `design-to-spec` skill to translate
them into a draft spec, then review the requirements and resolve blocking
questions. Use `spec-to-work` on the approved spec to draft a plan and work items.
Publishing work items and starting implementation require separate authorization.
See the [spec workflow and template](docs/specs/README.md) for the lightweight process.

## What belongs in this repo

This project is an open-source service for orchestrating Linux developer environments. Internal, private, or proprietary approaches will not be merged. At the moment this project lives in the `microsoft` GitHub org, and is private. To preserve its ability to be promoted to a public repo, do not commit private information about Microsoft or other companies.

## How to contribute docs and code to Tuxlet

Please make a fork of the repo, and contribute a PR using your fork.

Keep PRs small and independently reviewable where practical. A non-blocking
reminder appears when a PR exceeds 400 added and deleted lines, excluding
`Cargo.lock`, `package-lock.json`, `packages.lock.json`, `pnpm-lock.yaml`,
`yarn.lock`, `go.sum`, and files ending in `.generated.<extension>` or `.g.cs`.
Tests and documentation count toward the guideline. Larger PRs are welcome
when splitting them would make the change harder to review.

## Update the project site

The [site](pages/) is plain HTML and CSS.

- **Changelog:** Add an entry in [index.html](pages/index.html) linking to the
  relevant repository file or folder.
- **Blog:** Copy [introducing-tuxlet.html](pages/introducing-tuxlet.html) to a new file in `pages/`,
  replace its title and article, and link to it from [blog.html](pages/blog.html).

In either list, copy the first `<li>` and put the new entry first. Update its
`datetime` value, displayed date, link, and title.

To preview from the repository root, run
`python -m http.server 8000 --bind 127.0.0.1 --directory pages` and open
<http://127.0.0.1:8000/>.

To publish, a maintainer selects **GitHub Actions** as the source in
**Settings > Pages** once, then runs **Publish Tuxlet site** from `main`
in the **Actions** tab for each update. Only `pages/` is published.
