/** Addressing someone in the room's chat: finding the "@…" being typed and completing it. */

import { foldText } from '@/lib/format';
import type { Member } from './protocol';

/** Longer than any display name the server accepts (60), so a real name is never cut off. */
const MAX_QUERY_LENGTH = 60;

export interface MentionDraft {
  /** Index of the "@". */
  start: number;
  /** What has been typed after it, up to the caret. May contain spaces: names do. */
  query: string;
}

/**
 * The mention under the caret, if the listener is in the middle of typing one.
 * An "@" only starts a mention at the beginning of the text or after a space,
 * so e-mail addresses are left alone.
 */
export function mentionAt(text: string, caret: number): MentionDraft | null {
  const before = text.slice(0, caret);
  const start = before.lastIndexOf('@');
  if (start === -1) return null;
  if (start > 0 && !/\s/.test(before.charAt(start - 1))) return null;
  const query = before.slice(start + 1);
  if (query.length > MAX_QUERY_LENGTH || query.startsWith(' ') || query.includes('\n')) return null;
  return { start, query };
}

/**
 * Members the draft could mean, best match first: names that start with what was
 * typed, then names that contain it. Tone marks and case are ignored, so "ngu"
 * finds "Người Nghe Thử". The listener themself is never offered.
 */
export function mentionCandidates(
  members: readonly Member[],
  query: string,
  selfId: string | null,
  limit = 5,
): Member[] {
  const needle = foldText(query.trim());
  const others = members.filter((member) => member.id !== selfId);
  if (!needle) return others.slice(0, limit);
  // A whole name followed by a space is a finished mention, not a search: offering
  // it again would turn the next Enter into "pick" when the listener means "send".
  if (/\s$/.test(query) && others.some((member) => foldText(member.name) === needle)) return [];
  const starts: Member[] = [];
  const contains: Member[] = [];
  for (const member of others) {
    const name = foldText(member.name);
    if (name.startsWith(needle)) starts.push(member);
    else if (name.includes(needle)) contains.push(member);
  }
  return [...starts, ...contains].slice(0, limit);
}

/** Replaces the draft with the full name, and says where the caret belongs afterwards. */
export function completeMention(
  text: string,
  draft: MentionDraft,
  caret: number,
  name: string,
): { text: string; caret: number } {
  const inserted = `@${name} `;
  // The server reads "@Name" out of the text itself, so the name goes in whole.
  const rest = text.slice(caret).replace(/^ /, '');
  return {
    text: text.slice(0, draft.start) + inserted + rest,
    caret: draft.start + inserted.length,
  };
}
