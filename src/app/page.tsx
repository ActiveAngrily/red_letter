import Link from 'next/link';
import { Article, FrontpageEdition, LayoutBlock } from '@/types/article';
import BlockRenderer from '@/components/BlockRenderer';
import { getLatestArticles } from '@/lib/server/queries';
import { formatDistanceToNow } from 'date-fns';

export default async function Home() {
  const latestDbArticles = await getLatestArticles(20);
  
  const realArticles: Omit<Article, 'displayMode'>[] = latestDbArticles.map((doc) => ({
    id: doc.$id,
    title: doc.title,
    summary: doc.summary,
    category: doc.category,
    author: doc.author,
    timePublished: formatDistanceToNow(new Date(doc.$createdAt), { addSuffix: true }),
    imageUrl: doc.imageUrl
  }));

  const dynamicBlocks: LayoutBlock[] = [];
  let currentIndex = 0;

  if (realArticles.length > 0) {
      // 1. HERO_PACKAGE (1 article)
      const heroArticle = { ...realArticles[currentIndex++], displayMode: 'HERO' as const };
      dynamicBlocks.push({
          id: 'block-hero',
          type: 'HERO_PACKAGE',
          colSpan: 12,
          articles: [heroArticle]
      });
  }

  // 2. FEATURE_GRID (up to 4 articles)
  if (currentIndex < realArticles.length) {
      const featureArticles = realArticles.slice(currentIndex, currentIndex + 4).map(a => ({ ...a, displayMode: 'FEATURE' as const }));
      currentIndex += featureArticles.length;
      dynamicBlocks.push({
          id: 'block-features',
          type: 'FEATURE_GRID',
          sectionTitle: 'Top Stories',
          colSpan: 12,
          articles: featureArticles
      });
  }

  // 3. OPINION_COLUMN (up to 3 articles) - We just use them as opinions for layout variety
  if (currentIndex < realArticles.length) {
      const opinionArticles = realArticles.slice(currentIndex, currentIndex + 3).map(a => ({ ...a, displayMode: 'OP_ED' as const }));
      currentIndex += opinionArticles.length;
      dynamicBlocks.push({
          id: 'block-opinions',
          type: 'OPINION_COLUMN',
          sectionTitle: 'Analysis & Perspectives',
          colSpan: 4,
          articles: opinionArticles
      });
  }

  // 4. BRIEFING_STACK (Remaining articles)
  if (currentIndex < realArticles.length) {
      const briefingArticles = realArticles.slice(currentIndex).map(a => ({ ...a, displayMode: 'LIST_ITEM' as const }));
      dynamicBlocks.push({
          id: 'block-briefing',
          type: 'BRIEFING_STACK',
          sectionTitle: 'The Briefing',
          colSpan: 8,
          articles: briefingArticles
      });
  }

  // Fallback if empty
  if (dynamicBlocks.length === 0) {
      dynamicBlocks.push({
          id: 'block-empty',
          type: 'HERO_PACKAGE',
          colSpan: 12,
          articles: [{
              id: 'empty',
              title: 'No articles generated yet.',
              summary: 'Trigger the worker to generate the first edition.',
              category: 'System',
              author: 'Red Letter AI',
              timePublished: 'Just now',
              displayMode: 'HERO'
          }]
      });
  }

  const edition: FrontpageEdition = {
      editionNumber: 1404,
      publishedAt: `Evening Edition • ${new Date().toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' })}`,
      blocks: dynamicBlocks
  };

  return (
    <>
      <main className="w-full bg-background min-h-screen">
        <div className="max-w-[1400px] mx-auto px-4 md:px-8">
          
          {/* Edition Header */}
          <div className="flex flex-col items-center justify-center py-6 border-b-4 border-foreground mb-12">
            <h1 className="font-sans font-bold text-sm tracking-[0.3em] uppercase text-foreground">
              {edition.publishedAt}
            </h1>
            <p className="font-sans text-xs text-gray-500 mt-2">Edition No. {edition.editionNumber}</p>
          </div>

          {/* Layout Engine Renderer */}
          <div className="grid grid-cols-1 lg:grid-cols-12 grid-flow-dense gap-[1px] bg-border border-l border-r border-t border-border mb-16">
            {edition.blocks.map(block => (
              <BlockRenderer key={block.id} block={block} />
            ))}
          </div>
        </div>
      </main>

      {/* FOOTER */}
      <footer className="w-full bg-[#111111] text-white py-12 md:py-20 border-t-8 border-accent">
        <div className="max-w-[1400px] mx-auto px-4 md:px-8">
          <div className="grid grid-cols-1 md:grid-cols-4 gap-12 mb-12">
            <div className="col-span-1 md:col-span-2">
              <h2 className="font-headline font-black text-3xl mb-4">Red Letter</h2>
              <p className="font-sans text-sm text-gray-400 max-w-sm leading-relaxed mb-6">
                An open-source, autonomous digital newspaper. Driven by an AI editorial agent and community contributions.
              </p>
            </div>
            <div>
              <h3 className="font-sans font-bold text-xs uppercase tracking-widest text-gray-500 mb-4">Sections</h3>
              <ul className="space-y-2 font-sans text-sm text-gray-300">
                <li><Link href="#" className="hover:text-accent transition-colors">World</Link></li>
                <li><Link href="#" className="hover:text-accent transition-colors">Politics</Link></li>
                <li><Link href="#" className="hover:text-accent transition-colors">Business</Link></li>
                <li><Link href="#" className="hover:text-accent transition-colors">Tech</Link></li>
                <li><Link href="#" className="hover:text-accent transition-colors">Science</Link></li>
              </ul>
            </div>
            <div>
              <h3 className="font-sans font-bold text-xs uppercase tracking-widest text-gray-500 mb-4">Project</h3>
              <ul className="space-y-2 font-sans text-sm text-gray-300">
                <li><a href="https://github.com/" target="_blank" rel="noopener noreferrer" className="hover:text-accent transition-colors">GitHub Repository</a></li>
                <li><Link href="#" className="hover:text-accent transition-colors">Documentation</Link></li>
              </ul>
            </div>
          </div>
          <div className="border-t border-gray-800 pt-8 flex flex-col md:flex-row justify-between items-center font-sans text-xs text-gray-600">
            <p>© {new Date().getFullYear()} Red Letter Project. Open Source.</p>
            <div className="flex space-x-6 mt-4 md:mt-0">
              <a href="https://github.com/" target="_blank" rel="noopener noreferrer" className="hover:text-gray-300 transition-colors">GitHub</a>
            </div>
          </div>
        </div>
      </footer>
    </>
  );
}
