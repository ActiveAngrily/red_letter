import Link from 'next/link';
import { useRouter } from 'next/router';
import { useEffect, useRef } from 'react';
import { sections } from '@/lib/types';

export const sectionName = (slug: string) =>
  slug === 'frontpage' ? 'Front page' : slug[0].toUpperCase() + slug.slice(1);
export default function Navigation({ mobile = false }: { mobile?: boolean }) {
  const router = useRouter();
  const nav = useRef<HTMLElement>(null);
  useEffect(() => {
    if (mobile || !nav.current) return;
    const active = nav.current.querySelector<HTMLElement>('[aria-current="page"]');
    if (!active) return;
    const bounds = nav.current.getBoundingClientRect();
    const item = active.getBoundingClientRect();
    if (item.left < bounds.left || item.right > bounds.right) {
      nav.current.scrollLeft += item.left - bounds.left - (bounds.width - item.width) / 2;
    }
  }, [router.asPath, mobile]);
  return (
    <nav ref={nav} className={mobile ? 'nav mobile' : 'nav desktop'} aria-label={mobile ? 'Menu sections' : 'Sections'}>
      {['frontpage', ...sections].map((slug) => {
        const href = slug === 'frontpage' ? '/' : '/section/' + slug;
        const active = router.asPath.split(/[?#]/)[0] === href;
        return (
          <Link key={slug} href={href} prefetch={false} aria-current={active ? 'page' : undefined}>
            {sectionName(slug)}
          </Link>
        );
      })}
    </nav>
  );
}
