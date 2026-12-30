import type { AppProps } from 'next/app';
import Head from 'next/head';
import Shell from '@/components/Shell';
import '@/app/globals.css';

export default function App({ Component, pageProps, router }: AppProps) {
  const edition = pageProps.edition?.data || pageProps.result?.data;
  return (
    <Shell scheduledAt={edition?.scheduledAt} sample={!!edition?.id?.startsWith('sample-')}>
      <Head>
        <title>Red Letter</title>
        <link rel="icon" href="/icon.svg" />
      </Head>
      <Component key={router.asPath.split('#')[0]} {...pageProps} />
    </Shell>
  );
}
