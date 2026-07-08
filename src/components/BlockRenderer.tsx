import { LayoutBlock } from '@/types/article';
import ArticleCard from './ArticleCard';

function HeroPackage({ block }: { block: LayoutBlock }) {
  const heroArticle = block.articles[0];
  const sideArticles = block.articles.slice(1, 4);

  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-background shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-[1px] bg-border flex-1">
        <div className="lg:col-span-8 bg-background flex flex-col h-full">
          {heroArticle && <ArticleCard article={heroArticle} className="h-full justify-center" />}
        </div>
        
        <div className="lg:col-span-4 bg-background flex flex-col gap-[1px] bg-border h-full">
          {sideArticles.map((art) => (
            <div key={art.id} className="bg-background flex-1 flex flex-col justify-center">
              <ArticleCard article={art} />
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}

function BriefingStack({ block }: { block: LayoutBlock }) {
  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-background shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-[1px] bg-border flex-1">
        {block.articles.map((art) => (
          <div key={art.id} className="bg-background flex flex-col">
            <ArticleCard article={art} />
          </div>
        ))}
      </div>
    </section>
  );
}

function DoubleBriefingStack({ block }: { block: LayoutBlock }) {
  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-background shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className="p-4 md:p-6 columns-1 md:columns-2 lg:columns-3 gap-6 md:gap-8 flex-1">
        {block.articles.map((art) => (
          <div key={art.id} className="break-inside-avoid mb-6">
            <ArticleCard article={art} className="!p-0" />
          </div>
        ))}
      </div>
    </section>
  );
}

function FeatureGrid({ block }: { block: LayoutBlock }) {
  const cols = block.articles.length % 3 === 0 ? 'lg:grid-cols-3' : 'lg:grid-cols-4';
  
  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-background shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className={`grid grid-cols-1 md:grid-cols-2 ${cols} gap-[1px] bg-border flex-1`}>
        {block.articles.map((art) => (
          <div key={art.id} className="bg-background flex flex-col">
            <ArticleCard article={art} />
          </div>
        ))}
      </div>
    </section>
  );
}

function DoubleFeatureGrid({ block }: { block: LayoutBlock }) {
  const chunks = [];
  for (let i = 0; i < block.articles.length; i += 2) {
    chunks.push(block.articles.slice(i, i + 2));
  }
  const cols = chunks.length % 3 === 0 ? 'lg:grid-cols-3' : 'lg:grid-cols-4';

  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-background shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className={`grid grid-cols-1 md:grid-cols-2 ${cols} gap-[1px] bg-border flex-1`}>
        {chunks.map((pair, idx) => (
          <div key={idx} className="flex flex-col gap-[1px] bg-border">
            {pair.map(art => (
              <div key={art.id} className="bg-background flex flex-col flex-1">
                <ArticleCard article={art} />
              </div>
            ))}
          </div>
        ))}
      </div>
    </section>
  );
}

function OpinionColumn({ block }: { block: LayoutBlock }) {
  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-4 py-2 border-b border-border bg-gray-50 dark:bg-[#161616] shrink-0">
          <h2 className="font-headline font-black text-xl tracking-tight text-foreground italic">{block.sectionTitle}</h2>
        </div>
      )}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-[1px] bg-border flex-1">
        {block.articles.map((art) => (
          <div key={art.id} className="bg-gray-50 dark:bg-[#161616] flex flex-col">
            <ArticleCard article={art} />
          </div>
        ))}
      </div>
    </section>
  );
}

function CompactStack({ block }: { block: LayoutBlock }) {
  return (
    <section className="bg-background h-full flex flex-col">
      {block.sectionTitle && (
        <div className="flex items-center px-3 py-1.5 border-b border-border bg-gray-50 dark:bg-[#161616] shrink-0">
          <h2 className="font-headline font-bold text-sm tracking-widest uppercase text-foreground">{block.sectionTitle}</h2>
        </div>
      )}
      <div className="flex flex-col gap-[1px] bg-border flex-1">
        {block.articles.map((art) => (
          <div key={art.id} className="bg-background flex flex-col">
            <ArticleCard article={art} />
          </div>
        ))}
      </div>
    </section>
  );
}

export default function BlockRenderer({ block }: { block: LayoutBlock }) {
  let renderedBlock = null;

  switch (block.type) {
    case 'HERO_PACKAGE':
      renderedBlock = <HeroPackage block={block} />;
      break;
    case 'BRIEFING_STACK':
      renderedBlock = <BriefingStack block={block} />;
      break;
    case 'DOUBLE_BRIEFING_STACK':
      renderedBlock = <DoubleBriefingStack block={block} />;
      break;
    case 'FEATURE_GRID':
      renderedBlock = <FeatureGrid block={block} />;
      break;
    case 'DOUBLE_FEATURE_GRID':
      renderedBlock = <DoubleFeatureGrid block={block} />;
      break;
    case 'OPINION_COLUMN':
      renderedBlock = <OpinionColumn block={block} />;
      break;
    case 'COMPACT_STACK':
      renderedBlock = <CompactStack block={block} />;
      break;
    default:
      return null;
  }

  // Force full width on mobile, and apply the dynamic span on larger screens using a css variable strategy 
  // or inline styles. We'll use inline styles since they don't get purged by Tailwind.
  // Note: mobile by default in Tailwind is block-level, but in a CSS grid it will span exactly what we tell it.
  // Since we want responsive design (1 col on mobile, 12 on desktop), we will apply the span *only* on large screens
  // by using a custom Tailwind class or relying on the parent grid definition.
  // Actually, the parent is `grid-cols-1 lg:grid-cols-12`.
  // The simplest way to handle this responsively in inline styles without writing complex media queries 
  // is to use a CSS variable and a Tailwind arbitrary value: `lg:col-[var(--col-span)]` 
  
  const spanStyles = {
    '--col-span': `span ${block.colSpan || 12} / span ${block.colSpan || 12}`,
    '--row-span': `span ${block.rowSpan || 1} / span ${block.rowSpan || 1}`,
  } as React.CSSProperties;

  return (
    <div 
      style={spanStyles} 
      className="lg:[grid-column:var(--col-span)] lg:[grid-row:var(--row-span)] bg-background flex flex-col h-full"
    >
      {renderedBlock}
    </div>
  );
}
