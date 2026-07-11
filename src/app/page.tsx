import Link from 'next/link';
import { Article, FrontpageEdition } from '@/types/article';
import BlockRenderer from '@/components/BlockRenderer';

// Dummy Data Generator
const getDummyArticle = (
  id: number, 
  width: number, 
  height: number, 
  category: string, 
  title: string, 
  summary: string, 
  author: string, 
  timePublished: string,
  displayMode: Article['displayMode']
): Article => ({
  id: `art-${id}`,
  imageUrl: width > 0 ? `https://images.unsplash.com/photo-${[
    '1585829365295-ab7cd400c167', // News
    '1504711434969-e33886168f5c', // Press
    '1495020632542-a39e8020e5d8', // Politics
    '1486406146926-c627a92ad1ab', // Business
    '1532094349884-543bc11b234d', // Tech
    '1507679799987-c73779587ccf', // Science
    '1584036561584-b034f941b8c0', // World
    '1478358161113-b0e11994a36b', // Cities
  ][id % 8]}?q=80&w=${width}&h=${height}&auto=format&fit=crop` : undefined,
  category,
  title,
  summary,
  author,
  timePublished,
  displayMode,
});

const currentEdition: FrontpageEdition = {
  editionNumber: 1404,
  publishedAt: "Evening Edition • July 8, 2026",
  blocks: [
    {
      id: 'block-1',
      type: 'HERO_PACKAGE',
      colSpan: 12,
      articles: [
        getDummyArticle(305, 1200, 800, 'World', 'The Architecture of Tomorrow: Reimagining Urban Sprawl', 'As megacities face unprecedented population density, urban planners are turning to vertical zoning, subterranean infrastructure, and hyper-local ecosystems.', 'Elena Rostova', '1h ago', 'HERO'),
        getDummyArticle(301, 0, 0, 'Politics', 'Senate passes sweeping infrastructure bill after marathon session.', '', '', '1h ago', 'HEADLINE_ONLY'),
        getDummyArticle(302, 0, 0, 'Health', 'FDA approves groundbreaking treatment for rare genetic disorder.', '', '', '2h ago', 'HEADLINE_ONLY'),
        getDummyArticle(303, 0, 0, 'Science', 'Researchers discover a new species of deep-sea squid.', '', '', '3h ago', 'HEADLINE_ONLY'),
      ]
    },
    {
      id: 'block-2',
      type: 'FEATURE_GRID',
      sectionTitle: 'Global Markets',
      colSpan: 8,
      articles: [
        getDummyArticle(311, 600, 400, 'Economy', 'Global Markets Rally on Unexpected Jobs Data', 'The unemployment rate dropped to a historic low, defying analyst expectations.', 'Sarah Jenkins', '3h ago', 'FEATURE'),
        getDummyArticle(306, 600, 400, 'Environment', 'Record-breaking heatwave sweeps across the continent, prompting widespread emergency measures.', '', 'David Sterling', '2h ago', 'FEATURE'),
        getDummyArticle(312, 600, 400, 'Tech', 'Quantum Computing Reaches Milestone', 'Scientists at MIT have successfully stabilized a 1000-qubit processor for over an hour.', 'Dr. Alan Turing', '5h ago', 'FEATURE'),
        getDummyArticle(320, 600, 400, 'Business', 'Oil prices surge amidst geopolitical tensions.', '', 'Michael Chang', '6h ago', 'FEATURE'),
      ]
    },
    {
      id: 'block-3',
      type: 'OPINION_COLUMN',
      sectionTitle: 'Opinions & Editorials',
      colSpan: 4,
      rowSpan: 1,
      articles: [
        getDummyArticle(307, 0, 0, 'Opinion', 'We traded privacy for convenience, and now we are paying the price.', '', 'Jonathan Cross', '5h ago', 'OP_ED'),
        getDummyArticle(308, 0, 0, 'Opinion', 'Why the standard 40-hour work week is a relic of the industrial age.', '', 'Maria Chen', '6h ago', 'OP_ED'),
        getDummyArticle(309, 0, 0, 'Opinion', 'The inevitable collapse of the influencer economy.', '', 'David Sterling', '7h ago', 'OP_ED'),
      ]
    },
    {
      id: 'block-trending',
      type: 'COMPACT_STACK',
      sectionTitle: 'Trending',
      colSpan: 4,
      rowSpan: 1,
      articles: [
        getDummyArticle(340, 0, 0, 'Politics', 'Emergency elections called.', '', '', '1h ago', 'COMPACT_LIST_ITEM'),
        getDummyArticle(341, 0, 0, 'World', 'Historic treaty signed.', '', '', '2h ago', 'COMPACT_LIST_ITEM'),
        getDummyArticle(342, 0, 0, 'Tech', 'New AI reasoning model unveiled.', '', '', '3h ago', 'COMPACT_LIST_ITEM'),
        getDummyArticle(343, 0, 0, 'Sports', 'Finals pushed to game seven.', '', '', '4h ago', 'COMPACT_LIST_ITEM'),
      ]
    },
    {
      id: 'block-4',
      type: 'BRIEFING_STACK',
      sectionTitle: 'The Briefing',
      colSpan: 8,
      articles: [
        getDummyArticle(313, 100, 100, 'World', 'Peace talks stall as new demands are introduced.', '', '', '1h ago', 'LIST_ITEM'),
        getDummyArticle(314, 100, 100, 'Politics', 'Mayor announces run for governor in upcoming election.', '', '', '2h ago', 'LIST_ITEM'),
        getDummyArticle(315, 100, 100, 'Sports', 'Local team wins championship after 30-year drought.', '', '', '3h ago', 'LIST_ITEM'),
        getDummyArticle(316, 100, 100, 'Entertainment', 'Award-winning director announces retirement.', '', '', '4h ago', 'LIST_ITEM'),
      ]
    },
    {
      id: 'block-5',
      type: 'DOUBLE_FEATURE_GRID',
      sectionTitle: 'Arts & Culture',
      colSpan: 6,
      articles: [
        getDummyArticle(325, 600, 400, 'Culture', 'The resurgence of analog media in a digital world.', '', 'David Sterling', '11h ago', 'FEATURE'),
        getDummyArticle(326, 600, 400, 'Art', 'Inside the controversial new exhibit at the Modern Museum.', '', 'Elena Rostova', '12h ago', 'FEATURE'),
        getDummyArticle(327, 600, 400, 'Music', 'How AI is changing the landscape of pop music production.', '', 'Michael Chang', '13h ago', 'FEATURE'),
        getDummyArticle(344, 600, 400, 'Design', 'The architects fighting the glass skyscraper trend.', '', 'Jonathan Cross', '14h ago', 'FEATURE'),
        getDummyArticle(345, 600, 400, 'Theatre', 'A modern reimagining of Shakespeare sweeps the nation.', '', 'Sarah Jenkins', '15h ago', 'FEATURE'),
        getDummyArticle(346, 600, 400, 'Literature', 'The forgotten pulp sci-fi novels making a comeback.', '', 'Robert Hughes', '16h ago', 'FEATURE'),
      ]
    },
    {
      id: 'block-6',
      type: 'DOUBLE_BRIEFING_STACK',
      sectionTitle: 'Latest Wire',
      colSpan: 6,
      rowSpan: 1,
      articles: [
        getDummyArticle(329, 0, 0, 'Politics', 'Senators clash over proposed tax reforms.', '', '', '15h ago', 'HEADLINE_ONLY'),
        getDummyArticle(330, 0, 0, 'World', 'Protests erupt in capital over rising cost of living.', '', '', '16h ago', 'HEADLINE_ONLY'),
        getDummyArticle(331, 0, 0, 'Economy', 'Central bank hints at upcoming interest rate hikes.', '', '', '17h ago', 'HEADLINE_ONLY'),
        getDummyArticle(332, 0, 0, 'Science', 'Astronomers detect unusual signal from distant galaxy.', '', '', '18h ago', 'HEADLINE_ONLY'),
        getDummyArticle(333, 0, 0, 'Health', 'Flu cases spike unusually early this season.', '', '', '19h ago', 'HEADLINE_ONLY'),
        getDummyArticle(334, 0, 0, 'Tech', 'Startup unveils revolutionary solid-state battery.', '', '', '20h ago', 'HEADLINE_ONLY'),
        getDummyArticle(335, 0, 0, 'Sports', 'Star player out for season following injury.', '', '', '21h ago', 'HEADLINE_ONLY'),
        getDummyArticle(336, 0, 0, 'Cities', 'City council passes controversial zoning ordinance.', '', '', '22h ago', 'HEADLINE_ONLY'),
      ]
    }
  ]
};

import { getLatestArticles } from '@/lib/server/queries';
import { formatDistanceToNow } from 'date-fns';

export default async function Home() {
  const latestDbArticles = await getLatestArticles(20);
  
  // Map DB articles to UI Articles
  const realArticles: Article[] = latestDbArticles.map((doc, idx) => ({
    id: doc.$id,
    title: doc.title,
    summary: doc.summary,
    category: doc.category,
    author: doc.author,
    timePublished: formatDistanceToNow(new Date(doc.$createdAt), { addSuffix: true }),
    imageUrl: doc.imageUrl,
    displayMode: idx === 0 ? 'HERO' : (idx < 5 ? 'FEATURE' : 'LIST_ITEM') // Simple heuristic
  }));

  // Construct dynamic blocks. 
  // For the MVP, we will put the newest article as HERO, and the rest in a GRID.
  const dynamicBlocks: typeof currentEdition.blocks = [];
  
  if (realArticles.length > 0) {
      dynamicBlocks.push({
          id: 'real-hero',
          type: 'HERO_PACKAGE',
          colSpan: 12,
          articles: [realArticles[0], ...currentEdition.blocks[0].articles.slice(1)]
      });
      
      if (realArticles.length > 1) {
          dynamicBlocks.push({
              id: 'real-features',
              type: 'FEATURE_GRID',
              sectionTitle: 'Latest Syntheses',
              colSpan: 12,
              articles: realArticles.slice(1).map(a => ({...a, displayMode: 'FEATURE'}))
          });
      }
  } else {
      dynamicBlocks.push(currentEdition.blocks[0]);
  }
  
  // Append the rest of the dummy layout to fill the page
  dynamicBlocks.push(...currentEdition.blocks.slice(1));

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
