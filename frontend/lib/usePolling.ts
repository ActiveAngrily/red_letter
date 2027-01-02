import { useEffect, useEffectEvent } from 'react';

export function usePolling(
  path: string | null,
  onResponse: (response: Response, signal: AbortSignal) => Promise<void>,
  onTick?: () => void,
) {
  const receive = useEffectEvent(onResponse);
  const tick = useEffectEvent(() => onTick?.());

  useEffect(() => {
    if (!path) return;
    const url = path;
    let controller: AbortController | undefined;
    let cancelled = false;

    async function refresh() {
      if (document.hidden || (controller && !controller.signal.aborted)) return;
      const request = new AbortController();
      controller = request;
      const timeout = window.setTimeout(() => request.abort(), 10_000);
      try {
        const response = await fetch(url, { cache: 'no-store', signal: request.signal });
        if (!request.signal.aborted) await receive(response, request.signal);
      } catch {
        // Keep the last successful data during an outage.
      } finally {
        clearTimeout(timeout);
        if (controller === request) {
          controller = undefined;
          if (!cancelled) tick();
        }
      }
    }

    function onVisibilityChange() {
      if (document.hidden) controller?.abort();
      else void refresh();
    }

    const timer = window.setInterval(() => {
      tick();
      void refresh();
    }, 60_000);
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => {
      cancelled = true;
      controller?.abort();
      clearInterval(timer);
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [path]);
}
