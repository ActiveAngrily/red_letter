import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { CatchUpResult, Edition, ReadResult } from '@/lib/types';
import { getEdition, getCatchUp } from '@/lib/api';
import CatchUp from '@/components/CatchUp';
import { Story, StoryList, uniqueStories } from '@/components/Story';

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
  const [lead] = uniqueStories(groups);
  const initial = briefing.status === 'ok' ? briefing.data : null;
  const rest = groups.map((group, i) => ({
    ...group,
    heading: i ? group.heading : null,
    articles: group.articles.filter((item) => item.id !== lead?.id),
  }));
  return (
    <main id="main-content">
      <Head>
        <title>Red Letter | Front page</title>
      </Head>
      {edition.data.isDelayed && (
        <p className="status">Edition delayed. You’re reading the last complete edition.</p>
      )}
      {lead ? (
        <>
          <div className="top-stories">
            <Story article={lead} lead />
            <CatchUp key={edition.data.id} initial={initial} />
          </div>
          <StoryList groups={rest} />
        </>
      ) : (
        <>
          <h1>Front page</h1>
          <p className="status">There are no stories in this edition.</p>
          <CatchUp initial={initial} />
        </>
      )}
    </main>
  );
}
