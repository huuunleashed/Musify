---
name: resume-and-log
description: Pick up the work on Musify where it was left, and record progress so the next session can do the same. Use at the start of a session and whenever a piece of work is finished.
---

# Resume and log

The work runs across many sessions, and context gets lost between them. The
repository is the memory. Nothing important may live only in a conversation.

## Starting

1. Read `docs/STATUS.md` top to bottom: goals, what is built, decisions, what is
   missing, next up, what is not verified, the log.
2. Check the tree matches the log: `git status --short` and `git log --oneline -5`.
   If they disagree, trust the tree and correct the document.
3. Start what you need (see `verify-changes` for ports and commands).
4. Take the first item under "Next up" unless you were told otherwise.

## While working

- After each finished milestone or owner request, add a dated line to the log: what
  now exists, where it lives, anything surprising. A reader with no other context
  should be able to continue from it.
- A decision that shapes later work goes under "Decisions", with its reason.
- Behaviour you chose not to carry over goes under "Missing compared with Aurora".
- Something written but not checked goes under "Not verified yet".
- Keep "Next up" ordered and current. Remove items as they are done, and update the
  "What is built" table.
- How-to knowledge (a gotcha, a procedure) goes in the matching skill, not here.

## Finishing

- Run `npm run check`. Record failures honestly if you have to stop with any.
- Say in the document what is verified and what is not. "Written, not run" is a
  valid entry; a silent gap is not.
- Leave the tree in a state the next session can run.

## What a good log line looks like

> 2026-11-28 — Milestone 6: offline downloads (`downloads/`). A saved track plays
> with no request to the server; verified offline in a real browser. Not verified on
> iOS, the reason the MP4 header fix exists.

Concrete paths, concrete behaviour, the gap named.
