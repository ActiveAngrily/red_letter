import Image from 'next/image';
import Link from 'next/link';

export default function HeroArticle({ article }: { article: any | null }) {
  if (!article) {
    return (
      <article className="flex flex-col pb-8">
        <div className="w-full flex flex-col justify-center items-center py-24 text-gray-500">
          <p>No breaking news available at the moment.</p>
        </div>
      </article>
    );
  }

  const imageUrl = article.imageUrl || "https://images.unsplash.com/photo-1504711434969-e33886168f5c?q=80&w=2070&auto=format&fit=crop";

  return (
    <article className="flex flex-col group border-b-2 md:border-b-0 border-border pb-6">
      {/* Image first — WaPo style */}
      <Link href={`/article/${article.$id}`} className="block w-full mb-4">
        <div className="relative w-full aspect-[3/2] bg-gray-100 dark:bg-gray-800 overflow-hidden">
          <Image
            src={imageUrl}
            alt={article.title}
            fill
            className="object-cover transition-transform duration-700 group-hover:scale-105"
            priority
            sizes="(max-width: 1024px) 100vw, 66vw"
          />
        </div>
      </Link>

      {/* Category + Headline + Summary below the image */}
      <span className="text-accent font-bold text-[10px] uppercase tracking-widest mb-2 block">
        {article.category || 'Breaking News'}
      </span>

      <Link href={`/article/${article.$id}`}>
        <h1 className="font-headline font-extrabold text-3xl md:text-4xl lg:text-5xl leading-[1.08] mb-3 text-foreground hover:text-gray-600 dark:hover:text-gray-300 cursor-pointer transition-colors tracking-tight">
          {article.title}
        </h1>
      </Link>

      {article.summary && (
        <p className="font-body text-base md:text-lg leading-relaxed text-gray-700 dark:text-gray-300 mb-3 line-clamp-3">
          {article.summary}
        </p>
      )}

      <div className="flex items-center space-x-3 text-[10px] font-sans text-gray-500 uppercase tracking-wide border-t border-border pt-3 mt-auto">
        <span className="font-bold text-foreground">AI Aggregated</span>
        <span className="text-gray-300 dark:text-gray-700">|</span>
        <span>{new Date(article.publishedAt).toLocaleDateString()}</span>
      </div>
    </article>
  );
}
