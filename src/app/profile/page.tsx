import Link from 'next/link';

export default function ProfilePage() {
  // Mock Data
  const user = {
    name: 'Active Mac',
    email: 'reader@theredletter.com',
    memberSince: 'July 2026',
  };

  const readingHistory = [
    { id: '1', title: 'The Global Shift in Semiconductor Manufacturing', date: 'Jul 4, 2026', category: 'Tech' },
    { id: '2', title: 'Why Urban Centers are Reclaiming Their Streets', date: 'Jul 2, 2026', category: 'Cities' },
    { id: '3', title: 'The Future of Deep Space Telescopes', date: 'Jun 28, 2026', category: 'Science' },
  ];

  return (
    <div className="min-h-screen bg-gray-50 dark:bg-[#050505] py-12 md:py-24">
      <div className="max-w-5xl mx-auto px-4 md:px-8">
        <h1 className="font-headline font-black text-4xl md:text-5xl mb-12 tracking-tight text-foreground">
          Your Dashboard
        </h1>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-8">
          {/* Sidebar - Account Info & Support */}
          <div className="md:col-span-1 space-y-8">
            <div className="bg-background border border-border p-6 shadow-sm">
              <h2 className="text-xs font-bold uppercase tracking-widest text-gray-500 mb-6 border-b border-border pb-2">Account</h2>
              <div className="flex items-center space-x-4 mb-6">
                <div className="w-16 h-16 rounded-full bg-foreground text-background flex items-center justify-center font-headline font-bold text-2xl">
                  {user.name.charAt(0)}
                </div>
                <div>
                  <h3 className="font-bold text-foreground font-sans">{user.name}</h3>
                  <p className="text-sm text-gray-500">{user.email}</p>
                </div>
              </div>
              <p className="text-sm font-sans text-gray-500 mb-6">
                Reader since {user.memberSince}
              </p>
              <button className="w-full bg-transparent border border-border text-foreground py-2 text-sm font-bold uppercase tracking-wider hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors cursor-pointer">
                Edit Profile
              </button>
            </div>

            <div className="bg-background border border-border p-6 shadow-sm">
              <h2 className="text-xs font-bold uppercase tracking-widest text-gray-500 mb-6 border-b border-border pb-2">Support Us</h2>
              <div className="space-y-4 font-sans">
                <div className="flex items-center justify-between">
                  <span className="font-bold text-foreground">Independent Journalism</span>
                  <span className="bg-accent text-white text-xs font-bold px-2 py-1 uppercase tracking-wider">Free</span>
                </div>
                <p className="text-sm text-gray-500">We never charge for content. If you love what we do, please consider donating to keep our newsroom running.</p>
                <button className="w-full mt-4 bg-accent text-white py-2 text-sm font-bold uppercase tracking-wider hover:opacity-90 transition-opacity cursor-pointer shadow-sm">
                  Donate
                </button>
              </div>
            </div>
          </div>

          {/* Main Area - Reading History */}
          <div className="md:col-span-2">
            <div className="bg-background border border-border p-6 shadow-sm min-h-[400px]">
              <div className="flex items-center justify-between border-b border-border pb-4 mb-6">
                <h2 className="text-lg font-black font-headline tracking-tight text-foreground">Reading History</h2>
                <span className="text-sm text-accent hover:opacity-80 transition-opacity cursor-pointer font-bold">View All</span>
              </div>
              
              {readingHistory.length > 0 ? (
                <div className="space-y-6">
                  {readingHistory.map((item) => (
                    <article key={item.id} className="flex flex-col border-b border-border pb-6 last:border-0 last:pb-0">
                      <span className="font-sans text-[10px] font-bold uppercase tracking-widest text-accent mb-2">
                        {item.category} • {item.date}
                      </span>
                      <Link href={`/article/${item.id}`} className="group">
                        <h3 className="font-headline font-bold text-xl leading-tight text-foreground group-hover:text-foreground/70 transition-colors">
                          {item.title}
                        </h3>
                      </Link>
                    </article>
                  ))}
                </div>
              ) : (
                <div className="flex flex-col items-center justify-center h-64 text-center">
                  <svg className="w-12 h-12 text-gray-300 mb-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={1} d="M12 6.253v13m0-13C10.832 5.477 9.246 5 7.5 5S4.168 5.477 3 6.253v13C4.168 18.477 5.754 18 7.5 18s3.332.477 4.5 1.253m0-13C13.168 5.477 14.754 5 16.5 5c1.747 0 3.332.477 4.5 1.253v13C19.832 18.477 18.247 18 16.5 18c-1.746 0-3.332.477-4.5 1.253" /></svg>
                  <h3 className="text-lg font-bold font-headline text-foreground">No recent activity</h3>
                  <p className="mt-2 text-sm text-gray-500 max-w-sm font-sans">
                    Articles you read or save will appear here for easy access later.
                  </p>
                  <Link href="/" className="mt-6 bg-accent text-white px-6 py-2 text-sm font-bold uppercase tracking-wider hover:opacity-90 transition-opacity">
                    Start Reading
                  </Link>
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
