import { z } from 'zod';
import { mediaPath } from './media';
import {
  sections,
  type Article,
  type Briefing,
  type CatchUpResult,
  type Edition,
  type EditionSection,
  type LiveEvent,
  type ReadResult,
  type Section,
} from './types';

const id = z.string().regex(/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/);
const text = z.string().min(1);
const date = z.string().datetime({ offset: true });
const section = z.enum(sections);
const source = z.object({
  id,
  publisher: text,
  url: text,
  title: text.nullish(),
  publishedAt: date.nullish(),
});
const image = z.object({
  url: text.transform(
    (value) => mediaPath(value, process.env.READER_MEDIA_ORIGIN || 'http://127.0.0.1:8080') || '',
  ),
  alt: z.string(),
  caption: text.nullish(),
  credit: text.nullish(),
});
const card = z.object({
  id,
  isPreview: z.boolean().optional(),
  sectionSlugs: z.array(section).optional(),
  headline: text,
  kind: z.enum(['news', 'opinion']),
  publishedAt: date,
  summary: text.nullish(),
  image: image.nullish(),
});
const group = z.object({ id, heading: text.nullish(), articles: z.array(card) });
const metadata = {
  id, scheduledAt: date, publishedAt: date, isDelayed: z.boolean(),
  isPreview: z.boolean().optional(),
};
const edition = z.object({
  ...metadata,
  groupsBySection: z.object({
    frontpage: z.array(group),
    world: z.array(group),
    india: z.array(group),
    politics: z.array(group),
    business: z.array(group),
    tech: z.array(group),
    sports: z.array(group),
    culture: z.array(group),
  }),
});
const editionSection = z.object({ ...metadata, section, groups: z.array(group) });
const article = card.extend({
  inlineMedia: z.array(z.object({ afterParagraph: z.number().int().positive(), image })).nullish(),
  paragraphCitations: z.array(z.object({
    paragraph: z.number().int().positive(),
    sourceIds: z.array(id).min(1),
  })).optional(),
  revision: z.number().int().positive(),
  updatedAt: date,
  bodyMarkdown: text,
  sectionSlugs: z.array(section).min(1),
  publicationByline: text,
  sources: z.array(source).min(1),
  corrections: z.array(z.object({ id, publishedAt: date, note: text })).default([]),
  relatedLiveId: id.nullish(),
});
const live = z.object({
  id,
  revision: z.number().int().positive(),
  headline: text,
  summary: text,
  status: z.enum(['active', 'ended']),
  publishedAt: date,
  updatedAt: date,
  updates: z.array(z.object({ id, publishedAt: date, text, sources: z.array(source).min(1) })),
  relatedArticles: z.array(card),
});
const briefing = z.object({
  id,
  updatedAt: date,
  items: z.array(
    z.object({
      id,
      headline: text,
      summary: text,
      target: z.object({ kind: z.enum(['article', 'live']), id }).nullish(),
    }),
  ),
});
const withdrawal = z.object({ headline: text, withdrawnAt: date, notice: text });

async function read<T>(
  path: string,
  schema: z.ZodType<T>,
  allowEmpty = false,
): Promise<ReadResult<T> | { status: 'empty' }> {
  try {
    const base = process.env.READER_API_URL || 'http://127.0.0.1:8080';
    const response = await fetch(`${base.replace(/\/$/, '')}${path}`, {
      cache: 'no-store',
      signal: AbortSignal.timeout(10000),
    });
    if (response.status === 204 && allowEmpty) return { status: 'empty' };
    if (response.status === 404) return { status: 'missing' };
    if (response.status === 410) {
      const body = await response.json();
      const parsed = withdrawal.safeParse(body?.withdrawal);
      return parsed.success ? { status: 'withdrawn', notice: parsed.data } : { status: 'unavailable' };
    }
    if (!response.ok) {
      const retry = Number(response.headers.get('retry-after'));
      return Number.isFinite(retry) && retry > 0
        ? { status: 'unavailable', retryAfterSeconds: retry }
        : { status: 'unavailable' };
    }
    const parsed = schema.safeParse(await response.json());
    return parsed.success
      ? { status: 'ok', data: parsed.data, fetchedAt: new Date().toISOString() }
      : { status: 'unavailable' };
  } catch {
    return { status: 'unavailable' };
  }
}

export async function getEdition(): Promise<ReadResult<Edition>> {
  return read('/v1/editions/current', edition) as Promise<ReadResult<Edition>>;
}
export async function getSection(value: string): Promise<ReadResult<EditionSection>> {
  return section.safeParse(value).success
    ? (read(`/v1/sections/${value}`, editionSection) as Promise<ReadResult<EditionSection>>)
    : { status: 'missing' };
}
export async function getArticle(value: string): Promise<ReadResult<Article>> {
  return id.safeParse(value).success
    ? (read(`/v1/articles/${value}`, article) as Promise<ReadResult<Article>>)
    : { status: 'missing' };
}
const cardLookup = z.array(z.object({
  id,
  status: z.enum(['ok', 'missing', 'withdrawn', 'unavailable']),
  card: card.optional(),
}));
export async function getArticleCards(values: string[]) {
  if (!values.length) return { status: 'ok' as const, data: [] };
  if (values.length > 12 || values.some((value) => !id.safeParse(value).success))
    return { status: 'unavailable' as const };
  const query = new URLSearchParams({ ids: values.join(',') });
  const result = await read(`/v1/article-cards?${query}`, cardLookup);
  return result.status === 'ok' ? result : { status: 'unavailable' as const };
}
export async function getLive(value: string): Promise<ReadResult<LiveEvent>> {
  return id.safeParse(value).success
    ? (read(`/v1/live/${value}`, live) as Promise<ReadResult<LiveEvent>>)
    : { status: 'missing' };
}
export async function getCatchUp(): Promise<CatchUpResult> {
  return read('/v1/catch-up', briefing, true);
}
export type { Section };
