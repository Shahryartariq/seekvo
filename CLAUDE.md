# Seekvo

File search and cleanup for Windows. In development: this repo holds the landing site and the search engine. Live: https://seekvo.vercel.app

## Stack

Landing site: Next.js 16, React 19, TypeScript, Vitest (repo root). Engine: Rust, edition 2024, in `engine/`.

Package manager: npm.

## Commands

- `npm run dev`: start the dev server
- `npm run build`: production build
- `npm run lint`: lint
- `npm run typecheck`: type-check
- `npm test`: unit tests
- `npm run test:e2e`: browser tests (Playwright), against the production build, so run `npm run build` first
- `cargo test` (inside `engine/`): engine tests
- `cargo clippy` and `cargo fmt` (inside `engine/`): lint and format the engine

## Rules

- Never commit to `main`. Work on a branch and open a pull request.
- Before opening a pull request, run `npm run lint`, `npm run typecheck`, `npm test`, `npm run build` and `npm run test:e2e`. CI runs on every pull request.
- Write commit messages and pull request titles as one plain sentence that says what changed.
- Never commit secrets or `.env` files.
- This is Next.js 16. Read the matching guide in `node_modules/next/dist/docs/` before writing Next.js code; do not rely on older Next.js habits.
- Two projects share this repo. npm commands run at the root for the site; cargo commands run inside `engine/`.
- The engine reads the NTFS index and has Windows-only code. Some engine tests only run on Windows.
- There is no download yet. Do not write copy that says the app can be installed.
- When behaviour or setup changes, update `README.md` in the same pull request.
