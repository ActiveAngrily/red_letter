import Navigation from '@/components/Navigation';
import MarkdownRenderer from '@/components/MarkdownRenderer';

export default async function ArticlePage({ params }: { params: Promise<{ id: string }> }) {
  const id = (await params).id;
  
  // Static Mock Article
  const article = {
    id,
    title: 'Historic Economic Reforms Announced Amid Global Market Shifts',
    summary: 'The new policy framework aims to drastically increase foreign direct investment while prioritizing domestic tech manufacturing.',
    category: 'Business',
    author: 'Anjali Sharma',
    publishedAt: new Date().toISOString(),
    heroImage: 'https://images.unsplash.com/photo-1590283603385-17ffb3a7f29f?q=80&w=1600&auto=format&fit=crop',
    heroCaption: 'Photograph by Anjali Sharma via Unsplash',
    markdownContent: `
MUMBAI — In a landmark decision that sent ripples through global markets, the finance ministry announced sweeping economic reforms on Tuesday aimed at restructuring foreign direct investment (FDI) regulations and heavily subsidizing domestic technology manufacturing.

The policy, which has been debated in parliamentary committees for the better part of a year, represents a significant pivot from the protectionist stances of the past decade. Analysts predict the move will open the floodgates for multinational tech conglomerates looking to diversify their supply chains outside of traditional hubs.

> "This is not just a policy shift; it is a generational leap. We are signaling to the world that our infrastructure and our workforce are ready to build the future."

Market reactions were immediate. The national stock index surged by 3.4% in early morning trading, led primarily by domestic semiconductor and consumer electronics manufacturers. Foreign currency markets also saw high volatility as institutional investors moved to price in the expected influx of capital.

![Traders at the Bombay Stock Exchange monitor screens as markets hit record highs following the announcement.](https://images.unsplash.com/photo-1611974789855-9c2a0a7236a3?q=80&w=1600&auto=format&fit=crop)

However, the sweeping changes have not been met without criticism. Labor unions have raised concerns regarding the lack of worker protection clauses in the new manufacturing mandates, arguing that the rush to attract foreign capital may lead to compromised labor standards.

## The Road Ahead

As the dust settles on the immediate market euphoria, the true test of the policy will lie in its execution. The government has promised the establishment of specialized "Tech-Economic Zones" (TEZs) across three major states by the end of the fiscal year, a highly ambitious timeline that will require unprecedented coordination between state and federal agencies.

*   Establishment of three new Tech-Economic Zones.
*   Tax holidays for semiconductor manufacturers for up to 10 years.
*   Simplified fast-track visas for highly skilled foreign labor.

If successful, these reforms could completely reshape the region's economic standing on the global stage.
    `,
    sources: [
      { name: 'Reuters', url: '#' },
      { name: 'The Associated Press', url: '#' },
      { name: 'Financial Times', url: '#' },
      { name: 'Ministry of Finance Official Press Release', url: '#' }
    ]
  };

  const formattedDate = new Date(article.publishedAt).toLocaleDateString('en-US', {
    month: 'short', day: 'numeric', year: 'numeric',
  });

  return (
    <main className="flex-1 w-full bg-background pt-10 pb-24">
      <article className="max-w-[1040px] mx-auto px-4 md:px-8 flex flex-col lg:flex-row gap-12 lg:gap-16">
          
          {/* Main Article Content */}
          <div className="flex-1 max-w-[720px] mx-auto lg:mx-0">
            {/* Article Header */}
            <header className="mb-10 text-center md:text-left">
              <div className="font-sans text-[11px] uppercase font-bold text-foreground mb-4 tracking-[0.2em]">{article.category}</div>
              <h1 className="font-headline font-black text-4xl md:text-[3.25rem] leading-[1.05] text-foreground mb-6">
                {article.title}
              </h1>
              <p className="font-headline text-xl md:text-[24px] leading-[1.3] text-foreground/70 mb-8 font-light italic">
                {article.summary}
              </p>
              
              {/* Byline and Date - NYT Style */}
              <div className="flex flex-col md:flex-row md:items-center justify-between border-y border-foreground/10 py-3 mb-10">
                <div className="font-sans text-[13px] font-bold text-foreground uppercase tracking-wider">
                  By <span className="underline decoration-accent decoration-2 underline-offset-2">{article.author}</span>
                </div>
                <time dateTime={article.publishedAt} className="font-sans text-[11px] font-bold text-foreground/50 mt-2 md:mt-0 uppercase tracking-widest">
                  {formattedDate}
                </time>
              </div>
            </header>

            {/* Hero Image */}
            <figure className="w-full mb-12">
              <div className="w-full aspect-[16/10] bg-gray-100 overflow-hidden border border-border">
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img src={article.heroImage} alt="Hero Image" className="w-full h-full object-cover" />
              </div>
              <figcaption className="font-sans font-bold text-[10px] md:text-xs text-foreground/60 mt-3 text-right uppercase tracking-widest">
                {article.heroCaption}
              </figcaption>
            </figure>

            {/* Article Body */}
            <MarkdownRenderer content={article.markdownContent} />
          </div>

          {/* Right Sidebar - Sources */}
          <aside className="w-full lg:w-[280px] shrink-0 pt-2 lg:pt-0">
            <div className="sticky top-24">
              <div className="border-t-[3px] border-foreground pt-3 mb-6">
                <h3 className="font-sans text-[11px] font-black uppercase tracking-[0.15em] text-foreground">
                  Sources & Citations
                </h3>
              </div>
              <div className="bg-gray-50 dark:bg-[#161616] border border-border p-5">
                <p className="font-body text-xs text-foreground/70 mb-4 leading-relaxed">
                  This article was synthesized by the Editorial Agent using information from the following verified publishers:
                </p>
                <ul className="flex flex-col gap-3">
                  {article.sources.map((source, idx) => (
                    <li key={idx} className="flex items-start gap-2">
                      <span className="text-accent text-[10px] mt-0.5 font-bold">↳</span>
                      <a 
                        href={source.url} 
                        className="font-headline font-bold text-sm text-foreground hover:text-accent transition-colors leading-tight"
                      >
                        {source.name}
                      </a>
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          </aside>

        </article>
      </main>
  );
}
