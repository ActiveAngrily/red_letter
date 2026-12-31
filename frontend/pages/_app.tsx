import type { AppProps } from 'next/app';
import Head from 'next/head';
import Shell from '@/components/Shell';
import { SavedProvider } from '@/components/Save';
import '@/app/globals.css';

export default function App({ Component, pageProps, router }: AppProps) {
  const edition = pageProps.edition?.data || pageProps.result?.data;
  return (
    <SavedProvider>
      <Shell scheduledAt={edition?.scheduledAt} sample={!!edition?.id?.startsWith('sample-')} preview={edition?.isPreview}>
        <Head>
          <title>Red Letter</title>
          <link rel="icon" href="/icon.svg" />
          {edition?.isPreview && <meta name="robots" content="noindex" />}
        </Head>
        <Component key={router.asPath.split('#')[0]} {...pageProps} />
      </Shell>
    </SavedProvider>
  );
}
