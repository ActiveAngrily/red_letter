import Markdown, { type Components } from 'react-markdown';
import type { Article } from '@/lib/types';
import { ImageFigure } from './ImageFigure';
import { safeUrl } from './shared';

// Match only top-level paragraphs. Leave headings, lists, quotes and code intact.
export default function Body({ article }: { article: Article }) {
  const components: Components = {
    p: ({ node, children }) => {
      const placement = article.inlineMedia?.find(
        (item) => item.afterParagraph === node?.properties['data-position'],
      );
      return (
        <>
          <p>{children}</p>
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
