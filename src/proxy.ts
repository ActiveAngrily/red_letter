import { NextResponse } from 'next/server';
import type { NextRequest } from 'next/server';

// Add paths that require authentication here
const protectedPaths = ['/profile', '/saved-articles'];
const authPaths = ['/auth/login', '/auth/signup'];

export function proxy(request: NextRequest) {
  const session = request.cookies.get('session');
  const path = request.nextUrl.pathname;

  const isProtectedPath = protectedPaths.some(p => path.startsWith(p));
  const isAuthPath = authPaths.some(p => path.startsWith(p));

  // If trying to access protected route without session, redirect to login
  if (isProtectedPath && !session) {
    const url = new URL('/auth/login', request.url);
    // Optionally pass the original URL as a redirect parameter
    url.searchParams.set('redirect', path);
    return NextResponse.redirect(url);
  }

  // If trying to access login/signup while already logged in, redirect to home
  if (isAuthPath && session) {
    return NextResponse.redirect(new URL('/', request.url));
  }

  return NextResponse.next();
}

// See "Matching Paths" below to learn more
export const config = {
  matcher: [
    /*
     * Match all request paths except for the ones starting with:
     * - api (API routes)
     * - _next/static (static files)
     * - _next/image (image optimization files)
     * - favicon.ico, sitemap.xml, robots.txt (metadata files)
     */
    '/((?!api|_next/static|_next/image|favicon.ico|sitemap.xml|robots.txt).*)',
  ],
};
