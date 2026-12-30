import sharp from 'sharp';
import { photoWidths, safeMediaPath } from '@/lib/media';

export const dynamic = 'force-dynamic';

export async function GET(request: Request) {
  const { pathname, search } = new URL(request.url);
  const width = photoWidths.find((size) => search.endsWith('&w=' + size));
  const path = safeMediaPath(pathname + (width ? search.slice(0, search.lastIndexOf('&')) : search));
  const headers = { 'Cache-Control': 'private, no-store', 'X-Content-Type-Options': 'nosniff' };
  if (!path?.startsWith('/v1/media/')) return new Response(null, { status: 404, headers });
  try {
    const upstream = await fetch(new URL(path, process.env.READER_API_URL || 'http://127.0.0.1:8080'), {
      redirect: 'error',
      cache: 'no-store',
      signal: AbortSignal.timeout(10000),
    });
    if (upstream.status !== 200 || upstream.headers.get('content-type') !== 'image/jpeg')
      return new Response(null, { status: upstream.status === 404 ? 404 : 502, headers });
    if (!width)
      return new Response(upstream.body, { headers: { ...headers, 'Content-Type': 'image/jpeg' } });

    // Validate the original asset/candidate pair on every request so withdrawals
    // apply to thumbnails immediately, including those already seen by a reader.
    const bytes = await sharp(await upstream.arrayBuffer(), { limitInputPixels: 20_000_000 })
      .resize({ width, withoutEnlargement: true })
      .webp({ quality: 80, effort: 3 })
      .toBuffer();
    return new Response(new Uint8Array(bytes), { headers: { ...headers, 'Content-Type': 'image/webp' } });
  } catch {
    return new Response(null, { status: 503, headers });
  }
}
