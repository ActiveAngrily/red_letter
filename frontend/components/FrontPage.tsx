import Link from 'next/link';
import CatchUp from './CatchUp';
import Icon from './Icons';
import { sectionName } from './Navigation';
import { Story, hasPhoto, uniqueStories } from './Story';
import { sections, type ArticleCard, type Briefing, type Group } from '@/lib/types';

type EditionPreview = { count: number; scheduledAt: string };

// The editor's first story remains the lead. When it has no photo, a separate
// illustrated story can occupy the visual column under its own headline.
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
}: {
  highlights: ReturnType<typeof selectHighlights>;
  section?: string;
  preview?: EditionPreview;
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
                day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', timeZone: 'UTC',
              })} UTC
            </time>
          </div>
        )}
      </div>
      <div className={grid}>
        <div className="highlight-column primary-column">
          <Story article={lead} variant="lead" section={section} headingLevel={3} priority={hasPhoto(lead)} />
          {!!supporting.length && (
            <div className="supporting-stories">
              {supporting.map((article) => (
                <Story key={article.id} article={article} variant="brief" section={section} headingLevel={3} eager={hasPhoto(article)} />
              ))}
            </div>
          )}
        </div>
        {companion && (
          <div className="highlight-column visual-column">
            <Story article={companion} variant="feature" section={section} headingLevel={3} priority />
            {visualSupport.map((article) => (
              <Story key={article.id} article={article} variant="brief" section={section} headingLevel={3} eager={hasPhoto(article)} />
            ))}
          </div>
        )}
        {!!headlines.length && (
          <aside className="highlight-column headlines-column" aria-label="More headlines">
            <h3 className="rail-title">More headlines</h3>
            {headlines.map((article) => (
              <Story key={article.id} article={article} variant="brief" section={section} headingLevel={4} eager={hasPhoto(article)} />
            ))}
          </aside>
        )}
      </div>
    </section>
  );
}

// Independent columns let small briefs sit directly under their preceding
// stories instead of inheriting the height of an unrelated image or headline.
export function StoryColumns({ stories, section }: { stories: ArticleCard[]; section?: string }) {
  const count = stories.length <= 3 ? stories.length : stories.length <= 5 ? 2 : 3;
  if (!count) return null;
  const columns = Array.from({ length: count }, (_, index) => {
    const start = Math.floor(index * stories.length / count);
    const end = Math.floor((index + 1) * stories.length / count);
    return stories.slice(start, end);
  });
  return (
    <div className="desk-columns" data-columns={count}>
      {columns.map((column) => (
        <div className="desk-column" key={column[0].id}>
          {column.map((article, index) => (
            <Story
              key={article.id}
              article={article}
              variant={index === 0 || hasPhoto(article) ? 'standard' : 'brief'}
              section={section}
              headingLevel={3}
            />
          ))}
        </div>
      ))}
    </div>
  );
}

export default function FrontPage({ groups, briefing, preview }: { groups: Group[]; briefing: Briefing | null; preview?: EditionPreview }) {
  const highlights = selectHighlights(uniqueStories(groups));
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
      <EditorialHighlights highlights={highlights} preview={preview} />
      <CatchUp initial={briefing} />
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
            <StoryColumns stories={stories} section={slug === 'more' ? undefined : slug} />
          </section>
        );
      })}
    </div>
  );
}
