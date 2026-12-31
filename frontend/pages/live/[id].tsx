import type { GetServerSideProps } from 'next';
import Head from 'next/head';
import type { LiveEvent, ReadResult } from '@/lib/types';
import { getLive } from '@/lib/api';
import { Unavailable } from '@/components/reader/shared';
import LiveCoverage from '@/components/reader/LiveCoverage';
export const getServerSideProps: GetServerSideProps = async ({ params, res }) => {
  const result = await getLive(String(params?.id || ''));
  res.setHeader('Cache-Control', 'no-store');
  if (result.status === 'missing') return { notFound: true };
  if (result.status !== 'ok') {
    res.statusCode = 503;
    if (result.status === 'unavailable' && result.retryAfterSeconds)
      res.setHeader('Retry-After', String(result.retryAfterSeconds));
  }
  return { props: { result } };
};
export default function LivePage({ result }: { result: ReadResult<LiveEvent> }) {
  if (result.status !== 'ok') return <Unavailable />;
  return (
    <main id="main-content">
      <Head>
        <title>{result.data.headline} | Red Letter</title>
      </Head>
      <LiveCoverage key={result.data.id} initial={result.data} fetchedAt={result.fetchedAt} />
    </main>
  );
}
