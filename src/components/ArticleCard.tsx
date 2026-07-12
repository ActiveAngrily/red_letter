import Link from 'next/link';
import Image from 'next/image';
import { Article } from '@/types/article';

interface ArticleCardProps {
  article: Article;
  className?: string;
}

export default function ArticleCard({ article, className = '' }: ArticleCardProps) {
  switch (article.displayMode) {
    case 'HERO':
      return (
        <article className={`flex flex-col items-center text-center ${className} px-3 py-4`}>
          <Link href={`/article/${article.id}`} className="group flex flex-col items-center w-full">
            <h2 className="font-headline font-black text-2xl md:text-3xl leading-[1.05] tracking-tight text-foreground group-hover:text-foreground/70 transition-colors mb-3">
              {article.title}
            </h2>
            {article.imageUrl && (
              <div className="w-full bg-gray-100 relative mb-3 overflow-hidden aspect-[2/1] md:aspect-[16/6]">
                <Image 
                  src={article.imageUrl} 
                  alt={article.title}
                  fill
                  className="object-cover group-hover:scale-[1.02] transition-transform duration-700" 
                />
              </div>
            )}
            {article.summary && (
              <p className="font-body text-xs text-foreground/80 leading-snug max-w-2xl mx-auto mb-2">
                {article.summary}
              </p>
            )}
            <div className="flex items-center justify-center space-x-2 font-sans text-[9px] font-bold uppercase tracking-widest text-foreground/60 w-full">
              <span>By {article.author}</span>
              <span>•</span>
              <span className="text-accent">{article.category}</span>
            </div>
          </Link>
        </article>
      );

    case 'FEATURE':
      return (
        <article className={`flex flex-col group ${className} p-3`}>
          {article.imageUrl && (
            <div className="w-full relative bg-gray-100 mb-2 overflow-hidden aspect-[2/1]">
              <Image 
                src={article.imageUrl} 
                alt={article.title} 
                fill
                className="object-cover group-hover:scale-[1.02] transition-transform duration-500" 
              />
            </div>
          )}
          <span className="font-sans text-[8px] font-bold uppercase tracking-widest text-accent mb-1">{article.category}</span>
          <Link href={`/article/${article.id}`}>
            <h3 className="font-headline font-black text-base md:text-lg leading-tight text-foreground group-hover:text-foreground/70 transition-colors mb-1.5">
              {article.title}
            </h3>
            {article.summary && (
              <p className="font-body text-[11px] text-foreground/80 leading-snug mb-1.5 line-clamp-2">{article.summary}</p>
            )}
            <span className="font-sans text-[9px] text-gray-500">By {article.author}</span>
          </Link>
        </article>
      );

    case 'LIST_ITEM':
      return (
        <article className={`flex flex-col group ${className} p-3`}>
          {article.imageUrl && (
            <div className="w-full relative mb-3 bg-gray-100 overflow-hidden aspect-[3/2]">
              <Image 
                src={article.imageUrl} 
                alt={article.title} 
                fill
                className="object-cover group-hover:scale-[1.02] transition-transform duration-500" 
              />
            </div>
          )}
          <div className="flex flex-col flex-1">
            <span className="font-sans text-[8px] font-bold uppercase tracking-widest text-accent mb-1">{article.category}</span>
            <Link href={`/article/${article.id}`}>
              <h4 className="font-headline font-bold text-sm leading-snug text-foreground group-hover:text-foreground/70 transition-colors mb-1.5">
                {article.title}
              </h4>
            </Link>
            <span className="font-sans text-[9px] text-gray-500">{article.timePublished}</span>
          </div>
        </article>
      );

    case 'COMPACT_LIST_ITEM':
      return (
        <article className={`flex flex-col group ${className} p-2`}>
          <span className="font-sans text-[7px] font-bold uppercase tracking-widest text-accent mb-0.5">{article.category}</span>
          <Link href={`/article/${article.id}`}>
            <h4 className="font-headline font-bold text-xs leading-tight text-foreground group-hover:text-foreground/70 transition-colors mb-0.5">
              {article.title}
            </h4>
          </Link>
          <span className="font-sans text-[8px] text-gray-500">{article.timePublished}</span>
        </article>
      );

    case 'OP_ED':
      return (
        <article className={`group ${className} p-3`}>
          <Link href={`/article/${article.id}`} className="block">
            <h4 className="font-headline font-bold text-base italic leading-tight text-foreground group-hover:text-foreground/70 transition-colors mb-1">
              {article.title}
            </h4>
            <p className="font-sans font-bold text-[10px] text-accent uppercase tracking-wider">— {article.author}</p>
          </Link>
        </article>
      );

    case 'HEADLINE_ONLY':
    default:
      return (
        <article className={`flex flex-col group ${className} p-2.5`}>
          <span className="font-sans text-[8px] font-bold uppercase tracking-widest text-accent mb-1">
            {article.category}
          </span>
          <Link href={`/article/${article.id}`} className="block">
            <h3 className="font-headline font-bold text-sm leading-tight text-foreground group-hover:text-foreground/70 transition-colors mb-1">
              {article.title}
            </h3>
          </Link>
          <span className="font-sans text-[9px] text-gray-500">{article.timePublished}</span>
        </article>
      );
  }
}

