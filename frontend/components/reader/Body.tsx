import Markdown, { type Components } from 'react-markdown';
import type { Article } from '@/lib/types';
import { ImageFigure } from './ImageFigure';
import { safeUrl } from './shared';

// Match only top-level paragraphs. Leave headings, lists, quotes and code intact.
export default function Body({ article }: { article: Article }) {
  const components: Components = {
    p: ({ node, children }) => {
      const index = node?.properties['data-position'];
      const placement = article.inlineMedia?.find(
        (item) => item.afterParagraph === index,
      );
      const citations = article.paragraphCitations?.find((item) => item.paragraph === index);
      return (
        <>
          <p>
            {children}
            {citations && (
              <sup className="inline-citations">
                {citations.sourceIds.map((id) => {
                  const position = article.sources.findIndex((source) => source.id === id);
                  if (position < 0) return null;
                  return (
                    <a key={id} href={`#article-sources-${id}`} aria-label={`Source ${position + 1}, ${article.sources[position].publisher}`}>
                      {`[${position + 1}]`}
                    </a>
                  );
                })}
              </sup>
            )}
          </p>
          {placement && <ImageFigure image={placement.image} />}
        </>
      );
    },
    img: () => null,
    a: ({ href, children }) => {
      const url = safeUrl(href);
      return url ? <a href={url}>{children}</a> : <>{children}</>;
    },
  };
  return (
    <div className="article-body">
      <Markdown
        skipHtml
        urlTransform={(url) => safeUrl(url) || ''}
        components={components}
        rehypePlugins={[
          () => (tree) => {
            // Compute placements before React renders, so rerenders cannot increment a paragraph counter.
            let index = 0;
            for (const node of tree.children) {
              if (node.type === 'element' && node.tagName === 'p')
                node.properties['data-position'] = ++index;
            }
          },
        ]}
      >
        {article.bodyMarkdown}
      </Markdown>
    </div>
  );
}
