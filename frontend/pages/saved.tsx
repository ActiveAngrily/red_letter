import Head from 'next/head';
import Link from 'next/link';
import { useState, useEffect } from 'react';
import { Save, useSaved } from '@/components/Save';
import { Story } from '@/components/Story';
import type { CardLookup } from '@/lib/types';

export default function Saved() {
  const { ids, error } = useSaved();
  const [byId, setById] = useState(() => new Map<string, CardLookup>());
  const [count, show] = useState(12);
  const [retry, reload] = useState(0);
  const key = ids?.slice(0, count).join(',');

  useEffect(() => {
    if (!key) return;
    const selectedKey = key;
    const controller = new AbortController();
    async function refresh() {
      const entries: CardLookup[] = [];
      const selected = selectedKey.split(',');
      for (let i = 0; i < selected.length; i += 12) {
        const batch = selected.slice(i, i + 12);
        const query = new URLSearchParams();
        batch.forEach((id) => query.append('id', id));
        try {
          const res = await fetch('/api/saved?' + query, {
            signal: controller.signal,
            cache: 'no-store',
          });
          if (!res.ok) throw Error();
          entries.push(...(await res.json()));
        } catch {
          if (controller.signal.aborted) return;
          entries.push(...batch.map((id) => ({ id, status: 'unavailable' as const })));
        }
      }
      if (!controller.signal.aborted) setById(new Map(entries.map((entry) => [entry.id, entry])));
    }
    void refresh();
    return () => controller.abort();
  }, [key, retry]);

  return (
    <main id="main-content">
      <Head>
        <title>Saved stories | Red Letter</title>
      </Head>
      <h1>Saved stories</h1>
      <p className="meta">Bookmarks are stored on this device.</p>
      {error ? (
        <p className="status">Your browser has disabled local storage.</p>
      ) : !ids ? (
        <p>Loading saved stories…</p>
      ) : !ids.length ? (
        <p className="status">
          Use the bookmark on any story to save it here. <Link href="/">Browse the front page</Link>
        </p>
      ) : (
        <div className="story-grid">
          {ids.slice(0, count).map((id) => {
            const item = byId.get(id);
            if (item?.card) return <Story key={id} article={item.card} />;
            return (
              <div key={id} className="row">
                {!item ? (
                  'Loading story…'
                ) : item.status === 'withdrawn' ? (
                  <Link href={'/article/' + id}>View withdrawal notice</Link>
                ) : item.status === 'missing' ? (
                  'Story no longer available'
                ) : (
                  <button onClick={() => reload((n) => n + 1)}>Try loading story again</button>
                )}
                <Save id={id} />
              </div>
            );
          })}
        </div>
      )}
      {ids && ids.length > count && (
        <button className="action" onClick={() => show(count + 12)}>
          Show more stories
        </button>
      )}
    </main>
  );
}
