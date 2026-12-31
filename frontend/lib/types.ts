export const sections = [
  'world',
  'india',
  'politics',
  'business',
  'tech',
  'sports',
  'culture',
] as const;
export type Section = (typeof sections)[number];
export interface Image {
  url: string;
  alt: string;
  caption?: string | null;
  credit?: string | null;
}
export interface ArticleCard {
  sectionSlugs?: Section[];
  id: string;
  isPreview?: boolean;
  headline: string;
  kind: 'news' | 'opinion';
  publishedAt: string;
  summary?: string | null;
  image?: Image | null;
}
export interface Source {
  id: string;
  publisher: string;
  url: string;
  title?: string | null;
  publishedAt?: string | null;
}
export interface Correction {
  id: string;
  publishedAt: string;
  note: string;
}
export interface Article extends ArticleCard {
  inlineMedia?: { afterParagraph: number; image: Image }[] | null;
  paragraphCitations?: { paragraph: number; sourceIds: string[] }[];
  revision: number;
  updatedAt: string;
  bodyMarkdown: string;
  sectionSlugs: Section[];
  publicationByline: string;
  sources: Source[];
  corrections: Correction[];
  relatedLiveId?: string | null;
}
export interface Group {
  id: string;
  heading?: string | null;
  articles: ArticleCard[];
}
export interface Edition {
  id: string;
  scheduledAt: string;
  publishedAt: string;
  isDelayed: boolean;
  isPreview?: boolean;
  groupsBySection: Record<'frontpage' | Section, Group[]>;
}
export interface EditionSection {
  id: string;
  scheduledAt: string;
  publishedAt: string;
  isDelayed: boolean;
  isPreview?: boolean;
  section: Section;
  groups: Group[];
}
export interface LiveUpdate {
  id: string;
  publishedAt: string;
  text: string;
  sources: Source[];
}
export interface LiveEvent {
  id: string;
  revision: number;
  headline: string;
  summary: string;
  status: 'active' | 'ended';
  publishedAt: string;
  updatedAt: string;
  updates: LiveUpdate[];
  relatedArticles: ArticleCard[];
}
export interface BriefingItem {
  id: string;
  headline: string;
  summary: string;
  target?: { kind: 'article' | 'live'; id: string } | null;
}
export interface Briefing {
  id: string;
  updatedAt: string;
  items: BriefingItem[];
}
export interface WithdrawalNotice {
  headline: string;
  withdrawnAt: string;
  notice: string;
}
export type ReadResult<T> =
  | { status: 'ok'; data: T; fetchedAt: string }
  | { status: 'missing' }
  | { status: 'withdrawn'; notice: WithdrawalNotice }
  | { status: 'unavailable'; retryAfterSeconds?: number };
export type CatchUpResult = ReadResult<Briefing> | { status: 'empty' };
