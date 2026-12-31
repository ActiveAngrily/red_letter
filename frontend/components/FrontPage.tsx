import Link from 'next/link';
import CatchUp from './CatchUp';
import Icon from './Icons';
import { sectionName } from './Navigation';
import { Story, hasPhoto, uniqueStories } from './Story';
import { sections, type ArticleCard, type Briefing, type Group } from '@/lib/types';

type EditionPreview = { count: number; scheduledAt: string };

export function selectHighlights(stories: ArticleCard[]) {
  const lead = stories[0];
  const companion = lead && !hasPhoto(lead) ? stories.slice(1).find(hasPhoto) : undefined;
  const queue = stories.slice(1).filter((story) => story.id !== companion?.id);
  const supporting = queue.splice(0, 2);
  const visualSupport = companion && queue.length > 3 ? queue.splice(0, 1) : [];
  const headlines = queue.splice(0, 4);
  return { lead, companion, supporting, visualSupport, headlines, remaining: queue };
}

export function EditorialHighlights({
  highlights,
  section,
  preview,
  editionDate,
}: {
  highlights: ReturnType<typeof selectHighlights>;
  section?: string;
  preview?: EditionPreview;
  editionDate?: string;
}) {
  const { lead, companion, supporting, visualSupport, headlines } = highlights;
  if (!lead) return null;
  const grid = ['highlights', companion ? 'with-companion' : 'no-companion', headlines.length ? 'with-rail' : 'no-rail'].join(' ');
  return (
    <section className="editorial-highlights" aria-labelledby="top-stories-heading">
      <div className="highlights-heading">
        <h2 className="edition-band-title" id="top-stories-heading">Top stories</h2>
        {preview && (
          <div className="edition-preview">
            <strong>Next edition preview</strong>
            <span>{preview.count} reviewed stories</span>
            <time dateTime={preview.scheduledAt}>
              Scheduled for {new Date(preview.scheduledAt).toLocaleString('en-GB', {
                hour: '2-digit', minute: '2-digit', timeZone: 'UTC',
              })} UTC
            </time>
          </div>
        )}
      </div>
      <div className={grid}>
        <div className="highlight-column primary-column">
          <Story article={lead} variant="lead" editionDate={editionDate} section={section} headingLevel={3} priority={hasPhoto(lead)} />
          {!!supporting.length && (
            <div className="supporting-stories">
              {supporting.map((article) => (
                <Story key={article.id} article={article} variant="brief" editionDate={editionDate} section={section} headingLevel={3} eager={hasPhoto(article)} />
              ))}
            </div>
          )}
        </div>
        {companion && (
          <div className="highlight-column visual-column">
            <Story article={companion} variant="feature" editionDate={editionDate} section={section} headingLevel={3} priority />
            {visualSupport.map((article) => (
              <Story key={article.id} article={article} variant="brief" editionDate={editionDate} section={section} headingLevel={3} eager={hasPhoto(article)} />
            ))}
          </div>
        )}
        {!!headlines.length && (
          <aside className="highlight-column headlines-column" aria-label="More headlines">
            <h3 className="rail-title">More headlines</h3>
            {headlines.map((article) => (
              <Story key={article.id} article={article} variant="brief" editionDate={editionDate} section={section} headingLevel={4} eager={hasPhoto(article)} />
            ))}
          </aside>
        )}
      </div>
    </section>
  );
}

function HeadlineList({ stories, section, editionDate }: {
  stories: ArticleCard[]; section?: string; editionDate?: string;
}) {
  return (
    <div className="headline-list">
      {stories.map((article) => (
        <Story key={article.id} article={article} variant="brief" section={section} headingLevel={3} editionDate={editionDate} />
      ))}
    </div>
  );
}

export function StoryColumns({ stories, section, editionDate, expanded = false }: {
  stories: ArticleCard[]; section?: string; editionDate?: string; expanded?: boolean;
}) {
  if (!stories.length) return null;
  if (stories.length <= 3) {
    return (
      <div className="desk-cards" data-count={stories.length}>
        {stories.map((article) => (
          <Story key={article.id} article={article} section={section} headingLevel={3} editionDate={editionDate} />
        ))}
      </div>
    );
  }
  const lead = stories[0];
  const companion = !hasPhoto(lead) ? stories.slice(1).find(hasPhoto) : undefined;
  const queue = stories.slice(1).filter((article) => article.id !== companion?.id);
  const visible = queue.slice(0, companion ? 3 : 4);
  const remaining = queue.slice(visible.length);
  const name = section ? sectionName(section) : 'this edition';
  return (
    <>
      <div className={`desk-feature ${companion ? 'has-companion' : ''}`}>
        <Story article={lead} variant="feature" section={section} headingLevel={3} editionDate={editionDate} />
        {companion && <Story article={companion} section={section} headingLevel={3} editionDate={editionDate} />}
        <HeadlineList stories={visible} section={section} editionDate={editionDate} />
      </div>
      {!!remaining.length && (
        <details className="desk-overflow" open={expanded || undefined}>
          <summary><span>More from {name}</span><span className="overflow-count">{remaining.length} {remaining.length === 1 ? 'story' : 'stories'}</span></summary>
          <HeadlineList stories={remaining} section={section} editionDate={editionDate} />
        </details>
      )}
    </>
  );
}

export default function FrontPage({ groups, briefing, preview, editionDate }: { groups: Group[]; briefing: Briefing | null; preview?: EditionPreview; editionDate: string }) {
  const all = uniqueStories(groups);
  const highlights = selectHighlights(all);
  if (!highlights.lead) return null;
  const desks = new Map<string, ArticleCard[]>(sections.map((slug) => [slug, []]));
  const other: ArticleCard[] = [];
  for (const article of highlights.remaining) {
    const desk = article.sectionSlugs?.find((slug) => desks.has(slug));
    if (desk) desks.get(desk)!.push(article);
    else other.push(article);
  }
  return (
    <div className="front-page">
      <EditorialHighlights highlights={highlights} preview={preview} editionDate={editionDate} />
      <CatchUp initial={briefing} covered={all} />
      {[...desks, ['more', other] as const].map(([slug, stories]) => {
        if (!stories.length) return null;
        const title = slug === 'more' ? 'More stories' : sectionName(slug);
        return (
          <section className="desk-band" key={slug} aria-labelledby={`desk-${slug}`}>
            <div className="desk-heading">
              <h2 id={`desk-${slug}`}>{title}</h2>
              {slug !== 'more' && (
                <Link href={'/section/' + slug} prefetch={false} className="section-link">
                  All {title} <Icon name="forward" />
                </Link>
              )}
            </div>
            <StoryColumns stories={stories} section={slug === 'more' ? undefined : slug} editionDate={editionDate} />
          </section>
        );
      })}
    </div>
  );
}
