'use client';

import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import type { LiveEvent, ReadResult, WithdrawalNotice } from '@/lib/types';
import { DateLabel, Sources } from './shared';

export default function LiveCoverage({
  initial,
  fetchedAt,
}: {
  initial: LiveEvent;
  fetchedAt: string;
}) {
  const [event, setEvent] = useState(initial);
  const [removed, setRemoved] = useState<
    { status: 'missing' } | { status: 'withdrawn'; notice: WithdrawalNotice } | null
  >(null);
  const revision = useRef(initial.revision);
  const articleRef = useRef<HTMLElement>(null);
  const noticeRef = useRef<HTMLHeadingElement>(null);
  const headlineRef = useRef<HTMLHeadingElement>(null);
  const relatedFocus = useRef(false);
  const restoreFocus = useRef(false);
  const [visibleIds, setVisibleIds] = useState(
    () => new Set(initial.updates.map((update) => update.id)),
  );
  const [lastSuccess, setLastSuccess] = useState(() => Date.parse(fetchedAt));
  const [now, setNow] = useState(() => Date.parse(fetchedAt));
  const [hasShownUpdates, setHasShownUpdates] = useState(false);
  const newCount = event.updates.filter((update) => !visibleIds.has(update.id)).length;

  useEffect(() => {
    if (removed && restoreFocus.current) noticeRef.current?.focus();
  }, [removed]);

  useEffect(() => {
    if (relatedFocus.current && document.activeElement === document.body) headlineRef.current?.focus();
    relatedFocus.current = false;
  }, [event.relatedArticles]);

  function preserveRelatedFocus(ids: Set<string>) {
    const focusedCard = document.activeElement?.closest<HTMLElement>('[data-related-id]');
    const focusedId = focusedCard?.dataset.relatedId;
    relatedFocus.current = !!focusedId && !ids.has(focusedId);
  }

  useEffect(() => {
    if (event.status === 'ended' || removed) return;
    let cancelled = false;
    let inFlight = false;
    let controller: AbortController | undefined;
    async function refresh() {
      if (document.hidden || inFlight) return;
      inFlight = true;
      controller = new AbortController();
      const timeout = window.setTimeout(() => controller?.abort(), 10_000);
      try {
        const response = await fetch(`/api/live/${encodeURIComponent(initial.id)}`, {
          cache: 'no-store',
          signal: controller.signal,
        });
        if (response.status === 404 && !cancelled) {
          restoreFocus.current = !!articleRef.current?.contains(document.activeElement);
          setRemoved({ status: 'missing' });
        } else if (response.status === 410) {
          const result: ReadResult<LiveEvent> = await response.json();
          if (!cancelled && result.status === 'withdrawn') {
            restoreFocus.current = !!articleRef.current?.contains(document.activeElement);
            setRemoved(result);
          }
        } else if (response.ok) {
          const result: ReadResult<LiveEvent> = await response.json();
          if (!cancelled && result.status === 'ok') {
            const latest = result.data;
            if (latest.revision >= revision.current) {
              revision.current = latest.revision;
              preserveRelatedFocus(new Set(latest.relatedArticles.map((article) => article.id)));
              setEvent(latest);
              setLastSuccess(Date.now());
            }
          }
        }
      } catch {
        /* Keep the last validated event on failure. */
      } finally {
        clearTimeout(timeout);
        inFlight = false;
        if (!cancelled) setNow(Date.now());
      }
    }
    function onVisibilityChange() {
      if (!document.hidden) void refresh();
    }
    const timer = window.setInterval(() => {
      setNow(Date.now());
      void refresh();
    }, 60_000);
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      cancelled = true;
      controller?.abort();
      clearInterval(timer);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [event.status, initial.id, removed]);

  useEffect(() => {
    if (event.status !== 'ended' || removed || !event.relatedArticles.length) return;
    let cancelled = false;
    let inFlight = false;
    let controller: AbortController | undefined;
    async function refreshRelated() {
      if (document.hidden || inFlight) return;
      inFlight = true;
      controller = new AbortController();
      const timeout = window.setTimeout(() => controller?.abort(), 10_000);
      try {
        const response = await fetch(`/api/related-articles?id=${encodeURIComponent(event.id)}`, {
          cache: 'no-store',
          signal: controller.signal,
        });
        if (response.ok) {
          const result: { revision: number; ids: string[] } = await response.json();
          if (!cancelled && result.revision >= revision.current && Array.isArray(result.ids)) {
            const availableIds = new Set(result.ids);
            preserveRelatedFocus(availableIds);
            setEvent((current) => {
              const relatedArticles = current.relatedArticles.filter((article) =>
                availableIds.has(article.id),
              );
              return relatedArticles.length === current.relatedArticles.length
                ? current
                : { ...current, relatedArticles };
            });
          }
        }
      } catch {
        /* Keep related articles when availability cannot be checked. */
      } finally {
        clearTimeout(timeout);
        inFlight = false;
      }
    }
    function onVisibilityChange() {
      if (!document.hidden) void refreshRelated();
    }
    const timer = window.setInterval(() => void refreshRelated(), 60_000);
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      cancelled = true;
      controller?.abort();
      clearInterval(timer);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [event.status, event.relatedArticles, removed]);

  if (removed)
    return (
      <section className="status" aria-live="polite">
        <h1 ref={noticeRef} tabIndex={-1}>
          {removed.status === 'withdrawn' ? removed.notice.headline : 'Live coverage unavailable'}
        </h1>
        <p>
          {removed.status === 'withdrawn'
            ? removed.notice.notice
            : 'This live coverage is no longer available.'}
        </p>
        <Link href="/">Return to the front page</Link>
      </section>
    );

  return (
    <article ref={articleRef} className="live-coverage">
      <header>
        <p className="status">{event.status === 'active' ? 'Live' : 'Ended'}</p>
        <h1 ref={headlineRef} tabIndex={-1}>
          {event.headline}
        </h1>
        <p>{event.summary}</p>
        <p>
          Last updated <DateLabel value={event.updatedAt} />
        </p>
      </header>
      {now - lastSuccess >= 120_000 && (
        <p className="status">
          Live updates are temporarily delayed. Last checked successfully{' '}
          <DateLabel value={new Date(lastSuccess).toISOString()} />.
        </p>
      )}
      <section className="live-timeline" aria-label="Live updates">
        <h2>Updates</h2>
        <p aria-live="polite" role="status">
          {newCount > 0
            ? `${newCount} new ${newCount === 1 ? 'update is' : 'updates are'} available.`
            : ''}
        </p>
        {(newCount > 0 || hasShownUpdates) && (
          <button
            type="button"
            onClick={() => {
              setVisibleIds(new Set(event.updates.map((update) => update.id)));
              setHasShownUpdates(true);
            }}
          >
            {newCount > 0
              ? `Show ${newCount} new ${newCount === 1 ? 'update' : 'updates'}`
              : 'All updates shown'}
          </button>
        )}
        {event.updates
          .filter((update) => visibleIds.has(update.id))
          .map((update) => (
            <article key={update.id}>
              <h3>
                <DateLabel value={update.publishedAt} />
              </h3>
              <p>{update.text}</p>
              <Sources sources={update.sources} />
            </article>
          ))}
      </section>
      {event.relatedArticles.length > 0 && (
        <section>
          <h2>Related stories</h2>
          <div className="story-grid">
            {event.relatedArticles.map((article) => (
              <article key={article.id} data-related-id={article.id} className="story-card">
                <h3>
                  <Link href={`/article/${encodeURIComponent(article.id)}`}>{article.headline}</Link>
                </h3>
                {article.kind === 'opinion' && <p className="status">Opinion</p>}
                {article.summary && <p>{article.summary}</p>}
              </article>
            ))}
          </div>
        </section>
      )}
    </article>
  );
}
