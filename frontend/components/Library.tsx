import { useRouter } from 'next/router';
import { useState } from 'react';
import Icon from './Icons';
import type { ArticleCard } from '@/lib/types';
import { Story } from './Story';

export default function Library({
  stories,
  saved = false,
}: {
  stories: ArticleCard[];
  saved?: boolean;
}) {
  const router = useRouter();
  const query = String(router.query.q || '')
    .trim()
    .slice(0, 180);
  const [term, setTerm] = useState(query);
  const words = term.toLowerCase().trim().split(/\s+/);
  const results = stories.filter((s) =>
    words.every((w) =>
      [s.headline, s.summary, ...(s.sectionSlugs || [])].join(' ').toLowerCase().includes(w),
    ),
  );
  return (
    <>
      {!saved && (
        <form
          className="find"
          action="/search"
          role="search"
          onSubmit={(e) => {
            e.preventDefault();
            void router.replace({ pathname: '/search', query: term ? { q: term } : {} }, undefined, {
              shallow: true,
            });
          }}
        >
          <Icon name="search" />
          <input
            type="search"
            name="q"
            autoFocus
            value={term}
            maxLength={180}
            onChange={(e) => setTerm(e.target.value)}
            aria-label="Search this edition"
            placeholder="Search headlines and summaries"
          />
          <button>Search</button>
        </form>
      )}
      <p className="meta" role="status">
        {results.length === 1 ? '1 story' : results.length + ' stories'}
        {!saved && (term ? ' matched' : ' in this edition')}
      </p>
      {results.length ? (
        <div className="story-grid">
          {results.map((s) => (
            <Story key={s.id} article={s} />
          ))}
        </div>
      ) : (
        <p className="status">
          {saved
            ? 'Use the bookmark on any story to save it on this device.'
            : 'No stories match your search. Try another word or section.'}
        </p>
      )}
    </>
  );
}
