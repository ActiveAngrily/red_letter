import Link from 'next/link';

export function DateLabel({ value }: { value: string }) {
  return (
    <time dateTime={value}>
      {new Intl.DateTimeFormat('en-GB', {
        dateStyle: 'long',
        timeStyle: 'short',
        timeZone: 'UTC',
      }).format(new Date(value))}{' '}
      UTC
    </time>
  );
}

export function safeUrl(value: string | null | undefined): string | undefined {
  if (!value) return undefined;
  try {
    const url = new URL(value);
    return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : undefined;
  } catch {
    return undefined;
  }
}

export function Unavailable() {
  return (
    <main id="main-content" className="status">
      <h1>Temporarily unavailable</h1>
      <p>We couldn’t load this page. Please try again.</p>
      <p>
        <a href="">Try again</a> · <Link href="/">Return to the front page</Link>
      </p>
    </main>
  );
}

export function Sources({
  sources,
  id,
}: {
  id?: string;
  sources: {
    id: string;
    publisher: string;
    url: string;
    title?: string | null;
    publishedAt?: string | null;
  }[];
}) {
  return (
    <section className="sources" aria-label="Sources" id={id}>
      <h2>Sources</h2>
      <ol className={id ? 'numbered-sources' : undefined}>
        {sources.map((source, index) => {
          const url = safeUrl(source.url);
          return (
            <li key={source.id} id={id ? `${id}-${source.id}` : undefined}>
              <span className="source-publisher">
                {id && <span className="source-number">{`${index + 1}. `}</span>}
                {source.publisher}
              </span>
              {url ? (
                <a className="source-title" href={url} aria-label={source.title ? undefined : 'Read original report from ' + source.publisher}>
                  {source.title || 'Read original report'}
                </a>
              ) : (
                source.title && <span className="source-title">{source.title}</span>
              )}
              {source.publishedAt && (
                <div className="source-date"><DateLabel value={source.publishedAt} /></div>
              )}
            </li>
          );
        })}
      </ol>
    </section>
  );
}
