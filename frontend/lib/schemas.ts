import { z } from 'zod';
import { mediaPath } from './media';
import { idPattern } from './id';
import { sections } from './sections';

export const id = z.string().regex(idPattern);
const text = z.string().min(1);
const date = z.string().datetime({ offset: true });
export const section = z.enum(sections);
export const source = z.object({
  id,
  publisher: text,
  url: text,
  title: text.nullish(),
  publishedAt: date.nullish(),
});
export const image = z.object({
  url: text.transform(
    (value) => mediaPath(value, process.env.READER_MEDIA_ORIGIN || 'http://127.0.0.1:8080') || '',
  ),
  alt: z.string(),
  caption: text.nullish(),
  credit: text.nullish(),
});
export const card = z.object({
  id,
  isPreview: z.boolean().optional(),
  sectionSlugs: z.array(section).optional(),
  headline: text,
  kind: z.enum(['news', 'opinion']),
  publishedAt: date,
  summary: text.nullish(),
  image: image.nullish(),
});
export const group = z.object({ id, heading: text.nullish(), articles: z.array(card) });
const metadata = {
  id, scheduledAt: date, publishedAt: date, isDelayed: z.boolean(),
  isPreview: z.boolean().optional(),
};
export const edition = z.object({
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
export const editionSection = z.object({ ...metadata, section, groups: z.array(group) });
export const article = card.extend({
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
export const live = z.object({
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
export const briefing = z.object({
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
export const withdrawal = z.object({ headline: text, withdrawnAt: date, notice: text });

export const cardLookup = z.array(z.object({
  id,
  status: z.enum(['ok', 'missing', 'withdrawn', 'unavailable']),
  card: card.optional(),
}));
