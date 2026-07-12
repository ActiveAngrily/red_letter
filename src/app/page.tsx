import Link from 'next/link';
import { Article, FrontpageEdition, LayoutBlock } from '@/types/article';
import BlockRenderer from '@/components/BlockRenderer';
import { getLatestArticles, getLatestEdition } from '@/lib/server/queries';
import { formatDistanceToNow } from 'date-fns';

export default async function Home({ searchParams }: { searchParams: Promise<{ category?: string }> }) {
  const { category } = await searchParams;
  let edition: FrontpageEdition;

  const latestEditionDoc = await getLatestEdition();
  const latestDbArticles = await getLatestArticles(200);
  
  const articleMap = new Map<string, Omit<Article, 'displayMode'>>();
  latestDbArticles.forEach(doc => {
      articleMap.set(doc.$id, {
          id: doc.$id,
          title: doc.title,
          summary: doc.summary,
          category: doc.category,
          author: doc.author,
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
