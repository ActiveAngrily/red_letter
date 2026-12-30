import { safeMediaPath } from '@/lib/media';

export const dynamic = 'force-dynamic';

export async function GET(request: Request) {
  const { pathname, search } = new URL(request.url);
  const path = safeMediaPath(pathname + search);
  const headers = { 'Cache-Control': 'private, no-store', 'X-Content-Type-Options': 'nosniff' };
  if (!path?.startsWith('/v1/media/')) return new Response(null, { status: 404, headers });
  try {
    const upstream = await fetch(new URL(path, process.env.READER_API_URL || 'http://127.0.0.1:8080'), {
      redirect: 'error',
      cache: 'no-store',
      signal: AbortSignal.timeout(10000),
    });
    if (upstream.status === 200 && upstream.headers.get('content-type') === 'image/jpeg')
      return new Response(upstream.body, { headers: { ...headers, 'Content-Type': 'image/jpeg' } });
    return new Response(null, { status: upstream.status === 404 ? 404 : 502, headers });
  } catch {
    return new Response(null, { status: 503, headers });
  }
}
