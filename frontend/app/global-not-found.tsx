import './globals.css';
import MissingStoryPage from '@/components/MissingStoryPage';

export const metadata = { title: 'Page not found | Red Letter', icons: { icon: '/icon.svg' } };

export default function GlobalNotFound() {
  return (
    <html lang="en">
      <body>
        <div className="container">
          <header className="header compact missing-header">
            <a href="/" className="brand">
              <img src="/wordmark.svg" width="240" height="46" alt="Red Letter home" />
            </a>
          </header>
          <MissingStoryPage />
        </div>
      </body>
    </html>
  );
}
