import { useEffect, useState } from 'react';
import Icon from './Icons';

const key = 'red-letter:saved';
export function savedIds(): string[] {
  const ids = JSON.parse(localStorage.getItem(key) || '[]');
  return Array.isArray(ids)
    ? ids.filter((id) => typeof id === 'string' && /^[a-z0-9_-]{1,128}$/i.test(id))
    : [];
}
export function useSaved() {
  const [ids, set] = useState<string[] | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    function sync() {
      try {
        set(savedIds());
      } catch {
        setError(true);
      }
    }
    sync();
    window.addEventListener('storage', sync);
    window.addEventListener('saved-change', sync);
    return () => {
      window.removeEventListener('storage', sync);
      window.removeEventListener('saved-change', sync);
    };
  }, []);
  return { ids, error };
}
export function Save({ id, label = false }: { id: string; label?: boolean }) {
  const { ids, error } = useSaved();
  const [failed, fail] = useState(false);
  const saved = !!ids?.includes(id);
  const action = saved ? 'Remove from saved stories' : 'Save story';
  function toggle() {
    try {
      const current = savedIds();
      const next = current.includes(id) ? current.filter((x) => x !== id) : [id, ...current];
      localStorage.setItem(key, JSON.stringify(next));
      window.dispatchEvent(new Event('saved-change'));
    } catch {
      fail(true);
    }
  }
  if (error || failed) return <small role="status">Saving unavailable</small>;
  return (
    <button
      className="save"
      type="button"
      aria-label={action}
      title={action}
      aria-pressed={saved}
      onClick={toggle}
    >
      <Icon name="bookmark" fill={saved} />
      {label && (saved ? 'Saved' : 'Save')}
    </button>
  );
}
