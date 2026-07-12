
import { getLoggedInUser } from '../auth/actions';
import { redirect } from 'next/navigation';
import { ProfileSidebar } from './ProfileSidebar';

export default async function ProfilePage() {
  const account = await getLoggedInUser();

  if (!account) {
    redirect('/auth/login');
  }

  const date = new Date(account.$createdAt);
  const memberSince = date.toLocaleDateString('en-US', { month: 'long', year: 'numeric' });

  const user = {
    name: account.name || 'Anonymous',
    email: account.email,
    memberSince,
  };

  return (
    <div className="min-h-[70vh] bg-gray-50 dark:bg-[#050505] py-12 md:py-24">
      <div className="max-w-3xl mx-auto px-4 md:px-8">
        <h1 className="font-headline font-black text-4xl md:text-5xl mb-12 tracking-tight text-foreground">
          Your Dashboard
        </h1>

        <div className="space-y-8">
          <ProfileSidebar user={user} />

          <div className="bg-background border border-border p-6 shadow-sm">
            <h2 className="text-xs font-bold uppercase tracking-widest text-gray-500 mb-6 border-b border-border pb-2">Contribute</h2>
            <div className="space-y-4 font-sans">
              <div className="flex items-center justify-between">
                <span className="font-bold text-foreground">Open Source</span>
                <span className="bg-foreground text-background text-xs font-bold px-2 py-1 uppercase tracking-wider">GitHub</span>
              </div>
              <p className="text-sm text-gray-500">
                The Red Letter Project is open-source. We don&apos;t want your money, we want your code. Contribute to our mission of objective, AI-curated journalism.
              </p>
              <a 
                href="https://github.com/ActiveAngrily/red_letter" 
                target="_blank" 
                rel="noopener noreferrer"
                className="block text-center w-full mt-4 bg-transparent border border-border text-foreground py-2 text-sm font-bold uppercase tracking-wider hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors cursor-pointer"
              >
                View Repository
              </a>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
