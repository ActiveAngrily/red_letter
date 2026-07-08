import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';

interface MarkdownRendererProps {
  content: string;
}

export default function MarkdownRenderer({ content }: MarkdownRendererProps) {
  return (
    <div className="prose max-w-none article-body">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          p: ({ node, ...props }) => <p className="font-body text-[18px] md:text-[20px] leading-[1.8] text-foreground mb-6" {...props} />,
          h2: ({ node, ...props }) => <h2 className="font-headline font-bold text-2xl md:text-3xl mt-12 mb-4 text-foreground" {...props} />,
          h3: ({ node, ...props }) => <h3 className="font-headline font-bold text-xl md:text-2xl mt-8 mb-4 text-foreground" {...props} />,
          blockquote: ({ node, ...props }) => (
            <blockquote className="my-10 pl-6 border-l-4 border-foreground/20 italic font-headline text-2xl md:text-[32px] text-foreground/80 leading-[1.4] py-2 md:-ml-8" {...props} />
          ),
          ul: ({ node, ...props }) => <ul className="list-disc list-outside font-body text-[18px] md:text-[20px] leading-[1.8] text-foreground mb-6 ml-6 space-y-2" {...props} />,
          ol: ({ node, ...props }) => <ol className="list-decimal list-outside font-body text-[18px] md:text-[20px] leading-[1.8] text-foreground mb-6 ml-6 space-y-2" {...props} />,
          li: ({ node, ...props }) => <li className="pl-2" {...props} />,
          a: ({ node, ...props }) => <a className="underline decoration-1 underline-offset-4 decoration-accent hover:text-accent transition-colors" {...props} />,
          img: ({ node, ...props }) => (
            <figure className="my-10 w-full flex flex-col items-center">
              <div className="border border-border bg-gray-50 w-full overflow-hidden">
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img className="w-full h-auto object-cover" {...props} />
              </div>
              {props.alt && <figcaption className="font-sans font-bold text-[10px] md:text-xs text-foreground/60 mt-2 uppercase tracking-widest w-full text-right">{props.alt}</figcaption>}
            </figure>
          ),
          strong: ({ node, ...props }) => <strong className="font-bold" {...props} />,
          em: ({ node, ...props }) => <em className="italic" {...props} />,
        }}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
}
