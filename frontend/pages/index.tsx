import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { CatchUpResult, Edition, ReadResult } from '@/lib/types';
import { getEdition, getCatchUp } from '@/lib/api';
import CatchUp from '@/components/CatchUp';
import FrontPage from '@/components/FrontPage';

export const getServerSideProps: GetServerSideProps = async ({ res }) => {
  const [edition, briefing] = await Promise.all([getEdition(), getCatchUp()]);
  res.setHeader('Cache-Control', 'no-store');
  if (edition.status !== 'ok') {
    res.statusCode = 503;
    if (edition.status === 'unavailable' && edition.retryAfterSeconds)
      res.setHeader('Retry-After', String(edition.retryAfterSeconds));
  }
  return { props: { edition, briefing } };
};
export default function Home({
  edition,
  briefing,
}: {
  edition: ReadResult<Edition>;
  briefing: CatchUpResult;
}) {
  if (edition.status !== 'ok')
    return (
      <main id="main-content">
        <section className="status">
          <h1>Front page unavailable</h1>
          <p>The current edition is temporarily unavailable. Please try again shortly.</p>
          <a href="/">Try again</a>
        </section>
        <CatchUp initial={briefing.status === 'ok' ? briefing.data : null} />
      </main>
    );
  const groups = edition.data.groupsBySection.frontpage;
  const hasStories = groups.some((group) => group.articles.length);
  const storyCount = new Set(groups.flatMap((group) => group.articles.map((article) => article.id))).size;
  const initial = briefing.status === 'ok' ? briefing.data : null;
  return (
    <main id="main-content" className="front-main">
      <Head>
        <title>Red Letter | Front page</title>
      </Head>
      <h1 className="sr-only">Front page</h1>
      {edition.data.isDelayed && (
        <p className="status">Edition delayed. You’re reading the last complete edition.</p>
      )}
      {hasStories ? (
        <FrontPage key={edition.data.id} groups={groups} briefing={initial} editionDate={edition.data.scheduledAt}
          preview={edition.data.isPreview ? { count: storyCount, scheduledAt: edition.data.scheduledAt } : undefined} />
      ) : (
        <>
          <p className="status">There are no stories in this edition.</p>
          <CatchUp initial={initial} />
        </>
      )}
    </main>
  );
}
