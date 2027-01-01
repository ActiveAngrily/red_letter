import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import Icon from './Icons';

const key = 'red-letter:saved';
export function savedIds(): string[] {
  const ids = JSON.parse(localStorage.getItem(key) || '[]');
  return Array.isArray(ids)
    ? ids.filter((id) => typeof id === 'string' && /^[a-z0-9][a-z0-9_-]{0,127}$/i.test(id))
    : [];
}
const SavedContext = createContext<{ ids: string[] | null; error: boolean }>({ ids: null, error: false });
export function SavedProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<{ ids: string[] | null; error: boolean }>({ ids: null, error: false });
  useEffect(() => {
    function sync() {
      try {
        setState({ ids: savedIds(), error: false });
      } catch {
        setState({ ids: null, error: true });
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
  return <SavedContext.Provider value={state}>{children}</SavedContext.Provider>;
}
export function useSaved() {
  return useContext(SavedContext);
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
