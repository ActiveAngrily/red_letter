import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import { getEdition } from '@/lib/api';
import type { Edition, ReadResult } from '@/lib/types';
import { Unavailable } from '@/components/reader/shared';
import Library from '@/components/Library';
import { uniqueStories } from '@/components/Story';

export const getServerSideProps: GetServerSideProps = async ({ res }) => {
  const edition = await getEdition();
  res.setHeader('Cache-Control', 'no-store');
  if (edition.status !== 'ok') res.statusCode = 503;
  return { props: { edition } };
};
export default function Search({ edition }: { edition: ReadResult<Edition> }) {
  if (edition.status !== 'ok') return <Unavailable />;
  return (
    <main id="main-content">
      <Head>
        <title>Search this edition | Red Letter</title>
        <meta name="robots" content="noindex" />
      </Head>
      <h1>Search this edition</h1>
      <Library stories={uniqueStories(Object.values(edition.data.groupsBySection).flat())} />
    </main>
  );
}
