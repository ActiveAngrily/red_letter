import Link from 'next/link';
import { Article, FrontpageEdition, LayoutBlock } from '@/types/article';
import BlockRenderer from '@/components/BlockRenderer';
import { getLatestArticles, getLatestEdition } from '@/lib/server/queries';
import { formatDistanceToNow } from 'date-fns';

export const dynamic = 'force-dynamic';

export default async function Home({ searchParams }: { searchParams: Promise<{ category?: string }> }) {
  const { category } = await searchParams;
  let edition: FrontpageEdition;

  const latestEditionDoc = await getLatestEdition();
  const latestDbArticles = await getLatestArticles(200);
  
  const articleMap = new Map<string, Omit<Article, 'displayMode'>>();
  latestDbArticles.forEach(doc => {
      let author = doc.author;
      if (author.startsWith('OPINION:')) {
          author = author.replace('OPINION:', '').trim();
      }
      articleMap.set(doc.$id, {
          id: doc.$id,
          title: doc.title,
          summary: doc.summary,
          category: doc.category,
          author: author,
          timePublished: formatDistanceToNow(new Date(doc.$createdAt), { addSuffix: true }),
          imageUrl: doc.imageUrl
      });
  });
  
  if (latestEditionDoc) {
      let layoutDataParsed;
      try {
          layoutDataParsed = JSON.parse(latestEditionDoc.layoutData);
      } catch (e) {
          layoutDataParsed = {};
      }

      // Check if it's the old array format or the new multi-category format
      let layoutArray = [];
      if (Array.isArray(layoutDataParsed)) {
          layoutArray = !category ? layoutDataParsed : []; // Old format only had frontpage
      } else {
          const targetKey = category ? category.toLowerCase() : 'frontpage';
          layoutArray = layoutDataParsed[targetKey] || layoutDataParsed['frontpage'] || [];
      }
      
      const fullBlocks: LayoutBlock[] = layoutArray.map((block: any, index: number) => {
          let colSpan = block.colSpan;
          if (!colSpan) {
              colSpan = 12;
              if (block.type === 'OPINION_COLUMN' || block.type === 'COMPACT_STACK') colSpan = 4;
              if (block.type === 'BRIEFING_STACK' || block.type === 'DOUBLE_BRIEFING_STACK') colSpan = 8;
          }
          
          const blockArticles = (block.articles || [])
              .map((id: string) => articleMap.get(id))
              .filter(Boolean)
              .map((article: any, i: number) => {
                  let displayMode: 'HERO' | 'FEATURE' | 'LIST_ITEM' | 'OP_ED' | 'COMPACT_LIST_ITEM' = 'LIST_ITEM';
                  if (block.type === 'HERO_PACKAGE' && i === 0) displayMode = 'HERO';
                  else if (block.type === 'HERO_PACKAGE' && i > 0) displayMode = 'COMPACT_LIST_ITEM';
                  else if (block.type === 'FEATURE_GRID' || block.type === 'DOUBLE_FEATURE_GRID') displayMode = 'FEATURE';
                  else if (block.type === 'OPINION_COLUMN') displayMode = 'OP_ED';
                  else if (block.type === 'COMPACT_STACK') displayMode = 'COMPACT_LIST_ITEM';
                  
                  return { ...article, displayMode };
              });
              
          return {
              id: block.id || `block-${index}`,
              type: block.type,
              sectionTitle: block.sectionTitle,
              colSpan,
              rowSpan: block.rowSpan,
              articles: blockArticles
          };
      });

      const titlePrefix = category 
          ? category.charAt(0).toUpperCase() + category.slice(1) + ' Edition'
          : 'Evening Edition';

      edition = {
          editionNumber: latestEditionDoc.editionNumber,
          publishedAt: `${titlePrefix} • ${new Date(latestEditionDoc.publishedAt).toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' })}`,
          blocks: fullBlocks
      };
  } else {
      edition = {
          editionNumber: 1,
          publishedAt: `Initial Edition • ${new Date().toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' })}`,
          blocks: [{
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
          }]
      };
  }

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
            {edition.blocks.map((block: LayoutBlock) => (
              <BlockRenderer key={block.id} block={block} />
            ))}
          </div>
        </div>
      </main>

      {/* FOOTER */}
      <footer className="w-full bg-[#0a0a0a] text-white py-12 md:py-16 border-t-[12px] border-accent">
        <div className="max-w-[1400px] mx-auto px-4 md:px-8">
          <div className="flex flex-col md:flex-row justify-between items-start md:items-end mb-12">
            <div className="max-w-md">
              <h2 className="font-headline font-black text-4xl mb-4 tracking-tight">Red Letter</h2>
              <p className="font-sans text-sm text-gray-400 leading-relaxed">
                An open-source, autonomous digital newspaper. Curated entirely by an AI editorial agent and driven by community contributions.
              </p>
            </div>
            
            <div className="mt-8 md:mt-0">
              <a 
                href="https://github.com/ActiveAngrily/red_letter" 
                target="_blank" 
                rel="noopener noreferrer" 
                className="group inline-flex items-center space-x-2 text-gray-400 hover:text-white font-sans text-sm transition-colors"
              >
                <svg className="w-5 h-5 group-hover:scale-110 transition-transform" fill="currentColor" viewBox="0 0 24 24"><path fillRule="evenodd" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.531 1.032 1.531 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z" clipRule="evenodd" /></svg>
                <span className="border-b border-transparent group-hover:border-white transition-colors pb-0.5">GitHub</span>
              </a>
            </div>
          </div>
          
          <div className="border-t border-gray-800 pt-6 flex flex-col md:flex-row justify-between items-center font-sans text-xs text-gray-500">
            <p>© {new Date().getFullYear()} The Red Letter Project. No rights reserved.</p>
            <div className="flex space-x-6 mt-4 md:mt-0">
              <span className="text-accent font-bold tracking-widest uppercase">Truth & Transparency</span>
            </div>
          </div>
        </div>
      </footer>
    </>
  );
}
