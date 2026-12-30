import Link from 'next/link';
import { useState } from 'react';
import { safeMediaPath } from '@/lib/media';
import type { ArticleCard, Group } from '@/lib/types';
import { sectionName } from './Navigation';
import { Save } from './Save';

export function uniqueStories(groups: Group[]) {
  const seen = new Set<string>();
  return groups
    .flatMap((group) => group.articles)
    .filter((article) => {
      if (seen.has(article.id)) return false;
      seen.add(article.id);
      return true;
    });
}

export function Story({
  article,
  lead = false,
  section,
}: {
  article: ArticleCard;
  lead?: boolean;
  section?: string;
}) {
  const [failed, setFailed] = useState('');
  const Heading = lead && !section ? 'h1' : 'h2';
  const src = safeMediaPath(article.image?.url);
  const visible = src && failed !== src;
  const href = '/article/' + encodeURIComponent(article.id);
  const slug = article.sectionSlugs?.[0] || section;
  const label = article.kind === 'opinion' ? 'Opinion' : sectionName(slug || 'news');
  const time = new Date(article.publishedAt);
  return (
    <article className={(lead ? 'lead' : 'story-card') + (visible ? ' illustrated' : ' text-only')}>
      {visible && (
        <Link href={href} className="photo" tabIndex={-1} aria-hidden="true">
          <img
            src={src}
            alt={article.image?.alt || ''}
            width="764"
            height="508"
            fetchPriority={lead ? 'high' : 'auto'}
            loading={lead ? 'eager' : 'lazy'}
            onError={() => setFailed(src)}
          />
        </Link>
      )}
      <div className="story-copy">
        <div className="row">
          <span className="kicker">
            {slug && article.kind === 'news' && section !== slug ? (
              <Link href={'/section/' + slug}>{label}</Link>
            ) : (
              label
            )}
          </span>
          <Save id={article.id} />
        </div>
        <Heading>
          <Link href={href}>{article.headline}</Link>
        </Heading>
        {article.summary && <p>{article.summary}</p>}
        <time dateTime={article.publishedAt}>
          {time.toLocaleString('en-GB', {
            day: 'numeric',
            month: 'short',
            hour: '2-digit',
            minute: '2-digit',
            timeZone: 'UTC',
          })}{' '}
          UTC
        </time>
      </div>
    </article>
  );
}
export function StoryList({ groups, section }: { groups: Group[]; section?: string }) {
  return groups.map((group) =>
    group.articles.length ? (
      <section className="story-block" key={group.id}>
        {group.heading && <h2 className="section-heading">{group.heading}</h2>}
        <div className="story-grid">
          {group.articles.map((article) => (
            <Story key={article.id} article={article} section={section} />
          ))}
        </div>
      </section>
    ) : null,
  );
}
