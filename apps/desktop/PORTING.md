# Porting a web feature to the Windows client

The owner's rule: the Windows client looks and behaves like the web app (`apps/web`), adjusted
only where a desktop window asks for it, plus features the web cannot have. So every feature
starts from its web source, not from a blank page. Read `README.md` here first.

## Before writing

1. Read the web feature end to end: the page or component (`apps/web/src/features/<x>`,
   `player`, `library`, `shell`), its store, its API calls (`apps/web/src/lib/server.ts`
   users), and `docs/api-contract.md` for the endpoints.
2. Note its layout in points (Tailwind: `size-10` = 40, `gap-2` = 8, `px-4` = 16,
   `rounded-full`, `text-sm` = 14, `text-xs` = 12, `max-w-2xl` = 672), its colours (tokens in
   `apps/web/src/design/themes.css`, already in `src/theme.rs`), its glass variant, its motion
   (springs in `motion/react` calls), its Vietnamese strings word for word, its empty, loading
   and error states.
3. Read the Rune API you need at the pinned revision (`~/.cargo/git/checkouts/rune-*/ae4d8bc/`
   `crates/rune/README.md`, `examples/`). Do not guess method names: grep them.

## How a page fits

- A page is a module in `src/views/` with `pub fn <page>(s: &State, width: f32) -> El`.
  Add a `Route` variant in `src/app.rs`, a match arm in `views::page`, and an entry in
  `views/nav.rs` `ITEMS` only once the page is real (the web nav lists only built pages).
- Its state is one struct in its own module (`src/<feature>.rs`), held as one field of
  `State`. Background work uses `rune::Latest` (set its waker in `app::setup`) and is taken
  in `app::poll`; keep the poll code in the feature module (`pub fn poll(s: &mut State) ->
  bool`) and call it from `app::poll` with one line.
- API calls go in `src/api.rs` with serde types, blocking, called only from workers.
- Artwork: `s.art.want(&api, url, Size::…)` when the data arrives (in poll), then
  `ui::cover(s, url, size, radius, Size::…)` in the view. Pick the `Size` whose points
  (`art.rs`) cover the largest the picture draws there: `Thumb` for rows, `Quarter` for a
  mosaic's quarters, `Tile` for cards, `Cover` for a page's hero and the player. Pictures are
  kept as the centred square, so draw them square with `SurfaceFit::Fill`.
- Glass: `views::glass_panel(mark, radius, Variant::…)` with the variant the web uses there
  (`glass_panel_with(…, Optics::with(bezel, refraction))` where the web passes `optics=`), and
  a mark of its own in `glass::mark`. Glass is for chrome and a few surfaces, never for every list item.
- Keys: every interactive element gets a stable `.key(…)` (scripts and tests use them), a
  role and a Vietnamese label.
- Pure logic (parsing, merging, formatting) lives in plain functions with `#[cfg(test)]`
  tests next to them.
- Sound: the client decodes and plays the music itself (`src/audio/`, README "Playback"), so a
  feature that changes what is heard or reads it (the equalizer, a visualiser that wants the
  spectrum, crossfades) works there. The device's render callback (`Feed::render`) runs on
  Rune's audio thread: hold locks briefly, allocate nothing, and let changes glide
  (`audio::filter`). The player's state for the views stays in `Playback`.

## Rules

- Interface Vietnamese, exactly as the web app words it; code, comments, docs in English.
  Comments say why, not what.
- Never fake a feature: if it is not built, it is not in the UI.
- Touch only your feature's files, plus the one-line hooks above in `app.rs`, `views/mod.rs`,
  `views/nav.rs`, `api.rs`, `ui.rs` (append; do not rewrite what is there).
- No new dependency unless the feature cannot be done without it; say why in the commit.
- When the web behaviour cannot be matched (Rune lacks something), do the closest honest
  thing and write it down under "Missing in the Windows client" in `docs/STATUS.md`.

## Check before you stop

```powershell
cargo fmt --manifest-path apps/desktop/Cargo.toml
cargo clippy --manifest-path apps/desktop/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path apps/desktop/Cargo.toml
```

Then look at it: start the local server (`npm run dev:server` from the repository root, if
port 4000 is not answering already), and render your page headless with real data:

```powershell
apps/desktop/target/debug/musify.exe --realtime --script s.json --snap out.png --at 10 --size 1280x820
```

Read the PNG and compare it with the web page. Fix what differs. `--tree tree.json` dumps the
element tree with rectangles. Throwaway accounts: `node apps/server/scripts/qa-accounts.mjs
create` (passwords in `musify-qa-accounts.json` in the temp folder; never print them). Headless
runs use Rune's in-memory credential store, so a scripted run always starts signed out and
signs in through the dialog (`type` sends a character every 35 ms: leave room before the next
event, or give it `"wait_s"`). The server takes 15 sign-ins per 15 minutes per address, shared
by everyone testing here: sign in once per run, and render signed-out pages where you can.
`RUNE_DIRS_ROOT=<folder>` keeps a run's library and sync files off the real `%APPDATA%\Musify`.

In a separate worktree, seed its `apps/desktop/target/debug` with a copy of the main
checkout's before the first build, so Rune is not rebuilt (a few minutes); its own target
folder keeps your builds and your `musify.exe` apart from anyone else's.

Commit on your branch with a message that says what the feature is, and list in your final
report what you verified by looking, what you could not, and what you left out.
