'use client';
import { useEffect, useState } from 'react';
import Link from 'next/link';
import Icon from './Icons';
import type { ArticleCard, Briefing } from '@/lib/types';
import { headlineKey } from './Story';
export default function CatchUp({ initial, covered = [] }: { initial: Briefing | null; covered?: ArticleCard[] }) {
  const [data, setData] = useState(initial);
  const [lastSuccess, setLastSuccess] = useState(0);
  const [now, setNow] = useState(0);
  useEffect(() => {
    setLastSuccess(Date.now());
    setNow(Date.now());
    let cancelled = false;
    let inFlight = false;
    let controller: AbortController | undefined;
    async function refresh() {
      if (document.hidden || inFlight) return;
      inFlight = true;
      controller = new AbortController();
      const timeout = window.setTimeout(() => controller?.abort(), 10_000);
      try {
        const res = await fetch('/api/catch-up', { cache: 'no-store', signal: controller.signal });
        if (res.status === 204) {
          if (!cancelled) {
            setData(null);
            setLastSuccess(Date.now());
          }
        } else if (res.ok) {
          const value = await res.json();
          if (!cancelled) {
            setData(value);
            setLastSuccess(Date.now());
          }
        }
      } catch {
        // The last successful briefing stays visible during an outage.
      } finally {
        clearTimeout(timeout);
        inFlight = false;
        if (!cancelled) setNow(Date.now());
      }
    }
    const timer = window.setInterval(() => {
      setNow(Date.now());
      void refresh();
    }, 60_000);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      cancelled = true;
      controller?.abort();
      clearInterval(timer);
      document.removeEventListener('visibilitychange', refresh);
    };
  }, []);
  if (!data) return null;
  const ids = new Set(covered.map((article) => article.id));
  const headlines = new Set(covered.map((article) => headlineKey(article.headline)));
  const items = data.items.filter((item) => {
    if (item.target?.kind === 'live') return true;
    const key = headlineKey(item.headline);
    if ((item.target?.kind === 'article' && ids.has(item.target.id)) || headlines.has(key)) return false;
    headlines.add(key);
    return true;
  }).slice(0, 5);
  if (!items.length) return null;
  return (
    <aside className="catchup" aria-label="Catch up">
      <h2>
        <Icon name="clock" />
        Catch up
      </h2>
      {now - lastSuccess >= 120_000 && <p className="status">Updates are temporarily delayed.</p>}
      <ol>
        {items.map((item) => (
          <li key={item.id}>
            <h3>
              {item.target ? (
                <Link href={`/${item.target.kind}/${encodeURIComponent(item.target.id)}`}>
                  {item.headline}
                </Link>
              ) : (
                item.headline
              )}
            </h3>
            <p>{item.summary}</p>
          </li>
        ))}
      </ol>
      <p className="meta">
        Updated{' '}
        <time dateTime={data.updatedAt}>
          {new Intl.DateTimeFormat('en-GB', {
            hour: '2-digit',
            minute: '2-digit',
            timeZone: 'UTC',
          }).format(new Date(data.updatedAt))}{' '}
          UTC
        </time>
      </p>
    </aside>
  );
}
