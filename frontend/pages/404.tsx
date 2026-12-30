import Link from 'next/link';
import Head from 'next/head';
export default function Missing() {
  return (
    <main id="main-content" className="empty">
      <Head>
        <title>Page not found | Red Letter</title>
      </Head>
      <span className="kicker">404</span>
      <h1>Page not found</h1>
      <p>Check the address or browse the current edition.</p>
      <Link href="/">Return to the front page</Link>
    </main>
  );
}
