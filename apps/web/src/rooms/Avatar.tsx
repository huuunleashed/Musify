import { Avatar as Picture } from '@/account/Picture';
import type { Person } from './protocol';

/**
 * Only pictures this server hosts are shown. A member chooses their own avatar
 * address; loading whatever they name would hand every listener's IP address
 * to a host of that member's choosing.
 */
const HOSTED = /^\/api\/avatars\/[\w.-]+(\?v=\d+)?$/;

/** A member's picture, or their initials. Decorative: the name is always beside it. */
export function Avatar({
  person,
  className,
}: {
  person: Pick<Person, 'name' | 'avatarUrl'>;
  className?: string;
}) {
  const hosted = person.avatarUrl && HOSTED.test(person.avatarUrl) ? person.avatarUrl : null;
  return <Picture name={person.name} src={hosted} className={className} />;
}
