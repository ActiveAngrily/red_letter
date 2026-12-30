import Head from 'next/head';

export default function About() {
  return (
    <main id="main-content">
      <Head>
        <title>About | Red Letter</title>
      </Head>
      <article className="article">
        <h1>About Red Letter</h1>
        <p>
          Red Letter is an international English-language digital newspaper. New editions are scheduled
          for midnight and noon UTC. You can follow developing events between editions in our live
          coverage and catch up on the front page.
        </p>
        <h2>How we report</h2>
        <p>
          Our automated newsroom groups reports about the same event. AI tools select stories, draft
          articles from source material and check the drafts against that evidence. Follow the links
          under Sources to read the original reporting. We label opinion separately.
        </p>
        <h2>Corrections and withdrawals</h2>
        <p>
          Corrections appear alongside the article. When a story is withdrawn, we keep a notice at its
          original address explaining why.
        </p>
        <h2>Sample editions</h2>
        <p>
          Stories in a sample edition are fictional. Their illustrations are AI-generated and their
          source links are examples.
        </p>
      </article>
    </main>
  );
}
