import Link from 'next/link';
import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { Article, ReadResult } from '@/lib/types';
import ReadingTools from '@/components/reader/ReadingTools';
import Body from '@/components/reader/Body';
import { sectionName } from '@/components/Navigation';
import { getArticle } from '@/lib/api';
import { ImageFigure } from '@/components/reader/ImageFigure';
import { DateLabel, Sources, Unavailable } from '@/components/reader/shared';

export const getServerSideProps: GetServerSideProps = async ({ params, res }) => {
  const result = await getArticle(String(params?.id || ''));
  res.setHeader('Cache-Control', 'no-store');
  if (result.status === 'missing') return { notFound: true };
  if (result.status === 'withdrawn') res.statusCode = 410;
  if (result.status === 'unavailable') {
    res.statusCode = 503;
    if (result.retryAfterSeconds) res.setHeader('Retry-After', String(result.retryAfterSeconds));
  }
  return { props: { result } };
};

export default function ArticlePage({ result }: { result: ReadResult<Article> }) {
  if (result.status === 'withdrawn')
    return (
      <main id="main-content" className="status">
        <p>Withdrawn</p>
        <h1>{result.notice.headline}</h1>
        <p>{result.notice.notice}</p>
        <p>
          Withdrawn <DateLabel value={result.notice.withdrawnAt} />
        </p>
        <Link href="/">Return to the front page</Link>
      </main>
    );
  if (result.status !== 'ok') return <Unavailable />;
  const article = result.data;
  return (
    <main id="main-content">
      <Head>
        <title>{article.headline} | Red Letter</title>
        {article.summary && <meta name="description" content={article.summary} />}
        <meta property="og:type" content="article" />
        <meta property="og:title" content={article.headline} />
      </Head>
      {article.isPreview && <p className="edition-preview">Reviewed article · Next edition preview</p>}
      <article className="article">
        <header>
          <div className="kicker">
            {article.kind === 'opinion' && 'Opinion · '}
            {article.sectionSlugs.map((slug) => (
              <Link key={slug} href={'/section/' + slug}>
                {sectionName(slug)}
              </Link>
            ))}
          </div>
          <h1>{article.headline}</h1>
          {article.summary && <p className="deck">{article.summary}</p>}
          <div className="byline">
            <div>
              <strong>{article.publicationByline}</strong>
              <br />
              {article.isPreview && 'Draft prepared '}
              <DateLabel value={article.publishedAt} />
              {article.updatedAt !== article.publishedAt && (
                <div>
                  Updated <DateLabel value={article.updatedAt} />
                </div>
              )}
            </div>
            <ReadingTools id={article.id} />
          </div>
          {article.relatedLiveId && (
            <Link className="follow" href={'/live/' + article.relatedLiveId}>
              Follow live coverage →
            </Link>
          )}
        </header>
        <ImageFigure image={article.image} priority />
        <div className="reading-grid">
          <div>
            <Body article={article} />
            {article.corrections?.length > 0 && (
              <section aria-label="Corrections" className="corrections">
                <h2>Corrections</h2>
                {article.corrections.map((correction) => (
                  <div key={correction.id}>
                    <p>
                      Correction · <DateLabel value={correction.publishedAt} />
                    </p>
                    <p>{correction.note}</p>
                  </div>
                ))}
              </section>
            )}
          </div>
          <Sources sources={article.sources} />
        </div>
      </article>
    </main>
  );
}
