/**
 * What a listener likes, from what they play and keep: the seed tracks, top
 * artists and genres that `/recommendations/personalized` builds a shelf from.
 * Everything here is pure; the device's library is the only input.
 */

import type { Track } from '@/lib/api';
import type { HistoryEntry } from './model';

/** Genres the server knows a search for (see `genre_query` in the Rust server). */
export type Genre =
  | 'K-Pop'
  | 'J-Pop / Anime'
  | 'C-Pop / Hoa ngữ'
  | 'Rap / Hip-Hop'
  | 'Lo-Fi / Chill'
  | 'EDM / Remix'
  | 'Indie / Acoustic'
  | 'R&B / Soul'
  | 'Ballad'
  | 'Rock'
  | 'V-Pop'
  | 'US-UK Pop';

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&');

/**
 * Matches any of `words` as a whole word. Unicode-aware on both sides: plain
 * `\b` in JavaScript only knows ASCII, so it never finds names such as "Đen".
 */
function words(list: readonly string[]): RegExp {
  return new RegExp(`(?<![\\p{L}\\p{N}])(?:${list.map(escape).join('|')})(?![\\p{L}\\p{N}])`, 'iu');
}

/** In rule order: the first that matches is a track's main genre. */
const GENRE_RULES: readonly { genre: Genre; patterns: readonly RegExp[] }[] = [
  {
    genre: 'K-Pop',
    patterns: [
      /[가-힯]/u,
      words(['k-pop', 'kpop', 'korean pop']),
      words([
        'bts',
        'blackpink',
        'newjeans',
        'aespa',
        'ive',
        'twice',
        'seventeen',
        'stray kids',
        'le sserafim',
        'iu',
        'bigbang',
        'g-dragon',
        'jungkook',
        'jennie',
        'rosé',
        'rose',
        'jisoo',
        'exo',
        'txt',
        'enhypen',
        'babymonster',
        'illit',
        'red velvet',
        'itzy',
        'nct',
        'ateez',
        'taeyeon',
        'psy',
        'zico',
        'jay park',
      ]),
    ],
  },
  {
    genre: 'J-Pop / Anime',
    patterns: [
      /[぀-ヿ]/u,
      words(['j-pop', 'jpop', 'anime', 'opening', 'ending', 'vocaloid']),
      words([
        'yoasobi',
        'kenshi yonezu',
        'fujii kaze',
        'ado',
        'radwimps',
        'aimyon',
        'king gnu',
        'eve',
        'official hige dandism',
        'vaundy',
        'yorushika',
        'zutomayo',
        'milet',
        'aimer',
        'imase',
        'creepy nuts',
      ]),
    ],
  },
  {
    genre: 'C-Pop / Hoa ngữ',
    patterns: [
      /[一-鿿]/u,
      words([
        'c-pop',
        'cpop',
        'douyin',
        'nhạc hoa',
        'nhac hoa',
        'cổ trang',
        'co trang',
        'hoa ngữ',
        'hoa ngu',
      ]),
      words([
        'jay chou',
        'châu kiệt luân',
        'jj lin',
        'g.e.m.',
        'tiết chi khiêm',
        'mao bất dịch',
        'eric chou',
        'zhou shen',
      ]),
    ],
  },
  {
    genre: 'Rap / Hip-Hop',
    patterns: [
      words([
        'rap',
        'hip hop',
        'hip-hop',
        'hiphop',
        'cypher',
        'freestyle',
        'drill',
        'trap',
        'diss',
        'rapper',
        'rap việt',
        'rap viet',
      ]),
      words([
        'đen vâu',
        'den vau',
        'đen',
        'binz',
        'karik',
        'suboi',
        'wowy',
        'justatee',
        'rhymastic',
        'andree',
        'b ray',
        'obito',
        'low g',
        'mck',
        'rpt mck',
        'tlinh',
        'hieuthuhai',
        'double2t',
        '24k.right',
        'hurrykng',
        'negav',
        'wxrdie',
        'gill',
        'tey',
        'young milo',
        'eminem',
        'kendrick lamar',
        'drake',
        'travis scott',
        'snoop dogg',
        'tyga',
        'kanye west',
        'playboi carti',
        'central cee',
        '21 savage',
        'metro boomin',
        'j. cole',
        'j cole',
        'nicki minaj',
        'cardi b',
        'lil baby',
        'lil uzi vert',
      ]),
    ],
  },
  {
    genre: 'Lo-Fi / Chill',
    patterns: [
      words([
        'lofi',
        'lo-fi',
        'chill',
        'study',
        'relax',
        'ambient',
        'instrumental',
        'piano',
        'rain',
        'sleep',
        'coffee',
        'cafe',
        'slowed',
        'reverb',
        'beats to',
        'nhạc ngủ',
        'nhac ngu',
        'nhạc nhẹ',
        'nhac nhe',
        'thư giãn',
        'thu gian',
      ]),
    ],
  },
  {
    genre: 'EDM / Remix',
    patterns: [
      words([
        'remix',
        'vinahouse',
        'edm',
        'nonstop',
        'mashup',
        'house',
        'techno',
        'dubstep',
        'trance',
        'club mix',
        'sped up',
        'nightcore',
        'dj',
        'electronic',
      ]),
      words([
        'alan walker',
        'martin garrix',
        'avicii',
        'calvin harris',
        'marshmello',
        'kygo',
        'illenium',
        'the chainsmokers',
        'david guetta',
        'skrillex',
        'tiësto',
        'tiesto',
        'zedd',
        'masew',
        'hoaprox',
        'k-icm',
        'k391',
        'tobu',
        'thefatrat',
      ]),
    ],
  },
  {
    genre: 'Indie / Acoustic',
    patterns: [
      words(['indie', 'acoustic', 'unplugged', 'live session', 'mộc', 'guitar cover']),
      words([
        'vũ.',
        'ngọt',
        'ngot',
        'cá hồi hoang',
        'ca hoi hoang',
        'chillies',
        'da lab',
        'hoàng dũng',
        'hoang dung',
        'thịnh suy',
        'thinh suy',
        'nguyên hà',
        'nguyen ha',
        'vũ cát tường',
        'vu cat tuong',
        'thái đinh',
        'thai dinh',
        'madihu',
        'phùng khánh linh',
        'phung khanh linh',
        'buitruonglinh',
        'tráng',
        'minh tốc',
        'cigarettes after sex',
        'laufey',
        'phoebe bridgers',
        'clairo',
        'beabadoobee',
        'mac demarco',
        'men i trust',
      ]),
    ],
  },
  {
    genre: 'R&B / Soul',
    patterns: [
      words(['r&b', 'rnb', 'neo-soul', 'neo soul', 'soul']),
      words([
        'the weeknd',
        'frank ocean',
        'sza',
        'daniel caesar',
        'bruno mars',
        'khalid',
        'giveon',
        'keshi',
        'joji',
        'soobin',
        'mỹ anh',
        'my anh',
        'wren evans',
        'tóc tiên',
        'toc tien',
        'hứa kim tuyền',
        'hua kim tuyen',
        'summer walker',
        'brent faiyaz',
        'h.e.r.',
        'alicia keys',
      ]),
    ],
  },
  {
    genre: 'Ballad',
    patterns: [
      words([
        'ballad',
        'nhạc buồn',
        'nhac buon',
        'tâm trạng',
        'tam trang',
        'ost',
        'nhạc phim',
        'nhac phim',
      ]),
      words([
        'trung quân',
        'trung quan',
        'bùi anh tuấn',
        'bui anh tuan',
        'hà anh tuấn',
        'ha anh tuan',
        'phan mạnh quỳnh',
        'phan manh quynh',
        'lê bảo bình',
        'le bao binh',
        'quân a.p',
        'quan ap',
        'khắc việt',
        'khac viet',
        'mr. siro',
        'mr siro',
        'bảo anh',
        'bao anh',
        'hương tràm',
        'huong tram',
        'anh tú',
        'anh tu',
        'tăng phúc',
        'tang phuc',
        'noo phước thịnh',
        'noo phuoc thinh',
        'văn mai hương',
        'van mai huong',
        'adele',
        'sam smith',
        'lewis capaldi',
        'john legend',
      ]),
    ],
  },
  {
    genre: 'Rock',
    patterns: [
      words(['rock', 'metal', 'punk', 'grunge', 'alternative']),
      words([
        'linkin park',
        'queen',
        'nirvana',
        'coldplay',
        'onerepublic',
        'imagine dragons',
        'arctic monkeys',
        'radiohead',
        'green day',
        'maroon 5',
        'bức tường',
        'buc tuong',
        'microwave',
        'the beatles',
        'ac/dc',
        'metallica',
        'bon jovi',
        'oasis',
      ]),
    ],
  },
  {
    genre: 'V-Pop',
    patterns: [
      // Any Vietnamese letter: the broad fallback for local music.
      /[ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ]/iu,
      words([
        'v-pop',
        'vpop',
        'nhạc việt',
        'nhac viet',
        'nhạc trẻ',
        'nhac tre',
        'anh trai say hi',
        'em xinh say hi',
        'tinh hà',
        'say hi',
      ]),
      words([
        'sơn tùng',
        'son tung',
        'm-tp',
        'hoàng thùy linh',
        'hoang thuy linh',
        'amee',
        'erik',
        'đức phúc',
        'duc phuc',
        'bích phương',
        'bich phuong',
        'mỹ tâm',
        'my tam',
        'hòa minzy',
        'hoa minzy',
        'jack',
        'j97',
        'mono',
        'grey d',
        'trúc nhân',
        'truc nhan',
        'isaac',
        'chi pu',
        'đông nhi',
        'dong nhi',
        'min',
        'tăng duy tân',
        'tang duy tan',
        'phương ly',
        'phuong ly',
        'lyly',
        'jaysonlei',
        'rhyder',
        'quang hùng masterd',
        'quang hung',
        'dương domic',
        'duong domic',
        'captain boy',
        'wean',
        'lou hoàng',
      ]),
    ],
  },
  {
    genre: 'US-UK Pop',
    patterns: [
      words(['us-uk', 'usuk', 'us uk']),
      words([
        'taylor swift',
        'ed sheeran',
        'justin bieber',
        'ariana grande',
        'billie eilish',
        'dua lipa',
        'olivia rodrigo',
        'sabrina carpenter',
        'charlie puth',
        'shawn mendes',
        'lana del rey',
        'post malone',
        'miley cyrus',
        'lady gaga',
        'katy perry',
        'rihanna',
        'beyoncé',
        'beyonce',
        'selena gomez',
        'harry styles',
        'camila cabello',
        'troye sivan',
        'benson boone',
        'chappell roan',
        'gracie abrams',
        'tate mcrae',
      ]),
    ],
  },
];

/** Genres every listener shares too much of to say much on their own. */
const BROAD: ReadonlySet<Genre> = new Set(['V-Pop', 'US-UK Pop']);

/** The genres a track's title and credits suggest, main genre first. */
export function detectGenres(track: Pick<Track, 'title' | 'artist'>): Genre[] {
  const text = `${track.title} ${track.artist}`.trim();
  if (!text) return [];
  return GENRE_RULES.filter((rule) => rule.patterns.some((pattern) => pattern.test(text))).map(
    (rule) => rule.genre,
  );
}

const NOT_ARTISTS = new Set([
  'unknown',
  'unknown artist',
  'various artists',
  'topic',
  'official',
  'lyrics',
  'music',
  'vpop',
  'kpop',
  'youtube',
]);

const CREDIT_SEPARATOR =
  /\s*(?:,|&|\+|\/|\||(?<![\p{L}\p{N}])(?:feat\.?|ft\.?|with|x)(?![\p{L}\p{N}]))\s*/iu;

/** The people in a credit line: "Đen ft. MIN, JustaTee" → Đen, MIN, JustaTee. */
export function splitArtists(credit: string): string[] {
  return credit
    .split(CREDIT_SEPARATOR)
    .map((part) => part.replace(/\s*-\s*Topic$/i, '').trim())
    .filter(
      (name) => name.length >= 2 && name.length <= 50 && !NOT_ARTISTS.has(name.toLowerCase()),
    );
}

export interface Taste {
  /** Tracks to find more like: the strongest per artist first. */
  seeds: string[];
  artists: string[];
  genres: Genre[];
  /** Recently played and liked tracks, which suggestions should not repeat. */
  exclude: string[];
  /** Changes only when the taste does, for caching the shelf. */
  signature: string;
}

const DAY = 24 * 60 * 60 * 1000;
const HISTORY_SIGNALS = 150;
const FAVORITE_SIGNALS = 50;
const MAX_SEEDS = 4;
const MAX_ARTISTS = 4;
const MAX_GENRES = 3;
const MAX_EXCLUDED = 40;

/** Weight of a play by how long ago it was. */
function recency(playedAt: number, now: number): number {
  const age = Math.max(0, now - playedAt);
  if (age <= 3 * DAY) return 2.2;
  if (age <= 14 * DAY) return 1.5;
  return 1;
}

/**
 * The listener's taste, or null when there is nothing to go on yet. History is
 * newest first, as the library keeps it.
 */
export function buildTaste(
  history: readonly HistoryEntry[],
  favorites: readonly Track[],
  now: number,
): Taste | null {
  const artistScores = new Map<string, { score: number; names: Map<string, number> }>();
  const genreScores = new Map<Genre, number>();
  const tracks = new Map<string, { score: number; artist: string; latest: number }>();
  const exclude: string[] = [];

  const signal = (track: Track, weight: number, at: number, excluded: boolean) => {
    if (!/^[A-Za-z0-9_-]{11}$/.test(track.id)) return;
    if (excluded && exclude.length < MAX_EXCLUDED && !exclude.includes(track.id)) {
      exclude.push(track.id);
    }
    const artists = splitArtists(track.artist);
    const entry = tracks.get(track.id) ?? {
      score: 0,
      artist: artists[0]?.toLowerCase() ?? `track:${track.id}`,
      latest: 0,
    };
    entry.score += weight;
    entry.latest = Math.max(entry.latest, at);
    tracks.set(track.id, entry);

    artists.forEach((name, index) => {
      const key = name.toLowerCase();
      const artist = artistScores.get(key) ?? { score: 0, names: new Map<string, number>() };
      // The lead artist counts fully, featured ones a little over half.
      artist.score += index === 0 ? weight : weight * 0.6;
      artist.names.set(name, (artist.names.get(name) ?? 0) + 1);
      artistScores.set(key, artist);
    });

    const genres = detectGenres(track);
    genres.forEach((genre, index) => {
      const specificity = genre === 'V-Pop' && genres.length > 1 ? 0.75 : index === 0 ? 1 : 0.85;
      genreScores.set(genre, (genreScores.get(genre) ?? 0) + weight * specificity);
    });
  };

  history.slice(0, HISTORY_SIGNALS).forEach((entry, index) => {
    signal(entry.track, recency(entry.playedAt, now), entry.playedAt, index < 30);
  });
  // A like says more than a play.
  favorites.slice(0, FAVORITE_SIGNALS).forEach((track, index) => {
    signal(track, 3, 0, index < 15);
  });

  const ranked = [...tracks.entries()].sort(([, a], [, b]) =>
    Math.abs(b.score - a.score) > 0.25 ? b.score - a.score : b.latest - a.latest,
  );
  // One seed per artist first, so a listener of several gets a blend.
  const seeds: string[] = [];
  const seededArtists = new Set<string>();
  for (const [id, entry] of ranked) {
    if (seeds.length >= MAX_SEEDS) break;
    if (!seededArtists.has(entry.artist)) {
      seededArtists.add(entry.artist);
      seeds.push(id);
    }
  }
  for (const [id] of ranked) {
    if (seeds.length >= MAX_SEEDS) break;
    if (!seeds.includes(id)) seeds.push(id);
  }
  if (seeds.length === 0) return null;

  const artists = [...artistScores.values()]
    .sort((a, b) => b.score - a.score)
    .slice(0, MAX_ARTISTS)
    // The spelling seen most often.
    .map((artist) => [...artist.names.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? '')
    .filter(Boolean);
  const genres = [...genreScores.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, MAX_GENRES)
    .map(([genre]) => genre);

  return {
    seeds,
    artists,
    genres,
    exclude,
    signature: [
      seeds.slice(0, 3).join(','),
      artists.slice(0, 3).join(',').toLowerCase(),
      genres.slice(0, 2).join(','),
    ].join('|'),
  };
}

/** "Đen, Sơn Tùng M-TP · Rap / Hip-Hop": what a shelf of suggestions is based on. */
export function describeTaste(taste: Pick<Taste, 'artists' | 'genres'>): string {
  const parts = [
    taste.artists.slice(0, 2).join(', '),
    taste.genres.find((g) => !BROAD.has(g)) ?? taste.genres[0] ?? '',
  ];
  return parts.filter(Boolean).join(' · ');
}
