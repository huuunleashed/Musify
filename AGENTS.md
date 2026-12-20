# Musify: guide for contributors and coding agents

Musify is a music streaming web app with a Vietnamese interface, real Liquid Glass and
a Rust server. This file is the entry point for anyone, person or agent, working in
the repository. It is a living document: when something here stops being true, fix it
in the same change.

## Start here

1. Read `docs/STATUS.md`: what is built, the decisions behind it, the backlog, what
   comes next. It is the source of truth for where the work stands.
2. Skim `docs/ARCHITECTURE.md` if the part you are touching is new to you.
3. Read the skill that matches the task (index below) before starting it.
4. Record what you did in `docs/STATUS.md` before you stop.

Taking over from another agent or tool: `docs/HANDOVER.md` (2026-12-20) has the open work with
how far each item got, the release procedure and the owner's rules that were not written down
before. Notes from other sessions are in `docs/handover/`.

## The project

- **Goal:** better than the app it came from in every way: real Liquid Glass with
  actual refraction, a beautiful player, rich motion, strong mobile support, modular
  typed code, good performance, a Rust server.
- **Repository:** `github.com/huuunleashed/Musify`, public, owned by huuunleashed.
- **Origin:** a rewrite of Aurora (`github.com/Izzy1504/aurora-music`), credited in
  the README. Aurora's code is the reference for behaviour that has not been carried
  over yet (the list is in `docs/STATUS.md`). Read it there; never push to it.
- **Language:** the interface is Vietnamese. Code, comments and docs are English.

## Layout

| Path | What it is |
| --- | --- |
| `apps/web` | The web app. React, TypeScript, Vite, Tailwind. Default target of root scripts. |
| `apps/web/src/glass` | Liquid Glass engine (framework-agnostic core plus a React wrapper). |
| `apps/desktop` | Musify for Windows: a native client on Rune (Rust, GPU-drawn, no browser engine). Its own Cargo workspace. |
| `apps/server` | Rust server (axum): music, audio, accounts, admin, sync, on SQLite. The front door: forwards Listen Together to Express. |
| `backend` | Express server for Listen Together rooms only, until they move to Rust. |
| `deploy`, `Dockerfile` | The server's container, deployed on Railway (any container host works). |
| `.github/workflows` | Checks and the Pages deployment. Railway deploys the server from `main` itself. |
| `docs` | `STATUS.md`, `ARCHITECTURE.md`, `DEPLOY.md`, `api-contract.md`, `HANDOVER.md`. |
| `.agents/skills` | Task playbooks. |

## Commands

Run from the repository root.

| Command | Does |
| --- | --- |
| `npm run dev` | Web app dev server on port 3100 (sends `/api` and `/ws` to 4000). |
| `npm run dev:server` | Rust server on port 4000 (`apps/server/.env`, from `.env.example`). Answers everything but rooms. |
| `npm run dev:legacy` | Express on port 4001, rooms only (`backend/.env`, from `backend/.env.example`). |
| `cargo run --manifest-path apps/desktop/Cargo.toml` | The Windows client against the local server (see `apps/desktop/README.md`). |
| `npm run check` | Web typecheck, lint, format check and tests; Express tests; Rust format check, clippy and tests (what CI runs). Must pass before you stop. |
| `npm run build` | Production build of the web app into `apps/web/dist`. |
| `node apps/server/scripts/smoke.mjs` | End-to-end check through the Rust server (all three processes running). |
| `node apps/server/scripts/room-peer.mjs` | A scripted second member for testing Listen Together by hand (see `verify-changes`). |
| `node apps/server/scripts/qa-accounts.mjs create\|delete` | Throwaway admin and listener accounts on the local server, for testing signed-in pages. |
| `apps/desktop/scripts/headless-signed-in.sh` | The Windows client driven without a window: signed in, a song playing, your taps, a picture and the element tree (Git Bash; see its header). |

The local database is `apps/server/data/musify.db` (ignored by git). Delete it to
start from nothing; the server recreates it and imports Express's old store from
`backend/data` once, if that is there.

## Working agreement

From the owner. Follow it unless the owner says otherwise.

- **Build it properly.** When new code replaces old code, the old code is deleted in
  the same change. Git history is the reference for anything removed.
- **Record what you drop.** If a change leaves existing behaviour out, add it to the
  "Missing" list in `docs/STATUS.md` before deleting the old code.
- **Keep the web app and the Windows client at feature parity.** Aim for every feature in
  both. Where one has to go without, list it in `docs/STATUS.md`.
- **Write first, fix in a batch.** Write a whole slice, then run the checks once and
  fix everything together. Do not stop after every file.
- **Install what the work needs** (toolchains, CLIs, packages) without asking, and say
  what you installed.
- **Work directly and review your own work.** Do not hand the task to sub-agents, except
  where the owner asks for them (they did for the Windows client, 2026-12-10).
- **Keep `docs/STATUS.md` current** so the work survives a lost context.
- **Full autonomy on the roadmap.** Decide, record the decision in `docs/STATUS.md`,
  continue. Work in big batches and bundle the checks at milestones.
- **The quality bar is high and you hold it yourself.** At each milestone review the
  batch critically (correctness, accessibility, mobile, performance, design), click
  through what you built, and fix what you find before moving on.
- **Commit at milestones**, with a message that says what the milestone is. No tool
  attribution or "co-authored by" lines.
- **Push only when the owner asks**, and only to `origin` (`huuunleashed/Musify`).
  A push to `main` deploys the web app and the server. Never push to Aurora's
  repository.
- **Nothing in a dev build reaches someone else's service.** Local runs use the local
  store and local servers.
- **Secrets stay out of the repository.** `.env` files are ignored; deployment
  secrets live in the GitHub and Railway settings (`docs/DEPLOY.md`).

## Engineering conventions

- TypeScript strict; no `any`, no non-null assertions to quiet the checker.
- One feature per folder under `apps/web/src/features`. Shared UI in `design`,
  app chrome in `shell`, playback in `player`, the library in `library`, track UI in
  `tracks`, cross-cutting helpers in `lib`. Features never import each other.
- Pure logic lives in plain modules with unit tests next to them (`*.test.ts`).
  DOM- or network-bound code stays thin on top of it.
- Server state goes through TanStack Query; client state through small zustand
  stores. No global mega-store.
- The server's address comes from `lib/server.ts` (`serverUrl`, `socketUrl`,
  `SERVER_CREDENTIALS`). Never write `/api` into a `fetch` or `WebSocket` directly.
- Styling is Tailwind utilities plus tokens in `apps/web/src/design/tokens.css` and
  `themes.css`. Component-level CSS goes in `@layer components` so utilities can
  override it.
- Comments say why, not what. No commented-out code.
- Never fake a feature. If something is not built, it is not in the UI.

## Skills

Each skill is a folder in `.agents/skills/` with a `SKILL.md`. They are plain
Markdown and tool-neutral. Read the one that fits before you start.

| Skill | Use it when |
| --- | --- |
| `resume-and-log` | Starting a session, or finishing a piece of work. |
| `build-web-feature` | Adding or changing a view or feature in `apps/web`. |
| `port-legacy-feature` | Carrying behaviour over from Aurora or from Express into the new code. |
| `liquid-glass` | Putting glass on a surface, tuning optics, or extending the engine. |
| `design-language` | Making any visual or motion decision. |
| `verify-changes` | Before saying something works. |
| `api-contract` | Reading, documenting or changing a server endpoint. |
| `rust-server` | Working in `apps/server` or moving a route off Express. |
| `maintain-agent-docs` | This file or a skill is wrong, missing or stale. |

Skills are expected to change. If you learn something the next person would need
(a gotcha, a better procedure, a rule that turned out wrong), update the skill as
part of the work, not as a follow-up.
