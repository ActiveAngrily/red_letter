import Link from 'next/link';
import { useRouter } from 'next/router';
import { sections } from '@/lib/types';

export const sectionName = (slug: string) =>
  slug === 'frontpage' ? 'Front page' : slug[0].toUpperCase() + slug.slice(1);
export default function Navigation({ mobile = false }: { mobile?: boolean }) {
  const router = useRouter();
  return (
    <nav className={mobile ? 'nav mobile' : 'nav desktop'} aria-label="Sections">
      {['frontpage', ...sections].map((slug) => {
        const href = slug === 'frontpage' ? '/' : '/section/' + slug;
        const active = router.asPath.split(/[?#]/)[0] === href;
        return (
          <Link key={slug} href={href} aria-current={active ? 'page' : undefined}>
            {sectionName(slug)}
          </Link>
        );
      })}
    </nav>
  );
}
