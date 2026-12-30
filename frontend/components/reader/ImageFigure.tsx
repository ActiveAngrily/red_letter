import { useState } from 'react';
import { safeMediaPath } from '@/lib/media';
import type { Image } from '@/lib/types';

export function ImageFigure({ image, priority = false }: { image?: Image | null; priority?: boolean }) {
  const [failed, setFailed] = useState('');
  const url = safeMediaPath(image?.url);
  if (!image || !url || url === failed) return null;
  return (
    <figure>
      <img
        src={url}
        alt={image.alt}
        loading={priority ? 'eager' : 'lazy'}
        fetchPriority={priority ? 'high' : 'auto'}
        onError={() => setFailed(url)}
      />
      {(image.caption || image.credit) && (
        <figcaption>
          {image.caption} {image.credit && <span>{image.credit}</span>}
        </figcaption>
      )}
    </figure>
  );
}
