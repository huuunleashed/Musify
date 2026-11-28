---
name: maintain-agent-docs
description: Keep AGENTS.md and the skills in .agents/skills accurate and useful. Use when a skill is wrong, stale or missing, when a new kind of task keeps recurring, or when the project's rules change.
---

# Maintain the agent docs

`AGENTS.md` and the skills are working tools, not a specification. They are meant
to change as the project does. A stale instruction is worse than none, because the
next agent will follow it.

## Format (tool-neutral)

- `AGENTS.md` at the repo root is the entry point. Tools that look for another
  filename get a one-line pointer file (`CLAUDE.md` contains `@AGENTS.md`). Add
  pointers for other tools the same way; never fork the content.
- A skill is a folder `.agents/skills/<name>/` containing `SKILL.md`: plain Markdown
  with a small front-matter block holding `name` and `description`. Supporting files
  (scripts, examples) go in the same folder and are referenced from `SKILL.md`.
- No tool-specific syntax in the body. Refer to actions ("run", "read", "open in a
  browser"), not to a particular product's tool names.

## When to change something

| Situation | Do |
| --- | --- |
| You followed a skill and a step was wrong | Fix the step now, in the same change. |
| You hit a gotcha that cost real time | Add it to the relevant skill's rules or debugging section. |
| The owner states a new rule or preference | Add it to the working agreement in `AGENTS.md`. |
| The same multi-step task came up twice with no skill | Write one. |
| A skill describes something that no longer exists | Delete or rewrite it; update the index. |
| A fact belongs to the state of the work, not to how to work | It goes in `docs/STATUS.md`, not a skill. |

## Writing a skill

- **Description says when to use it.** Agents choose skills from the description
  alone. Lead with the task, include the words someone would search for.
- **Broad, not brittle.** Describe the approach and the reasons, so it still helps
  when the details shift. Put exact names and numbers only where they are stable or
  where getting them wrong is costly.
- **Give the why.** A rule with its reason can be applied to cases the author did
  not foresee; a bare rule gets misapplied or ignored.
- **Record what bit.** The most valuable lines are the ones that came from a real
  failure.
- Keep each skill to one screen or two. If it grows past that, split it.
- State what is not built yet where a reader would otherwise assume it exists.

## After editing

- Update the skills table in `AGENTS.md` if a skill was added, removed or renamed.
- Check that paths and commands mentioned still exist.
- Note the change in the progress log if it alters how work is done.
