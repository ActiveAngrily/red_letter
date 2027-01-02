import Link from 'next/link';
import { useState } from 'react';
import { photoSources, safeMediaPath } from '@/lib/media';
import type { ArticleCard, Group } from '@/lib/types';
import { sectionName } from '@/lib/sections';
import { Save } from './Save';
import { ImageCredit } from './reader/ImageCredit';

export function headlineKey(headline: string) {
  return headline.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

export function uniqueStories(groups: Group[]) {
  const seen = new Set<string>();
  const headlines = new Set<string>();
  return groups.flatMap((group) => group.articles).filter((article) => {
    const key = article.kind + ":" + headlineKey(article.headline);
    if (seen.has(article.id) || headlines.has(key)) return false;
    seen.add(article.id);
    headlines.add(key);
    return true;
  });
}

export function hasPhoto(article: ArticleCard) {
  return !!safeMediaPath(article.image?.url);
}

type StoryVariant = 'lead' | 'feature' | 'standard' | 'brief';

export function Story({
  article,
  variant = 'standard',
  section,
  headingLevel = 2,
  priority = false,
  eager = false,
  editionDate,
}: {
  article: ArticleCard;
  variant?: StoryVariant;
  section?: string;
  headingLevel?: 2 | 3 | 4;
  priority?: boolean;
  eager?: boolean;
  editionDate?: string;
}) {
  const [failed, setFailed] = useState('');
  const Heading = headingLevel === 2 ? 'h2' : headingLevel === 3 ? 'h3' : 'h4';
  const src = safeMediaPath(article.image?.url);
  const visible = !!src && failed !== src;
  const href = '/article/' + encodeURIComponent(article.id);
  const slug = article.sectionSlugs?.[0] || section;
  const showDesk = article.kind === 'opinion' || !section || !article.sectionSlugs?.some((desk) => desk === section);
  const label = article.kind === 'opinion' ? 'Opinion' : sectionName(slug || 'news');
  const time = new Date(article.publishedAt);
  const sameDay = editionDate && article.publishedAt.slice(0, 10) === editionDate.slice(0, 10);
  const clock = time.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' });
  const date = time.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC' });
  const timeLabel = sameDay ? (clock === '00:00' ? '' : clock + ' UTC') : editionDate ? date : date + ', ' + clock + ' UTC';
  const image = article.image;

  return (
    <article className={`story-card story-${variant} ${visible ? 'illustrated' : 'text-only'}`} data-story-id={article.id}>
      <div className="story-copy">
        {showDesk && (
          <div className="kicker">
            {slug && article.kind === 'news' && section !== slug ? (
              <Link href={'/section/' + slug} prefetch={false}>{label}</Link>
            ) : label}
          </div>
        )}
        <div className="story-heading-row">
          <Heading>
            <Link href={href} prefetch={false}>{article.headline}</Link>
          </Heading>
          <Save id={article.id} />
        </div>
        {article.summary && variant !== 'brief' && <p className="story-summary">{article.summary}</p>}
        {timeLabel && (
          <div className="story-meta">
            <time dateTime={article.publishedAt}>{timeLabel}</time>
          </div>
        )}
      </div>
      {visible && image && (
        <figure className="story-figure">
          <Link href={href} prefetch={false} className="photo" tabIndex={-1}>
            <img
              src={src}
              srcSet={photoSources(src)}
              sizes={variant === 'brief' ? '104px' : '(max-width: 699px) 100vw, (max-width: 1049px) 50vw, 36vw'}
              alt={image.alt || ''}
              width="764"
              height="508"
              fetchPriority={priority ? 'high' : 'auto'}
              loading={priority || eager ? 'eager' : 'lazy'}
              onError={() => setFailed(src)}
            />
          </Link>
          {(image.caption || image.alt || image.credit) && (
            <figcaption>
              {image.caption || image.alt}
              {(image.caption || image.alt) && image.credit && ' · '}
              {image.credit && <ImageCredit credit={image.credit} />}
            </figcaption>
          )}
        </figure>
      )}
    </article>
  );
}
