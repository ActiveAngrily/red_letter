import { getArticleById } from '@/lib/server/queries';
import { notFound } from 'next/navigation';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import Link from 'next/link';

export default async function ArticlePage({ params }: { params: Promise<{ id: string }> }) {
    const { id } = await params;
    const article = await getArticleById(id);

    if (!article) {
        notFound();
    }

    const publishDate = new Date(article.$createdAt).toLocaleDateString('en-US', {
        weekday: 'long',
        year: 'numeric',
        month: 'long',
        day: 'numeric',
        hour: 'numeric',
        minute: 'numeric'
    });

    return (
        <main className="w-full bg-background min-h-screen pt-24 pb-32">
            <article className="max-w-5xl mx-auto px-4 md:px-8">
                
                {/* Header */}
                <header className="mb-12 border-b-4 border-foreground pb-8">
                    <div className="flex items-center space-x-2 text-accent font-sans font-bold text-xs uppercase tracking-widest mb-6">
                        <span>{article.category || 'News'}</span>
                    </div>
                    
                    <h1 className="font-headline font-black text-5xl md:text-7xl leading-[1.05] mb-6 text-foreground tracking-tight">
                        {article.title}
                    </h1>
                    
                    <p className="font-sans text-xl md:text-2xl text-gray-500 mb-8 leading-relaxed">
                        {article.summary}
                    </p>

                    <div className="flex flex-col md:flex-row md:items-center md:justify-between font-sans text-sm text-gray-500 border-t border-gray-200 dark:border-gray-800 pt-6">
                        <div className="mb-4 md:mb-0">
                            By <span className="font-bold text-foreground">{article.author}</span>
                        </div>
                        <time dateTime={article.$createdAt}>{publishDate}</time>
                    </div>
                </header>

                {/* Hero Image if exists */}
                {article.imageUrl && (
                    <figure className="mb-12">
                        <img 
                            src={article.imageUrl} 
                            alt={article.title} 
                            className="w-full h-auto aspect-video object-cover"
                        />
                        <figcaption className="text-right text-xs text-gray-400 mt-2 font-sans italic">
                            Composite / Representative Image
                        </figcaption>
                    </figure>
                )}

                <div className="lg:flex lg:space-x-16 mt-16">
                    {/* Markdown Content */}
                    <div className="lg:w-[70%] prose prose-xl dark:prose-invert prose-headings:font-headline prose-h2:text-3xl prose-h2:mt-12 prose-h2:mb-6 prose-p:font-body prose-p:text-xl prose-p:leading-relaxed prose-a:text-accent hover:prose-a:text-accent/80 prose-li:font-body max-w-none first-letter:text-7xl first-letter:float-left first-letter:mr-4 first-letter:mt-2 first-letter:font-headline first-letter:font-black">
                        <ReactMarkdown 
                            remarkPlugins={[remarkGfm]}
                            components={{
                                img: ({node, ...props}) => (
                                    <figure className="my-10 mx-auto w-full max-w-4xl">
                                        <img {...props} className="w-full h-auto object-cover border border-border" />
                                        {props.alt && (
                                            <figcaption className="text-center text-xs md:text-sm text-gray-500 mt-4 font-sans italic px-4 border-l-2 border-accent/50 ml-4 inline-block text-left">
                                                {props.alt}
                                            </figcaption>
                                        )}
                                    </figure>
                                )
                            }}
                        >
                            {article.markdownContent}
                        </ReactMarkdown>
                    </div>

                    {/* Sources Sidebar */}
                    <aside className="lg:w-[30%] mt-16 lg:mt-0">
                        <div className="sticky top-24 bg-gray-50 dark:bg-[#111] p-6 border-l-4 border-accent">
                            <h3 className="font-sans font-bold text-xs uppercase tracking-widest text-gray-500 mb-4">
                                Source Transparency
                            </h3>
                            <p className="font-sans text-xs text-gray-600 dark:text-gray-400 mb-6 leading-relaxed">
                                This article was autonomously synthesized by comparing facts from the following publications. Ideological bias has been computationally removed.
                            </p>
                            <ul className="space-y-4">
                                {article.sources?.map((sourceUrl, idx) => {
                                    let domain = 'Source';
                                    try { domain = new URL(sourceUrl).hostname.replace('www.', ''); } catch(e){}
                                    return (
                                        <li key={idx} className="font-sans text-xs truncate">
                                            <a href={sourceUrl} target="_blank" rel="noopener noreferrer" className="text-accent hover:underline flex flex-col">
                                                <span className="font-bold uppercase tracking-wider text-foreground mb-1">{domain}</span>
                                                <span className="text-gray-500 truncate">{sourceUrl}</span>
                                            </a>
                                        </li>
                                    );
                                })}
                            </ul>
                        </div>
                    </aside>
                </div>
            </article>
        </main>
    );
}
