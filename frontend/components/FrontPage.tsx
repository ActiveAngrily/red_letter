import CatchUp from './CatchUp';
import { Story, uniqueStories } from './Story';
import { safeMediaPath } from '@/lib/media';
import type { ArticleCard, Briefing, Group } from '@/lib/types';

// Keep each story in its first editorial position, even if a feed repeats it.
function remainingGroups(groups: Group[], used: Set<string>): Group[] {
  return groups.flatMap((group) => {
    const articles = group.articles.filter((article) => {
      if (used.has(article.id)) return false;
      used.add(article.id);
      return true;
    });
    return articles.length ? [{ ...group, articles }] : [];
  });
}

function StoryGroup({ group, first }: { group: Group; first: boolean }) {
  const rows: ArticleCard[][] = [];
  let offset = 0;
  // Give the first illustrated story a little more room when the group supports it.
  const feature = group.articles.length >= 3 && !!safeMediaPath(group.articles[0].image?.url);
  if (feature) {
    rows.push(group.articles.slice(0, 3));
    offset = 3;
  }
  while (offset < group.articles.length) {
    const remaining = group.articles.length - offset;
    const count = remaining === 5 ? 3 : Math.min(4, remaining);
    rows.push(group.articles.slice(offset, offset + count));
    offset += count;
  }
  return (
    <section className="front-group">
      <h2 className="front-section-title">{group.heading || (first ? 'More top stories' : 'More stories')}</h2>
      {rows.map((row, index) => {
        const featured = feature && index === 0;
        return (
          <div
            className={'front-story-row' + (featured ? ' with-feature' : '')}
            style={{ '--story-count': row.length } as React.CSSProperties}
            key={row[0].id}
          >
            {row.map((article, i) => (
              <Story key={article.id} article={article} layout={featured && i === 0 ? 'front-feature' : 'front'} />
            ))}
          </div>
        );
      })}
    </section>
  );
}

export default function FrontPage({ groups, briefing }: { groups: Group[]; briefing: Briefing | null }) {
  const ordered = uniqueStories(groups);
  const lead = ordered[0];
  if (!lead) return null;
  // A separate illustrated story can provide the photograph when the lead has none.
  const companion = !safeMediaPath(lead.image?.url)
    ? ordered.slice(1).find((article) => safeMediaPath(article.image?.url))
    : undefined;
  const others = ordered.filter((article) => article.id !== lead.id && article.id !== companion?.id);
  const rail = [
    ...others.filter((article) => !safeMediaPath(article.image?.url)),
    ...others.filter((article) => safeMediaPath(article.image?.url)),
  ].slice(0, 3);
  const used = new Set([lead.id, ...(companion ? [companion.id] : []), ...rail.map((article) => article.id)]);
  const lower = remainingGroups(groups, used);
  return (
    <div className="front-page">
      <div className={'front-top' + (!rail.length ? ' no-rail' : '')}>
        <div className={'front-feature' + (companion ? ' has-companion' : '')}>
          <Story article={lead} lead layout="feature" />
          {companion && <Story article={companion} layout="front-feature" />}
        </div>
        {!!rail.length && (
          <aside className="headline-rail" aria-label="More headlines">
            <h2 className="front-section-title">More headlines</h2>
            {rail.map((article) => <Story key={article.id} article={article} layout="rail" />)}
          </aside>
        )}
      </div>
      {lower.map((group, index) => <StoryGroup key={group.id} group={group} first={index === 0} />)}
      <CatchUp initial={briefing} />
    </div>
  );
}
