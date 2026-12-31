import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { EditionSection, ReadResult } from '@/lib/types';
import { getSection } from '@/lib/api';
import { uniqueStories } from '@/components/Story';
import { EditorialHighlights, selectHighlights, StoryColumns } from '@/components/FrontPage';
import { DateLabel, Unavailable } from '@/components/reader/shared';

const sections: Record<string, string> = {
  world: 'World',
  india: 'India',
  politics: 'Politics',
  business: 'Business',
  tech: 'Tech',
  sports: 'Sports',
  culture: 'Culture',
};

export const getServerSideProps: GetServerSideProps = async ({ params, res }) => {
  const slug = String(params?.slug || '');
  if (!Object.hasOwn(sections, slug)) return { notFound: true };
  const result = await getSection(slug);
  res.setHeader('Cache-Control', 'no-store');
  if (result.status === 'missing') return { notFound: true };
  if (result.status !== 'ok') {
    res.statusCode = 503;
    if (result.status === 'unavailable' && result.retryAfterSeconds)
      res.setHeader('Retry-After', String(result.retryAfterSeconds));
  }
  return { props: { result, slug } };
};
export default function SectionPage({
  result,
  slug,
}: {
  result: ReadResult<EditionSection>;
  slug: string;
}) {
  if (result.status !== 'ok') return <Unavailable />;
  const edition = result.data;
  const stories = uniqueStories(edition.groups);
  const highlights = selectHighlights(stories);
  return (
    <main id="main-content">
      <Head>
        <title>{sections[slug]} | Red Letter</title>
      </Head>
      <header className="section-page-heading">
        <h1>{sections[slug]}</h1>
        <div className="section-page-meta">
          {edition.isPreview && <strong>Next edition preview</strong>}
          <span>{stories.length} {stories.length === 1 ? 'story' : 'stories'}</span>
          <DateLabel value={edition.isPreview ? edition.scheduledAt : edition.publishedAt} />
        </div>
      </header>
      {edition.isDelayed && (
        <p className="status">Edition delayed. You’re reading the last complete edition.</p>
      )}
      {highlights.lead ? (
        <>
          <EditorialHighlights highlights={highlights} section={slug} editionDate={edition.scheduledAt} />
          {!!highlights.remaining.length && (
            <section className="desk-band" aria-labelledby="section-more">
              <div className="desk-heading">
                <h2 id="section-more">More {sections[slug].toLowerCase()} stories</h2>
              </div>
              <StoryColumns stories={highlights.remaining} section={slug} editionDate={edition.scheduledAt} expanded />
            </section>
          )}
        </>
      ) : (
        <p className="status">This section has no available stories in the current edition.</p>
      )}
    </main>
  );
}
