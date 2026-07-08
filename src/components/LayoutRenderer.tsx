import React from 'react';
import Link from 'next/link';
import Image from 'next/image';
import HeroArticle from './HeroArticle';

interface LayoutData {
  heroArticleId: string;
  sections: SectionData[];
}

interface SectionData {
  name: string;
  style: string;
  articles: { id: string; treatment: string }[];
  treatment?: string;
  tagline?: string;
}

interface LayoutRendererProps {
  layout: LayoutData;
  articlesMap: Record<string, any>;
}

export default function LayoutRenderer({ layout, articlesMap }: LayoutRendererProps) {
  const heroArticle = articlesMap[layout.heroArticleId] || null;

  return (
    <div className="flex flex-col gap-12">
      {/* Hero Section */}
      {heroArticle && (
        <section className="border-b border-border pb-8">
          <HeroArticle article={heroArticle} />
        </section>
      )}

      {/* Dynamic Sections */}
      {layout.sections.map((section, idx) => {
        const sectionArticles = section.articles
          .map((a) => ({ ...articlesMap[a.id], treatment: a.treatment }))
          .filter((a) => a && a.title); // filter out missing articles

        if (sectionArticles.length === 0) return null;

        const sectionId = section.name.toLowerCase().replace(/[^a-z0-9]+/g, '-');

        const isSectionBreaking = section.treatment === 'breaking';
        const isSectionFeatured = section.treatment === 'featured';

        return (
          <section
            key={idx}
            id={sectionId}
            className={`border-b border-border pb-12 pt-4 scroll-mt-24 ${
              isSectionBreaking ? 'border-t-4 border-t-red-600 pt-6' : ''
            } ${
              isSectionFeatured ? 'shadow-lg bg-gray-50 dark:bg-gray-900/50 p-6 border border-border rounded-lg' : ''
            }`}
          >
            <div className="flex flex-col mb-6">
              <h2 className="font-headline font-black text-2xl uppercase tracking-wider text-foreground">
                {section.name}
              </h2>
              {section.tagline && (
                <p className="text-sm text-gray-500 font-sans mt-1 max-w-full break-words">
                  {section.tagline}
                </p>
              )}
            </div>
            
            <SectionRenderer style={section.style} articles={sectionArticles} />
          </section>
        );
      })}
    </div>
  );
}

function SectionRenderer({ style, articles }: { style: string; articles: any[] }) {
  switch (style) {
    case 'hero':
      return (
        <div className="grid grid-cols-1 gap-8">
          {articles.map((a) => (
             <HeroArticle key={a.$id} article={a} />
          ))}
        </div>
      );
    case 'feature-grid':
      return (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-8">
          {articles.map((a) => (
            <ArticleCard key={a.$id} article={a} />
          ))}
        </div>
      );
    case 'two-column':
      return (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-8 lg:gap-12">
          {articles.map((a) => (
            <ArticleCard key={a.$id} article={a} size="large" />
          ))}
        </div>
      );
    case 'compact-list':
      return (
        <ol className="grid grid-cols-1 lg:grid-cols-2 gap-x-8 gap-y-4 list-decimal pl-5">
          {articles.map((a) => (
            <li key={a.$id} className="list-item">
              <CompactArticleCard article={a} />
            </li>
          ))}
        </ol>
      );
    default:
      // Fallback to feature-grid
      return (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-8">
          {articles.map((a) => (
            <ArticleCard key={a.$id} article={a} />
          ))}
        </div>
      );
  }
}

function ArticleCard({ article, size = "normal" }: { article: any, size?: "normal" | "large" }) {
  const imageUrl = article.imageUrl || "https://images.unsplash.com/photo-1504711434969-e33886168f5c?q=80&w=2070&auto=format&fit=crop";
  const isBreaking = article.treatment === 'breaking';
  const isFeatured = article.treatment === 'featured';

  return (
    <article className={`flex flex-col group ${isFeatured ? 'bg-gray-50 dark:bg-gray-900 p-4 border border-border' : ''}`}>
      <Link href={`/article/${article.$id}`} className="block w-full mb-3">
        <div className={`relative w-full overflow-hidden bg-gray-100 dark:bg-gray-800 ${size === "large" ? "aspect-video" : "aspect-[3/2]"}`}>
          <Image
            src={imageUrl}
            alt={article.title}
            fill
            className="object-cover transition-transform duration-500 group-hover:scale-105"
            sizes="(max-width: 768px) 100vw, (max-width: 1200px) 50vw, 33vw"
          />
          {isBreaking && (
            <div className="absolute top-2 left-2 bg-red-600 text-white text-[10px] font-bold uppercase tracking-widest px-2 py-1">
              Breaking
            </div>
          )}
        </div>
      </Link>

      <div className="flex flex-col flex-1">
        <span className={`font-bold text-[10px] uppercase tracking-widest mb-2 block ${isBreaking ? 'text-red-600' : 'text-accent'}`}>
          {article.category || 'News'}
        </span>
        <Link href={`/article/${article.$id}`}>
          <h3 className={`font-headline font-bold leading-tight mb-2 text-foreground hover:text-gray-600 dark:hover:text-gray-300 transition-colors ${size === "large" ? "text-2xl" : "text-xl"} ${isBreaking ? 'text-red-700 dark:text-red-500' : ''}`}>
            {article.title}
          </h3>
        </Link>
        {article.summary && (
          <p className="font-body text-sm text-gray-700 dark:text-gray-400 mb-4 line-clamp-3">
            {article.summary}
          </p>
        )}
        <div className="mt-auto pt-4 border-t border-border flex items-center justify-between text-[10px] uppercase tracking-wider text-gray-500">
           <span>{new Date(article.publishedAt).toLocaleDateString()}</span>
        </div>
      </div>
    </article>
  );
}

function CompactArticleCard({ article }: { article: any }) {
  const isBreaking = article.treatment === 'breaking';

  return (
    <article className="flex flex-col sm:flex-row py-3 border-b border-border group last:border-0">
      <div className="flex flex-col flex-1 sm:pr-4">
        <span className={`font-bold text-[9px] uppercase tracking-widest mb-1 block ${isBreaking ? 'text-red-600' : 'text-accent'}`}>
          {isBreaking && <span className="mr-1">🔴</span>}
          {article.category || 'News'}
        </span>
        <Link href={`/article/${article.$id}`}>
          <h3 className={`font-headline font-bold text-base leading-snug mb-1 text-foreground hover:text-gray-600 dark:hover:text-gray-300 transition-colors ${isBreaking ? 'text-red-700 dark:text-red-500' : ''}`}>
            {article.title}
          </h3>
        </Link>
        <span className="text-[10px] text-gray-400 mt-1">{new Date(article.publishedAt).toLocaleDateString()}</span>
      </div>
    </article>
  );
}
