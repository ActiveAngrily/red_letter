import type { z } from 'zod';
import { isId } from './id';
import { section, edition, editionSection, article, live, briefing, withdrawal, cardLookup } from './schemas';
import type { Article, Briefing, CatchUpResult, Edition, EditionSection, LiveEvent, ReadResult } from './types';

async function read<T>(
  path: string,
  schema: z.ZodType<T>,
  allowEmpty?: false,
): Promise<ReadResult<T>>;
async function read<T>(path: string, schema: z.ZodType<T>, allowEmpty: true): Promise<ReadResult<T> | { status: 'empty' }>;
async function read<T>(path: string, schema: z.ZodType<T>, allowEmpty = false): Promise<ReadResult<T> | { status: 'empty' }> {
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
  return read('/v1/editions/current', edition);
}
export async function getSection(value: string): Promise<ReadResult<EditionSection>> {
  return section.safeParse(value).success
    ? read(`/v1/sections/${value}`, editionSection)
    : { status: 'missing' };
}
export async function getArticle(value: string): Promise<ReadResult<Article>> {
  return isId(value)
    ? read(`/v1/articles/${value}`, article)
    : { status: 'missing' };
}
export async function getArticleCards(values: string[]) {
  if (!values.length) return { status: 'ok' as const, data: [] };
  if (values.length > 12 || values.some((value) => !isId(value)))
    return { status: 'unavailable' as const };
  const query = new URLSearchParams({ ids: values.join(',') });
  const result = await read(`/v1/article-cards?${query}`, cardLookup);
  return result.status === 'ok' ? result : { status: 'unavailable' as const };
}
export async function getLive(value: string): Promise<ReadResult<LiveEvent>> {
  return isId(value)
    ? read(`/v1/live/${value}`, live)
    : { status: 'missing' };
}
export async function getCatchUp(): Promise<CatchUpResult> {
  return read('/v1/catch-up', briefing, true);
}
