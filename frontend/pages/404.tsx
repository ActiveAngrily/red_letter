import MissingStoryPage from '@/components/MissingStoryPage';
import Head from 'next/head';
export default function Missing() {
  return (
    <>
      <Head>
        <title>Page not found | Red Letter</title>
      </Head>
      <MissingStoryPage />
    </>
  );
}
