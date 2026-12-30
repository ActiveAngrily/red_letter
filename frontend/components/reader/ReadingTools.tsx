import { useState } from 'react';
import Icon from '../Icons';
import { Save } from '../Save';

export default function ReadingTools({ id }: { id: string }) {
  const [status, set] = useState('');
  const canonical = () => window.location.href.split('#')[0];
  async function share() {
    const url = canonical();
    try {
      if (navigator.share) await navigator.share({ url, title: document.title });
      else {
        await navigator.clipboard.writeText(url);
        set('Link copied');
      }
    } catch (e) {
      if ((e as Error).name !== 'AbortError') set('Copy this link');
    }
  }
  return (
    <div className="reading-tools">
      <Save id={id} label />
      <button onClick={share}>
        <Icon name={status === 'Link copied' ? 'check' : 'share'} />
        <span aria-live="polite">{status || 'Share'}</span>
      </button>
      {status === 'Copy this link' && (
        <input
          type="text"
          aria-label="Story link"
          readOnly
          value={canonical()}
          onFocus={(e) => e.target.select()}
        />
      )}
    </div>
  );
}
