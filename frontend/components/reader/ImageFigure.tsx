import { useState } from 'react';
import { photoSources, safeMediaPath } from '@/lib/media';
import type { Image } from '@/lib/types';
import { ImageCredit } from './ImageCredit';

export function ImageFigure({ image, priority = false }: { image?: Image | null; priority?: boolean }) {
  const [failed, setFailed] = useState('');
  const url = safeMediaPath(image?.url);
  if (!image || !url || url === failed) return null;
  return (
    <figure className={priority ? 'article-figure primary-photo' : 'article-figure'}>
      <img
        src={url}
        srcSet={photoSources(url)}
        sizes="(max-width: 820px) 100vw, (max-width: 1150px) 67vw, 780px"
        alt={image.alt}
        loading={priority ? 'eager' : 'lazy'}
        fetchPriority={priority ? 'high' : 'auto'}
        onError={() => setFailed(url)}
      />
      {(image.caption || image.alt || image.credit) && (
        <figcaption>
          {image.caption || image.alt}
          {image.credit && <span className="image-credit"><ImageCredit credit={image.credit} /></span>}
        </figcaption>
      )}
    </figure>
  );
}
