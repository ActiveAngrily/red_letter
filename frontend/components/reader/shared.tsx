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
}: {
  sources: {
    id: string;
    publisher: string;
    url: string;
    title?: string | null;
    publishedAt?: string | null;
  }[];
}) {
  return (
    <section className="sources" aria-label="Sources">
      <h2>Sources</h2>
      <ul>
        {sources.map((source) => {
          const url = safeUrl(source.url);
          return (
            <li key={source.id}>
              {url ? (
                <a href={url}>{source.title || source.publisher}</a>
              ) : (
                source.title || source.publisher
              )}
              {source.title && <> · {source.publisher}</>}
              {source.publishedAt && (
                <>
                  {' '}
                  · <DateLabel value={source.publishedAt} />
                </>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
