import Link from 'next/link';
import Head from 'next/head';
import type { GetServerSideProps } from 'next';
import type { Article, ArticleCard, ReadResult } from '@/lib/types';
import ReadingTools from '@/components/reader/ReadingTools';
import Body from '@/components/reader/Body';
import { sectionName } from '@/components/Navigation';
import { getArticle, getSection } from '@/lib/api';
import { Story, uniqueStories } from '@/components/Story';
import Icon from '@/components/Icons';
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
  let related: ArticleCard[] = [];
  if (result.status === 'ok') {
    const section = await getSection(result.data.sectionSlugs[0]);
    if (section.status === 'ok') {
      related = uniqueStories(section.data.groups).filter((item) => item.id !== result.data.id).slice(0, 3);
    }
  }
  return { props: { result, related } };
};

export default function ArticlePage({ result, related = [] }: { result: ReadResult<Article>; related?: ArticleCard[] }) {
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
  const desk = article.sectionSlugs[0];
  const minutes = Math.max(1, Math.ceil(article.bodyMarkdown.trim().split(/\s+/).length / 230));
  return (
    <main id="main-content">
      <Head>
        <title>{article.headline} | Red Letter</title>
        {article.summary && <meta name="description" content={article.summary} />}
        <meta property="og:type" content="article" />
        <meta property="og:title" content={article.headline} />
      </Head>
      <article className="article article-detail">
        <header className="article-header">
          <div className="article-topline">
            <div className="kicker">
              {article.kind === 'opinion' && 'Opinion · '}
              {article.sectionSlugs.map((slug) => (
                <Link key={slug} href={'/section/' + slug} prefetch={false}>
                  {sectionName(slug)}
                </Link>
              ))}
            </div>
            {article.isPreview && <span className="article-preview-label">Next edition preview</span>}
          </div>
          <h1>{article.headline}</h1>
          {article.summary && <p className="deck">{article.summary}</p>}
          <div className="byline">
            <div className="byline-meta">
              <strong>{article.publicationByline}</strong>
              <div className="article-dateline">
                <span>{article.isPreview && 'Draft prepared '}<DateLabel value={article.publishedAt} /></span>
                <span>{minutes} min read</span>
                <a href="#article-sources">{article.sources.length} {article.sources.length === 1 ? 'source' : 'sources'}</a>
              </div>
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
        <div className="reading-grid">
          <div className="reading-copy">
            <ImageFigure image={article.image} priority />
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
          <aside className="article-source-rail">
            <Sources sources={article.sources} id="article-sources" />
          </aside>
        </div>
        {!!related.length && (
          <section className="related-edition desk-band" aria-labelledby="related-edition-heading">
            <div className="desk-heading">
              <h2 id="related-edition-heading">More in {sectionName(desk)}</h2>
              <Link className="section-link" href={'/section/' + desk} prefetch={false}>
                All {sectionName(desk)} <Icon name="forward" />
              </Link>
            </div>
            <div className="story-grid">
              {related.map((item) => <Story key={item.id} article={item} section={desk} headingLevel={3} />)}
            </div>
          </section>
        )}
      </article>
    </main>
  );
}
