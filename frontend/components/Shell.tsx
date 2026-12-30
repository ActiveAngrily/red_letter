import Link from 'next/link';
import { useRouter } from 'next/router';
import { useEffect, useRef, useState } from 'react';
import Navigation from './Navigation';
import Icon from './Icons';

export default function Shell({
  children,
  scheduledAt,
  sample,
  preview,
}: {
  children: React.ReactNode;
  scheduledAt?: string;
  sample: boolean;
  preview?: boolean;
}) {
  const menu = useRef<HTMLDialogElement>(null);
  const { pathname, events } = useRouter();
  const [navigating, setNavigating] = useState(false);
  useEffect(() => {
    let delay: number | undefined;
    let destination = '';
    function start(url: string) {
      destination = url;
      window.clearTimeout(delay);
      delay = window.setTimeout(() => setNavigating(true), 160);
    }
    function finish(url: string) {
      if (url !== destination) return;
      window.clearTimeout(delay);
      setNavigating(false);
    }
    function fail(_error: unknown, url: string) {
      finish(url);
    }
    events.on('routeChangeStart', start);
    events.on('routeChangeComplete', finish);
    events.on('routeChangeError', fail);
    return () => {
      window.clearTimeout(delay);
      events.off('routeChangeStart', start);
      events.off('routeChangeComplete', finish);
      events.off('routeChangeError', fail);
    };
  }, [events]);
  const date = scheduledAt ? new Date(scheduledAt) : null;
  const compact = pathname.startsWith('/article/') || pathname.startsWith('/live/');
  return (
    <>
      <div className={'navigation-progress' + (navigating ? ' active' : '')} aria-hidden="true" />
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <header className={'header container' + (compact ? ' compact' : '')}>
        <div className="masthead">
          <button
            className="menu-toggle"
            aria-label="Open sections"
            onClick={() => menu.current?.showModal()}
          >
            <Icon name="menu" />
          </button>
          <div className="dateline">
            {date ? (
              <>
                <time dateTime={scheduledAt}>
                  {date.toLocaleDateString('en-US', {
                    weekday: 'long',
                    month: 'long',
                    day: 'numeric',
                    year: 'numeric',
                    timeZone: 'UTC',
                  })}
                </time>
                <span>{preview ? 'Next edition preview' : sample ? 'Sample edition' : 'International edition'}</span>
              </>
            ) : (
              <Link href="/">Back to front page</Link>
            )}
          </div>
          <Link href="/" aria-label="Red Letter home" className="brand">
            <img src="/wordmark.svg" alt="Red Letter" width="320" height="61" />
          </Link>
          <div className="tools">
            <Link href="/search" aria-label="Search this edition">
              <Icon name="search" />
              <span>Search</span>
            </Link>
            <Link href="/saved" aria-label="Saved stories">
              <Icon name="bookmark" />
              <span>Saved</span>
            </Link>
          </div>
        </div>
        <Navigation />
        {date && (
          <div className="mobile-date">
            <time dateTime={scheduledAt}>
              {date.toLocaleDateString('en-GB', {
                weekday: 'short',
                day: 'numeric',
                month: 'short',
                year: 'numeric',
                timeZone: 'UTC',
              })}
            </time>
            <span>{preview ? 'Next edition preview' : sample ? 'Sample edition' : 'International edition'}</span>
          </div>
        )}
      </header>
      <dialog
        className="drawer"
        ref={menu}
        aria-label="Newspaper sections"
        onClick={(e) => {
          if (e.target === menu.current || (e.target as Element).closest('a,button'))
            menu.current?.close();
        }}
      >
        <div>
          <div className="row">
            <strong>Sections</strong>
            <button aria-label="Close sections">
              <Icon name="close" />
            </button>
          </div>
          <Navigation mobile />
          <Link href="/about">About Red Letter</Link>
        </div>
      </dialog>
      <div className="container">{children}</div>
      <footer className="container footer">
        <Link href="/">
          <img src="/wordmark.svg" width="164" height="32" alt="Red Letter" />
        </Link>
        <Link href="/about">About this newspaper</Link>
        <a href="#main-content">Back to top ↑</a>
      </footer>
    </>
  );
}
