import type { z } from 'zod';
import type * as schemas from './schemas';

export type Image = z.infer<typeof schemas.image>;
export type ArticleCard = z.infer<typeof schemas.card>;
export type Source = z.infer<typeof schemas.source>;
export type Article = z.infer<typeof schemas.article>;
export type Group = z.infer<typeof schemas.group>;
export type Edition = z.infer<typeof schemas.edition>;
export type EditionSection = z.infer<typeof schemas.editionSection>;
export type LiveEvent = z.infer<typeof schemas.live>;
export type Briefing = z.infer<typeof schemas.briefing>;
export type WithdrawalNotice = z.infer<typeof schemas.withdrawal>;
export type ReadResult<T> =
  | { status: 'ok'; data: T; fetchedAt: string }
  | { status: 'missing' }
  | { status: 'withdrawn'; notice: WithdrawalNotice }
  | { status: 'unavailable'; retryAfterSeconds?: number };
export type CatchUpResult = ReadResult<Briefing> | { status: 'empty' };
export type CardLookup = z.infer<typeof schemas.cardLookup>[number];
