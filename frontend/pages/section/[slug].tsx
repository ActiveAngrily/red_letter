import Link from 'next/link';
import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { EditionSection, ReadResult } from '@/lib/types';
import { getSection } from '@/lib/api';
import { Story, StoryList, uniqueStories } from '@/components/Story';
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
  const [lead] = uniqueStories(edition.groups);
  return (
    <main id="main-content">
      <Head>
        <title>{sections[slug]} | Red Letter</title>
      </Head>
      <header className="section-heading">
        <h1>{sections[slug]}</h1>
        <DateLabel value={edition.isPreview ? edition.scheduledAt : edition.publishedAt} />
      </header>
      {edition.isPreview && <p className="edition-preview">Next edition preview · Reviewed stories</p>}
      {edition.isDelayed && (
        <p className="status">Edition delayed. You’re reading the last complete edition.</p>
      )}
      {lead ? (
        <>
          <Story article={lead} section={slug} lead />
          <StoryList
            groups={edition.groups.map((g) => ({
              ...g,
              articles: g.articles.filter((item) => item.id !== lead.id),
            }))}
            section={slug}
          />
        </>
      ) : (
        <p className="status">This section has no available stories in the current edition.</p>
      )}
    </main>
  );
}
